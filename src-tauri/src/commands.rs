//! Tauri v2 IPC commands.
//!
//! Process execution and event emission are intentionally separate from this API layer.
//! Commands validate/persist lifecycle changes and delegate scheduling to `QueueManager`.

use crate::binaries::BinaryManager;
use crate::core::{
    fetch_metadata_with_options as run_metadata, run_download_with_cancel_options, MetadataOptions,
    QueueManager, RunnerError, RunnerEvent, RunnerOptions, RunnerStop,
};
use crate::db::DownloadRepository;
use crate::ipc::{
    BinariesStatus, DownloadRequest, DownloadSettings, DownloadStatus, DownloadTask, IpcError,
    VideoMeta,
};
use crate::observability::SafeLogger;
use rusqlite::Connection;
use std::collections::HashMap;
use std::sync::atomic::AtomicU64;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{Emitter, Manager, Runtime};

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

pub struct AppState {
    pub(crate) repository: Mutex<DownloadRepository>,
    pub(crate) queue: Mutex<QueueManager>,
    pub(crate) binaries: BinaryManager,
    pub(crate) processes: Mutex<HashMap<String, ProcessControl>>,
    pub(crate) settings: Mutex<DownloadSettings>,
    pub(crate) logger: SafeLogger,
}

pub(crate) struct ProcessControl {
    pub cancelled: Arc<AtomicBool>,
    pub child: Option<Arc<Mutex<std::process::Child>>>,
}

impl AppState {
    pub fn new(
        connection: Connection,
        max_concurrent: usize,
        bin_dir: impl Into<std::path::PathBuf>,
    ) -> Result<Self, String> {
        let bin_dir = bin_dir.into();
        let log_dir = bin_dir.parent().unwrap_or(&bin_dir).join("logs");
        let logger = SafeLogger::new(log_dir);
        let repository = DownloadRepository::new(connection);
        let settings = repository
            .load_settings()
            .map_err(|error| error.to_string())?;
        let persisted_tasks = repository.list().map_err(|error| error.to_string())?;
        let mut queue = QueueManager::new(if settings.max_concurrent == 0 {
            max_concurrent
        } else {
            settings.max_concurrent
        })
        .map_err(|error| error.to_string())?;

        // A process cannot survive an application restart reliably. Requeue
        // tasks that were active and let the normal dispatcher resume them.
        let mut recovered = 0;
        for mut task in persisted_tasks {
            if matches!(
                &task.status,
                DownloadStatus::Queued
                    | DownloadStatus::Downloading
                    | DownloadStatus::PostProcessing
            ) {
                if matches!(
                    &task.status,
                    DownloadStatus::Downloading | DownloadStatus::PostProcessing
                ) {
                    repository
                        .update_status(&task.id, &DownloadStatus::Queued, None, None, now())
                        .map_err(|error| error.to_string())?;
                    task.status = DownloadStatus::Queued;
                    recovered += 1;
                }
                queue.enqueue(&task).map_err(|error| error.to_string())?;
            }
        }
        if recovered > 0 {
            logger.event("startup.recovered_tasks", None, None);
        }

        Ok(Self {
            repository: Mutex::new(repository),
            queue: Mutex::new(queue),
            binaries: BinaryManager::for_platform(bin_dir),
            processes: Mutex::new(HashMap::new()),
            settings: Mutex::new(settings),
            logger,
        })
    }
}

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock is before UNIX epoch")
        .as_secs() as i64
}

fn next_task_id() -> String {
    format!("task-{}-{}", now(), NEXT_ID.fetch_add(1, Ordering::Relaxed))
}

fn lock_error<T>(_: std::sync::PoisonError<T>) -> String {
    "application state lock is poisoned".into()
}

#[tauri::command]
pub fn enqueue_download<R: Runtime>(
    app: tauri::AppHandle<R>,
    state: tauri::State<'_, AppState>,
    request: DownloadRequest,
) -> Result<String, IpcError> {
    state.binaries.yt_dlp_path().ok_or_else(|| {
        "yt-dlp не найден. Установите бинарник в настройках приложения".to_owned()
    })?;
    let settings = state.settings.lock().map_err(lock_error)?.clone();
    let mut request = request;
    if request.output_dir.trim().is_empty() {
        request.output_dir = settings.output_dir.clone();
    }
    if request.output_dir.trim().is_empty() {
        return Err("укажите папку сохранения в настройках или в форме загрузки".into());
    }
    let id = next_task_id();
    let task = {
        let repository = state.repository.lock().map_err(lock_error)?;
        repository
            .insert(&id, &request, now())
            .map_err(|error| error.to_string())?
    };
    state
        .queue
        .lock()
        .map_err(lock_error)?
        .enqueue(&task)
        .map_err(|error| error.to_string())?;
    dispatch_available(&app, &state)?;
    state.logger.event("download.enqueued", Some(&id), None);
    Ok(id)
}

