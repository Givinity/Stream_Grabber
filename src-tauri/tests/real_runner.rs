use std::sync::{Arc, Mutex};
use yt_tweak_lib::core::{run_download, RunnerEvent};
use yt_tweak_lib::ipc::DownloadRequest;

#[test]
fn real_runner_executes_fake_yt_dlp_and_collects_output_path() {
    let request = DownloadRequest {
        url: "https://example.test/video".into(),
        title: "Fake video".into(),
        thumbnail_url: None,
        format_spec: "best".into(),
        section_range: None,
        output_dir: "/tmp/yt-tweak-runner".into(),
    };
    let events = Arc::new(Mutex::new(Vec::new()));
    let captured = Arc::clone(&events);
    let binary = format!(
        "{}/tests/fixtures/fake_yt_dlp.sh",
        env!("CARGO_MANIFEST_DIR")
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut permissions = std::fs::metadata(&binary).unwrap().permissions();
        permissions.set_mode(0o755);
        std::fs::set_permissions(&binary, permissions).unwrap();
    }
    let result = run_download(
        std::path::Path::new(&binary),
        "task-runner",
        &request,
        |event| {
            captured.lock().unwrap().push(event);
        },
    )
    .expect("fake runner should succeed");

    assert_eq!(result.file_path.to_string_lossy(), "/tmp/fake-output.mp4");
    let events = events.lock().unwrap();
    assert!(events
        .iter()
        .any(|event| matches!(event, RunnerEvent::Progress(_))));
    assert!(events
        .iter()
        .any(|event| matches!(event, RunnerEvent::PostProcessing)));
}
