use crate::ipc::{DownloadProgress, DownloadRequest};
use std::fmt;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};
use std::thread;
use std::time::{Duration, Instant};

const PROGRESS_INTERVAL: Duration = Duration::from_millis(200);
const MAX_STDERR_BYTES: usize = 32 * 1024;

#[derive(Debug, Clone, PartialEq)]
pub enum RunnerEvent {
    Progress(DownloadProgress),
    PostProcessing,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunnerResult {
    pub file_path: PathBuf,
}

#[derive(Debug, Clone, Default)]
pub struct RunnerOptions {
    pub proxy: Option<String>,
    pub cookies_path: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunnerStop {
    Cancelled,
}

/// Runs one yt-dlp process and converts its fixed stdout protocol into events.
/// stderr is drained on a separate thread so a verbose extractor cannot block
/// the child process while stdout is being parsed.
pub fn run_download<F>(
    yt_dlp: &Path,
    task_id: &str,
    request: &DownloadRequest,
    emit: F,
) -> Result<RunnerResult, String>
where
    F: FnMut(RunnerEvent),
{
    run_download_with_cancel_options(
        yt_dlp,
        task_id,
        request,
        Arc::new(AtomicBool::new(false)),
        |_| {},
        RunnerOptions::default(),
        emit,
    )
    .map_err(|error| match error {
        RunnerError::Stopped(RunnerStop::Cancelled) => "download cancelled".to_owned(),
        RunnerError::Failed(message) => message,
    })
}

pub enum RunnerError {
    Stopped(RunnerStop),
    Failed(String),
}

impl From<String> for RunnerError {
    fn from(value: String) -> Self {
        Self::Failed(value)
    }
}

/// Variant used by the command layer. The cancellation flag is set before
/// killing the child, so an EOF caused by kill is never reported as a failure.
pub fn run_download_with_cancel<F>(
    yt_dlp: &Path,
    task_id: &str,
    request: &DownloadRequest,
    cancelled: Arc<AtomicBool>,
    on_spawn: impl FnOnce(Arc<Mutex<std::process::Child>>),
    emit: F,
) -> Result<RunnerResult, RunnerError>
where
    F: FnMut(RunnerEvent),
{
    run_download_with_cancel_options(
        yt_dlp,
        task_id,
        request,
        cancelled,
        on_spawn,
        RunnerOptions::default(),
        emit,
    )
}

pub fn run_download_with_cancel_options<F>(
    yt_dlp: &Path,
    task_id: &str,
    request: &DownloadRequest,
    cancelled: Arc<AtomicBool>,
    on_spawn: impl FnOnce(Arc<Mutex<std::process::Child>>),
    options: RunnerOptions,
    mut emit: F,
) -> Result<RunnerResult, RunnerError>
where
    F: FnMut(RunnerEvent),
{
    std::fs::create_dir_all(&request.output_dir)
        .map_err(|error| RunnerError::from(format!("cannot create output directory: {error}")))?;
    let mut command = Command::new(yt_dlp);
    command
        .arg("--newline")
        // `--print` implies quiet mode in yt-dlp; explicitly re-enable
        // progress so the progress template continues to reach stdout.
        .arg("--progress")
        .arg("--no-playlist")
        .arg("--continue")
        .arg("--progress-template")
        .arg("download:PROG|%(progress.downloaded_bytes)s|%(progress.total_bytes,progress.total_bytes_estimate)s|%(progress.speed)s|%(progress.eta)s")
        .arg("--progress-template")
        .arg("postprocess:POST|%(progress.status)s")
        .arg("--print")
        .arg("after_move:file:%(filepath)s")
        .arg("-f")
        .arg(&request.format_spec)
        .arg("-o")
        .arg(Path::new(&request.output_dir).join("%(title)s.%(ext)s"))
        .arg(&request.url)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(section) = &request.section_range {
        command.arg("--download-sections").arg(section);
    }
    if let Some(proxy) = options.proxy.as_deref().filter(|value| !value.is_empty()) {
        command.arg("--proxy").arg(proxy);
    }
    if let Some(cookies) = options
        .cookies_path
        .as_deref()
        .filter(|value| !value.is_empty())
    {
        command.arg("--cookies").arg(cookies);
    }

    let child = command
        .spawn()
        .map_err(|error| RunnerError::from(format!("cannot start yt-dlp: {error}")))?;
    let child = Arc::new(Mutex::new(child));
    on_spawn(child.clone());
    let stdout = child
        .lock()
        .map_err(|_| RunnerError::from("child process lock poisoned".to_owned()))?
        .stdout
        .take()
        .ok_or_else(|| RunnerError::from("yt-dlp stdout was not captured".to_owned()))?;
    let stderr = child
        .lock()
        .map_err(|_| RunnerError::from("child process lock poisoned".to_owned()))?
        .stderr
        .take()
        .ok_or_else(|| RunnerError::from("yt-dlp stderr was not captured".to_owned()))?;
    let (stderr_tx, stderr_rx) = mpsc::channel();
    thread::spawn(move || {
        let mut captured = Vec::with_capacity(MAX_STDERR_BYTES);
        let mut reader = BufReader::new(stderr);
        let mut buffer = [0_u8; 4096];
        loop {
            match reader.read(&mut buffer) {
                Ok(0) | Err(_) => break,
                Ok(count) => {
                    let remaining = MAX_STDERR_BYTES.saturating_sub(captured.len());
                    captured.extend_from_slice(&buffer[..count.min(remaining)]);
                }
            }
        }
        let _ = stderr_tx.send(captured);
    });

    let mut throttler = ProgressThrottler::default();
    let mut file_path = None;
    for line in BufReader::new(stdout).lines() {
        if cancelled.load(Ordering::Acquire) {
            break;
        }
        let line = line.map_err(|error| {
            if cancelled.load(Ordering::Acquire) {
                RunnerError::Stopped(RunnerStop::Cancelled)
            } else {
                RunnerError::from(format!("cannot read yt-dlp stdout: {error}"))
            }
        })?;
        if let Some(path) = line.strip_prefix("file:") {
            if !path.trim().is_empty() {
                file_path = Some(PathBuf::from(path.trim()));
            }
            continue;
        }
        match parse_line(task_id, &line) {
            Ok(Some(RunnerEvent::Progress(progress)))
                if throttler.should_emit(Instant::now())
                    || progress.percent.is_some_and(|percent| percent >= 100.0) =>
            {
                emit(RunnerEvent::Progress(progress))
            }
            Ok(Some(RunnerEvent::PostProcessing)) => emit(RunnerEvent::PostProcessing),
            Ok(Some(_)) | Ok(None) => {}
            Err(_) => {}
        }
    }
    let status = child
        .lock()
        .map_err(|_| RunnerError::from("child process lock poisoned".to_owned()))?
        .wait()
        .map_err(|error| RunnerError::from(format!("cannot wait for yt-dlp: {error}")))?;
    let stderr = stderr_rx.recv().unwrap_or_default();
    if cancelled.load(Ordering::Acquire) {
        return Err(RunnerError::Stopped(RunnerStop::Cancelled));
    }
    if !status.success() {
        return Err(RunnerError::Failed(safe_process_error(&stderr)));
    }
    let file_path = file_path.ok_or_else(|| {
        RunnerError::from("yt-dlp completed without reporting the output file".to_owned())
    })?;
    Ok(RunnerResult { file_path })
}

/// Classifies stderr without returning it. yt-dlp diagnostics may contain
/// signed URLs, cookie values, or proxy credentials, so raw text is never
/// stored in task history or forwarded to the frontend.
fn safe_process_error(stderr: &[u8]) -> String {
    let detail = String::from_utf8_lossy(stderr).to_ascii_lowercase();
    if detail.contains("no space") || detail.contains("disk full") || detail.contains("enospc") {
        "Недостаточно места на диске для сохранения файла".into()
    } else if detail.contains("permission denied") || detail.contains("eacces") {
        "Нет прав для записи в выбранную папку".into()
    } else if detail.contains("timed out")
        || detail.contains("timeout")
        || detail.contains("network")
        || detail.contains("connection")
    {
        "Сетевая ошибка при обращении к видеосервису".into()
    } else if detail.contains("private")
        || detail.contains("members-only")
        || detail.contains("unavailable")
    {
        "Видео недоступно или требует авторизации".into()
    } else {
        "Ошибка выполнения yt-dlp. Проверьте доступность видео и повторите попытку".into()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProgressParseError {
    InvalidPrefix,
    InvalidFieldCount { expected: usize, actual: usize },
    InvalidNumber { field: &'static str, value: String },
}

impl fmt::Display for ProgressParseError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidPrefix => write!(formatter, "unknown yt-dlp progress prefix"),
            Self::InvalidFieldCount { expected, actual } => {
                write!(formatter, "expected {expected} fields, got {actual}")
            }
            Self::InvalidNumber { field, value } => {
                write!(formatter, "invalid {field} value: {value}")
            }
        }
    }
}

impl std::error::Error for ProgressParseError {}

/// Parses the fixed output produced by yt-dlp's progress templates.
pub fn parse_line(id: &str, line: &str) -> Result<Option<RunnerEvent>, ProgressParseError> {
    // The `download:` / `postprocess:` part of --progress-template selects
    // the event type; yt-dlp does not include that selector in emitted output.
    if let Some(payload) = line.strip_prefix("PROG|") {
        let fields: Vec<&str> = payload.split('|').collect();
        if fields.len() != 4 {
            return Err(ProgressParseError::InvalidFieldCount {
                expected: 4,
                actual: fields.len(),
            });
        }

        let downloaded_bytes = parse_u64("downloaded_bytes", fields[0])?;
        let total_bytes = parse_u64_or_zero("total_bytes", fields[1])?;
        let speed = parse_optional_f64("speed", fields[2])?;
        let eta = parse_optional_u64("eta", fields[3])?;
        let percent =
            (total_bytes > 0).then(|| downloaded_bytes as f64 * 100.0 / total_bytes as f64);

        return Ok(Some(RunnerEvent::Progress(DownloadProgress {
            id: id.to_owned(),
            downloaded_bytes,
            total_bytes,
            speed,
            eta,
            percent,
        })));
    }

    if line.starts_with("POST|") {
        return Ok(Some(RunnerEvent::PostProcessing));
    }

    // yt-dlp can write unrelated diagnostics to stdout; the runner ignores them.
    if line.starts_with("PROG|") || line.starts_with("POST|") {
        return Err(ProgressParseError::InvalidPrefix);
    }
    Ok(None)
}

fn parse_u64(field: &'static str, value: &str) -> Result<u64, ProgressParseError> {
    value
        .parse()
        .map_err(|_| ProgressParseError::InvalidNumber {
            field,
            value: value.into(),
        })
}

fn parse_u64_or_zero(field: &'static str, value: &str) -> Result<u64, ProgressParseError> {
    if value.is_empty() || value == "NA" || value == "None" {
        Ok(0)
    } else {
        parse_u64(field, value)
    }
}

fn parse_optional_u64(field: &'static str, value: &str) -> Result<Option<u64>, ProgressParseError> {
    if value.is_empty() || value == "NA" || value == "None" {
        Ok(None)
    } else {
        parse_u64(field, value).map(Some)
    }
}

fn parse_optional_f64(field: &'static str, value: &str) -> Result<Option<f64>, ProgressParseError> {
    if value.is_empty() || value == "NA" || value == "None" {
        Ok(None)
    } else {
        value
            .parse()
            .map(Some)
            .map_err(|_| ProgressParseError::InvalidNumber {
                field,
                value: value.into(),
            })
    }
}

/// Allows one progress event immediately, then no more often than every 200 ms.
#[derive(Debug, Clone)]
pub struct ProgressThrottler {
    interval: Duration,
    last_emit: Option<Instant>,
}

impl Default for ProgressThrottler {
    fn default() -> Self {
        Self::new(PROGRESS_INTERVAL)
    }
}

impl ProgressThrottler {
    pub fn new(interval: Duration) -> Self {
        Self {
            interval,
            last_emit: None,
        }
    }

