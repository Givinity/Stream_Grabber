//! Metadata extraction through yt-dlp.
//!
//! The extractor deliberately returns a small, stable subset of yt-dlp's JSON
//! and never exposes the complete stderr payload to the UI.

use crate::ipc::{FormatInfo, VideoMeta};
use serde::Deserialize;
use std::io::{BufReader, Read};
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Default)]
pub struct MetadataOptions {
    pub proxy: Option<String>,
    pub cookies_path: Option<String>,
}

const METADATA_TIMEOUT: Duration = Duration::from_secs(30);
const MAX_STDOUT_BYTES: usize = 4 * 1024 * 1024;
const MAX_STDERR_BYTES: usize = 16 * 1024;

#[derive(Debug, Deserialize)]
struct RawMetadata {
    id: Option<String>,
    title: Option<String>,
    uploader: Option<String>,
    duration: Option<f64>,
    thumbnail: Option<String>,
    webpage_url: Option<String>,
    formats: Option<Vec<RawFormat>>,
}

#[derive(Debug, Deserialize)]
struct RawFormat {
    format_id: Option<String>,
    ext: Option<String>,
    width: Option<u64>,
    height: Option<u64>,
    resolution: Option<String>,
    filesize: Option<u64>,
    filesize_approx: Option<u64>,
    vcodec: Option<String>,
    acodec: Option<String>,
}

/// Fetches metadata without allowing yt-dlp to download media.
pub fn fetch_metadata(yt_dlp: &Path, url: &str) -> Result<VideoMeta, String> {
    fetch_metadata_with_options(yt_dlp, url, MetadataOptions::default())
}

pub fn fetch_metadata_with_options(
    yt_dlp: &Path,
    url: &str,
    options: MetadataOptions,
) -> Result<VideoMeta, String> {
    validate_url(url)?;

    let mut command = Command::new(yt_dlp);
    command.args(["--dump-single-json", "--no-warnings", "--no-playlist"]);
    if let Some(proxy) = options.proxy.as_deref().filter(|value| !value.is_empty()) {
        command.args(["--proxy", proxy]);
    }
    if let Some(cookies) = options
        .cookies_path
        .as_deref()
        .filter(|value| !value.is_empty())
    {
        command.args(["--cookies", cookies]);
    }
    let mut child = command
        .arg(url)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("не удалось запустить yt-dlp: {error}"))?;

    let stdout = child.stdout.take().ok_or("yt-dlp stdout недоступен")?;
    let stderr = child.stderr.take().ok_or("yt-dlp stderr недоступен")?;
    let stdout_thread = thread::spawn(move || read_limited(stdout, MAX_STDOUT_BYTES));
    let stderr_thread = thread::spawn(move || read_limited(stderr, MAX_STDERR_BYTES));

    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if started.elapsed() >= METADATA_TIMEOUT => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = stdout_thread.join();
                let _ = stderr_thread.join();
                return Err("получение metadata превысило лимит времени".into());
            }
            Ok(None) => thread::sleep(Duration::from_millis(25)),
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("не удалось дождаться yt-dlp: {error}"));
            }
        }
    };

    let stdout = stdout_thread
        .join()
        .map_err(|_| "не удалось прочитать ответ yt-dlp".to_owned())??;
    let stderr = stderr_thread
        .join()
        .map_err(|_| "не удалось прочитать ошибку yt-dlp".to_owned())??;
    if stdout.len() >= MAX_STDOUT_BYTES {
        return Err("ответ yt-dlp слишком большой".into());
    }
    if !status.success() {
        return Err(format_metadata_error(&stderr));
    }

    let raw: RawMetadata = serde_json::from_slice(&stdout)
        .map_err(|_| "yt-dlp вернул некорректный metadata JSON".to_owned())?;
    map_metadata(raw, url)
}

fn read_limited<R: Read>(reader: R, limit: usize) -> Result<Vec<u8>, String> {
    let mut output = Vec::new();
    let mut reader = BufReader::new(reader);
    let mut buffer = [0_u8; 8192];
    loop {
        let count = reader
            .read(&mut buffer)
            .map_err(|error| format!("ошибка чтения процесса: {error}"))?;
        if count == 0 {
            return Ok(output);
        }
        output.extend_from_slice(&buffer[..count]);
        if output.len() >= limit {
            return Ok(output);
        }
    }
}

