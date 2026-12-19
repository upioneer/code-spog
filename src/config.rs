use crate::theme::{CustomThemeDef, MuxTokenOverrides};
use crate::workspace::{LayoutRecipe, SplitDirection};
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
pub enum LandingScreen {
    #[default]
    Launcher,
    Workspace,
    Setup,
    Workspaces,
    Settings,
}

impl LandingScreen {
    pub fn all() -> &'static [LandingScreen] {
        &[
            Self::Launcher,
            Self::Workspace,
            Self::Setup,
            Self::Workspaces,
            Self::Settings,
        ]
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Launcher => "Launcher",
            Self::Workspace => "Workspace (Last/Default)",
            Self::Setup => "Setup (Onboarding)",
            Self::Workspaces => "Workspaces Picker",
            Self::Settings => "Settings",
        }
    }

    pub fn next(self) -> Self {
        let all = Self::all();
        let idx = all.iter().position(|x| *x == self).unwrap_or(0);
        all[(idx + 1) % all.len()]
    }

    pub fn prev(self) -> Self {
        let all = Self::all();
        let idx = all.iter().position(|x| *x == self).unwrap_or(0);
        all[(idx + all.len() - 1) % all.len()]
    }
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
pub struct Pane2Memory {
    pub project_dir: Option<PathBuf>,
    pub harness_id: Option<String>,
    pub preset_name: String,
    pub extra_args: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(default)]
pub struct ProjectHarnessMemory {
    pub harness_id: String,
    pub preset_name: String,
    pub extra_args: Vec<String>,
    pub recipe: LayoutRecipe,
    pub split_ratio: Option<u16>,
    pub split_direction: SplitDirection,
    pub pane2: Option<Pane2Memory>,
    pub launched_harnesses: Vec<String>,
}

