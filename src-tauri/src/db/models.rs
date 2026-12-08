use crate::ipc::{DownloadRequest, DownloadStatus, DownloadTask};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewDownload {
    pub id: String,
    pub request: DownloadRequest,
    pub created_at: i64,
}

impl NewDownload {
    pub fn into_task(self) -> DownloadTask {
        DownloadTask {
            id: self.id,
            url: self.request.url,
            title: self.request.title,
            thumbnail_url: self.request.thumbnail_url,
            format_spec: self.request.format_spec,
            section_range: self.request.section_range,
            output_dir: self.request.output_dir,
            file_path: None,
            status: DownloadStatus::Queued,
            downloaded_bytes: 0,
            total_bytes: 0,
            error_message: None,
            created_at: self.created_at,
            updated_at: self.created_at,
        }
    }
}

pub fn status_to_db(status: &DownloadStatus) -> &'static str {
    match status {
        DownloadStatus::Queued => "Queued",
        DownloadStatus::Downloading => "Downloading",
        DownloadStatus::PostProcessing => "PostProcessing",
        DownloadStatus::Paused => "Paused",
        DownloadStatus::Completed => "Completed",
        DownloadStatus::Failed => "Failed",
    }
}

pub fn status_from_db(value: &str) -> rusqlite::Result<DownloadStatus> {
    match value {
        "Queued" => Ok(DownloadStatus::Queued),
        "Downloading" => Ok(DownloadStatus::Downloading),
        "PostProcessing" => Ok(DownloadStatus::PostProcessing),
        "Paused" => Ok(DownloadStatus::Paused),
        "Completed" => Ok(DownloadStatus::Completed),
        "Failed" => Ok(DownloadStatus::Failed),
        other => Err(rusqlite::Error::InvalidParameterName(format!(
            "unknown download status: {other}"
        ))),
    }
}