fn map_metadata(raw: RawMetadata, requested_url: &str) -> Result<VideoMeta, String> {
    let id = raw
        .id
        .filter(|value| !value.trim().is_empty())
        .ok_or("yt-dlp не вернул id видео")?;
    let title = raw
        .title
        .filter(|value| !value.trim().is_empty())
        .ok_or("yt-dlp не вернул название видео")?;
    let webpage_url = raw.webpage_url.unwrap_or_else(|| requested_url.to_owned());
    let formats = raw
        .formats
        .unwrap_or_default()
        .into_iter()
        .filter_map(|format| {
            Some(FormatInfo {
                format_id: format.format_id?,
                ext: format.ext.unwrap_or_else(|| "unknown".into()),
                resolution: format
                    .resolution
                    .or_else(|| match (format.width, format.height) {
                        (Some(width), Some(height)) => Some(format!("{width}x{height}")),
                        _ => None,
                    }),
                filesize: format.filesize.or(format.filesize_approx),
                vcodec: clean_optional(format.vcodec),
                acodec: clean_optional(format.acodec),
            })
        })
        .collect();

    Ok(VideoMeta {
        id,
        title,
        uploader: clean_optional(raw.uploader),
        duration_seconds: raw
            .duration
            .filter(|duration| duration.is_finite() && *duration >= 0.0),
        thumbnail_url: clean_optional(raw.thumbnail),
        webpage_url,
        formats,
    })
}

fn clean_optional(value: Option<String>) -> Option<String> {
    value.filter(|value| !value.is_empty() && !matches!(value.as_str(), "NA" | "None" | "none"))
}

fn validate_url(url: &str) -> Result<(), String> {
    let Some((scheme, remainder)) = url.split_once("://") else {
        return Err("укажите корректный URL видео (http или https)".into());
    };
    if !matches!(scheme.to_ascii_lowercase().as_str(), "http" | "https")
        || remainder.trim().is_empty()
        || remainder
            .chars()
            .any(|character| character.is_whitespace() || character.is_control())
        || remainder
            .split(['/', '?', '#'])
            .next()
            .is_none_or(str::is_empty)
    {
        return Err("укажите корректный URL видео (http или https)".into());
    }
    Ok(())
}

fn format_metadata_error(stderr: &[u8]) -> String {
    // Do not forward yt-dlp stderr: it can contain URLs with cookies or proxy
    // credentials. Only classify the error using a few harmless keywords.
    let detail = String::from_utf8_lossy(stderr).to_ascii_lowercase();
    if detail.contains("private") || detail.contains("members-only") {
        "не удалось получить metadata: видео приватное или недоступно".into()
    } else if detail.contains("unsupported") || detail.contains("invalid url") {
        "не удалось получить metadata: URL не поддерживается".into()
    } else {
        "не удалось получить metadata: yt-dlp завершился с ошибкой".into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_optional_fields_and_dimensions() {
        let result = map_metadata(
            serde_json::from_value(serde_json::json!({
                "id": "abc", "title": "Demo", "duration": null,
                "formats": [{"format_id": "18", "ext": "mp4", "width": 1280,
                    "height": 720, "filesize_approx": 42, "vcodec": "avc1", "acodec": "none"}]
            }))
            .unwrap(),
            "https://example.test/abc",
        )
        .unwrap();
        assert_eq!(result.duration_seconds, None);
        assert_eq!(result.formats[0].resolution.as_deref(), Some("1280x720"));
        assert_eq!(result.formats[0].filesize, Some(42));
        assert_eq!(result.formats[0].acodec.as_deref(), None);
    }

    #[test]
    fn rejects_invalid_urls_before_spawning_process() {
        assert!(validate_url("file:///tmp/video").is_err());
        assert!(validate_url("not a url").is_err());
        assert!(validate_url("https://example.test/video").is_ok());
    }

    #[test]
    fn private_video_error_is_safe_and_does_not_echo_stderr() {
        let error = format_metadata_error(
            b"ERROR: private video https://user:secret@example.test/video?cookies=token",
        );
        assert!(error.contains("приватное"));
        assert!(!error.contains("secret"));
        assert!(!error.contains("cookies"));
    }
}
