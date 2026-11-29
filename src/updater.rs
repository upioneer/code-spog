use anyhow::{bail, Context, Result};
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::time::timeout;

pub const REPO_OWNER: &str = "upioneer";
pub const REPO_NAME: &str = "code-spog";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateReport {
    pub updated: bool,
    pub from_version: String,
    pub to_version: String,
    pub sibling_synced: Option<PathBuf>,
    pub sibling_warning: Option<String>,
}

#[derive(Debug, Clone)]
pub enum UpdateEvent {
    Available(String),
    CheckResult(Result<Option<String>, String>),
    ApplyResult(Result<UpdateReport, String>),
}

/// Map `(OS, ARCH)` to `(ota_payload_target_stem, inner_binary_name)` matching
/// `.github/workflows/release.yml`.
pub fn target_spec_for(os: &str, arch: &str) -> Option<(&'static str, &'static str)> {
    match (os, arch) {
        ("windows", "x86_64") => Some(("ota-payload-windows-x64", "update.exe")),
        ("windows", "aarch64") => Some(("ota-payload-windows-arm64", "update.exe")),
        ("linux", "x86_64") => Some(("ota-payload-linux-x64", "update.bin")),
        ("linux", "aarch64") => Some(("ota-payload-linux-arm64", "update.bin")),
        ("macos", "aarch64") => Some(("ota-payload-macos-arm64", "update.bin")),
        _ => None,
    }
}

pub fn current_target_spec() -> Option<(&'static str, &'static str)> {
    target_spec_for(std::env::consts::OS, std::env::consts::ARCH)
}

pub fn is_newer_version(current: &str, candidate: &str) -> bool {
    let curr = current.trim().trim_start_matches(['v', 'V']);
    let cand = candidate.trim().trim_start_matches(['v', 'V']);
    if curr.is_empty() || cand.is_empty() {
        return false;
    }
    self_update::version::bump_is_greater(curr, cand).unwrap_or(false)
}

fn configure_updater(token: Option<&str>) -> Result<Box<dyn self_update::update::ReleaseUpdate>> {
    let Some((target_str, bin_name)) = current_target_spec() else {
        bail!(
            "OTA self-update is not supported on {}-{}",
            std::env::consts::OS,
            std::env::consts::ARCH
        );
    };

    let mut builder = self_update::backends::github::Update::configure();
    builder
        .repo_owner(REPO_OWNER)
        .repo_name(REPO_NAME)
        .bin_name(bin_name)
        .target(target_str)
        .show_download_progress(false)
        .show_output(false)
        .no_confirm(true)
        .current_version(env!("CARGO_PKG_VERSION"));

    if let Some(t) = token.filter(|s| !s.trim().is_empty()) {
        builder.auth_token(t);
    }

    builder
        .build()
        .context("Failed to initialize GitHub self-updater")
}

pub fn check_latest_version() -> Result<Option<String>> {
    let token = std::env::var("GITHUB_TOKEN").ok();
    let updater = configure_updater(token.as_deref())?;
    let latest = updater
        .get_latest_release()
        .context("Failed to query latest GitHub release")?;
    if is_newer_version(env!("CARGO_PKG_VERSION"), &latest.version) {
        Ok(Some(
            latest.version.trim_start_matches(['v', 'V']).to_string(),
        ))
    } else {
        Ok(None)
    }
}

pub fn spawn_update_checker(tx: tokio::sync::mpsc::UnboundedSender<UpdateEvent>) {
    if current_target_spec().is_none() {
        return;
    }

    tokio::spawn(async move {
        let token = std::env::var("GITHUB_TOKEN").ok();
        let frequency = if token.is_some() {
            60 * 60 // 1 hour
        } else {
            4 * 60 * 60 // 4 hours
        };

        loop {
            let check_task = tokio::task::spawn_blocking(check_latest_version);
            if let Ok(Ok(Ok(Some(latest_version)))) =
                timeout(Duration::from_secs(10), check_task).await
            {
                let _ = tx.send(UpdateEvent::Available(latest_version));
            }

            tokio::time::sleep(Duration::from_secs(frequency)).await;
        }
    });
}

