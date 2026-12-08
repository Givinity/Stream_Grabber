use super::models::{status_from_db, status_to_db};
use crate::ipc::{DownloadRequest, DownloadSettings, DownloadStatus, DownloadTask};
use rusqlite::{params, Connection, OptionalExtension, Result, Row};

pub struct DownloadRepository {
    connection: Connection,
}

impl DownloadRepository {
    pub fn new(connection: Connection) -> Self {
        Self { connection }
    }

    pub fn connection(&self) -> &Connection {
        &self.connection
    }

    pub fn insert(&self, id: &str, request: &DownloadRequest, now: i64) -> Result<DownloadTask> {
        self.connection.execute(
            "INSERT INTO downloads (
                id, url, title, thumbnail_url, format_spec, section_range, output_dir,
                status, created_at, updated_at
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 'Queued', ?8, ?8)",
            params![
                id,
                request.url,
                request.title,
                request.thumbnail_url,
                request.format_spec,
                request.section_range,
                request.output_dir,
                now,
            ],
        )?;
        self.get(id)?.ok_or(rusqlite::Error::QueryReturnedNoRows)
    }

    pub fn get(&self, id: &str) -> Result<Option<DownloadTask>> {
        self.connection
            .query_row(&select_sql("WHERE id = ?1"), [id], row_to_task)
            .optional()
    }

    pub fn list(&self) -> Result<Vec<DownloadTask>> {
        let mut statement = self
            .connection
            .prepare(&select_sql("ORDER BY created_at ASC"))?;
        let rows = statement.query_map([], row_to_task)?;
        rows.collect()
    }

    pub fn update_status(
        &self,
        id: &str,
        status: &DownloadStatus,
        error_message: Option<&str>,
        file_path: Option<&str>,
        now: i64,
    ) -> Result<bool> {
        let changed = self.connection.execute(
            "UPDATE downloads SET status = ?1, error_message = ?2, file_path = ?3, updated_at = ?4 WHERE id = ?5",
            params![status_to_db(status), error_message, file_path, now, id],
        )?;
        Ok(changed == 1)
    }

    pub fn update_progress(
        &self,
        id: &str,
        downloaded_bytes: u64,
        total_bytes: u64,
        now: i64,
    ) -> Result<bool> {
        let changed = self.connection.execute(
            "UPDATE downloads SET downloaded_bytes = ?1, total_bytes = ?2, updated_at = ?3 WHERE id = ?4",
            params![downloaded_bytes as i64, total_bytes as i64, now, id],
        )?;
        Ok(changed == 1)
    }

    pub fn delete(&self, id: &str) -> Result<bool> {
        Ok(self
            .connection
            .execute("DELETE FROM downloads WHERE id = ?1", [id])?
            == 1)
    }

    pub fn load_settings(&self) -> Result<DownloadSettings> {
        let mut settings = DownloadSettings::default();
        let mut statement = self
            .connection
            .prepare("SELECT key, value FROM app_settings")?;
        let rows = statement.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?;
        for row in rows {
            let (key, value) = row?;
            match key.as_str() {
                "outputDir" => settings.output_dir = value,
                "proxy" => settings.proxy = value,
                "cookiesPath" => settings.cookies_path = value,
                "maxConcurrent" => settings.max_concurrent = value.parse().unwrap_or(3),
                _ => {}
            }
        }
        Ok(settings)
    }

    pub fn save_settings(&self, settings: &DownloadSettings) -> Result<()> {
        let transaction = self.connection.unchecked_transaction()?;
        for (key, value) in [
            ("outputDir", settings.output_dir.clone()),
            ("proxy", settings.proxy.clone()),
            ("cookiesPath", settings.cookies_path.clone()),
            ("maxConcurrent", settings.max_concurrent.to_string()),
        ] {
            transaction.execute(
                "INSERT INTO app_settings(key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                rusqlite::params![key, value],
            )?;
        }
        transaction.commit()
    }
}

fn select_sql(suffix: &str) -> String {
    format!(
        "SELECT id, url, title, thumbnail_url, format_spec, section_range, output_dir,
                file_path, status, downloaded_bytes, total_bytes, error_message, created_at, updated_at
         FROM downloads {suffix}"
    )
}

fn row_to_task(row: &Row<'_>) -> Result<DownloadTask> {
    let status: String = row.get(8)?;
    Ok(DownloadTask {
        id: row.get(0)?,
        url: row.get(1)?,
        title: row.get(2)?,
        thumbnail_url: row.get(3)?,
        format_spec: row.get(4)?,
        section_range: row.get(5)?,
        output_dir: row.get(6)?,
        file_path: row.get(7)?,
        status: status_from_db(&status)?,
        downloaded_bytes: row.get::<_, i64>(9)? as u64,
        total_bytes: row.get::<_, i64>(10)? as u64,
        error_message: row.get(11)?,
        created_at: row.get(12)?,
        updated_at: row.get(13)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::open_in_memory;

    fn request() -> DownloadRequest {
        DownloadRequest {
            url: "https://example.test/video".into(),
            title: "Demo".into(),
            thumbnail_url: Some("https://example.test/thumb.jpg".into()),
            format_spec: "bv*+ba/b".into(),
            section_range: None,
            output_dir: "/tmp/videos".into(),
        }
    }

    #[test]
    fn insert_get_and_list_round_trip() {
        let repository = DownloadRepository::new(open_in_memory().unwrap());
        let inserted = repository.insert("task-1", &request(), 100).unwrap();
        assert_eq!(inserted.status, DownloadStatus::Queued);
        assert_eq!(repository.get("task-1").unwrap(), Some(inserted.clone()));
        assert_eq!(repository.list().unwrap(), vec![inserted]);
    }

    #[test]
    fn progress_and_status_updates_are_persisted() {
        let repository = DownloadRepository::new(open_in_memory().unwrap());
        repository.insert("task-1", &request(), 100).unwrap();
        assert!(repository
            .update_progress("task-1", 512, 1024, 101)
            .unwrap());
        assert!(repository
            .update_status(
                "task-1",
                &DownloadStatus::Failed,
                Some("network"),
                None,
                102
            )
            .unwrap());

        let task = repository.get("task-1").unwrap().unwrap();
        assert_eq!(task.downloaded_bytes, 512);
        assert_eq!(task.total_bytes, 1024);
        assert_eq!(task.status, DownloadStatus::Failed);
        assert_eq!(task.error_message.as_deref(), Some("network"));
        assert_eq!(task.updated_at, 102);
    }

    #[test]
    fn missing_rows_return_false_or_none() {
        let repository = DownloadRepository::new(open_in_memory().unwrap());
        assert_eq!(repository.get("missing").unwrap(), None);
        assert!(!repository.delete("missing").unwrap());
        assert!(!repository
            .update_status("missing", &DownloadStatus::Paused, None, None, 1)
            .unwrap());
    }
}