#[tauri::command]
pub fn get_downloads(state: tauri::State<'_, AppState>) -> Result<Vec<DownloadTask>, IpcError> {
    state
        .repository
        .lock()
        .map_err(lock_error)?
        .list()
        .map_err(|error| error.to_string())
        .map_err(IpcError::from)
}

#[tauri::command]
pub fn pause_download<R: Runtime>(
    app: tauri::AppHandle<R>,
    state: tauri::State<'_, AppState>,
    task_id: String,
) -> Result<(), IpcError> {
    let control = state
        .processes
        .lock()
        .map_err(lock_error)?
        .get(&task_id)
        .map(|control| (control.cancelled.clone(), control.child.clone()));
    state
        .queue
        .lock()
        .map_err(lock_error)?
        .transition(&task_id, DownloadStatus::Paused)
        .map_err(|error| error.to_string())?;
    if let Some((cancelled, child)) = control {
        cancelled.store(true, Ordering::Release);
        if let Some(child) = child {
            child
                .lock()
                .map_err(lock_error)?
                .kill()
                .map_err(|error| format!("cannot stop download: {error}"))?;
        }
    }
    update_status(&state, &task_id, DownloadStatus::Paused)?;
    emit_status(&app, &task_id, DownloadStatus::Paused, None, None);
    state.logger.event("download.paused", Some(&task_id), None);
    Ok(())
}

#[tauri::command]
pub fn resume_download<R: Runtime>(
    app: tauri::AppHandle<R>,
    state: tauri::State<'_, AppState>,
    task_id: String,
) -> Result<(), IpcError> {
    state
        .queue
        .lock()
        .map_err(lock_error)?
        .transition(&task_id, DownloadStatus::Queued)
        .map_err(|error| error.to_string())?;
    update_status(&state, &task_id, DownloadStatus::Queued)?;
    dispatch_available(&app, &state)?;
    Ok(())
}

#[tauri::command]
pub fn cancel_download<R: Runtime>(
    app: tauri::AppHandle<R>,
    state: tauri::State<'_, AppState>,
    task_id: String,
    delete_files: bool,
) -> Result<(), IpcError> {
    let task = state
        .repository
        .lock()
        .map_err(lock_error)?
        .get(&task_id)
        .map_err(|error| error.to_string())?
        .ok_or_else(|| format!("unknown task: {task_id}"))?;
    let control = state.processes.lock().map_err(lock_error)?.remove(&task_id);
    if let Some(control) = control {
        control.cancelled.store(true, Ordering::Release);
        if let Some(child) = control.child {
            child
                .lock()
                .map_err(lock_error)?
                .kill()
                .map_err(|error| format!("cannot stop download: {error}"))?;
        }
    }
    state
        .queue
        .lock()
        .map_err(lock_error)?
        .remove(&task_id)
        .map_err(|error| error.to_string())?;
    let deleted = state
        .repository
        .lock()
        .map_err(lock_error)?
        .delete(&task_id)
        .map_err(|error| error.to_string())?;
    if deleted {
        if delete_files {
            if let Some(path) = task.file_path.as_deref() {
                let _ = std::fs::remove_file(path);
            }
        }
        state
            .logger
            .event("download.cancelled", Some(&task_id), None);
        dispatch_available(&app, &state)?;
        Ok(())
    } else {
        Err(format!("unknown task: {task_id}").into())
    }
}

fn update_status(
    state: &tauri::State<'_, AppState>,
    task_id: &str,
    status: DownloadStatus,
) -> Result<(), String> {
    let changed = state
        .repository
        .lock()
        .map_err(lock_error)?
        .update_status(task_id, &status, None, None, now())
        .map_err(|error| error.to_string())?;
    if changed {
        Ok(())
    } else {
        Err(format!("unknown task: {task_id}"))
    }
}

fn update_status_with(
    state: &tauri::State<'_, AppState>,
    task_id: &str,
    status: DownloadStatus,
    error_message: Option<&str>,
    file_path: Option<&str>,
) -> Result<(), String> {
    let changed = state
        .repository
        .lock()
        .map_err(lock_error)?
        .update_status(task_id, &status, error_message, file_path, now())
        .map_err(|error| error.to_string())?;
    if changed {
        Ok(())
    } else {
        Err(format!("unknown task: {task_id}"))
    }
}

fn emit_status<R: Runtime>(
    app: &tauri::AppHandle<R>,
    id: &str,
    status: DownloadStatus,
    error_message: Option<String>,
    file_path: Option<String>,
) {
    let _ = app.emit(
        "download:status",
        crate::ipc::DownloadStatusEvent {
            id: id.to_owned(),
            status,
            error_message,
            file_path,
        },
    );
}