/// Resolve the sibling dual-binary path next to `current_exe` (`code-spog` <-> `spog`).
pub fn sibling_binary_path(current_exe: &Path) -> Option<PathBuf> {
    let file_name = current_exe.file_name()?.to_str()?;
    #[cfg(windows)]
    let mapped = match file_name.to_ascii_lowercase().as_str() {
        "code-spog.exe" => Some("spog.exe"),
        "spog.exe" => Some("code-spog.exe"),
        "code-spog" => Some("spog"),
        "spog" => Some("code-spog"),
        _ => None,
    };
    #[cfg(not(windows))]
    let mapped = match file_name {
        "code-spog.exe" => Some("spog.exe"),
        "spog.exe" => Some("code-spog.exe"),
        "code-spog" => Some("spog"),
        "spog" => Some("code-spog"),
        _ => None,
    };
    mapped.map(|name| current_exe.with_file_name(name))
}

/// Copy `updated_exe` into `sibling` atomically via a temporary file in the sibling directory.
pub fn sync_sibling_binary(updated_exe: &Path, sibling: &Path) -> Result<()> {
    let parent = sibling
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let sibling_name = sibling
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("sibling");

    let tmp = parent.join(format!(".{}.spog-ota.tmp", sibling_name));
    let _ = std::fs::remove_file(&tmp);

    if let Err(err) = std::fs::copy(updated_exe, &tmp) {
        let _ = std::fs::remove_file(&tmp);
        return Err(err).with_context(|| format!("Failed to stage copy to {}", tmp.display()));
    }

    if let Ok(meta) = std::fs::metadata(updated_exe) {
        let _ = std::fs::set_permissions(&tmp, meta.permissions());
    }

    #[cfg(unix)]
    {
        if let Err(err) = std::fs::rename(&tmp, sibling) {
            let _ = std::fs::remove_file(&tmp);
            return Err(err).with_context(|| format!("Failed to replace {}", sibling.display()));
        }
        Ok(())
    }

    #[cfg(windows)]
    {
        let backup = parent.join(format!(".{}.spog-ota.old", sibling_name));
        let _ = std::fs::remove_file(&backup);

        let moved_old = if sibling.exists() {
            match std::fs::rename(sibling, &backup) {
                Ok(()) => true,
                Err(err) => {
                    let _ = std::fs::remove_file(&tmp);
                    return Err(err).with_context(|| {
                        format!(
                            "Failed to move existing {} out of the way (close any running instance)",
                            sibling.display()
                        )
                    });
                }
            }
        } else {
            false
        };

        if let Err(err) = std::fs::rename(&tmp, sibling) {
            let _ = std::fs::remove_file(&tmp);
            if moved_old {
                let _ = std::fs::rename(&backup, sibling);
            }
            return Err(err).with_context(|| format!("Failed to install {}", sibling.display()));
        }

        // Best-effort removal of backup; Windows may hold a handle briefly if renamed while open.
        let _ = std::fs::remove_file(&backup);
        Ok(())
    }
}