    pub fn should_emit(&mut self, now: Instant) -> bool {
        let allowed = self
            .last_emit
            .is_none_or(|last| now.duration_since(last) >= self.interval);
        if allowed {
            self.last_emit = Some(now);
        }
        allowed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_download_progress_and_calculates_percent() {
        let event = parse_line("task-1", "PROG|512|1024|128.5|4").unwrap();

        assert_eq!(
            event,
            Some(RunnerEvent::Progress(DownloadProgress {
                id: "task-1".into(),
                downloaded_bytes: 512,
                total_bytes: 1024,
                speed: Some(128.5),
                eta: Some(4),
                percent: Some(50.0),
            }))
        );
    }

    #[test]
    fn parses_unknown_sizes_and_post_processing() {
        let progress = parse_line("task-1", "PROG|10|NA|NA|NA").unwrap();
        assert_eq!(
            progress,
            Some(RunnerEvent::Progress(DownloadProgress {
                id: "task-1".into(),
                downloaded_bytes: 10,
                total_bytes: 0,
                speed: None,
                eta: None,
                percent: None,
            }))
        );
        assert_eq!(
            parse_line("task-1", "POST|finished").unwrap(),
            Some(RunnerEvent::PostProcessing)
        );
        assert_eq!(
            parse_line("task-1", "WARNING: extractor message").unwrap(),
            None
        );
    }

    #[test]
    fn rejects_malformed_progress() {
        assert!(matches!(
            parse_line("task-1", "PROG|1|2"),
            Err(ProgressParseError::InvalidFieldCount { .. })
        ));
        assert!(matches!(
            parse_line("task-1", "PROG|bad|2|3|4"),
            Err(ProgressParseError::InvalidNumber {
                field: "downloaded_bytes",
                ..
            })
        ));
    }

    #[test]
    fn throttler_emits_immediately_and_every_interval() {
        let start = Instant::now();
        let mut throttler = ProgressThrottler::new(Duration::from_millis(200));
        assert!(throttler.should_emit(start));
        assert!(!throttler.should_emit(start + Duration::from_millis(199)));
        assert!(throttler.should_emit(start + Duration::from_millis(200)));
    }

    #[test]
    fn cancellation_stops_child_without_reporting_failure() {
        let request = DownloadRequest {
            url: "https://example.test/video".into(),
            title: "cancelled".into(),
            thumbnail_url: None,
            format_spec: "best".into(),
            section_range: None,
            output_dir: std::env::temp_dir().display().to_string(),
        };
        let cancel = Arc::new(AtomicBool::new(false));
        let cancel_for_spawn = cancel.clone();
        let result = run_download_with_cancel(
            &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fake_yt_dlp.sh"),
            "cancelled-task",
            &request,
            cancel,
            move |child| {
                cancel_for_spawn.store(true, Ordering::Release);
                let _ = child.lock().expect("child lock").kill();
            },
            |_| {},
        );
        assert!(matches!(
            result,
            Err(RunnerError::Stopped(RunnerStop::Cancelled))
        ));
    }

    #[test]
    fn preserves_unicode_urls_and_output_paths_with_spaces() {
        let output_dir =
            std::env::temp_dir().join(format!("yt tweak тестовый путь {}", std::process::id()));
        let request = DownloadRequest {
            url: "https://example.test/видео%20с%20пробелом?id=тест".into(),
            title: "Тестовое видео".into(),
            thumbnail_url: None,
            format_spec: "best".into(),
            section_range: None,
            output_dir: output_dir.display().to_string(),
        };
        let runner =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fake_yt_dlp.sh");
        let result = run_download(&runner, "unicode-task", &request, |_| {});
        assert!(result.is_ok(), "runner rejected UTF-8 URL/path: {result:?}");
        assert!(output_dir.is_dir());
        let _ = std::fs::remove_dir_all(output_dir);
    }

    #[test]
    fn process_error_classifier_never_returns_raw_diagnostics() {
        let error = safe_process_error(
            b"ERROR: proxy http://user:secret@example.test and cookies=credential-value",
        );
        assert!(!error.contains("secret"));
        assert!(!error.contains("credential-value"));
        assert!(error.contains("yt-dlp"));
    }
}
