//! IPC contracts shared by Tauri commands/events and the TypeScript frontend.
//!
//! JSON field names intentionally use camelCase to match `src/types/ipc.ts`.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum IpcErrorCode {
    InvalidUrl,
    BinaryMissing,
    MediaUnavailable,
    Network,
    PermissionDenied,
    DiskFull,
    InvalidState,
    NotFound,
    Storage,
    Configuration,
    Process,
    Internal,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCategory {
    Input,
    Dependency,
    Availability,
    Network,
    Filesystem,
    State,
    Storage,
    Process,
    Internal,
}

/// Stable and safe command error payload. The message is selected locally and
/// never includes raw process output, URLs, proxy credentials, or cookie data.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct IpcError {
    pub code: IpcErrorCode,
    pub category: ErrorCategory,
    pub message: String,
}

impl IpcError {
    pub fn from_message(message: &str) -> Self {
        let lower = message.to_ascii_lowercase();
        let (code, category, safe_message) = if lower.contains("invalid url")
            || lower.contains("url не поддерж")
            || lower.contains("корректный url")
            || lower.contains("ссыл")
        {
            (
                IpcErrorCode::InvalidUrl,
                ErrorCategory::Input,
                "Проверьте ссылку: нужен корректный URL видео (http или https).",
            )
        } else if lower.contains("yt-dlp не найден")
            || lower.contains("binary")
            || lower.contains("бинарник")
        {
            (
                IpcErrorCode::BinaryMissing,
                ErrorCategory::Dependency,
                "Не найден yt-dlp. Установите или обновите его в настройках.",
            )
        } else if lower.contains("приват")
            || lower.contains("недоступ")
            || lower.contains("private")
        {
            (
                IpcErrorCode::MediaUnavailable,
                ErrorCategory::Availability,
                "Видео недоступно: оно может быть приватным или требовать авторизацию.",
            )
        } else if lower.contains("network")
            || lower.contains("сеть")
            || lower.contains("сетев")
            || lower.contains("timeout")
            || lower.contains("времени")
            || lower.contains("proxy")
            || lower.contains("прокси")
        {
            (
                IpcErrorCode::Network,
                ErrorCategory::Network,
                "Не удалось связаться с сервисом. Проверьте подключение и настройки прокси.",
            )
        } else if lower.contains("permission")
            || lower.contains("denied")
            || lower.contains("доступ")
            || lower.contains("прав")
            || lower.contains("eacces")
        {
            (
                IpcErrorCode::PermissionDenied,
                ErrorCategory::Filesystem,
                "Нет доступа к файлу или папке. Проверьте права доступа.",
            )
        } else if lower.contains("no space")
            || lower.contains("disk full")
            || lower.contains("места на устройстве")
            || lower.contains("места на диске")
            || lower.contains("enospc")
        {
            (
                IpcErrorCode::DiskFull,
                ErrorCategory::Filesystem,
                "Недостаточно места на диске. Освободите место и повторите попытку.",
            )
        } else if lower.contains("unknown task") || lower.contains("неизвестн") {
            (
                IpcErrorCode::NotFound,
                ErrorCategory::State,
                "Загрузка не найдена. Обновите список и попробуйте снова.",
            )
        } else if lower.contains("invalid transition")
            || lower.contains("cannot") && lower.contains("state")
        {
            (
                IpcErrorCode::InvalidState,
                ErrorCategory::State,
                "Это действие сейчас недоступно для выбранной загрузки.",
            )
        } else if lower.contains("sqlite") || lower.contains("database") || lower.contains("баз")
        {
            (
                IpcErrorCode::Storage,
                ErrorCategory::Storage,
                "Не удалось сохранить данные приложения. Перезапустите приложение.",
            )
        } else if lower.contains("output directory")
            || lower.contains("cookies")
            || lower.contains("настрой")
            || lower.contains("папк")
        {
            (
                IpcErrorCode::Configuration,
                ErrorCategory::Input,
                "Проверьте настройки папки сохранения и файла cookies.",
            )
        } else if lower.contains("yt-dlp")
            || lower.contains("process")
            || lower.contains("процесс")
            || lower.contains("скачив")
        {
            (IpcErrorCode::Process, ErrorCategory::Process, "Не удалось выполнить операцию yt-dlp. Проверьте доступность видео и повторите попытку.")
        } else {
            (IpcErrorCode::Internal, ErrorCategory::Internal, "Произошла внутренняя ошибка. Повторите попытку; если она повторяется, перезапустите приложение.")
        };

        Self {
            code,
            category,
            message: safe_message.to_owned(),
        }
    }
}

impl From<String> for IpcError {
    fn from(message: String) -> Self {
        Self::from_message(&message)
    }
}

impl From<&str> for IpcError {
    fn from(message: &str) -> Self {
        Self::from_message(message)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "PascalCase")]