fn spawn_download<R: Runtime>(
    app: tauri::AppHandle<R>,
    task: DownloadTask,
    yt_dlp: std::path::PathBuf,
    options: RunnerOptions,
) {
    std::thread::spawn(move || {
        let task_id = task.id.clone();
        let request = task_to_request(&task);
        let cancelled = Arc::new(AtomicBool::new(false));
        if let Ok(mut processes) = app.state::<AppState>().processes.lock() {
            processes.insert(
                task_id.clone(),
                ProcessControl {
                    cancelled: cancelled.clone(),
                    child: None,
                },
            );
        }
        let result = run_download_with_cancel_options(
            &yt_dlp,
            &task_id,
            &request,
            cancelled.clone(),
            |child| {
                let stop_immediately = cancelled.load(Ordering::Acquire);
                if let Ok(mut processes) = app.state::<AppState>().processes.lock() {
                    if let Some(control) = processes.get_mut(&task_id) {
                        control.child = Some(child.clone());
                    }
                }
                if stop_immediately {
                    if let Ok(mut process) = child.lock() {
                        let _ = process.kill();
                    }
                }
            },
            options,
            |event| {
                let state = app.state::<AppState>();
                match event {
                    RunnerEvent::Progress(progress) => {
                        if let Ok(repository) = state.repository.lock() {
                            let _ = repository.update_progress(
                                &task_id,
                                progress.downloaded_bytes,
                                progress.total_bytes,
                                now(),
                            );
                        }
                        let _ = app.emit("download:progress", progress);
                    }
                    RunnerEvent::PostProcessing => {
                        if let Ok(mut queue) = state.queue.lock() {
                            let _ = queue.transition(&task_id, DownloadStatus::PostProcessing);
                        }
                        if let Ok(repository) = state.repository.lock() {
                            let _ = repository.update_status(
                                &task_id,
                                &DownloadStatus::PostProcessing,
                                None,
                                None,
                                now(),
                            );
                        }
                        emit_status(&app, &task_id, DownloadStatus::PostProcessing, None, None);
                    }
                }
            },
        );
        if let Ok(mut processes) = app.state::<AppState>().processes.lock() {
            processes.remove(&task_id);
        }
        let state = app.state::<AppState>();
        // cancel_download can remove the DB row while the runner is leaving
        // its read loop. Never emit a terminal event for that deleted task.
        let still_present = state
            .repository
            .lock()
            .ok()
            .and_then(|repository| repository.get(&task_id).ok())
            .flatten()
            .is_some();
        if !still_present {
            let _ = dispatch_available(&app, &state);
            return;
        }
        match result {
            Ok(result) => {
                state
                    .logger
                    .event("download.completed", Some(&task_id), None);
                if let Ok(mut queue) = state.queue.lock() {
                    let _ = queue.transition(&task_id, DownloadStatus::Completed);
                }
                let path = result.file_path.display().to_string();
                if let Ok(repository) = state.repository.lock() {
                    let _ = repository.update_status(
                        &task_id,
                        &DownloadStatus::Completed,
                        None,
                        Some(&path),
                        now(),
                    );
                }
                emit_status(&app, &task_id, DownloadStatus::Completed, None, Some(path));
            }
            Err(RunnerError::Stopped(RunnerStop::Cancelled)) => {
                // pause/cancel already persisted the desired result; do not
                // turn a deliberately killed process into Failed.
            }
            Err(RunnerError::Failed(error)) => {
                let classified = IpcError::from_message(&error);
                state.logger.event(
                    "download.failed",
                    Some(&task_id),
                    Some(classified.code.clone()),
                );
                let safe_message = classified.message.clone();
                if let Ok(mut queue) = state.queue.lock() {
                    let _ = queue.transition(&task_id, DownloadStatus::Failed);
                }
                if let Ok(repository) = state.repository.lock() {
                    let _ = repository.update_status(
                        &task_id,
                        &DownloadStatus::Failed,
                        Some(&safe_message),
                        None,
                        now(),
                    );
                }
                emit_status(
                    &app,
                    &task_id,
                    DownloadStatus::Failed,
                    Some(safe_message),
                    None,
                );
            }
        }
        let state = app.state::<AppState>();
        let _ = dispatch_available(&app, &state);
    });
}

