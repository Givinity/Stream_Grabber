//! SQLite persistence for the download queue and history.

mod migrations;
pub mod models;
pub mod repository;

pub use repository::DownloadRepository;

use rusqlite::Connection;

/// Opens a database and applies all migrations that have not run yet.
pub fn open_database(path: impl AsRef<std::path::Path>) -> rusqlite::Result<Connection> {
    let path = path.as_ref();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|error| rusqlite::Error::ToSqlConversionFailure(Box::new(error)))?;
    }
    let connection = Connection::open(path)?;
    migrations::apply(&connection)?;
    Ok(connection)
}

/// Creates an isolated in-memory database for unit and integration tests.
pub fn open_in_memory() -> rusqlite::Result<Connection> {
    let connection = Connection::open_in_memory()?;
    migrations::apply(&connection)?;
    Ok(connection)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrations_create_downloads_table_and_index() {
        let connection = open_in_memory().unwrap();

        let table: String = connection
            .query_row(
                "SELECT name FROM sqlite_master WHERE type = 'table' AND name = 'downloads'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        let index_count: i64 = connection
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type = 'index' AND name = 'idx_downloads_status'",
                [],
                |row| row.get(0),
            )
            .unwrap();

        assert_eq!(table, "downloads");
        assert_eq!(index_count, 1);
    }

    #[test]
    fn migrations_are_idempotent() {
        let connection = Connection::open_in_memory().unwrap();
        migrations::apply(&connection).unwrap();
        migrations::apply(&connection).unwrap();

        let version: i64 = connection
            .query_row("SELECT MAX(version) FROM schema_migrations", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(version, 2);
    }
}
