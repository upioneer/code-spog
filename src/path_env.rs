use crate::ui::dir_picker::clean_display_path;
use anyhow::Result;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PathCheckStatus {
    pub exe_dir: Option<PathBuf>,
    pub in_path: bool,
    pub added_in_session: bool,
}

/// Normalizes a directory path for `PATH` membership comparison without substring ambiguity.
pub fn normalize_dir_for_path(path: &Path) -> String {
    let cleaned = clean_display_path(path);
    #[cfg(windows)]
    let normalized = cleaned.replace('/', "\\");
    #[cfg(not(windows))]
    let normalized = cleaned;

    if normalized == "/" {
        return normalized;
    }

    #[cfg(windows)]
    if normalized.len() == 3
        && normalized.as_bytes()[1] == b':'
        && (normalized.as_bytes()[2] == b'\\' || normalized.as_bytes()[2] == b'/')
    {
        return normalized;
    }

    let trimmed = normalized.trim_end_matches(['/', '\\']);
    if trimmed.is_empty() {
        normalized
    } else {
        #[cfg(windows)]
        if trimmed.len() == 2 && trimmed.as_bytes()[1] == b':' {
            return format!("{}\\", trimmed);
        }
        trimmed.to_string()
    }
}

/// Returns true if `dir` matches an exact segment of `path_var` (no prefix/substring false positives).
pub fn is_dir_in_path_var(dir: &Path, path_var: &OsStr) -> bool {
    let target = normalize_dir_for_path(dir);
    if target.is_empty() {
        return false;
    }

    for entry in std::env::split_paths(path_var) {
        let candidate = normalize_dir_for_path(&entry);
        #[cfg(windows)]
        if candidate.eq_ignore_ascii_case(&target) {
            return true;
        }
        #[cfg(not(windows))]
        if candidate == target {
            return true;
        }
    }
    false
}

/// Zero-latency startup check: checks whether `current_exe().parent()` is present on `PATH`.
pub fn detect_current_exe_path_status() -> PathCheckStatus {
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(clean_display_path))
        .map(PathBuf::from);

    let in_path = match (&exe_dir, std::env::var_os("PATH")) {
        (Some(dir), Some(path_var)) => is_dir_in_path_var(dir, &path_var),
        _ => false,
    };

    PathCheckStatus {
        exe_dir,
        in_path,
        added_in_session: false,
    }
}

pub fn unix_install_command(exe_dir: &Path) -> String {
    let clean = clean_display_path(exe_dir);
    format!(
        "sudo ln -sf \"{0}/code-spog\" \"{0}/spog\" /usr/local/bin/",
        clean.trim_end_matches('/')
    )
}

/// Injects `dir` into the Windows User `Path` environment variable if not already present.
/// Returns `Ok(true)` if newly added, `Ok(false)` if already present.
pub fn add_dir_to_user_path(dir: &Path) -> Result<bool> {
    #[cfg(windows)]
    {
        let dir_clean = normalize_dir_for_path(dir);
        if dir_clean.is_empty() {
            anyhow::bail!("Cannot add an empty directory to PATH.");
        }

        let script = r#"
$target = $env:SPOG_ADD_PATH_DIR
if ([string]::IsNullOrWhiteSpace($target)) { exit 2 }
$targetNorm = $target.TrimEnd('\', '/')
if ($targetNorm -match '^[A-Za-z]:$') { $targetNorm = $targetNorm + '\' }
$userPath = [Environment]::GetEnvironmentVariable('Path', 'User')
if ($null -eq $userPath) { $userPath = '' }
$entries = @($userPath -split ';' | Where-Object { -not [string]::IsNullOrWhiteSpace($_) })
$exists = $false
foreach ($e in $entries) {
    $norm = $e.Trim().TrimEnd('\', '/')
    if ($norm -match '^[A-Za-z]:$') { $norm = $norm + '\' }
    if ($norm.Equals($targetNorm, [System.StringComparison]::OrdinalIgnoreCase)) {
        $exists = $true
        break
    }
}
if ($exists) {
    Write-Output 'EXISTS'
} else {
    $newEntries = @($entries + $target)
    $newPath = ($newEntries -join ';')
    [Environment]::SetEnvironmentVariable('Path', $newPath, 'User')
    Write-Output 'ADDED'
}
"#;

        let output = match std::process::Command::new("powershell")
            .args(["-NoProfile", "-Command", script])
            .env("SPOG_ADD_PATH_DIR", &dir_clean)
            .output()
        {
            Ok(out) => out,
            Err(_) => std::process::Command::new("pwsh")
                .args(["-NoProfile", "-Command", script])
                .env("SPOG_ADD_PATH_DIR", &dir_clean)
                .output()?,
        };

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
            anyhow::bail!(
                "PowerShell exited with status {}{}",
                output.status,
                if stderr.is_empty() {
                    String::new()
                } else {
                    format!(": {}", stderr)
                }
            );
        }

        let stdout = String::from_utf8_lossy(&output.stdout);
        Ok(stdout.trim() == "ADDED")
    }

    #[cfg(not(windows))]
    {
        anyhow::bail!(
            "Automatic User PATH injection is Windows-only; run: {}",
            unix_install_command(dir)
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsString;

    #[test]
    fn test_is_dir_in_path_var_normalized_and_no_prefix_false_positive() {
        let joined = if cfg!(windows) {
            OsString::from(r"C:\Tools\bin2;C:\dev\Projects\code-spog\target\release\;D:\Other")
        } else {
            OsString::from("/opt/bin2:/home/user/.local/bin/:/usr/bin")
        };

        if cfg!(windows) {
            assert!(is_dir_in_path_var(
                Path::new(r"\\?\C:\dev\Projects\code-spog\target\release"),
                &joined
            ));
            assert!(is_dir_in_path_var(
                Path::new(r"c:\dev\projects\code-spog\target\release"),
                &joined
            ));
            assert!(!is_dir_in_path_var(Path::new(r"C:\Tools\bin"), &joined));
        } else {
            assert!(is_dir_in_path_var(
                Path::new("/home/user/.local/bin"),
                &joined
            ));
            assert!(!is_dir_in_path_var(Path::new("/opt/bin"), &joined));
        }
    }

    #[test]
    fn test_unix_install_command_includes_both_binaries() {
        let cmd = unix_install_command(Path::new("/opt/code-spog"));
        assert!(cmd.contains("/opt/code-spog/code-spog"));
        assert!(cmd.contains("/opt/code-spog/spog"));
        assert!(cmd.contains("/usr/local/bin/"));
    }
}