pub fn perform_update() -> Result<UpdateReport> {
    // Capture exe_path BEFORE `updater.update()` so Linux `/proc/self/exe` does not gain
    // a ` (deleted)` suffix after replacement on disk.
    let exe_path = std::env::current_exe().ok();

    let token = std::env::var("GITHUB_TOKEN").ok();
    let updater = configure_updater(token.as_deref())?;
    let status = updater
        .update()
        .context("Failed to download or apply in-place update")?;

    let from_version = env!("CARGO_PKG_VERSION").to_string();
    let to_version = status.version().trim_start_matches(['v', 'V']).to_string();

    if !status.updated() {
        return Ok(UpdateReport {
            updated: false,
            from_version,
            to_version,
            sibling_synced: None,
            sibling_warning: None,
        });
    }

    let mut sibling_synced = None;
    let mut sibling_warning = None;

    if let Some(current_exe) = exe_path.as_deref() {
        if let Some(sibling) = sibling_binary_path(current_exe) {
            if sibling.exists() && current_exe.exists() {
                match sync_sibling_binary(current_exe, &sibling) {
                    Ok(()) => sibling_synced = Some(sibling),
                    Err(err) => {
                        sibling_warning = Some(format!(
                            "Sibling binary {} could not be synced: {}. Close any running instance and copy {} over it or re-run --update.",
                            sibling.display(),
                            err,
                            current_exe.display()
                        ));
                    }
                }
            }
        }
    }

    Ok(UpdateReport {
        updated: true,
        from_version,
        to_version,
        sibling_synced,
        sibling_warning,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn test_target_spec_for_all_five_ci_targets_and_unsupported() {
        assert_eq!(
            target_spec_for("windows", "x86_64"),
            Some(("ota-payload-windows-x64", "update.exe"))
        );
        assert_eq!(
            target_spec_for("windows", "aarch64"),
            Some(("ota-payload-windows-arm64", "update.exe"))
        );
        assert_eq!(
            target_spec_for("linux", "x86_64"),
            Some(("ota-payload-linux-x64", "update.bin"))
        );
        assert_eq!(
            target_spec_for("linux", "aarch64"),
            Some(("ota-payload-linux-arm64", "update.bin"))
        );
        assert_eq!(
            target_spec_for("macos", "aarch64"),
            Some(("ota-payload-macos-arm64", "update.bin"))
        );
        assert_eq!(target_spec_for("freebsd", "x86_64"), None);
        assert_eq!(target_spec_for("macos", "x86_64"), None);
    }

    #[test]
    fn test_is_newer_version_semver_cases() {
        assert!(is_newer_version("0.1.0", "0.1.1"));
        assert!(is_newer_version("0.1.0", "v0.2.0"));
        assert!(is_newer_version("v0.1.0", "1.0.0"));
        assert!(!is_newer_version("0.2.0", "0.2.0"));
        assert!(!is_newer_version("0.2.0", "v0.2.0"));
        assert!(!is_newer_version("0.2.0", "0.1.9"));
        assert!(!is_newer_version("0.2.0", ""));
        assert!(!is_newer_version("0.2.0", "not-semver"));
    }

    #[test]
    fn test_sibling_binary_path_windows_and_unix() {
        let dir = Path::new("/opt/bin");
        assert_eq!(
            sibling_binary_path(&dir.join("code-spog.exe")),
            Some(dir.join("spog.exe"))
        );
        assert_eq!(
            sibling_binary_path(&dir.join("spog.exe")),
            Some(dir.join("code-spog.exe"))
        );
        assert_eq!(
            sibling_binary_path(&dir.join("code-spog")),
            Some(dir.join("spog"))
        );
        assert_eq!(
            sibling_binary_path(&dir.join("spog")),
            Some(dir.join("code-spog"))
        );
        assert_eq!(sibling_binary_path(&dir.join("other-tool.exe")), None);

        #[cfg(windows)]
        assert_eq!(
            sibling_binary_path(&dir.join("Code-Spog.EXE")),
            Some(dir.join("spog.exe"))
        );
    }

    #[test]
    fn test_sync_sibling_binary_replaces_contents_and_leaves_no_tmp() {
        let tmp = tempdir().unwrap();
        let main_bin = tmp.path().join("code-spog.exe");
        let sibling_bin = tmp.path().join("spog.exe");

        std::fs::write(&main_bin, b"new-binary-payload-v0.2.0").unwrap();
        std::fs::write(&sibling_bin, b"old-binary-payload-v0.1.0").unwrap();

        sync_sibling_binary(&main_bin, &sibling_bin).unwrap();

        assert_eq!(
            std::fs::read(&sibling_bin).unwrap(),
            b"new-binary-payload-v0.2.0"
        );
        let leftovers: Vec<_> = std::fs::read_dir(tmp.path())
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().contains(".spog-ota."))
            .collect();
        assert!(
            leftovers.is_empty(),
            "leftover staging files: {:?}",
            leftovers
        );
    }
}