/// Fills all free slots, persists each transition before starting its process,
/// and is called after enqueue, startup recovery, and runner completion.
fn dispatch_available<R: Runtime>(
    app: &tauri::AppHandle<R>,
    state: &tauri::State<'_, AppState>,
) -> Result<(), String> {
    let Some(yt_dlp) = state.binaries.yt_dlp_path() else {
        return Ok(());
    };
    let ids = state.queue.lock().map_err(lock_error)?.dispatch();

    for id in ids {
        let task = state
            .repository
            .lock()
            .map_err(lock_error)?
            .get(&id)
            .map_err(|error| error.to_string())?
            .ok_or_else(|| format!("queued task disappeared: {id}"))?;
        update_status_with(state, &id, DownloadStatus::Downloading, None, None)?;
        emit_status(app, &id, DownloadStatus::Downloading, None, None);
        let settings = state.settings.lock().map_err(lock_error)?.clone();
        spawn_download(
            app.clone(),
            task,
            yt_dlp.clone(),
            RunnerOptions {
                proxy: (!settings.proxy.is_empty()).then_some(settings.proxy),
                cookies_path: (!settings.cookies_path.is_empty()).then_some(settings.cookies_path),
            },
        );
    }
    Ok(())
}

pub(crate) fn start_recovered_downloads<R: Runtime>(
    app: tauri::AppHandle<R>,
    state: &tauri::State<'_, AppState>,
) -> Result<(), String> {
    dispatch_available(&app, state)
}

fn task_to_request(task: &DownloadTask) -> DownloadRequest {
    DownloadRequest {
        url: task.url.clone(),
        title: task.title.clone(),
        thumbnail_url: task.thumbnail_url.clone(),
        format_spec: task.format_spec.clone(),
        section_range: task.section_range.clone(),
        output_dir: task.output_dir.clone(),
    }
}

#[tauri::command]
pub fn fetch_metadata(
    state: tauri::State<'_, AppState>,
    url: String,
) -> Result<VideoMeta, IpcError> {
    let yt_dlp = state.binaries.yt_dlp_path().ok_or_else(|| {
        "yt-dlp не найден. Установите бинарник в настройках приложения".to_owned()
    })?;
    let settings = state.settings.lock().map_err(lock_error)?.clone();
    let result = run_metadata(
        &yt_dlp,
        &url,
        MetadataOptions {
            proxy: (!settings.proxy.is_empty()).then_some(settings.proxy),
            cookies_path: (!settings.cookies_path.is_empty()).then_some(settings.cookies_path),
        },
    );
    if let Err(error) = &result {
        let error = IpcError::from_message(error);
        state
            .logger
            .event("metadata.failed", None, Some(error.code));
    }
    result.map_err(IpcError::from)
}

#[tauri::command]
pub fn get_settings(state: tauri::State<'_, AppState>) -> Result<DownloadSettings, IpcError> {
    state
        .settings
        .lock()
        .map(|settings| settings.clone())
        .map_err(lock_error)
        .map_err(IpcError::from)
}

#[tauri::command]
pub fn save_settings<R: Runtime>(
    app: tauri::AppHandle<R>,
    state: tauri::State<'_, AppState>,
    mut settings: DownloadSettings,
) -> Result<DownloadSettings, IpcError> {
    settings.output_dir = settings.output_dir.trim().to_owned();
    settings.proxy = settings.proxy.trim().to_owned();
    settings.cookies_path = settings.cookies_path.trim().to_owned();
    settings.max_concurrent = settings.max_concurrent.clamp(1, 10);
    state
        .repository
        .lock()
        .map_err(lock_error)?
        .save_settings(&settings)
        .map_err(|error| error.to_string())?;
    *state.settings.lock().map_err(lock_error)? = settings.clone();
    state
        .queue
        .lock()
        .map_err(lock_error)?
        .set_max_concurrent(settings.max_concurrent)
        .map_err(|error| error.to_string())?;
    dispatch_available(&app, &state)?;
    Ok(settings)
}

#[tauri::command]
pub fn check_binaries(state: tauri::State<'_, AppState>) -> Result<BinariesStatus, IpcError> {
    Ok(state.binaries.check())
}

#[tauri::command]
pub fn update_yt_dlp(state: tauri::State<'_, AppState>) -> Result<String, IpcError> {
    let result = state.binaries.update_yt_dlp();
    if let Err(error) = &result {
        let error = IpcError::from_message(error);
        state
            .logger
            .event("binary.update_failed", None, Some(error.code));
    }
    result.map_err(IpcError::from)
}

/// Stops children owned by this app before the event loop exits. This also
/// prevents yt-dlp/ffmpeg from continuing as an orphan after a normal shutdown.
pub fn stop_active_processes(state: &AppState) {
    if let Ok(mut processes) = state.processes.lock() {
        for (task_id, control) in processes.iter_mut() {
            control.cancelled.store(true, Ordering::Release);
            if let Some(child) = &control.child {
                if let Ok(mut child) = child.lock() {
                    let _ = child.kill();
                }
            }
            state
                .logger
                .event("process.stopped_on_exit", Some(task_id), None);
        }
    }
}

/// Keeps runner event types available at the command boundary for the next stage.
#[allow(dead_code)]
fn _runner_event_type(_: RunnerEvent) {}