pub enum DownloadStatus {
    Queued,
    Downloading,
    PostProcessing,
    Paused,
    Completed,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FormatInfo {
    pub format_id: String,
    pub ext: String,
    pub resolution: Option<String>,
    pub filesize: Option<u64>,
    pub vcodec: Option<String>,
    pub acodec: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct VideoMeta {
    pub id: String,
    pub title: String,
    pub uploader: Option<String>,
    pub duration_seconds: Option<f64>,
    pub thumbnail_url: Option<String>,
    pub webpage_url: String,
    pub formats: Vec<FormatInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DownloadRequest {
    pub url: String,
    pub title: String,
    pub thumbnail_url: Option<String>,
    pub format_spec: String,
    pub section_range: Option<String>,
    pub output_dir: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DownloadSettings {
    pub output_dir: String,
    pub proxy: String,
    pub cookies_path: String,
    pub max_concurrent: usize,
}

impl Default for DownloadSettings {
    fn default() -> Self {
        Self {
            output_dir: String::new(),
            proxy: String::new(),
            cookies_path: String::new(),
            max_concurrent: 3,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DownloadTask {
    pub id: String,
    pub url: String,
    pub title: String,
    pub thumbnail_url: Option<String>,
    pub format_spec: String,
    pub section_range: Option<String>,
    pub output_dir: String,
    pub file_path: Option<String>,
    pub status: DownloadStatus,
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
    pub error_message: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DownloadProgress {
    pub id: String,
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
    pub speed: Option<f64>,
    pub eta: Option<u64>,
    pub percent: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DownloadStatusEvent {
    pub id: String,
    pub status: DownloadStatus,
    pub error_message: Option<String>,
    pub file_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BinariesStatus {
    pub yt_dlp_ready: bool,
    pub ffmpeg_ready: bool,
    pub message: String,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn download_request_uses_frontend_field_names() {
        let request = DownloadRequest {
            url: "https://example.test/video".into(),
            title: "Demo".into(),
            thumbnail_url: None,
            format_spec: "bv*+ba/b".into(),
            section_range: Some("*00:01:00-00:02:00".into()),
            output_dir: "/tmp/videos".into(),
        };

        let value = serde_json::to_value(&request).unwrap();
        assert_eq!(
            value,
            json!({
                "url": "https://example.test/video",
                "title": "Demo",
                "thumbnailUrl": null,
                "formatSpec": "bv*+ba/b",
                "sectionRange": "*00:01:00-00:02:00",
                "outputDir": "/tmp/videos"
            })
        );
    }

    #[test]
    fn download_status_round_trips_with_spec_values() {
        for status in [
            DownloadStatus::Queued,
            DownloadStatus::Downloading,
            DownloadStatus::PostProcessing,
            DownloadStatus::Paused,
            DownloadStatus::Completed,
            DownloadStatus::Failed,
        ] {
            let json = serde_json::to_string(&status).unwrap();
            let decoded: DownloadStatus = serde_json::from_str(&json).unwrap();
            assert_eq!(decoded, status);
        }
    }

    #[test]
    fn progress_payload_matches_event_schema() {
        let progress = DownloadProgress {
            id: "task-1".into(),
            downloaded_bytes: 512,
            total_bytes: 1024,
            speed: Some(128.5),
            eta: Some(4),
            percent: Some(50.0),
        };

        let value = serde_json::to_value(progress).unwrap();
        assert_eq!(value["downloadedBytes"], 512);
        assert_eq!(value["totalBytes"], 1024);
        assert_eq!(value["speed"], 128.5);
        assert_eq!(value["eta"], 4);
        assert_eq!(value["percent"], 50.0);
    }

    #[test]
    fn task_deserializes_frontend_payload() {
        let task: DownloadTask = serde_json::from_value(json!({
            "id": "task-1",
            "url": "https://example.test/video",
            "title": "Demo",
            "thumbnailUrl": null,
            "formatSpec": "best",
            "sectionRange": null,
            "outputDir": "/tmp/videos",
            "filePath": null,
            "status": "Queued",
            "downloadedBytes": 0,
            "totalBytes": 0,
            "errorMessage": null,
            "createdAt": 1730000000,
            "updatedAt": 1730000000
        }))
        .unwrap();

        assert_eq!(task.status, DownloadStatus::Queued);
        assert_eq!(task.format_spec, "best");
    }

    #[test]
    fn errors_have_stable_codes_and_safe_messages() {
        let error = IpcError::from_message(
            "Network failure for https://user:secret@example.test/?cookies=token",
        );
        let value = serde_json::to_value(error).unwrap();
        assert_eq!(value["code"], "NETWORK");
        assert_eq!(value["category"], "network");
        assert!(!value["message"].as_str().unwrap().contains("secret"));
        assert!(!value["message"].as_str().unwrap().contains("token"));
    }
}
