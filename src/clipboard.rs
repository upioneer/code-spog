use crate::config::{AppConfig, AppPaths, CleanupPolicy, ClipboardStorageMode};
use crate::harness::{format_paste_path, HarnessDef};
use anyhow::{Context, Result};
use image::{ImageFormat, RgbaImage};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SmartPasteResult {
    Text(String),
    SavedImage { path: PathBuf, formatted: String },
    FilePath { path: PathBuf, formatted: String },
    Empty,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CleanupTrigger {
    Startup,
    Exit,
    Manual,
}

/// Extracts clipboard content (image bitmap -> PNG, file path, or plain text) formatted for `harness`.
pub fn extract_clipboard_for_harness(
    harness: Option<&HarnessDef>,
    project_dir: &Path,
    config: &AppConfig,
    paths: &AppPaths,
) -> Result<SmartPasteResult> {
    let mut clipboard =
        arboard::Clipboard::new().map_err(|e| anyhow::anyhow!("Clipboard unavailable: {}", e))?;

    if let Ok(img) = clipboard.get_image() {
        let target_dir = resolve_clip_dir(project_dir, config, paths)?;
        let file_name = next_clip_filename();
        let dest = target_dir.join(file_name);
        encode_rgba_to_png_file(img.width as u32, img.height as u32, &img.bytes, &dest)?;
        let formatted = format_paste_path(harness, &dest);
        return Ok(SmartPasteResult::SavedImage {
            path: dest,
            formatted,
        });
    }

    if let Ok(text) = clipboard.get_text() {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return Ok(SmartPasteResult::Empty);
        }
        let unquoted = trimmed.trim_matches('"').trim_matches('\'');
        let candidate = Path::new(unquoted);
        if candidate.exists() {
            let formatted = format_paste_path(harness, candidate);
            return Ok(SmartPasteResult::FilePath {
                path: candidate.to_path_buf(),
                formatted,
            });
        }
        return Ok(SmartPasteResult::Text(text));
    }

    Ok(SmartPasteResult::Empty)
}

