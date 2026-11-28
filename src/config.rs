use crate::theme::{CustomThemeDef, MuxTokenOverrides};
use anyhow::{Context, Result};
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

/// Platform config and data directories for Code SPOG.
#[derive(Debug, Clone)]
pub struct AppPaths {
    pub config_dir: PathBuf,
    pub data_dir: PathBuf,
    pub config_file: PathBuf,
    pub harnesses_file: PathBuf,
    pub last_session_file: PathBuf,
    pub pairings_file: PathBuf,
    pub workspaces_dir: PathBuf,
    pub clips_dir: PathBuf,
    pub managed_bin_dir: PathBuf,
}

impl AppPaths {
    pub fn resolve() -> Result<Self> {
        let proj = ProjectDirs::from("com", "upioneer", "code-spog")
            .context("Unable to determine platform config/data directories")?;
        let config_dir = proj.config_dir().to_path_buf();
        let data_dir = proj.data_local_dir().to_path_buf();
        Ok(Self::from_dirs(config_dir, data_dir))
    }

    pub fn from_root(root: PathBuf) -> Self {
        Self::from_dirs(root.join("config"), root.join("data"))
    }

    pub fn from_dirs(config_dir: PathBuf, data_dir: PathBuf) -> Self {
        Self {
            config_file: config_dir.join("config.toml"),
            harnesses_file: config_dir.join("harnesses.toml"),
            last_session_file: config_dir.join("last_session.toml"),
            pairings_file: config_dir.join("pairings.toml"),
            workspaces_dir: config_dir.join("workspaces"),
            clips_dir: data_dir.join("clips"),
            managed_bin_dir: data_dir.join("bin"),
            config_dir,
            data_dir,
        }
    }

    pub fn ensure_dirs(&self) -> Result<()> {
        fs::create_dir_all(&self.config_dir)?;
        fs::create_dir_all(&self.workspaces_dir)?;
        fs::create_dir_all(&self.clips_dir)?;
        fs::create_dir_all(&self.managed_bin_dir)?;
        Ok(())
    }
}

/// Atomically writes `content` to `path` via a `.tmp` sibling and rename.
pub fn write_atomic(path: &Path, content: &str) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp_name = format!(
        ".{}.tmp.{}",
        path.file_name().and_then(|n| n.to_str()).unwrap_or("state"),
        std::process::id()
    );
    let tmp_path = path.with_file_name(tmp_name);
    {
        let mut file = fs::File::create(&tmp_path)
            .with_context(|| format!("Failed to create temp file {}", tmp_path.display()))?;
        file.write_all(content.as_bytes())?;
        file.sync_all()?;
    }
    if path.exists() {
        let _ = fs::remove_file(path);
    }
    fs::rename(&tmp_path, path).with_context(|| {
        format!(
            "Failed to rename {} to {}",
            tmp_path.display(),
            path.display()
        )
    })?;
    Ok(())
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum KeymapPreset {
    #[default]
    Prefix,
    DirectChords,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum ClipboardStorageMode {
    #[default]
    GlobalScratch,
    ProjectLocal,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "type", content = "hours", rename_all = "snake_case")]
pub enum CleanupPolicy {
    TtlHours(u64),
    OnStartup,
    OnExit,
    Manual,
}

impl Default for CleanupPolicy {
    fn default() -> Self {
        Self::TtlHours(168) // 7 days
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(default)]
pub struct ClipboardConfig {
    pub storage_mode: ClipboardStorageMode,
    pub cleanup_policy: CleanupPolicy,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(default)]
pub struct ProjectHarnessMemory {
    pub harness_id: String,
    pub preset_name: String,
    pub extra_args: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct AppConfig {
    pub onboarding_complete: bool,
    pub parent_folders: Vec<PathBuf>,
    pub pinned_paths: Vec<PathBuf>,
    pub recent_projects: Vec<PathBuf>,
    pub default_harness: Option<String>,
    pub keymap_preset: KeymapPreset,
    pub keybind_overrides: HashMap<String, String>,
    pub theme: Option<String>,
    pub theme_sync_code_scaffold: bool,
    pub custom_themes: Vec<CustomThemeDef>,
    pub theme_mux: MuxTokenOverrides,
    pub clipboard: ClipboardConfig,
    pub code_scaffold_path: Option<PathBuf>,
    pub prompt_install_code_scaffold: bool,
    pub show_bottom_bar: bool,
    pub sidebar_open: bool,
    pub project_memory: HashMap<String, ProjectHarnessMemory>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            onboarding_complete: false,
            parent_folders: Vec::new(),
            pinned_paths: Vec::new(),
            recent_projects: Vec::new(),
            default_harness: None,
            keymap_preset: KeymapPreset::Prefix,
            keybind_overrides: HashMap::new(),
            theme: None,
            theme_sync_code_scaffold: true,
            custom_themes: Vec::new(),
            theme_mux: MuxTokenOverrides::default(),
            clipboard: ClipboardConfig::default(),
            code_scaffold_path: None,
            prompt_install_code_scaffold: true,
            show_bottom_bar: true,
            sidebar_open: true,
            project_memory: HashMap::new(),
        }
    }
}

impl AppConfig {
    pub fn load(paths: &AppPaths) -> Result<Self> {
        if !paths.config_file.exists() {
            return Ok(Self::default());
        }
        let raw = fs::read_to_string(&paths.config_file)
            .with_context(|| format!("Failed to read {}", paths.config_file.display()))?;
        let parsed: Self = toml::from_str(&raw)
            .with_context(|| format!("Failed to parse {}", paths.config_file.display()))?;
        Ok(parsed)
    }

    pub fn save(&self, paths: &AppPaths) -> Result<()> {
        let serialized = toml::to_string_pretty(self)?;
        write_atomic(&paths.config_file, &serialized)
    }

    pub fn record_recent_project(&mut self, dir: &Path) {
        let normalized = dir.to_path_buf();
        self.recent_projects.retain(|p| p != &normalized);
        self.recent_projects.insert(0, normalized);
        self.recent_projects.truncate(20);
    }

    pub fn remember_project_harness(
        &mut self,
        dir: &Path,
        harness_id: &str,
        preset_name: &str,
        extra_args: Vec<String>,
    ) {
        let key = normalize_project_key(dir);
        self.project_memory.insert(
            key,
            ProjectHarnessMemory {
                harness_id: harness_id.to_string(),
                preset_name: preset_name.to_string(),
                extra_args,
            },
        );
    }

    pub fn get_project_harness(&self, dir: &Path) -> Option<&ProjectHarnessMemory> {
        let key = normalize_project_key(dir);
        self.project_memory.get(&key)
    }
}

pub fn normalize_project_key(dir: &Path) -> String {
    let s = dir.to_string_lossy().replace('\\', "/");
    s.trim_end_matches('/').to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn test_config_atomic_roundtrip() {
        let tmp = tempdir().unwrap();
        let paths = AppPaths::from_root(tmp.path().to_path_buf());
        paths.ensure_dirs().unwrap();

        let mut cfg = AppConfig {
            onboarding_complete: true,
            parent_folders: vec![PathBuf::from("C:/dev/Projects")],
            default_harness: Some("opencode".to_string()),
            ..Default::default()
        };
        cfg.remember_project_harness(
            Path::new("C:/dev/Projects/demo"),
            "agy",
            "Plan Mode",
            vec!["--mode".to_string(), "plan".to_string()],
        );
        cfg.save(&paths).unwrap();

        let loaded = AppConfig::load(&paths).unwrap();
        assert_eq!(loaded, cfg);
        assert!(!paths.config_dir.join(".config.toml.tmp").exists());
    }
}
