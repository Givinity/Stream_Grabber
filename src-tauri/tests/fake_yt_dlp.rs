use std::path::PathBuf;
use std::process::Command;
use yt_tweak_lib::core::{fetch_metadata, parse_line, RunnerEvent};

fn fake_yt_dlp() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fake_yt_dlp.sh")
}

fn run_fake(args: &[&str], scenario: &str) -> std::process::Output {
    Command::new("sh")
        .arg(fake_yt_dlp())
        .args(args)
        .env("FAKE_YTDLP_SCENARIO", scenario)
        .output()
        .expect("fake yt-dlp should start through sh")
}

#[test]
fn fake_metadata_is_deterministic_and_network_free() {
    let output = run_fake(
        &["--dump-single-json", "https://example.test/fake-video"],
        "progress",
    );
    assert!(output.status.success());

    let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(json["id"], "fake-video");
    assert_eq!(json["title"], "Fake video");
    assert_eq!(json["formats"][0]["format_id"], "18");
}

#[test]
fn metadata_service_maps_fake_yt_dlp_json() {
    let metadata = fetch_metadata(&fake_yt_dlp(), "https://example.test/fake-video").unwrap();
    assert_eq!(metadata.id, "fake-video");
    assert_eq!(metadata.title, "Fake video");
    assert_eq!(metadata.duration_seconds, Some(12.0));
    assert_eq!(metadata.formats[0].resolution.as_deref(), Some("1280x720"));
}

#[test]
fn metadata_service_rejects_invalid_url_and_missing_binary() {
    assert!(fetch_metadata(&fake_yt_dlp(), "not-a-url").is_err());
    let missing = PathBuf::from("/definitely/missing/yt-dlp");
    let error = fetch_metadata(&missing, "https://example.test/fake-video").unwrap_err();
    assert!(error.contains("не удалось запустить yt-dlp"));
}

#[test]
fn fake_progress_is_accepted_by_runner_parser() {
    let output = run_fake(
        &["--newline", "https://example.test/fake-video"],
        "progress",
    );
    assert!(output.status.success());

    let mut progress_events = 0;
    let mut saw_post_processing = false;
    for line in String::from_utf8(output.stdout).unwrap().lines() {
        match parse_line("fake-task", line).unwrap() {
            Some(RunnerEvent::Progress(progress)) => {
                progress_events += 1;
                assert_eq!(progress.id, "fake-task");
            }
            Some(RunnerEvent::PostProcessing) => saw_post_processing = true,
            None => {}
        }
    }

    assert_eq!(progress_events, 3);
    assert!(saw_post_processing);
}

#[test]
fn fake_failure_has_nonzero_exit_code_and_stderr() {
    let output = run_fake(&["https://example.test/fake-video"], "fail");
    assert_eq!(output.status.code(), Some(7));
    assert!(String::from_utf8_lossy(&output.stderr).contains("fake download failure"));
}
