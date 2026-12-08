pub mod binaries;
pub mod commands;
pub mod core;

/// Register all frontend-facing commands in a Tauri builder.
pub fn command_handler<R: tauri::Runtime>() -> impl Fn(tauri::ipc::Invoke<R>) -> bool {
    tauri::generate_handler![
        commands::fetch_metadata,
        commands::enqueue_download,
        commands::pause_download,
        commands::resume_download,
        commands::cancel_download,
        commands::get_downloads,
        commands::check_binaries,
        commands::update_yt_dlp,
        commands::get_settings,
        commands::save_settings
    ]
}
pub mod db;
pub mod ipc;
pub mod observability;

use tauri::{Manager, RunEvent};

/// Starts the desktop application and wires its persistent state into Tauri.
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let data_dir = app.path().app_data_dir().map_err(|error| {
                std::io::Error::other(format!("cannot resolve app data directory: {error}"))
            })?;
            let database_path = data_dir.join("downloads.sqlite3");
            let connection = db::open_database(&database_path).map_err(|error| {
                std::io::Error::other(format!("cannot open application database: {error}"))
            })?;
            let state = commands::AppState::new(connection, 2, data_dir.join("bin"))
                .map_err(std::io::Error::other)?;
            app.manage(state);
            let state = app.state::<commands::AppState>();
            commands::start_recovered_downloads(app.handle().clone(), &state)
                .map_err(std::io::Error::other)?;
            Ok(())
        })
        .invoke_handler(command_handler())
        .build(tauri::generate_context!())
        .expect("error while building Stream Grabber")
        .run(|app, event| {
            if matches!(event, RunEvent::Exit) {
                if let Some(state) = app.try_state::<commands::AppState>() {
                    commands::stop_active_processes(&state);
                }
            }
        });
}
