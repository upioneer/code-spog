use crate::config::{AppConfig, AppPaths};
use crate::harness::{resolve_executable, ResolvedCommand};
use anyhow::{Context, Result};
use serde::Deserialize;
use std::collections::HashMap;
use std::fs;
use std::io::{Cursor, Read};
use std::path::PathBuf;

const CODE_SCAFFOLD_LATEST_URL: &str =
    "https://api.github.com/repos/upioneer/code-scaffold/releases/latest";

#[derive(Debug, Clone)]
pub struct PendingHandoff {
    pub project_dir: PathBuf,
    pub target_harness_id: String,
    pub target_preset: String,
    pub extra_args: Vec<String>,
}

#[derive(Default)]
pub struct HandoffTracker {
    pending: HashMap<String, PendingHandoff>,
}

impl HandoffTracker {
    pub fn register(&mut self, session_id: String, handoff: PendingHandoff) {
        self.pending.insert(session_id, handoff);
    }

    pub fn take(&mut self, session_id: &str) -> Option<PendingHandoff> {
        self.pending.remove(session_id)
    }

    pub fn contains(&self, session_id: &str) -> bool {
        self.pending.contains_key(session_id)
    }
}

/// Detects `code-scaffold` from config, managed bin dir, or `PATH`.
pub fn detect_code_scaffold(config: &AppConfig, paths: &AppPaths) -> Option<ResolvedCommand> {
    if let Some(custom) = &config.code_scaffold_path {
        if custom.is_file() {
            return Some(ResolvedCommand {
                program: custom.clone(),
                prefix_args: vec![],
                resolved_path: custom.clone(),
            });
        }
    }

    let managed_name = if cfg!(windows) {
        "code-scaffold.exe"
    } else {
        "code-scaffold"
    };
    let managed = paths.managed_bin_dir.join(managed_name);
    if managed.is_file() {
        return Some(ResolvedCommand {
            program: managed.clone(),
            prefix_args: vec![],
            resolved_path: managed,
        });
    }

    resolve_executable("code-scaffold")
}

#[derive(Debug, Deserialize)]
struct GitHubRelease {
    assets: Vec<GitHubAsset>,
}

#[derive(Debug, Deserialize)]
struct GitHubAsset {
    name: String,
    browser_download_url: String,
}

fn expected_asset_name() -> &'static str {
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
    {
        "code-scaffold-windows-x64.zip"
    }
    #[cfg(all(target_os = "windows", target_arch = "aarch64"))]
    {
        "code-scaffold-windows-arm64.zip"
    }
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    {
        "code-scaffold-linux-x64.tar.gz"
    }
    #[cfg(all(target_os = "linux", target_arch = "aarch64"))]
    {
        "code-scaffold-linux-arm64.tar.gz"
    }
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    {
        "code-scaffold-macos-arm64.tar.gz"
    }
    #[cfg(not(any(
        all(target_os = "windows", target_arch = "x86_64"),
        all(target_os = "windows", target_arch = "aarch64"),
        all(target_os = "linux", target_arch = "x86_64"),
        all(target_os = "linux", target_arch = "aarch64"),
        all(target_os = "macos", target_arch = "aarch64"),
    )))]
    {
        "code-scaffold-linux-x64.tar.gz"
    }
}

/// Downloads the latest `code-scaffold` release binary into `paths.managed_bin_dir`.
pub async fn download_latest_code_scaffold(paths: &AppPaths) -> Result<PathBuf> {
    fs::create_dir_all(&paths.managed_bin_dir)?;
    let client = reqwest::Client::builder()
        .user_agent("code-spog/0.1.0")
        .build()?;

    let release: GitHubRelease = client
        .get(CODE_SCAFFOLD_LATEST_URL)
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;

    let target_name = expected_asset_name();
    let asset = release
        .assets
        .into_iter()
        .find(|a| a.name == target_name)
        .with_context(|| format!("Release asset '{}' not found", target_name))?;

    let bytes = client
        .get(&asset.browser_download_url)
        .send()
        .await?
        .error_for_status()?
        .bytes()
        .await?;

    if target_name.ends_with(".zip") {
        let mut archive = zip::ZipArchive::new(Cursor::new(bytes))?;
        let dest = paths.managed_bin_dir.join("code-scaffold.exe");
        for i in 0..archive.len() {
            let mut file = archive.by_index(i)?;
            if file.name().ends_with("code-scaffold.exe") {
                let mut out = Vec::new();
                file.read_to_end(&mut out)?;
                fs::write(&dest, out)?;
                return Ok(dest);
            }
        }
        anyhow::bail!("code-scaffold.exe missing from release archive");
    } else {
        let tmp_archive = paths.managed_bin_dir.join(target_name);
        fs::write(&tmp_archive, &bytes)?;
        let status = std::process::Command::new("tar")
            .args([
                "-xzf",
                &tmp_archive.to_string_lossy(),
                "-C",
                &paths.managed_bin_dir.to_string_lossy(),
            ])
            .status()?;
        let _ = fs::remove_file(&tmp_archive);
        if !status.success() {
            anyhow::bail!("tar extraction failed for {}", target_name);
        }
        let dest = paths.managed_bin_dir.join("code-scaffold");
        if dest.is_file() {
            return Ok(dest);
        }
        anyhow::bail!("code-scaffold binary missing after extraction");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn test_handoff_tracker_and_managed_detection() {
        let tmp = tempdir().unwrap();
        let paths = AppPaths::from_root(tmp.path().to_path_buf());
        paths.ensure_dirs().unwrap();

        let bin_name = if cfg!(windows) {
            "code-scaffold.exe"
        } else {
            "code-scaffold"
        };
        let managed = paths.managed_bin_dir.join(bin_name);
        fs::write(&managed, b"stub").unwrap();

        let cfg = AppConfig::default();
        let detected = detect_code_scaffold(&cfg, &paths).unwrap();
        assert_eq!(detected.resolved_path, managed);

        let mut tracker = HandoffTracker::default();
        tracker.register(
            "sess-1".to_string(),
            PendingHandoff {
                project_dir: tmp.path().to_path_buf(),
                target_harness_id: "opencode".to_string(),
                target_preset: "Default".to_string(),
                extra_args: vec![],
            },
        );
        assert!(tracker.contains("sess-1"));
        assert!(tracker.take("sess-1").is_some());
        assert!(!tracker.contains("sess-1"));
    }
}
