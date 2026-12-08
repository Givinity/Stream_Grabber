//! End-to-end backend checks for the persistence, queue and runner boundary.
//!
//! These tests deliberately use the fake yt-dlp fixture instead of the network.
//! The flow is kept close to the application lifecycle so regressions in the
//! individual modules are caught when they are wired together.

use std::path::PathBuf;
use std::process::Command;

use yt_tweak_lib::core::{parse_line, QueueManager, RunnerEvent};
use yt_tweak_lib::db::{open_in_memory, DownloadRepository};
use yt_tweak_lib::ipc::{DownloadRequest, DownloadStatus};

fn fake_yt_dlp() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fake_yt_dlp.sh")
}

fn request() -> DownloadRequest {
    DownloadRequest {
        url: "https://example.test/fake-video".into(),
        title: "Fake video".into(),
        thumbnail_url: Some("https://example.test/thumb.jpg".into()),
        format_spec: "18".into(),
        section_range: None,
        output_dir: "/tmp/yt-tweak-e2e".into(),
    }
}

fn run_fake(scenario: &str) -> std::process::Output {
    Command::new("sh")
        .arg(fake_yt_dlp())
        .arg("--newline")
        .arg("https://example.test/fake-video")
        .env("FAKE_YTDLP_SCENARIO", scenario)
        .output()
        .expect("fake yt-dlp should start through sh")
}

#[test]
fn successful_download_flows_from_queue_to_completed() {
    let repository = DownloadRepository::new(open_in_memory().unwrap());
    let mut queue = QueueManager::new(1).unwrap();
    let task = repository.insert("e2e-success", &request(), 100).unwrap();

    queue.enqueue(&task).unwrap();
    assert_eq!(queue.dispatch(), vec!["e2e-success"]);
    repository
        .update_status("e2e-success", &DownloadStatus::Downloading, None, None, 101)
        .unwrap();

    let output = run_fake("progress");
    assert!(output.status.success());

    let mut progress_events = 0;
    let mut saw_post_processing = false;
    for line in String::from_utf8(output.stdout).unwrap().lines() {
        match parse_line("e2e-success", line).unwrap() {
            Some(RunnerEvent::Progress(progress)) => {
                progress_events += 1;
                repository
                    .update_progress(
                        &progress.id,
                        progress.downloaded_bytes,
                        progress.total_bytes,
                        101 + progress_events,
                    )
                    .unwrap();
            }
            Some(RunnerEvent::PostProcessing) => {
                saw_post_processing = true;
                queue
                    .transition("e2e-success", DownloadStatus::PostProcessing)
                    .unwrap();
                repository
                    .update_status(
                        "e2e-success",
                        &DownloadStatus::PostProcessing,
                        None,
                        None,
                        105,
                    )
                    .unwrap();
            }
            None => {}
        }
    }

    assert_eq!(progress_events, 3);
    assert!(saw_post_processing);
    queue
        .transition("e2e-success", DownloadStatus::Completed)
        .unwrap();
    repository
        .update_status(
            "e2e-success",
            &DownloadStatus::Completed,
            None,
            Some("/tmp/yt-tweak-e2e/Fake video.mp4"),
            106,
        )
        .unwrap();

    let persisted = repository.get("e2e-success").unwrap().unwrap();
    assert_eq!(persisted.status, DownloadStatus::Completed);
    assert_eq!(persisted.downloaded_bytes, 100);
    assert_eq!(persisted.total_bytes, 100);
    assert_eq!(
        persisted.file_path.as_deref(),
        Some("/tmp/yt-tweak-e2e/Fake video.mp4")
    );
    assert!(queue.snapshot().active.is_empty());
}

#[test]
fn failed_process_flows_to_failed_and_releases_queue_slot() {
    let repository = DownloadRepository::new(open_in_memory().unwrap());
    let mut queue = QueueManager::new(1).unwrap();
    let task = repository.insert("e2e-failure", &request(), 200).unwrap();

    queue.enqueue(&task).unwrap();
    assert_eq!(queue.dispatch(), vec!["e2e-failure"]);
    repository
        .update_status("e2e-failure", &DownloadStatus::Downloading, None, None, 201)
        .unwrap();

    let output = run_fake("fail");
    assert_eq!(output.status.code(), Some(7));
    let error = String::from_utf8_lossy(&output.stderr).trim().to_owned();
    queue
        .transition("e2e-failure", DownloadStatus::Failed)
        .unwrap();
    repository
        .update_status(
            "e2e-failure",
            &DownloadStatus::Failed,
            Some(&error),
            None,
            202,
        )
        .unwrap();

    let persisted = repository.get("e2e-failure").unwrap().unwrap();
    assert_eq!(persisted.status, DownloadStatus::Failed);
    assert_eq!(
        persisted.error_message.as_deref(),
        Some("ERROR: fake download failure")
    );
    assert!(queue.snapshot().active.is_empty());
}

#[test]
fn queue_dispatches_persisted_tasks_in_fifo_order() {
    let repository = DownloadRepository::new(open_in_memory().unwrap());
    let mut queue = QueueManager::new(1).unwrap();
    let first = repository.insert("e2e-first", &request(), 300).unwrap();
    let second = repository.insert("e2e-second", &request(), 301).unwrap();

    queue.enqueue(&first).unwrap();
    queue.enqueue(&second).unwrap();
    assert_eq!(queue.dispatch(), vec!["e2e-first"]);
    queue
        .transition("e2e-first", DownloadStatus::Failed)
        .unwrap();
    assert_eq!(queue.dispatch(), vec!["e2e-second"]);
    assert_eq!(repository.list().unwrap().len(), 2);
}
