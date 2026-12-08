use crate::ipc::IpcErrorCode;
use serde::Serialize;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_LOG_BYTES: u64 = 1024 * 1024;

#[derive(Serialize)]
struct LogRecord<'a> {
    timestamp: u64,
    level: &'static str,
    event: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    task_id: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    code: Option<IpcErrorCode>,
}

/// Minimal JSON-lines logger with a strict size cap. Only allow-listed event
/// names, generated task IDs, and error codes are written; never raw errors.
pub struct SafeLogger {
    path: PathBuf,
    lock: Mutex<()>,
}

impl SafeLogger {
    pub fn new(directory: impl AsRef<Path>) -> Self {
        Self {
            path: directory.as_ref().join("app.log"),
            lock: Mutex::new(()),
        }
    }

    pub fn event(&self, event: &'static str, task_id: Option<&str>, code: Option<IpcErrorCode>) {
        let Ok(_guard) = self.lock.lock() else { return };
        let Some(parent) = self.path.parent() else {
            return;
        };
        if fs::create_dir_all(parent).is_err() {
            return;
        }
        let record = LogRecord {
            timestamp: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs(),
            level: if code.is_some() { "warn" } else { "info" },
            event,
            task_id,
            code,
        };
        let Ok(mut line) = serde_json::to_vec(&record) else {
            return;
        };
        line.push(b'\n');
        let current_size = fs::metadata(&self.path)
            .map(|metadata| metadata.len())
            .unwrap_or(0);
        if current_size.saturating_add(line.len() as u64) > MAX_LOG_BYTES {
            let rotated = self.path.with_extension("log.1");
            let _ = fs::remove_file(&rotated);
            if self.path.exists() && fs::rename(&self.path, rotated).is_err() {
                return;
            }
        }
        if let Ok(mut options) = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)
        {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = options.set_permissions(fs::Permissions::from_mode(0o600));
            }
            let _ = options.write_all(&line);
        }
    }
}
