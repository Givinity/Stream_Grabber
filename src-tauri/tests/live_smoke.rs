//! Opt-in live smoke test for the locally available yt-dlp binary.
//!
//! The test is intentionally skipped in normal CI/local runs. Enable it only
//! with `LIVE_SMOKE=1` and provide a stable public URL through
//! `LIVE_SMOKE_URL`.

use std::process::Command;

#[test]
fn live_metadata_smoke() {
    if std::env::var("LIVE_SMOKE").as_deref() != Ok("1") {
        eprintln!("live smoke skipped; set LIVE_SMOKE=1 to enable");
        return;
    }

    let url =
        std::env::var("LIVE_SMOKE_URL").expect("LIVE_SMOKE_URL must be set when LIVE_SMOKE=1");
    let binary = std::env::var("YT_DLP_BIN").unwrap_or_else(|_| "yt-dlp".into());
    let output = Command::new(&binary)
        .args([
            "--dump-single-json",
            "--skip-download",
            "--no-warnings",
            &url,
        ])
        .output()
        .unwrap_or_else(|error| panic!("failed to start {binary}: {error}"));

    assert!(
        output.status.success(),
        "yt-dlp live smoke failed with status {} (diagnostics redacted)",
        output.status
    );

    let metadata: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("yt-dlp smoke output must be valid JSON");
    assert!(metadata
        .get("id")
        .and_then(|value| value.as_str())
        .is_some());
    assert!(metadata
        .get("title")
        .and_then(|value| value.as_str())
        .is_some());
    assert!(metadata
        .get("webpage_url")
        .and_then(|value| value.as_str())
        .is_some());
}
