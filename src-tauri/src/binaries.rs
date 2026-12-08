//! Discovery and installation of the external binaries used by the app.
//!
//! The manager deliberately keeps the download mechanism small and auditable:
//! the source is restricted to the official yt-dlp GitHub release host, the
//! payload is written next to the final file, and only then atomically renamed.

use crate::ipc::BinariesStatus;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const YT_DLP_RELEASE_HOST: &str = "https://github.com/yt-dlp/yt-dlp/releases/latest/download/";

#[derive(Debug, Clone)]
pub struct BinaryManager {
    bin_dir: PathBuf,
}

impl BinaryManager {
    pub fn new(bin_dir: impl Into<PathBuf>) -> Self {
        Self {
            bin_dir: bin_dir.into(),
        }
    }

    pub fn for_platform(root: impl AsRef<Path>) -> Self {
        Self::new(root.as_ref().join(format!(
            "{}-{}",
            std::env::consts::OS,
            std::env::consts::ARCH
        )))
    }

    pub fn bin_dir(&self) -> &Path {
        &self.bin_dir
    }

    pub fn yt_dlp_path(&self) -> Option<PathBuf> {
        self.find("yt-dlp")
    }

    pub fn check(&self) -> BinariesStatus {
        let yt_dlp = self.find("yt-dlp");
        let ffmpeg = self.find("ffmpeg");
        let yt_ready = yt_dlp
            .as_ref()
            .is_some_and(|path| command_works(path, "--version"));
        let ffmpeg_ready = ffmpeg
            .as_ref()
            .is_some_and(|path| command_works(path, "-version"));

        let message = match (yt_ready, ffmpeg_ready) {
            (true, true) => "yt-dlp и ffmpeg готовы к работе".to_owned(),
            (false, true) => "Не найден или не запускается yt-dlp".to_owned(),
            (true, false) => "Не найден или не запускается ffmpeg".to_owned(),
            (false, false) => "Нужно установить yt-dlp и ffmpeg".to_owned(),
        };

        BinariesStatus {
            yt_dlp_ready: yt_ready,
            ffmpeg_ready,
            message,
        }
    }

    pub fn update_yt_dlp(&self) -> Result<String, String> {
        fs::create_dir_all(&self.bin_dir)
            .map_err(|error| format!("не удалось создать bin directory: {error}"))?;
        let final_path = self.bin_dir.join(binary_filename("yt-dlp"));
        let temporary_path = self
            .bin_dir
            .join(format!(".yt-dlp.download-{}", std::process::id()));
        let artifact = yt_dlp_artifact_name()?;
        let url = std::env::var("YT_DLP_DOWNLOAD_URL")
            .unwrap_or_else(|_| format!("{YT_DLP_RELEASE_HOST}{artifact}"));
        validate_download_url(&url)?;

        let result = Command::new("curl")
            .args([
                "--fail",
                "--silent",
                "--show-error",
                "--location",
                "--proto",
                "=https",
                "--tlsv1.2",
                "--output",
            ])
            .arg(&temporary_path)
            .arg(&url)
            .output()
            .map_err(|error| format!("не удалось запустить curl: {error}"))?;

        if !result.status.success() {
            let _ = fs::remove_file(&temporary_path);
            return Err(format!(
                "скачивание yt-dlp завершилось ошибкой: {}",
                safe_process_error(&result.stderr)
            ));
        }
        if fs::metadata(&temporary_path)
            .map(|metadata| metadata.is_file() && metadata.len() > 0)
            .unwrap_or(false)
            == false
        {
            let _ = fs::remove_file(&temporary_path);
            return Err("скачанный yt-dlp пуст или недоступен для запуска".into());
        }
        make_executable(&temporary_path)?;
        replace_atomically(&temporary_path, &final_path)?;
        Ok(final_path.display().to_string())
    }

    fn find(&self, name: &str) -> Option<PathBuf> {
        let local = self.bin_dir.join(binary_filename(name));
        if is_executable_file(&local) {
            return Some(local);
        }

        let path_var = std::env::var_os("PATH")?;
        std::env::split_paths(&path_var)
            .map(|directory| directory.join(binary_filename(name)))
            .find(|candidate| is_executable_file(candidate))
    }
}