pub const DEFAULT_MAX_COCKPIT_RECENTS: usize = 5;
pub const MAX_STORED_RECENTS: usize = 20;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct AppConfig {
    pub onboarding_complete: bool,
    pub parent_folders: Vec<PathBuf>,
    pub pinned_paths: Vec<PathBuf>,
    pub recent_projects: Vec<PathBuf>,
    pub max_cockpit_recents: usize,
    pub default_harness: Option<String>,
    pub last_used_harness: Option<String>,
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
    #[serde(default)]
    pub landing_screen: LandingScreen,
    pub reviewed_guide_topics: Vec<String>,
    pub project_memory: HashMap<String, ProjectHarnessMemory>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            onboarding_complete: false,
            parent_folders: Vec::new(),
            pinned_paths: Vec::new(),
            recent_projects: Vec::new(),
            max_cockpit_recents: DEFAULT_MAX_COCKPIT_RECENTS,
            default_harness: None,
            last_used_harness: None,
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
            landing_screen: LandingScreen::Launcher,
            reviewed_guide_topics: Vec::new(),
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
        let key = normalize_project_key(dir);
        let normalized = dir.to_path_buf();
        self.recent_projects
            .retain(|p| !normalize_project_key(p).eq_ignore_ascii_case(&key));
        self.recent_projects.insert(0, normalized);
        self.recent_projects.truncate(MAX_STORED_RECENTS);
    }

    /// Removes `dir` from `recent_projects` without touching files on disk.
    pub fn remove_recent_project(&mut self, dir: &Path) -> bool {
        let key = normalize_project_key(dir);
        let before = self.recent_projects.len();
        self.recent_projects
            .retain(|p| !normalize_project_key(p).eq_ignore_ascii_case(&key));
        self.recent_projects.len() < before
    }

    /// Clears all entries from `recent_projects` and returns the removed count.
    pub fn clear_recent_projects(&mut self) -> usize {
        let count = self.recent_projects.len();
        self.recent_projects.clear();
        count
    }

    pub fn add_parent_folder(&mut self, dir: &Path) -> bool {
        let key = normalize_project_key(dir);
        if self
            .parent_folders
            .iter()
            .any(|p| normalize_project_key(p).eq_ignore_ascii_case(&key))
        {
            return false;
        }
        self.parent_folders.push(dir.to_path_buf());
        true
    }

    pub fn add_pinned_path(&mut self, dir: &Path) -> bool {
        let key = normalize_project_key(dir);
        if self
            .pinned_paths
            .iter()
            .any(|p| normalize_project_key(p).eq_ignore_ascii_case(&key))
        {
            return false;
        }
        self.pinned_paths.push(dir.to_path_buf());
        true
    }

    /// Toggles `dir` in `pinned_paths`. Returns `true` if now pinned, `false` if unpinned.
    pub fn toggle_pinned_path(&mut self, dir: &Path) -> bool {
        let key = normalize_project_key(dir);
        let before = self.pinned_paths.len();
        self.pinned_paths
            .retain(|p| !normalize_project_key(p).eq_ignore_ascii_case(&key));
        if self.pinned_paths.len() < before {
            false
        } else {
            self.pinned_paths.push(dir.to_path_buf());
            true
        }
    }

    pub fn is_guide_topic_reviewed(&self, topic_id: &str) -> bool {
        self.reviewed_guide_topics
            .iter()
            .any(|id| id.eq_ignore_ascii_case(topic_id))
    }

    pub fn mark_guide_topic_reviewed(&mut self, topic_id: &str) -> bool {
        if self.is_guide_topic_reviewed(topic_id) {
            return false;
        }
        self.reviewed_guide_topics.push(topic_id.to_string());
        true
    }

    pub fn toggle_guide_topic_reviewed(&mut self, topic_id: &str) -> bool {
        let before = self.reviewed_guide_topics.len();
        self.reviewed_guide_topics
            .retain(|id| !id.eq_ignore_ascii_case(topic_id));
        if self.reviewed_guide_topics.len() < before {
            false
        } else {
            self.reviewed_guide_topics.push(topic_id.to_string());
            true
        }
    }

    /// Removes missing directories from `0 => parent_folders`, `1 => pinned_paths`, `2 => recent_projects`.
    pub fn prune_missing_in_section(&mut self, section: usize) -> usize {
        let list = match section {
            0 => &mut self.parent_folders,
            1 => &mut self.pinned_paths,
            _ => &mut self.recent_projects,
        };
        let before = list.len();
        list.retain(|p| p.is_dir());
        before.saturating_sub(list.len())
    }

    pub fn remember_project_harness(
        &mut self,
        dir: &Path,
        harness_id: &str,
        preset_name: &str,
        extra_args: Vec<String>,
    ) {
        let key = normalize_project_key(dir);
        let entry = self.project_memory.entry(key).or_default();
        entry.harness_id = harness_id.to_string();
        entry.preset_name = preset_name.to_string();
        entry.extra_args = extra_args;
    }

    pub fn remember_project_cockpit_config(
        &mut self,
        dir: &Path,
        mut memory: ProjectHarnessMemory,
    ) {
        let key = normalize_project_key(dir);
        if memory.launched_harnesses.is_empty() {
            if let Some(existing) = self.project_memory.get(&key) {
                memory.launched_harnesses = existing.launched_harnesses.clone();
            }
        }
        self.project_memory.insert(key, memory);
    }

    pub fn record_harness_launch(&mut self, dir: &Path, harness_id: &str) {
        let key = normalize_project_key(dir);
        let entry = self.project_memory.entry(key).or_default();
        if !entry
            .launched_harnesses
            .iter()
            .any(|id| id.eq_ignore_ascii_case(harness_id))
        {
            entry.launched_harnesses.push(harness_id.to_string());
        }
    }

    pub fn has_launched_harness_in_project(&self, dir: &Path, harness_id: &str) -> bool {
        let key = normalize_project_key(dir);
        self.project_memory.get(&key).is_some_and(|m| {
            m.launched_harnesses
                .iter()
                .any(|id| id.eq_ignore_ascii_case(harness_id))
        })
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

    #[test]
    fn test_wd_helpers_dedup_pin_toggle_and_prune() {
        let tmp = tempdir().unwrap();
        let real_a = tmp.path().join("alpha");
        let real_b = tmp.path().join("beta");
        let missing_a = tmp.path().join("ghost");
        fs::create_dir_all(&real_a).unwrap();
        fs::create_dir_all(&real_b).unwrap();

        let mut cfg = AppConfig::default();
        assert!(cfg.add_parent_folder(tmp.path()));
        assert!(!cfg.add_parent_folder(tmp.path()));
        assert_eq!(cfg.parent_folders.len(), 1);

        assert!(cfg.toggle_pinned_path(&real_a));
        assert!(cfg.add_pinned_path(&missing_a));
        assert!(!cfg.add_pinned_path(&real_a));
        assert_eq!(cfg.pinned_paths.len(), 2);

        assert!(!cfg.toggle_pinned_path(&real_a));
        assert_eq!(cfg.pinned_paths.len(), 1);

        cfg.record_recent_project(&real_b);
        cfg.record_recent_project(&missing_a);
        cfg.record_recent_project(&PathBuf::from(format!("{}/", real_b.display())));
        assert_eq!(cfg.recent_projects.len(), 2);

        assert_eq!(cfg.prune_missing_in_section(1), 1);
        assert!(cfg.pinned_paths.is_empty());
        assert_eq!(cfg.prune_missing_in_section(2), 1);
        assert_eq!(cfg.recent_projects.len(), 1);
    }
}
