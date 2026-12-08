use crate::ipc::{DownloadStatus, DownloadTask};
use std::collections::{HashMap, HashSet, VecDeque};
use std::fmt;

/// A small, deterministic state machine for one download.
pub fn can_transition(from: &DownloadStatus, to: &DownloadStatus) -> bool {
    matches!(
        (from, to),
        (DownloadStatus::Queued, DownloadStatus::Downloading)
            | (DownloadStatus::Queued, DownloadStatus::Paused)
            | (DownloadStatus::Queued, DownloadStatus::Failed)
            | (DownloadStatus::Downloading, DownloadStatus::PostProcessing)
            | (DownloadStatus::Downloading, DownloadStatus::Paused)
            | (DownloadStatus::Downloading, DownloadStatus::Failed)
            | (DownloadStatus::PostProcessing, DownloadStatus::Paused)
            | (DownloadStatus::PostProcessing, DownloadStatus::Completed)
            | (DownloadStatus::PostProcessing, DownloadStatus::Failed)
            | (DownloadStatus::Paused, DownloadStatus::Queued)
    )
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QueueError {
    DuplicateTask(String),
    UnknownTask(String),
    InvalidTransition {
        id: String,
        from: DownloadStatus,
        to: DownloadStatus,
    },
    InvalidConcurrency,
}

impl fmt::Display for QueueError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DuplicateTask(id) => write!(formatter, "task already exists: {id}"),
            Self::UnknownTask(id) => write!(formatter, "unknown task: {id}"),
            Self::InvalidTransition { id, from, to } => {
                write!(formatter, "invalid transition for {id}: {from:?} -> {to:?}")
            }
            Self::InvalidConcurrency => {
                write!(formatter, "max concurrency must be greater than zero")
            }
        }
    }
}

impl std::error::Error for QueueError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueueSnapshot {
    pub queued: Vec<String>,
    pub active: Vec<String>,
}

/// In-memory scheduler. Persistence and process execution are intentionally kept outside it.
/// The manager owns ordering and validates all lifecycle transitions before a runner is started.
#[derive(Debug)]
pub struct QueueManager {
    max_concurrent: usize,
    tasks: HashMap<String, DownloadStatus>,
    queued: VecDeque<String>,
    active: HashSet<String>,
}

impl QueueManager {
    pub fn new(max_concurrent: usize) -> Result<Self, QueueError> {
        if max_concurrent == 0 {
            return Err(QueueError::InvalidConcurrency);
        }
        Ok(Self {
            max_concurrent,
            tasks: HashMap::new(),
            queued: VecDeque::new(),
            active: HashSet::new(),
        })
    }

    pub fn max_concurrent(&self) -> usize {
        self.max_concurrent
    }

    pub fn set_max_concurrent(&mut self, max_concurrent: usize) -> Result<(), QueueError> {
        if max_concurrent == 0 {
            return Err(QueueError::InvalidConcurrency);
        }
        self.max_concurrent = max_concurrent;
        Ok(())
    }

    pub fn enqueue(&mut self, task: &DownloadTask) -> Result<(), QueueError> {
        if self.tasks.contains_key(&task.id) {
            return Err(QueueError::DuplicateTask(task.id.clone()));
        }
        if task.status != DownloadStatus::Queued {
            return Err(QueueError::InvalidTransition {
                id: task.id.clone(),
                from: task.status.clone(),
                to: DownloadStatus::Queued,
            });
        }
        self.tasks.insert(task.id.clone(), DownloadStatus::Queued);
        self.queued.push_back(task.id.clone());
        Ok(())
    }

    /// Starts as many queued tasks as available slots and returns them in FIFO order.
    pub fn dispatch(&mut self) -> Vec<String> {
        let available = self.max_concurrent.saturating_sub(self.active.len());
        let mut started = Vec::with_capacity(available);
        for _ in 0..available {
            let Some(id) = self.queued.pop_front() else {
                break;
            };
            self.active.insert(id.clone());
            self.tasks.insert(id.clone(), DownloadStatus::Downloading);
            started.push(id);
        }
        started
    }

    pub fn transition(&mut self, id: &str, to: DownloadStatus) -> Result<(), QueueError> {
        let from = self
            .tasks
            .get(id)
            .cloned()
            .ok_or_else(|| QueueError::UnknownTask(id.to_owned()))?;
        if !can_transition(&from, &to) {
            return Err(QueueError::InvalidTransition {
                id: id.to_owned(),
                from,
                to,
            });
        }

        self.tasks.insert(id.to_owned(), to.clone());
        match to {
            DownloadStatus::Queued => {
                if !self.queued.iter().any(|queued_id| queued_id == id) {
                    self.queued.push_back(id.to_owned());
                }
            }
            DownloadStatus::Downloading => {
                self.queued.retain(|queued_id| queued_id != id);
                self.active.insert(id.to_owned());
            }
            DownloadStatus::Paused | DownloadStatus::Completed | DownloadStatus::Failed => {
                self.queued.retain(|queued_id| queued_id != id);
                self.active.remove(id);
            }
            DownloadStatus::PostProcessing => {
                self.queued.retain(|queued_id| queued_id != id);
            }
        }
        Ok(())
    }