fn binary_filename(name: &str) -> String {
    if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_owned()
    }
}

fn yt_dlp_artifact_name() -> Result<&'static str, String> {
    yt_dlp_artifact_name_for(std::env::consts::OS, std::env::consts::ARCH).ok_or_else(|| {
        format!(
            "официальный yt-dlp binary не опубликован для {}-{}",
            std::env::consts::OS,
            std::env::consts::ARCH
        )
    })
}

fn yt_dlp_artifact_name_for(os: &str, arch: &str) -> Option<&'static str> {
    match (os, arch) {
        ("windows", "x86_64") => Some("yt-dlp.exe"),
        ("windows", "aarch64") => Some("yt-dlp_arm64.exe"),
        ("windows", "x86") => Some("yt-dlp_x86.exe"),
        ("macos", "x86_64" | "aarch64") => Some("yt-dlp_macos"),
        ("linux", "x86_64") => Some("yt-dlp_linux"),
        ("linux", "aarch64") => Some("yt-dlp_linux_aarch64"),
        _ => None,
    }
}

fn is_executable_file(path: &Path) -> bool {
    let Ok(metadata) = fs::metadata(path) else {
        return false;
    };
    if !metadata.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        metadata.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        true
    }
}

fn make_executable(path: &Path) -> Result<(), String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut permissions = fs::metadata(path)
            .map_err(|error| error.to_string())?
            .permissions();
        permissions.set_mode(0o755);
        fs::set_permissions(path, permissions)
            .map_err(|error| format!("не удалось сделать yt-dlp исполняемым: {error}"))?;
    }
    Ok(())
}

fn replace_atomically(source: &Path, destination: &Path) -> Result<(), String> {
    #[cfg(windows)]
    if destination.exists() {
        fs::remove_file(destination).map_err(|error| error.to_string())?;
    }
    fs::rename(source, destination)
        .map_err(|error| format!("не удалось установить yt-dlp: {error}"))
}

fn command_works(path: &Path, argument: &str) -> bool {
    Command::new(path)
        .arg(argument)
        .output()
        .is_ok_and(|output| output.status.success())
}

fn safe_process_error(stderr: &[u8]) -> String {
    String::from_utf8_lossy(stderr)
        .lines()
        .next()
        .unwrap_or("unknown error")
        .chars()
        .take(240)
        .collect()
}

fn validate_download_url(url: &str) -> Result<(), String> {
    if url.starts_with(YT_DLP_RELEASE_HOST) || url.starts_with("https://github.com/yt-dlp/yt-dlp/")
    {
        Ok(())
    } else {
        Err("источник yt-dlp должен быть официальным HTTPS URL GitHub".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn check_reports_missing_binaries() {
        let manager = BinaryManager::new(
            std::env::temp_dir().join(format!("yt-tweak-missing-{}", std::process::id())),
        );
        let status = manager.check();
        assert!(!status.message.is_empty());
    }

    #[test]
    fn official_source_is_required() {
        assert!(validate_download_url(
            "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp"
        )
        .is_ok());
        assert!(validate_download_url("http://example.test/yt-dlp").is_err());
        assert!(validate_download_url("https://evil.example/yt-dlp").is_err());
    }

    #[test]
    fn selects_official_release_asset_for_supported_platforms() {
        assert_eq!(
            yt_dlp_artifact_name_for("linux", "x86_64"),
            Some("yt-dlp_linux")
        );
        assert_eq!(
            yt_dlp_artifact_name_for("linux", "aarch64"),
            Some("yt-dlp_linux_aarch64")
        );
        assert_eq!(
            yt_dlp_artifact_name_for("windows", "x86_64"),
            Some("yt-dlp.exe")
        );
        assert_eq!(
            yt_dlp_artifact_name_for("macos", "aarch64"),
            Some("yt-dlp_macos")
        );
        assert_eq!(yt_dlp_artifact_name_for("freebsd", "x86_64"), None);
    }
}
