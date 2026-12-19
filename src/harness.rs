use crate::config::{write_atomic, AppConfig, AppPaths};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ArgumentPreset {
    pub name: String,
    pub args: Vec<String>,
    #[serde(default)]
    pub description: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum FlagKind {
    Bool,
    Value,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FlagOption {
    pub flag: String,
    pub label: String,
    pub kind: FlagKind,
    #[serde(default)]
    pub default_value: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct HarnessDef {
    pub id: String,
    pub display_name: String,
    pub cmd: String,
    #[serde(default)]
    pub paste_template: String,
    #[serde(default)]
    pub is_shell: bool,
    #[serde(default)]
    pub recommended_presets: Vec<ArgumentPreset>,
    #[serde(default)]
    pub saved_presets: Vec<ArgumentPreset>,
    #[serde(default)]
    pub flag_schema: Vec<FlagOption>,
}

impl HarnessDef {
    pub fn all_presets(&self) -> Vec<&ArgumentPreset> {
        let mut out: Vec<&ArgumentPreset> = self.recommended_presets.iter().collect();
        out.extend(self.saved_presets.iter());
        out
    }

    pub fn resolve_preset_args(&self, preset_name: &str) -> Vec<String> {
        self.all_presets()
            .into_iter()
            .find(|p| p.name.eq_ignore_ascii_case(preset_name))
            .map(|p| p.args.clone())
            .unwrap_or_default()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct HarnessRegistry {
    pub harnesses: Vec<HarnessDef>,
}

impl Default for HarnessRegistry {
    fn default() -> Self {
        Self {
            harnesses: curated_harnesses(),
        }
    }
}

impl HarnessRegistry {
    pub fn load_or_create(paths: &AppPaths) -> Result<Self> {
        if paths.harnesses_file.exists() {
            let raw = fs::read_to_string(&paths.harnesses_file)
                .with_context(|| format!("Failed to read {}", paths.harnesses_file.display()))?;
            let mut parsed: Self = toml::from_str(&raw)
                .with_context(|| format!("Failed to parse {}", paths.harnesses_file.display()))?;
            if parsed.merge_curated_schemas() {
                let _ = parsed.save(paths);
            }
            return Ok(parsed);
        }
        let defaults = Self::default();
        defaults.save(paths)?;
        Ok(defaults)
    }

    pub fn save(&self, paths: &AppPaths) -> Result<()> {
        let raw = toml::to_string_pretty(self)?;
        write_atomic(&paths.harnesses_file, &raw)
    }

    pub fn find(&self, id: &str) -> Option<&HarnessDef> {
        self.harnesses
            .iter()
            .find(|h| h.id.eq_ignore_ascii_case(id))
    }

    pub fn find_mut(&mut self, id: &str) -> Option<&mut HarnessDef> {
        self.harnesses
            .iter_mut()
            .find(|h| h.id.eq_ignore_ascii_case(id))
    }

    /// Merges newly curated `flag_schema` options into an existing `harnesses.toml`
    /// without overwriting any user `saved_presets`.
    pub fn merge_curated_schemas(&mut self) -> bool {
        let mut changed = false;
        for curated in curated_harnesses() {
            if let Some(existing) = self.find_mut(&curated.id) {
                if existing.id.eq_ignore_ascii_case("agy")
                    && existing.display_name == "Antigravity (agy)"
                {
                    existing.display_name = curated.display_name.clone();
                    changed = true;
                }
                for preset in curated.recommended_presets {
                    if !existing
                        .recommended_presets
                        .iter()
                        .any(|p| p.name.eq_ignore_ascii_case(&preset.name))
                    {
                        existing.recommended_presets.push(preset);
                        changed = true;
                    }
                }
                for opt in curated.flag_schema {
                    if !existing.flag_schema.iter().any(|f| f.flag == opt.flag) {
                        existing.flag_schema.push(opt);
                        changed = true;
                    }
                }
            }
        }
        changed
    }

    pub fn upsert_saved_preset(&mut self, harness_id: &str, preset: ArgumentPreset) -> bool {
        let Some(def) = self.find_mut(harness_id) else {
            return false;
        };
        if let Some(slot) = def
            .saved_presets
            .iter_mut()
            .find(|p| p.name.eq_ignore_ascii_case(&preset.name))
        {
            *slot = preset;
        } else {
            def.saved_presets.push(preset);
        }
        true
    }

    pub fn delete_saved_preset(&mut self, harness_id: &str, preset_name: &str) -> bool {
        let Some(def) = self.find_mut(harness_id) else {
            return false;
        };
        let before = def.saved_presets.len();
        def.saved_presets
            .retain(|p| !p.name.eq_ignore_ascii_case(preset_name));
        def.saved_presets.len() != before
    }
}

/// Curated registry informed by `--help` probing of local CLI harnesses.
pub fn curated_harnesses() -> Vec<HarnessDef> {
    vec![
        HarnessDef {
            id: "opencode".to_string(),
            display_name: "OpenCode".to_string(),
            cmd: "opencode".to_string(),
            paste_template: "@{path}".to_string(),
            is_shell: false,
            recommended_presets: vec![
                ArgumentPreset {
                    name: "Default".to_string(),
                    args: vec![],
                    description: "Launch interactive OpenCode TUI".to_string(),
                },
                ArgumentPreset {
                    name: "Resume Last".to_string(),
                    args: vec!["--continue".to_string()],
                    description: "Continue the last session".to_string(),
                },
                ArgumentPreset {
                    name: "Auto Approve".to_string(),
                    args: vec!["--auto".to_string()],
                    description: "Auto approve non denied permissions".to_string(),
                },
                ArgumentPreset {
                    name: "Mini Mode".to_string(),
                    args: vec!["--mini".to_string()],
                    description: "Start minimal interactive interface".to_string(),
                },
            ],
            saved_presets: vec![],
            flag_schema: vec![
                FlagOption {
                    flag: "--continue".to_string(),
                    label: "Continue last session".to_string(),
                    kind: FlagKind::Bool,
                    default_value: None,
                },
                FlagOption {
                    flag: "--auto".to_string(),
                    label: "Auto approve".to_string(),
                    kind: FlagKind::Bool,
                    default_value: None,
                },
                FlagOption {
                    flag: "--mini".to_string(),
                    label: "Minimal interface".to_string(),
                    kind: FlagKind::Bool,
                    default_value: None,
                },
                FlagOption {
                    flag: "--fork".to_string(),
                    label: "Fork session on continue".to_string(),
                    kind: FlagKind::Bool,
                    default_value: None,
                },
                FlagOption {
                    flag: "--model".to_string(),
                    label: "Provider/Model".to_string(),
                    kind: FlagKind::Value,
                    default_value: None,
                },
                FlagOption {
                    flag: "--agent".to_string(),
                    label: "Agent name".to_string(),
                    kind: FlagKind::Value,
                    default_value: None,
                },
            ],
        },
        HarnessDef {
            id: "agy".to_string(),
            display_name: "Antigravity".to_string(),
            cmd: "agy".to_string(),
            paste_template: "@{path}".to_string(),
            is_shell: false,
            recommended_presets: vec![
                ArgumentPreset {
                    name: "Default".to_string(),
                    args: vec![],
                    description: "Launch interactive agy session".to_string(),
                },
                ArgumentPreset {
                    name: "Resume Last".to_string(),
                    args: vec!["--continue".to_string()],
                    description: "Resume last conversation for this WD (starts fresh if none)"
                        .to_string(),
                },
                ArgumentPreset {
                    name: "Plan Mode".to_string(),
                    args: vec!["--mode".to_string(), "plan".to_string()],
                    description: "Start in planning execution mode".to_string(),
                },
                ArgumentPreset {
                    name: "Auto Mode".to_string(),
                    args: vec!["--mode".to_string(), "auto".to_string()],
                    description: "Start in auto execution mode".to_string(),
                },
                ArgumentPreset {
                    name: "Skip Permissions".to_string(),
                    args: vec!["--dangerously-skip-permissions".to_string()],
                    description: "Auto approve all tool permission requests".to_string(),
                },
            ],
            saved_presets: vec![],
            flag_schema: vec![
                FlagOption {
                    flag: "--continue".to_string(),
                    label: "Continue most recent (-c)".to_string(),
                    kind: FlagKind::Bool,
                    default_value: None,
                },
                FlagOption {
                    flag: "--dangerously-skip-permissions".to_string(),
                    label: "Skip all permission prompts".to_string(),
                    kind: FlagKind::Bool,
                    default_value: None,
                },
                FlagOption {
                    flag: "--mode".to_string(),
                    label: "Execution mode (plan|auto|accept-edits)".to_string(),
                    kind: FlagKind::Value,
                    default_value: Some("plan".to_string()),
                },
                FlagOption {
                    flag: "--model".to_string(),
                    label: "Model".to_string(),
                    kind: FlagKind::Value,
                    default_value: None,
                },
                FlagOption {
                    flag: "--effort".to_string(),
                    label: "Reasoning effort (low|medium|high|xhigh|max)".to_string(),
                    kind: FlagKind::Value,
                    default_value: Some("high".to_string()),
                },
                FlagOption {
                    flag: "--sandbox".to_string(),
                    label: "Run with terminal sandbox".to_string(),
                    kind: FlagKind::Bool,
                    default_value: None,
                },
            ],
        },
        HarnessDef {
            id: "muse".to_string(),
            display_name: "Muse".to_string(),
            cmd: "muse".to_string(),
            paste_template: "\"{path}\"".to_string(),
            is_shell: false,
            recommended_presets: vec![
                ArgumentPreset {
                    name: "Default".to_string(),
                    args: vec![],
                    description: "Launch interactive Muse TUI".to_string(),
                },
                ArgumentPreset {
                    name: "YOLO".to_string(),
                    args: vec!["--yolo".to_string()],
                    description: "Disable approval & sandbox, trust workspace (this run)"
                        .to_string(),
                },
                ArgumentPreset {
                    name: "Resume Last".to_string(),
                    args: vec!["resume".to_string(), "--last".to_string()],
                    description: "Resume the previous Muse session".to_string(),
                },
                ArgumentPreset {
                    name: "Resume Last (YOLO)".to_string(),
                    args: vec![
                        "resume".to_string(),
                        "--last".to_string(),
                        "--yolo".to_string(),
                    ],
                    description: "Resume the previous Muse session with --yolo".to_string(),
                },
                ArgumentPreset {
                    name: "High Effort".to_string(),
                    args: vec!["--reasoning-effort".to_string(), "high".to_string()],
                    description: "Run with high reasoning effort".to_string(),
                },
                ArgumentPreset {
                    name: "Max Effort".to_string(),
                    args: vec!["--reasoning-effort".to_string(), "max".to_string()],
                    description: "Run with max reasoning effort".to_string(),
                },
            ],
            saved_presets: vec![],
            flag_schema: vec![
                FlagOption {
                    flag: "resume --last".to_string(),
                    label: "Resume previous session".to_string(),
                    kind: FlagKind::Bool,
                    default_value: None,
                },
                FlagOption {
                    flag: "--yolo".to_string(),
                    label: "Disable approval & sandbox, trust workspace".to_string(),
                    kind: FlagKind::Bool,
                    default_value: None,
                },
                FlagOption {
                    flag: "--model".to_string(),
                    label: "Model ID".to_string(),
                    kind: FlagKind::Value,
                    default_value: None,
                },
                FlagOption {
                    flag: "--reasoning-effort".to_string(),
                    label: "Reasoning effort".to_string(),
                    kind: FlagKind::Value,
                    default_value: Some("high".to_string()),
                },
            ],
        },
        HarnessDef {
            id: "gemini".to_string(),
            display_name: "Gemini CLI".to_string(),
            cmd: "gemini".to_string(),
            paste_template: "@{path}".to_string(),
            is_shell: false,
            recommended_presets: vec![
                ArgumentPreset {
                    name: "Default".to_string(),
                    args: vec![],
                    description: "Launch interactive Gemini CLI".to_string(),
                },
                ArgumentPreset {
                    name: "Resume Last".to_string(),
                    args: vec!["--resume".to_string(), "latest".to_string()],
                    description: "Resume latest Gemini session".to_string(),
                },
                ArgumentPreset {
                    name: "Plan Mode".to_string(),
                    args: vec!["--approval-mode".to_string(), "plan".to_string()],
                    description: "Read only plan approval mode".to_string(),
                },
                ArgumentPreset {
                    name: "Auto Edit".to_string(),
                    args: vec!["--approval-mode".to_string(), "auto_edit".to_string()],
                    description: "Auto approve edit tools".to_string(),
                },
                ArgumentPreset {
                    name: "YOLO".to_string(),
                    args: vec!["--yolo".to_string()],
                    description: "Auto approve all actions".to_string(),
                },
            ],
            saved_presets: vec![],
            flag_schema: vec![
                FlagOption {
                    flag: "--resume".to_string(),
                    label: "Resume session (latest|index)".to_string(),
                    kind: FlagKind::Value,
                    default_value: Some("latest".to_string()),
                },
                FlagOption {
                    flag: "--yolo".to_string(),
                    label: "Auto approve all (-y)".to_string(),
                    kind: FlagKind::Bool,
                    default_value: None,
                },
                FlagOption {
                    flag: "--approval-mode".to_string(),
                    label: "Approval mode (default|auto_edit|yolo|plan)".to_string(),
                    kind: FlagKind::Value,
                    default_value: Some("plan".to_string()),
                },
                FlagOption {
                    flag: "--model".to_string(),
                    label: "Model".to_string(),
                    kind: FlagKind::Value,
                    default_value: None,
                },
                FlagOption {
                    flag: "--sandbox".to_string(),
                    label: "Run in sandbox".to_string(),
                    kind: FlagKind::Bool,
                    default_value: None,
                },
            ],
        },
        HarnessDef {
            id: "claude".to_string(),
            display_name: "Claude Code".to_string(),
            cmd: "claude".to_string(),
            paste_template: "@{path}".to_string(),
            is_shell: false,
            recommended_presets: vec![
                ArgumentPreset {
                    name: "Default".to_string(),
                    args: vec![],
                    description: "Launch Claude Code".to_string(),
                },
                ArgumentPreset {
                    name: "Resume Last".to_string(),
                    args: vec!["--continue".to_string()],
                    description: "Continue most recent session".to_string(),
                },
                ArgumentPreset {
                    name: "Plan Mode".to_string(),
                    args: vec!["--permission-mode".to_string(), "plan".to_string()],
                    description: "Start in plan permission mode".to_string(),
                },
            ],
            saved_presets: vec![],
            flag_schema: vec![
                FlagOption {
                    flag: "--continue".to_string(),
                    label: "Continue most recent (-c)".to_string(),
                    kind: FlagKind::Bool,
                    default_value: None,
                },
                FlagOption {
                    flag: "--dangerously-skip-permissions".to_string(),
                    label: "Skip permission prompts".to_string(),
                    kind: FlagKind::Bool,
                    default_value: None,
                },
                FlagOption {
                    flag: "--permission-mode".to_string(),
                    label: "Permission mode".to_string(),
                    kind: FlagKind::Value,
                    default_value: Some("plan".to_string()),
                },
                FlagOption {
                    flag: "--model".to_string(),
                    label: "Model".to_string(),
                    kind: FlagKind::Value,
                    default_value: None,
                },
            ],
        },
        HarnessDef {
            id: "codex".to_string(),
            display_name: "OpenAI Codex".to_string(),
            cmd: "codex".to_string(),
            paste_template: "@{path}".to_string(),
            is_shell: false,
            recommended_presets: vec![
                ArgumentPreset {
                    name: "Default".to_string(),
                    args: vec![],
                    description: "Launch Codex CLI".to_string(),
                },
                ArgumentPreset {
                    name: "Resume Last".to_string(),
                    args: vec!["resume".to_string(), "--last".to_string()],
                    description: "Resume most recent session".to_string(),
                },
            ],
            saved_presets: vec![],
            flag_schema: vec![
                FlagOption {
                    flag: "resume --last".to_string(),
                    label: "Resume last session".to_string(),
                    kind: FlagKind::Bool,
                    default_value: None,
                },
                FlagOption {
                    flag: "--model".to_string(),
                    label: "Model".to_string(),
                    kind: FlagKind::Value,
                    default_value: None,
                },
            ],
        },
        HarnessDef {
            id: "pwsh".to_string(),
            display_name: "PowerShell".to_string(),
            cmd: "pwsh".to_string(),
            paste_template: "\"{path}\"".to_string(),
            is_shell: true,
            recommended_presets: vec![ArgumentPreset {
                name: "Default".to_string(),
                args: vec!["-NoLogo".to_string()],
                description: "PowerShell 7 interactive shell".to_string(),
            }],
            saved_presets: vec![],
            flag_schema: vec![],
        },
        HarnessDef {
            id: "cmd".to_string(),
            display_name: "Command Prompt".to_string(),
            cmd: "cmd".to_string(),
            paste_template: "\"{path}\"".to_string(),
            is_shell: true,
            recommended_presets: vec![ArgumentPreset {
                name: "Default".to_string(),
                args: vec![],
                description: "Windows Command Prompt".to_string(),
            }],
            saved_presets: vec![],
            flag_schema: vec![],
        },
        HarnessDef {
            id: "bash".to_string(),
            display_name: "Bash Shell".to_string(),
            cmd: "bash".to_string(),
            paste_template: "\"{path}\"".to_string(),
            is_shell: true,
            recommended_presets: vec![ArgumentPreset {
                name: "Default".to_string(),
                args: vec![],
                description: "POSIX Bash shell".to_string(),
            }],
            saved_presets: vec![],
            flag_schema: vec![],
        },
    ]
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedCommand {
    pub program: PathBuf,
    pub prefix_args: Vec<String>,
    pub resolved_path: PathBuf,
}

#[derive(Debug, Clone)]
pub struct InstalledHarness {
    pub def: HarnessDef,
    pub resolved: ResolvedCommand,
}

/// Resolves an executable or Windows shim (`.exe`, `.cmd`, `.bat`, `.ps1`) on `PATH`.
pub fn resolve_executable(cmd: &str) -> Option<ResolvedCommand> {
    let path_var = env::var_os("PATH").unwrap_or_default();
    let search_dirs: Vec<PathBuf> = env::split_paths(&path_var).collect();
    resolve_executable_in_dirs(cmd, &search_dirs)
}

pub fn resolve_executable_in_dirs(cmd: &str, search_dirs: &[PathBuf]) -> Option<ResolvedCommand> {
    let candidate = Path::new(cmd);
    if candidate.is_absolute() || cmd.contains('/') || cmd.contains('\\') {
        if candidate.is_file() {
            return Some(wrap_resolved_path(candidate.to_path_buf(), search_dirs));
        }
        return None;
    }

    #[cfg(windows)]
    {
        // Prefer native `.exe`, then `.cmd`/`.bat`, then `.ps1` shims.
        let has_ext = candidate.extension().is_some();
        let exts: &[&str] = if has_ext {
            &[""]
        } else {
            &[".exe", ".cmd", ".bat", ".ps1", ""]
        };

        for ext in exts {
            let file_name = if ext.is_empty() {
                cmd.to_string()
            } else {
                format!("{}{}", cmd, ext)
            };
            for dir in search_dirs {
                let full = dir.join(&file_name);
                if full.is_file() {
                    return Some(wrap_resolved_path(full, search_dirs));
                }
            }
        }
        None
    }

    #[cfg(not(windows))]
    {
        for dir in search_dirs {
            let full = dir.join(cmd);
            if full.is_file() && is_executable_unix(&full) {
                return Some(wrap_resolved_path(full, search_dirs));
            }
        }
        None
    }
}

#[cfg(not(windows))]
fn is_executable_unix(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    fs::metadata(path)
        .map(|m| m.permissions().mode() & 0o111 != 0)
        .unwrap_or(false)
}

fn wrap_resolved_path(path: PathBuf, search_dirs: &[PathBuf]) -> ResolvedCommand {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .unwrap_or_default();

    match ext.as_str() {
        "cmd" | "bat" => ResolvedCommand {
            program: PathBuf::from("cmd.exe"),
            prefix_args: vec!["/C".to_string(), path.to_string_lossy().to_string()],
            resolved_path: path,
        },
        "ps1" => {
            let shell = find_simple_in_dirs("pwsh.exe", search_dirs)
                .or_else(|| find_simple_in_dirs("pwsh", search_dirs))
                .unwrap_or_else(|| PathBuf::from("powershell.exe"));
            ResolvedCommand {
                program: shell,
                prefix_args: vec![
                    "-NoLogo".to_string(),
                    "-NoProfile".to_string(),
                    "-ExecutionPolicy".to_string(),
                    "Bypass".to_string(),
                    "-File".to_string(),
                    path.to_string_lossy().to_string(),
                ],
                resolved_path: path,
            }
        }
        _ => ResolvedCommand {
            program: path.clone(),
            prefix_args: Vec::new(),
            resolved_path: path,
        },
    }
}

fn find_simple_in_dirs(name: &str, search_dirs: &[PathBuf]) -> Option<PathBuf> {
    for dir in search_dirs {
        let p = dir.join(name);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

/// Tier 1 gate: returns only harnesses whose executable resolves on this host.
pub fn probe_installed_harnesses(registry: &HarnessRegistry) -> Vec<InstalledHarness> {
    let mut installed = Vec::new();
    let mut seen_ids = HashSet::new();
    for def in &registry.harnesses {
        if seen_ids.contains(&def.id) {
            continue;
        }
        if let Some(resolved) = resolve_executable(&def.cmd) {
            seen_ids.insert(def.id.clone());
            installed.push(InstalledHarness {
                def: def.clone(),
                resolved,
            });
        }
    }
    installed
}

fn latest_path_mtime(path: &Path) -> Option<SystemTime> {
    let meta = fs::metadata(path).ok()?;
    let mut best = meta.modified().ok();
    if meta.is_dir() {
        if let Ok(entries) = fs::read_dir(path) {
            for entry in entries.take(64).flatten() {
                if let Ok(em) = entry.metadata() {
                    if let Ok(t) = em.modified() {
                        best = Some(match best {
                            Some(cur) if cur >= t => cur,
                            _ => t,
                        });
                    }
                }
            }
        }
    }
    best
}

fn harness_mru_candidates(
    id: &str,
    home_dir: Option<&Path>,
    appdata_dir: Option<&Path>,
    local_appdata_dir: Option<&Path>,
) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    match id.to_ascii_lowercase().as_str() {
        "agy" => {
            if let Some(h) = home_dir {
                paths.push(h.join(".gemini").join("antigravity-cli"));
                paths.push(h.join(".gemini").join("antigravity-cli").join("brain"));
                paths.push(h.join(".gemini").join("antigravity"));
            }
        }
        "claude" => {
            if let Some(h) = home_dir {
                paths.push(h.join(".claude").join("history.jsonl"));
                paths.push(h.join(".claude").join("projects"));
                paths.push(h.join(".claude.json"));
            }
        }
        "codex" => {
            if let Some(h) = home_dir {
                paths.push(h.join(".codex").join("history.jsonl"));
                paths.push(h.join(".codex").join("sessions"));
                paths.push(h.join(".codex").join("config.toml"));
            }
        }
        "gemini" => {
            if let Some(h) = home_dir {
                paths.push(h.join(".gemini").join("tmp"));
                paths.push(h.join(".gemini").join("settings.json"));
            }
        }
        "opencode" => {
            if let Some(h) = home_dir {
                paths.push(h.join(".local").join("share").join("opencode"));
                paths.push(h.join(".config").join("opencode"));
            }
            if let Some(a) = appdata_dir {
                paths.push(a.join("opencode"));
            }
            if let Some(la) = local_appdata_dir {
                paths.push(la.join("opencode"));
            }
        }
        "muse" => {
            if let Some(h) = home_dir {
                paths.push(h.join(".muse"));
                paths.push(h.join(".config").join("muse"));
            }
            if let Some(a) = appdata_dir {
                paths.push(a.join("muse"));
            }
            if let Some(la) = local_appdata_dir {
                paths.push(la.join("muse"));
            }
        }
        _ => {}
    }
    paths
}

/// Programmatically detects the most recently used installed non-shell harness
/// from read-only metadata timestamps in known CLI state directories.
pub fn detect_most_recently_used_harness_in<'a>(
    installed: &'a [InstalledHarness],
    home_dir: Option<&Path>,
    appdata_dir: Option<&Path>,
    local_appdata_dir: Option<&Path>,
) -> Option<&'a InstalledHarness> {
    let mut best: Option<(SystemTime, (String, String), &'a InstalledHarness)> = None;
    for h in installed.iter().filter(|item| !item.def.is_shell) {
        let mut newest_for_harness: Option<SystemTime> = None;
        for candidate in harness_mru_candidates(&h.def.id, home_dir, appdata_dir, local_appdata_dir)
        {
            if let Some(t) = latest_path_mtime(&candidate) {
                newest_for_harness = Some(match newest_for_harness {
                    Some(cur) if cur >= t => cur,
                    _ => t,
                });
            }
        }
        if let Some(t) = newest_for_harness {
            let sort_key = (
                h.def.display_name.to_ascii_lowercase(),
                h.def.id.to_ascii_lowercase(),
            );
            let replace = match &best {
                None => true,
                Some((best_t, best_key, _)) => {
                    t > *best_t || (t == *best_t && sort_key < *best_key)
                }
            };
            if replace {
                best = Some((t, sort_key, h));
            }
        }
    }
    best.map(|(_, _, h)| h)
}

pub fn default_agy_brain_dir() -> Option<PathBuf> {
    directories::BaseDirs::new().map(|b| {
        b.home_dir()
            .join(".gemini")
            .join("antigravity-cli")
            .join("brain")
    })
}

fn normalize_dir_for_match(raw: &str) -> String {
    let s = raw
        .trim()
        .trim_matches('"')
        .trim_matches('\'')
        .replace("%20", " ")
        .replace("%3A", ":")
        .replace("%3a", ":");
    let s = s
        .strip_prefix("file:///")
        .or_else(|| s.strip_prefix("file://"))
        .unwrap_or(&s)
        .replace('\\', "/");
    let s = s.trim_end_matches('/');
    // Handle Unix-style "/C:/path" from file:/// URIs on Windows.
    let bytes = s.as_bytes();
    let s = if bytes.len() >= 3
        && bytes[0] == b'/'
        && bytes[1].is_ascii_alphabetic()
        && bytes[2] == b':'
    {
        &s[1..]
    } else {
        s
    };
    s.to_ascii_lowercase()
}

fn read_head_text(path: &Path, max_bytes: usize) -> Option<String> {
    use std::io::Read;
    let mut file = fs::File::open(path).ok()?;
    let mut buf = vec![0u8; max_bytes];
    let n = file.read(&mut buf).ok()?;
    buf.truncate(n);
    Some(String::from_utf8_lossy(&buf).into_owned())
}

fn text_declares_workspace(content: &str, target_norm: &str) -> bool {
    // Check explicit workspace header lines from agy transcripts / metadata JSON.
    for line in content.lines() {
        let lower = line.to_ascii_lowercase();
        if lower.contains("workspaceuris")
            || lower.contains("active workspaces")
            || lower.contains("command working directory")
            || lower.contains("workspace_dir")
        {
            let norm_line = line
                .replace("\\\\", "/")
                .replace('\\', "/")
                .replace("%20", " ")
                .replace("%3a", ":")
                .replace("%3A", ":")
                .to_ascii_lowercase();
            // Match exact path boundary so "proj" does not match "proj-two".
            let needle_plain = target_norm;
            let needle_uri = format!("file:///{}", target_norm);
            for needle in [needle_plain, needle_uri.as_str()] {
                for (pos, _) in norm_line.match_indices(needle) {
                    let after = norm_line.as_bytes().get(pos + needle.len()).copied();
                    let ok_boundary = matches!(
                        after,
                        None | Some(b'/')
                            | Some(b'"')
                            | Some(b'\'')
                            | Some(b' ')
                            | Some(b'\n')
                            | Some(b'\r')
                            | Some(b']')
                            | Some(b'}')
                            | Some(b',')
                            | Some(b'\\')
                    );
                    if ok_boundary {
                        return true;
                    }
                }
            }
        }
    }
    // Also handle multi-line "Active Workspaces:\n- C:\dev\Projects\foo" blocks.
    let mut in_active_ws = false;
    for line in content.lines() {
        let trimmed = line.trim();
        let lower = trimmed.to_ascii_lowercase();
        if lower.contains("active workspaces") {
            in_active_ws = true;
            continue;
        }
        if in_active_ws {
            if let Some(rest) = trimmed.strip_prefix("- ") {
                if normalize_dir_for_match(rest) == target_norm {
                    return true;
                }
            } else if !trimmed.is_empty() {
                in_active_ws = false;
            }
        }
    }
    false
}

/// Finds the most recent `agy` conversation ID inside `brain_dir` whose recorded
/// workspace matches `project_dir`, preventing global `--continue` cross-WD bleed.
pub fn find_latest_agy_conversation_for_dir(
    brain_dir: &Path,
    project_dir: &Path,
) -> Option<String> {
    let target_norm = normalize_dir_for_match(&project_dir.to_string_lossy());
    if target_norm.is_empty() {
        return None;
    }
    let mut candidates: Vec<(SystemTime, String, PathBuf)> = fs::read_dir(brain_dir)
        .ok()?
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            if !p.is_dir() {
                return None;
            }
            let name = e.file_name().to_string_lossy().into_owned();
            let transcript = p
                .join(".system_generated")
                .join("logs")
                .join("transcript.jsonl");
            let meta = p.join("metadata.json");
            let mtime = fs::metadata(&transcript)
                .or_else(|_| fs::metadata(&meta))
                .or_else(|_| e.metadata())
                .ok()?
                .modified()
                .ok()?;
            Some((mtime, name, p))
        })
        .collect();
    candidates.sort_by_key(|b| std::cmp::Reverse(b.0));

    for (_, conv_id, conv_dir) in candidates.into_iter().take(60) {
        let meta = conv_dir.join("metadata.json");
        if let Some(txt) = read_head_text(&meta, 24 * 1024) {
            if text_declares_workspace(&txt, &target_norm) {
                return Some(conv_id);
            }
        }
        let transcript = conv_dir
            .join(".system_generated")
            .join("logs")
            .join("transcript.jsonl");
        if let Some(txt) = read_head_text(&transcript, 24 * 1024) {
            if text_declares_workspace(&txt, &target_norm) {
                return Some(conv_id);
            }
        }
    }
    None
}

fn strip_flag(vec: &mut Vec<String>, flag: &str) -> bool {
    let before = vec.len();
    vec.retain(|a| a != flag);
    vec.len() != before
}

fn strip_flag_with_value(vec: &mut Vec<String>, flags: &[&str], value: &str) -> bool {
    let mut removed = false;
    let mut out = Vec::with_capacity(vec.len());
    let mut i = 0;
    while i < vec.len() {
        let is_flag = flags.contains(&vec[i].as_str());
        if is_flag
            && vec
                .get(i + 1)
                .is_some_and(|v| v.eq_ignore_ascii_case(value))
        {
            removed = true;
            i += 2;
            continue;
        }
        out.push(vec[i].clone());
        i += 1;
    }
    if removed {
        *vec = out;
    }
    removed
}

/// Guards global resume flags so launching a brand-new working directory never
/// pulls in a conversation from another project.
pub fn resolve_wd_scoped_resume_args(
    harness_id: &str,
    project_dir: &Path,
    mut args: Vec<String>,
    mut extra_args: Vec<String>,
    has_prior_spog_launch: bool,
    agy_brain_dir: Option<&Path>,
) -> (Vec<String>, Vec<String>, Option<String>) {
    let label = project_dir
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("WD");
    match harness_id.to_ascii_lowercase().as_str() {
        "agy" => {
            let had_continue = strip_flag(&mut args, "--continue")
                | strip_flag(&mut args, "-c")
                | strip_flag(&mut extra_args, "--continue")
                | strip_flag(&mut extra_args, "-c");
            if !had_continue {
                return (args, extra_args, None);
            }
            if let Some(conv_id) =
                agy_brain_dir.and_then(|b| find_latest_agy_conversation_for_dir(b, project_dir))
            {
                args.push("--resume".to_string());
                args.push(conv_id);
                (
                    args,
                    extra_args,
                    Some(format!("Resumed agy conversation for '{}'", label)),
                )
            } else {
                (
                    args,
                    extra_args,
                    Some(format!(
                        "No prior agy session for '{}'; started fresh instead of global --continue",
                        label
                    )),
                )
            }
        }
        "gemini" => {
            let had_latest = strip_flag_with_value(&mut args, &["--resume", "-r"], "latest")
                | strip_flag_with_value(&mut extra_args, &["--resume", "-r"], "latest");
            if !had_latest {
                return (args, extra_args, None);
            }
            if has_prior_spog_launch {
                args.push("--resume".to_string());
                args.push("latest".to_string());
                (args, extra_args, None)
            } else {
                (
                    args,
                    extra_args,
                    Some(format!(
                        "No prior gemini session for '{}'; started fresh session",
                        label
                    )),
                )
            }
        }
        _ => (args, extra_args, None),
    }
}

/// Detects the most recently used installed non-shell harness on the current host.
pub fn detect_most_recently_used_harness(
    installed: &[InstalledHarness],
) -> Option<&InstalledHarness> {
    let home = directories::UserDirs::new()
        .map(|u| u.home_dir().to_path_buf())
        .or_else(|| env::var_os("USERPROFILE").map(PathBuf::from))
        .or_else(|| env::var_os("HOME").map(PathBuf::from));
    let appdata = env::var_os("APPDATA").map(PathBuf::from);
    let local_appdata = env::var_os("LOCALAPPDATA").map(PathBuf::from);
    detect_most_recently_used_harness_in(
        installed,
        home.as_deref(),
        appdata.as_deref(),
        local_appdata.as_deref(),
    )
}

/// Returns the alphabetically first installed harness, preferring non-shell coding harnesses.
pub fn first_alphabetical_installed_harness(
    installed: &[InstalledHarness],
) -> Option<&InstalledHarness> {
    installed
        .iter()
        .filter(|h| !h.def.is_shell)
        .min_by_key(|h| {
            (
                h.def.display_name.to_ascii_lowercase(),
                h.def.id.to_ascii_lowercase(),
            )
        })
        .or_else(|| {
            installed.iter().min_by_key(|h| {
                (
                    h.def.display_name.to_ascii_lowercase(),
                    h.def.id.to_ascii_lowercase(),
                )
            })
        })
}

/// Five-tier harness resolution waterfall:
/// 1. Installed binary gate (input `installed` slice)
/// 2. Per-project memory in `config`
/// 3. Onboarding / global default harness in `config`
/// 4. Programmatically detected MRU (`config.last_used_harness`, then `detected_mru`)
/// 5. Alphabetical fallback across installed non-shell harnesses (then shells)
pub fn resolve_default_harness_for_project_with_mru<'a>(
    project_dir: &Path,
    config: &AppConfig,
    installed: &'a [InstalledHarness],
    detected_mru: Option<&str>,
) -> Option<(&'a InstalledHarness, String, Vec<String>)> {
    if installed.is_empty() {
        return None;
    }

    // Tier 2: Per-project memory (must still pass Tier 1 installed gate).
    if let Some(mem) = config.get_project_harness(project_dir) {
        if !mem.harness_id.is_empty() {
            if let Some(h) = installed
                .iter()
                .find(|item| item.def.id.eq_ignore_ascii_case(&mem.harness_id))
            {
                let preset = if mem.preset_name.is_empty() {
                    "Default".to_string()
                } else {
                    mem.preset_name.clone()
                };
                return Some((h, preset, mem.extra_args.clone()));
            }
        }
    }

    // Tier 3: Onboarding / global default harness.
    if let Some(default_id) = &config.default_harness {
        if let Some(h) = installed
            .iter()
            .find(|item| item.def.id.eq_ignore_ascii_case(default_id))
        {
            return Some((h, "Default".to_string(), Vec::new()));
        }
    }

    // Tier 4: Programmatically detected MRU (`last_used_harness`, then `detected_mru`).
    for candidate in config
        .last_used_harness
        .as_deref()
        .into_iter()
        .chain(detected_mru)
    {
        if let Some(h) = installed
            .iter()
            .find(|item| item.def.id.eq_ignore_ascii_case(candidate))
        {
            return Some((h, "Default".to_string(), Vec::new()));
        }
    }

    // Tier 5: Alphabetical fallback across installed non-shell harnesses (or shells).
    first_alphabetical_installed_harness(installed).map(|h| (h, "Default".to_string(), Vec::new()))
}

/// Deterministic wrapper delegating to `resolve_default_harness_for_project_with_mru` with no MRU hint.
pub fn resolve_default_harness_for_project<'a>(
    project_dir: &Path,
    config: &AppConfig,
    installed: &'a [InstalledHarness],
) -> Option<(&'a InstalledHarness, String, Vec<String>)> {
    resolve_default_harness_for_project_with_mru(project_dir, config, installed, None)
}

pub fn format_paste_path(harness: Option<&HarnessDef>, path: &Path) -> String {
    let path_str = path.to_string_lossy();
    let template = harness
        .map(|h| h.paste_template.as_str())
        .filter(|t| !t.is_empty())
        .unwrap_or("\"{path}\"");
    template.replace("{path}", &path_str)
}

/// Splits a shell-style argument string into tokens while respecting single and double quotes.
pub fn split_shell_args(raw: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    let mut in_token = false;

    for ch in raw.chars() {
        match quote {
            Some(q) if ch == q => {
                quote = None;
            }
            Some(_) => {
                current.push(ch);
            }
            None if ch == '"' || ch == '\'' => {
                quote = Some(ch);
                in_token = true;
            }
            None if ch.is_whitespace() => {
                if in_token {
                    args.push(std::mem::take(&mut current));
                    in_token = false;
                }
            }
            None => {
                current.push(ch);
                in_token = true;
            }
        }
    }
    if in_token {
        args.push(current);
    }
    args
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn test_windows_shim_resolution_priority_and_wrapping() {
        let dir = tempdir().unwrap();
        let ps1 = dir.path().join("opencode.ps1");
        let cmd = dir.path().join("opencode.cmd");
        let exe = dir.path().join("agy.exe");
        let pwsh = dir.path().join("pwsh.exe");
        fs::write(&ps1, "Write-Host hi").unwrap();
        fs::write(&cmd, "@echo off").unwrap();
        fs::write(&exe, "MZ").unwrap();
        fs::write(&pwsh, "MZ").unwrap();

        let dirs = vec![dir.path().to_path_buf()];

        #[cfg(windows)]
        {
            let resolved_oc = resolve_executable_in_dirs("opencode", &dirs).unwrap();
            assert_eq!(resolved_oc.program, PathBuf::from("cmd.exe"));
            assert_eq!(resolved_oc.prefix_args[0], "/C");
            assert!(resolved_oc.resolved_path.ends_with("opencode.cmd"));

            let resolved_agy = resolve_executable_in_dirs("agy", &dirs).unwrap();
            assert_eq!(resolved_agy.program, exe);
            assert!(resolved_agy.prefix_args.is_empty());

            fs::write(dir.path().join("onlyps.ps1"), "Write-Host ps1").unwrap();
            let resolved_ps = resolve_executable_in_dirs("onlyps", &dirs).unwrap();
            assert_eq!(resolved_ps.program, pwsh);
            assert!(resolved_ps.prefix_args.contains(&"-File".to_string()));
        }

        #[cfg(not(windows))]
        {
            assert!(resolve_executable_in_dirs("nonexistent_bin_xyz", &dirs).is_none());
        }
    }

    #[test]
    fn test_four_tier_waterfall_and_paste_template() {
        let registry = HarnessRegistry::default();
        let installed = vec![
            InstalledHarness {
                def: registry.find("opencode").unwrap().clone(),
                resolved: ResolvedCommand {
                    program: PathBuf::from("opencode"),
                    prefix_args: vec![],
                    resolved_path: PathBuf::from("opencode"),
                },
            },
            InstalledHarness {
                def: registry.find("agy").unwrap().clone(),
                resolved: ResolvedCommand {
                    program: PathBuf::from("agy"),
                    prefix_args: vec![],
                    resolved_path: PathBuf::from("agy"),
                },
            },
        ];

        let mut cfg = AppConfig {
            default_harness: Some("opencode".to_string()),
            ..Default::default()
        };
        let proj = Path::new("C:/dev/Projects/app");
        let (h, preset, _) = resolve_default_harness_for_project(proj, &cfg, &installed).unwrap();
        assert_eq!(h.def.id, "opencode");
        assert_eq!(preset, "Default");

        cfg.remember_project_harness(proj, "agy", "Plan Mode", vec!["--extra".to_string()]);
        let (h2, preset2, extra2) =
            resolve_default_harness_for_project(proj, &cfg, &installed).unwrap();
        assert_eq!(h2.def.id, "agy");
        assert_eq!(preset2, "Plan Mode");
        assert_eq!(extra2, vec!["--extra".to_string()]);

        let formatted = format_paste_path(Some(&h2.def), Path::new("C:/clips/a.png"));
        assert_eq!(formatted, "@C:/clips/a.png");
    }

    #[test]
    fn test_agy_display_name_clean_and_migrates_legacy_toml() {
        let mut reg = HarnessRegistry::default();
        assert_eq!(reg.find("agy").unwrap().display_name, "Antigravity");

        reg.find_mut("agy").unwrap().display_name = "Antigravity (agy)".to_string();
        assert!(reg.merge_curated_schemas());
        assert_eq!(reg.find("agy").unwrap().display_name, "Antigravity");

        // Custom user display names are preserved.
        reg.find_mut("agy").unwrap().display_name = "My AGY".to_string();
        reg.merge_curated_schemas();
        assert_eq!(reg.find("agy").unwrap().display_name, "My AGY");
    }

    #[test]
    fn test_muse_yolo_presets_and_merge_curated_schemas() {
        let reg = HarnessRegistry::default();
        let muse = reg.find("muse").unwrap();
        assert!(muse.flag_schema.iter().any(|f| f.flag == "--yolo"));
        let yolo_preset = muse
            .recommended_presets
            .iter()
            .find(|p| p.name == "YOLO")
            .unwrap();
        assert_eq!(yolo_preset.args, vec!["--yolo"]);
        let resume_yolo = muse
            .recommended_presets
            .iter()
            .find(|p| p.name == "Resume Last (YOLO)")
            .unwrap();
        assert_eq!(resume_yolo.args, vec!["resume", "--last", "--yolo"]);

        // Older harnesses.toml without --yolo presets/flags gets backfilled cleanly.
        let mut legacy = HarnessRegistry::default();
        let m = legacy.find_mut("muse").unwrap();
        m.recommended_presets
            .retain(|p| p.name != "YOLO" && p.name != "Resume Last (YOLO)");
        m.flag_schema.retain(|f| f.flag != "--yolo");
        assert!(legacy.merge_curated_schemas());
        let migrated = legacy.find("muse").unwrap();
        assert!(migrated.flag_schema.iter().any(|f| f.flag == "--yolo"));
        assert!(migrated
            .recommended_presets
            .iter()
            .any(|p| p.name == "Resume Last (YOLO)"));
    }

    #[test]
    fn test_mru_detection_and_alphabetical_fallback() {
        let registry = HarnessRegistry::default();
        // Order intentionally puts opencode before agy and pwsh first to test sorting vs insertion order
        let make = |id: &str| InstalledHarness {
            def: registry.find(id).unwrap().clone(),
            resolved: ResolvedCommand {
                program: PathBuf::from(id),
                prefix_args: vec![],
                resolved_path: PathBuf::from(id),
            },
        };
        let installed = vec![make("pwsh"), make("opencode"), make("agy"), make("claude")];
        let proj = Path::new("C:/dev/Projects/unconfigured");

        // Onboarding default wins over MRU when set
        let cfg_with_default = AppConfig {
            default_harness: Some("claude".to_string()),
            last_used_harness: Some("opencode".to_string()),
            ..Default::default()
        };
        let (h_def, _, _) = resolve_default_harness_for_project_with_mru(
            proj,
            &cfg_with_default,
            &installed,
            Some("agy"),
        )
        .unwrap();
        assert_eq!(h_def.def.id, "claude");

        // Programmatic MRU detection picks newest metadata timestamp across installed non-shells
        let root = tempdir().unwrap();
        let home = root.path();
        fs::create_dir_all(home.join(".claude")).unwrap();
        fs::write(home.join(".claude").join("history.jsonl"), b"old").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(25));
        fs::create_dir_all(home.join(".local").join("share").join("opencode")).unwrap();
        fs::write(
            home.join(".local")
                .join("share")
                .join("opencode")
                .join("db"),
            b"newer",
        )
        .unwrap();
        let mru = detect_most_recently_used_harness_in(&installed, Some(home), None, None).unwrap();
        assert_eq!(mru.def.id, "opencode");

        // Skipped onboarding uses config.last_used_harness when set
        let cfg_last_used = AppConfig {
            last_used_harness: Some("agy".to_string()),
            ..Default::default()
        };
        let (h_last, _, _) = resolve_default_harness_for_project_with_mru(
            proj,
            &cfg_last_used,
            &installed,
            Some("opencode"),
        )
        .unwrap();
        assert_eq!(h_last.def.id, "agy");

        // Skipped onboarding with no last_used uses detected MRU
        let cfg_none = AppConfig::default();
        let (h_mru, _, _) = resolve_default_harness_for_project_with_mru(
            proj,
            &cfg_none,
            &installed,
            Some("opencode"),
        )
        .unwrap();
        assert_eq!(h_mru.def.id, "opencode");

        // Neither onboarding default nor MRU -> alphabetical over installed non-shells (Antigravity < Claude Code < OpenCode)
        let (h_alpha, _, _) =
            resolve_default_harness_for_project_with_mru(proj, &cfg_none, &installed, None)
                .unwrap();
        assert_eq!(h_alpha.def.id, "agy");

        // Shells-only fallback sorts alphabetically (bash < cmd < pwsh)
        let shells_only = vec![make("pwsh"), make("cmd"), make("bash")];
        let (h_shell, _, _) =
            resolve_default_harness_for_project_with_mru(proj, &cfg_none, &shells_only, None)
                .unwrap();
        assert_eq!(h_shell.def.id, "bash");
    }

    #[test]
    fn test_agy_and_gemini_wd_scoped_resume_guard() {
        let tmp = tempfile::tempdir().unwrap();
        let brain = tmp.path().join("brain");
        let proj_a = tmp.path().join("proj-a");
        let proj_b = tmp.path().join("proj-b");
        let proj_new = tmp.path().join("proj-new");

        // Older conversation belongs to proj-a
        let conv_a = brain.join("conv-aaa-111");
        let log_a = conv_a.join(".system_generated").join("logs");
        fs::create_dir_all(&log_a).unwrap();
        fs::write(
            log_a.join("transcript.jsonl"),
            format!(
                r#"{{"type":"init","workspaceUris":["file:///{}"]}}"#,
                proj_a.to_string_lossy().replace('\\', "/")
            ),
        )
        .unwrap();

        std::thread::sleep(std::time::Duration::from_millis(20));

        // Newer conversation belongs to proj-b
        let conv_b = brain.join("conv-bbb-222");
        let log_b = conv_b.join(".system_generated").join("logs");
        fs::create_dir_all(&log_b).unwrap();
        fs::write(
            log_b.join("transcript.jsonl"),
            format!("Command Working Directory: {}\n", proj_b.to_string_lossy()),
        )
        .unwrap();

        // 1. agy --continue on proj-a rewrites to conv-aaa-111 (ignores newer proj-b)
        let (a_args, a_extra, a_notice) = resolve_wd_scoped_resume_args(
            "agy",
            &proj_a,
            vec!["--continue".to_string()],
            vec![],
            true,
            Some(&brain),
        );
        assert_eq!(a_args, vec!["--resume", "conv-aaa-111"]);
        assert!(a_extra.is_empty());
        assert!(a_notice.unwrap().contains("Resumed agy conversation"));

        // 2. agy --continue on brand-new proj-new strips --continue and starts fresh
        let (n_args, _, n_notice) = resolve_wd_scoped_resume_args(
            "agy",
            &proj_new,
            vec!["--continue".to_string()],
            vec![],
            false,
            Some(&brain),
        );
        assert!(n_args.is_empty());
        assert!(n_notice.unwrap().contains("started fresh"));

        // 3. gemini --resume latest strips on brand-new WD, preserves on previously launched WD
        let (g_new_args, _, g_new_notice) = resolve_wd_scoped_resume_args(
            "gemini",
            &proj_new,
            vec!["--resume".to_string(), "latest".to_string()],
            vec![],
            false,
            None,
        );
        assert!(g_new_args.is_empty());
        assert!(g_new_notice.unwrap().contains("started fresh"));

        let (g_old_args, _, g_old_notice) = resolve_wd_scoped_resume_args(
            "gemini",
            &proj_a,
            vec!["--resume".to_string(), "latest".to_string()],
            vec![],
            true,
            None,
        );
        assert_eq!(g_old_args, vec!["--resume", "latest"]);
        assert!(g_old_notice.is_none());
    }
}