pub fn resolve_clip_dir(
    project_dir: &Path,
    config: &AppConfig,
    paths: &AppPaths,
) -> Result<PathBuf> {
    let dir = match config.clipboard.storage_mode {
        ClipboardStorageMode::GlobalScratch => paths.clips_dir.clone(),
        ClipboardStorageMode::ProjectLocal => {
            let local = project_dir.join(".spog_clips");
            ensure_git_info_exclude(project_dir, ".spog_clips/")?;
            local
        }
    };
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// Appends `entry` to `.git/info/exclude` when inside a git repo so scratch clips never dirty `git status`.
pub fn ensure_git_info_exclude(project_dir: &Path, entry: &str) -> Result<()> {
    let git_info = project_dir.join(".git").join("info");
    if !project_dir.join(".git").is_dir() {
        return Ok(());
    }
    fs::create_dir_all(&git_info)?;
    let exclude_path = git_info.join("exclude");
    let existing = fs::read_to_string(&exclude_path).unwrap_or_default();
    if existing.lines().any(|line| line.trim() == entry.trim()) {
        return Ok(());
    }
    let mut updated = existing;
    if !updated.is_empty() && !updated.ends_with('\n') {
        updated.push('\n');
    }
    updated.push_str(entry);
    updated.push('\n');
    fs::write(&exclude_path, updated)?;
    Ok(())
}

pub fn encode_rgba_to_png_file(
    width: u32,
    height: u32,
    rgba_bytes: &[u8],
    dest_path: &Path,
) -> Result<()> {
    if let Some(parent) = dest_path.parent() {
        fs::create_dir_all(parent)?;
    }
    let img = RgbaImage::from_raw(width, height, rgba_bytes.to_vec())
        .context("Invalid RGBA image dimensions for clipboard bitmap")?;
    img.save_with_format(dest_path, ImageFormat::Png)
        .with_context(|| format!("Failed to encode PNG to {}", dest_path.display()))?;
    Ok(())
}

pub fn run_clipboard_cleanup(
    policy: &CleanupPolicy,
    clips_dir: &Path,
    trigger: CleanupTrigger,
) -> Result<usize> {
    if !clips_dir.is_dir() {
        return Ok(0);
    }

    let max_age: Option<Duration> = match policy {
        CleanupPolicy::Manual => return Ok(0),
        CleanupPolicy::OnStartup => {
            if trigger == CleanupTrigger::Startup || trigger == CleanupTrigger::Manual {
                Some(Duration::ZERO)
            } else {
                return Ok(0);
            }
        }
        CleanupPolicy::OnExit => {
            if trigger == CleanupTrigger::Exit || trigger == CleanupTrigger::Manual {
                Some(Duration::ZERO)
            } else {
                return Ok(0);
            }
        }
        CleanupPolicy::TtlHours(hours) => Some(Duration::from_secs(hours.saturating_mul(3600))),
    };

    let Some(limit) = max_age else {
        return Ok(0);
    };

    let mut removed = 0usize;
    let now = SystemTime::now();
    for entry in fs::read_dir(clips_dir)? {
        let entry = entry?;
        let path = entry.path();
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default();
        if !path.is_file() || !name.starts_with("clip_") || !name.ends_with(".png") {
            continue;
        }
        let modified = entry
            .metadata()
            .and_then(|m| m.modified())
            .unwrap_or(SystemTime::UNIX_EPOCH);
        let age = now.duration_since(modified).unwrap_or(Duration::ZERO);
        if (limit == Duration::ZERO || age >= limit) && fs::remove_file(&path).is_ok() {
            removed += 1;
        }
    }

    Ok(removed)
}

fn next_clip_filename() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let (y, m, d, hh, mm, ss) = utc_components(secs.as_secs());
    let millis = secs.subsec_millis();
    format!(
        "clip_{:04}{:02}{:02}_{:02}{:02}{:02}_{:03}.png",
        y, m, d, hh, mm, ss, millis
    )
}

fn utc_components(secs: u64) -> (i64, u32, u32, u64, u64, u64) {
    let days = secs / 86400;
    let rem = secs % 86400;
    let hh = rem / 3600;
    let mm = (rem % 3600) / 60;
    let ss = rem % 60;

    let z = days as i64 + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u32;
    let yoe = (doe - doe / 1024 + doe / 1461 - doe / 14245) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    (y, m, d, hh, mm, ss)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn test_png_encoding_git_exclude_and_ttl_cleanup() {
        let dir = tempdir().unwrap();
        let proj = dir.path().join("repo");
        fs::create_dir_all(proj.join(".git").join("info")).unwrap();

        ensure_git_info_exclude(&proj, ".spog_clips/").unwrap();
        ensure_git_info_exclude(&proj, ".spog_clips/").unwrap();
        let exclude = fs::read_to_string(proj.join(".git").join("info").join("exclude")).unwrap();
        assert_eq!(exclude.matches(".spog_clips/").count(), 1);

        let clips_dir = dir.path().join("clips");
        let png_path = clips_dir.join("clip_20261127_120000_000.png");
        let rgba = [
            255u8, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255,
        ];
        encode_rgba_to_png_file(2, 2, &rgba, &png_path).unwrap();
        assert!(png_path.is_file());

        // TTL of 168h keeps fresh files; OnStartup removes immediately.
        assert_eq!(
            run_clipboard_cleanup(
                &CleanupPolicy::TtlHours(168),
                &clips_dir,
                CleanupTrigger::Startup
            )
            .unwrap(),
            0
        );
        assert_eq!(
            run_clipboard_cleanup(
                &CleanupPolicy::OnStartup,
                &clips_dir,
                CleanupTrigger::Startup
            )
            .unwrap(),
            1
        );
        assert!(!png_path.exists());
    }
}