    /// Removes a task from the scheduler. This is used by cancel, and is
    /// deliberately different from a lifecycle transition because cancelled
    /// tasks are not part of the public status enum.
    pub fn remove(&mut self, id: &str) -> Result<DownloadStatus, QueueError> {
        self.remove_if_present(id)
            .ok_or_else(|| QueueError::UnknownTask(id.to_owned()))
    }

    /// Removes a task from the scheduler if it was registered in this process.
    /// Persisted terminal tasks are not re-registered on startup, but can still
    /// be deleted from the repository.
    pub fn remove_if_present(&mut self, id: &str) -> Option<DownloadStatus> {
        let status = self.tasks.remove(id);
        self.queued.retain(|queued_id| queued_id != id);
        self.active.remove(id);
        status
    }

    pub fn status(&self, id: &str) -> Option<&DownloadStatus> {
        self.tasks.get(id)
    }

    pub fn snapshot(&self) -> QueueSnapshot {
        QueueSnapshot {
            queued: self.queued.iter().cloned().collect(),
            active: self.active.iter().cloned().collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn task(id: &str) -> DownloadTask {
        DownloadTask {
            id: id.into(),
            url: "https://example.test/video".into(),
            title: id.into(),
            thumbnail_url: None,
            format_spec: "best".into(),
            section_range: None,
            output_dir: "/tmp".into(),
            file_path: None,
            status: DownloadStatus::Queued,
            downloaded_bytes: 0,
            total_bytes: 0,
            error_message: None,
            created_at: 1,
            updated_at: 1,
        }
    }

    #[test]
    fn dispatches_fifo_and_respects_concurrency() {
        let mut queue = QueueManager::new(2).unwrap();
        queue.enqueue(&task("one")).unwrap();
        queue.enqueue(&task("two")).unwrap();
        queue.enqueue(&task("three")).unwrap();

        assert_eq!(queue.dispatch(), vec!["one", "two"]);
        assert!(queue.dispatch().is_empty());
        assert_eq!(queue.status("one"), Some(&DownloadStatus::Downloading));
        assert_eq!(queue.snapshot().queued, vec!["three"]);
    }

    #[test]
    fn completion_frees_slot_and_pause_can_resume() {
        let mut queue = QueueManager::new(1).unwrap();
        queue.enqueue(&task("one")).unwrap();
        queue.enqueue(&task("two")).unwrap();
        assert_eq!(queue.dispatch(), vec!["one"]);
        queue.transition("one", DownloadStatus::Paused).unwrap();
        queue.transition("one", DownloadStatus::Queued).unwrap();
        assert_eq!(queue.dispatch(), vec!["two"]);
        queue
            .transition("two", DownloadStatus::PostProcessing)
            .unwrap();
        queue.transition("two", DownloadStatus::Completed).unwrap();
        assert!(queue.snapshot().active.is_empty());
    }

    #[test]
    fn rejects_invalid_transitions_and_duplicates() {
        let mut queue = QueueManager::new(1).unwrap();
        queue.enqueue(&task("one")).unwrap();
        assert!(matches!(
            queue.enqueue(&task("one")),
            Err(QueueError::DuplicateTask(_))
        ));
        assert!(matches!(
            queue.transition("one", DownloadStatus::Completed),
            Err(QueueError::InvalidTransition { .. })
        ));
        assert!(matches!(
            queue.transition("missing", DownloadStatus::Paused),
            Err(QueueError::UnknownTask(_))
        ));
    }

    #[test]
    fn zero_concurrency_is_rejected() {
        assert!(matches!(
            QueueManager::new(0),
            Err(QueueError::InvalidConcurrency)
        ));
    }

    #[test]
    fn remove_releases_active_slot_and_forgets_task() {
        let mut queue = QueueManager::new(1).unwrap();
        queue.enqueue(&task("one")).unwrap();
        assert_eq!(queue.dispatch(), vec!["one"]);
        assert_eq!(queue.remove("one").unwrap(), DownloadStatus::Downloading);
        assert!(queue.snapshot().active.is_empty());
        assert!(queue.status("one").is_none());
    }

    #[test]
    fn remove_if_present_handles_tasks_not_registered_after_restart() {
        let mut queue = QueueManager::new(1).unwrap();
        assert_eq!(queue.remove_if_present("persisted-completed-task"), None);
    }
}
