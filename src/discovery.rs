use crate::config::{normalize_project_key, AppConfig};
use serde::Deserialize;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProjectGroup {
    Pinned,
    Recent,
    ParentFolder(PathBuf),
    CurrentDir,
}

impl ProjectGroup {
    pub fn header_label(&self) -> String {
        match self {
            Self::Pinned => "PINNED".to_string(),
            Self::Recent => "RECENT".to_string(),
            Self::ParentFolder(path) => path.to_string_lossy().replace("\\\\?\\", ""),
            Self::CurrentDir => "CURRENT FOLDER (click [Folders] to add project roots)".to_string(),
        }
    }

    pub fn label(&self) -> String {
        match self {
            Self::Pinned => "PINNED".to_string(),
            Self::Recent => "RECENT".to_string(),
            Self::ParentFolder(path) => {
                format!("FOLDER: {}", path.to_string_lossy().replace("\\\\?\\", ""))
            }
            Self::CurrentDir => "CURRENT FOLDER".to_string(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScaffoldBadge {
    pub scaffold_version: Option<String>,
    pub skill_count: usize,
    pub has_lockfile: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectEntry {
    pub name: String,
    pub path: PathBuf,
    pub group: ProjectGroup,
    pub missing: bool,
    pub git_branch: Option<String>,
    pub git_dirty: bool,
    pub scaffold_badge: Option<ScaffoldBadge>,
}

#[derive(Debug, Deserialize)]
struct LockfileJson {
    #[serde(rename = "scaffoldVersion")]
    scaffold_version: Option<String>,
    #[serde(default)]
    skills: Vec<serde_json::Value>,
}

/// Reads `<dir>/.skills/.lockfile.json` matching `code-scaffold`'s schema.
pub fn read_scaffold_badge(dir: &Path) -> Option<ScaffoldBadge> {
    let skills_dir = dir.join(".skills");
    if !skills_dir.is_dir() {
        return None;
    }

    let lock_path = skills_dir.join(".lockfile.json");
    if lock_path.is_file() {
        if let Ok(raw) = fs::read_to_string(&lock_path) {
            if let Ok(parsed) = serde_json::from_str::<LockfileJson>(&raw) {
                return Some(ScaffoldBadge {
                    scaffold_version: parsed.scaffold_version,
                    skill_count: parsed.skills.len(),
                    has_lockfile: true,
                });
            }
        }
    }

    // Fallback when `.skills/` exists without `.lockfile.json`: count skill folders.
    let mut count = 0usize;
    if let Ok(entries) = fs::read_dir(&skills_dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() && p.join("SKILL.md").is_file() {
                count += 1;
            }
        }
    }
    Some(ScaffoldBadge {
        scaffold_version: None,
        skill_count: count,
        has_lockfile: false,
    })
}

/// Fast git branch and dirty inspection without blocking on large trees.
pub fn inspect_git_status(dir: &Path) -> (Option<String>, bool) {
    let git_dir = dir.join(".git");
    if !git_dir.exists() {
        return (None, false);
    }

    let branch = fs::read_to_string(git_dir.join("HEAD"))
        .ok()
        .map(|head| {
            let trimmed = head.trim();
            if let Some(rest) = trimmed.strip_prefix("ref: refs/heads/") {
                rest.to_string()
            } else if trimmed.len() > 8 {
                trimmed[..8].to_string()
            } else {
                trimmed.to_string()
            }
        })
        .filter(|s| !s.is_empty());

    let dirty = Command::new("git")
        .args(["status", "--porcelain", "--untracked-files=no"])
        .current_dir(dir)
        .output()
        .map(|o| o.status.success() && !o.stdout.is_empty())
        .unwrap_or(false);

    (branch, dirty)
}

fn path_sort_key(path: &Path) -> (String, String) {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let full = normalize_project_key(path).to_ascii_lowercase();
    (name, full)
}

/// Discovers projects from Pinned, Recent, and depth-1 Parent Folders.
/// `Pinned` and `Recent` act as quick-access shortcuts at the top without removing
/// those projects from their nested `ParentFolder` Working Directory sections below.
/// Pinned and Recent paths that no longer exist on disk are retained with `missing = true`.
pub fn discover_projects(config: &AppConfig) -> Vec<ProjectEntry> {
    let mut out = Vec::new();
    let mut seen_top = HashSet::new();

    let mut pinned: Vec<&PathBuf> = config.pinned_paths.iter().collect();
    pinned.sort_by_key(|p| path_sort_key(p));
    for p in pinned {
        let key = normalize_project_key(p).to_ascii_lowercase();
        if seen_top.insert(key) {
            out.push(build_entry(p, ProjectGroup::Pinned));
        }
    }

    let mut recent_added = 0usize;
    for p in &config.recent_projects {
        if recent_added >= config.max_cockpit_recents {
            break;
        }
        let key = normalize_project_key(p).to_ascii_lowercase();
        if seen_top.insert(key) {
            out.push(build_entry(p, ProjectGroup::Recent));
            recent_added += 1;
        }
    }

    let mut seen_parents = HashSet::new();
    let mut parents: Vec<&PathBuf> = config
        .parent_folders
        .iter()
        .filter(|p| p.is_dir())
        .collect();
    parents.sort_by_key(|p| normalize_project_key(p).to_ascii_lowercase());

    for parent in parents {
        let clean_parent = PathBuf::from(parent.to_string_lossy().replace("\\\\?\\", ""));

        if let Ok(entries) = fs::read_dir(parent) {
            let mut subdirs: Vec<PathBuf> = entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.is_dir() && !is_ignored_dir(p))
                .collect();
            subdirs.sort_by_key(|p| path_sort_key(p));
            for sub in subdirs {
                let key = normalize_project_key(&sub).to_ascii_lowercase();
                if seen_parents.insert(key) {
                    out.push(build_entry(
                        &sub,
                        ProjectGroup::ParentFolder(clean_parent.clone()),
                    ));
                }
            }
        }
    }

    if out.is_empty()
        && config.parent_folders.is_empty()
        && config.pinned_paths.is_empty()
        && config.recent_projects.is_empty()
    {
        if let Ok(cwd) = std::env::current_dir() {
            if cwd.is_dir() {
                let clean = PathBuf::from(cwd.to_string_lossy().replace("\\\\?\\", ""));
                out.push(build_entry(&clean, ProjectGroup::CurrentDir));
            }
        }
    }

    out
}

/// Suggests up to 8 existing common project root folders for fast Setup onboarding.
pub fn suggest_common_project_folders_in(
    home_dir: Option<&Path>,
    cwd: Option<&Path>,
) -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    if cfg!(windows) {
        candidates.push(PathBuf::from(r"C:\dev\Projects"));
        candidates.push(PathBuf::from(r"C:\dev"));
    }
    if let Some(h) = home_dir {
        for rel in ["Projects", "projects", "code", "dev", "repos", "workspace"] {
            candidates.push(h.join(rel));
        }
    }
    if let Some(c) = cwd {
        if c.join(".git").exists() {
            if let Some(parent) = c.parent() {
                candidates.push(parent.to_path_buf());
            }
        }
        candidates.push(c.to_path_buf());
    }

    let mut seen = HashSet::new();
    let mut existing = Vec::new();
    for path in candidates {
        if path.is_dir() {
            let clean = PathBuf::from(path.to_string_lossy().replace("\\\\?\\", ""));
            let key = normalize_project_key(&clean).to_ascii_lowercase();
            if seen.insert(key) {
                existing.push(clean);
                if existing.len() >= 8 {
                    break;
                }
            }
        }
    }
    existing
}

pub fn suggest_common_project_folders() -> Vec<PathBuf> {
    let home = directories::UserDirs::new()
        .map(|u| u.home_dir().to_path_buf())
        .or_else(|| std::env::var_os("USERPROFILE").map(PathBuf::from))
        .or_else(|| std::env::var_os("HOME").map(PathBuf::from));
    let cwd = std::env::current_dir().ok();
    suggest_common_project_folders_in(home.as_deref(), cwd.as_deref())
}

/// Returns any configured `parent_folders` that no longer exist on disk.
pub fn missing_parent_folders(config: &AppConfig) -> Vec<PathBuf> {
    config
        .parent_folders
        .iter()
        .filter(|p| !p.is_dir())
        .cloned()
        .collect()
}

fn is_ignored_dir(path: &Path) -> bool {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default();
    name.starts_with('.') || name == "node_modules" || name == "target"
}

pub fn build_entry(path: &Path, group: ProjectGroup) -> ProjectEntry {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .map(|s| s.to_string())
        .unwrap_or_else(|| path.to_string_lossy().to_string());
    let missing = !path.is_dir();
    let (git_branch, git_dirty) = if missing {
        (None, false)
    } else {
        inspect_git_status(path)
    };
    let scaffold_badge = if missing {
        None
    } else {
        read_scaffold_badge(path)
    };

    ProjectEntry {
        name,
        path: path.to_path_buf(),
        group,
        missing,
        git_branch,
        git_dirty,
        scaffold_badge,
    }
}

/// Subsequence fuzzy scorer prioritizing prefix and word-boundary matches.
pub fn fuzzy_score(query: &str, candidate: &str) -> Option<i64> {
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return Some(0);
    }
    let c_lower = candidate.to_ascii_lowercase();
    if c_lower == q {
        return Some(10_000);
    }
    if c_lower.starts_with(&q) {
        return Some(5_000 - candidate.len() as i64);
    }

    let q_chars: Vec<char> = q.chars().collect();
    let c_chars: Vec<char> = c_lower.chars().collect();
    let mut qi = 0usize;
    let mut score = 0i64;
    let mut prev_match: Option<usize> = None;

    for (ci, &ch) in c_chars.iter().enumerate() {
        if qi < q_chars.len() && ch == q_chars[qi] {
            score += 20;
            if let Some(prev) = prev_match {
                if ci == prev + 1 {
                    score += 35;
                }
            }
            if ci == 0 || matches!(c_chars[ci - 1], '-' | '_' | '/' | '\\' | ' ') {
                score += 25;
            }
            prev_match = Some(ci);
            qi += 1;
        }
    }

    if qi == q_chars.len() {
        Some(score - candidate.len() as i64)
    } else {
        None
    }
}

fn filter_group_rank(group: &ProjectGroup) -> u8 {
    match group {
        ProjectGroup::ParentFolder(_) => 0,
        ProjectGroup::Pinned => 1,
        ProjectGroup::Recent => 2,
        ProjectGroup::CurrentDir => 3,
    }
}

pub fn filter_projects<'a>(projects: &'a [ProjectEntry], query: &str) -> Vec<&'a ProjectEntry> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return projects.iter().collect();
    }
    let include_path = trimmed.contains('/') || trimmed.contains('\\');
    let mut scored: Vec<(i64, &'a ProjectEntry)> = projects
        .iter()
        .filter_map(|p| {
            let best = if include_path {
                fuzzy_score(trimmed, &p.name)
                    .into_iter()
                    .chain(fuzzy_score(trimmed, &p.path.to_string_lossy()))
                    .max()?
            } else {
                fuzzy_score(trimmed, &p.name)?
            };
            Some((best, p))
        })
        .collect();
    scored.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then_with(|| {
                a.1.name
                    .to_ascii_lowercase()
                    .cmp(&b.1.name.to_ascii_lowercase())
            })
            .then_with(|| a.1.name.cmp(&b.1.name))
            .then_with(|| filter_group_rank(&a.1.group).cmp(&filter_group_rank(&b.1.group)))
    });
    let mut seen_paths = HashSet::new();
    scored
        .into_iter()
        .map(|(_, p)| p)
        .filter(|p| seen_paths.insert(normalize_project_key(&p.path).to_ascii_lowercase()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn test_lockfile_badge_and_discovery() {
        let root = tempdir().unwrap();
        let parent = root.path().join("projects");
        let proj_a = parent.join("alpha-app");
        let proj_b = parent.join("beta-site");
        let hidden = parent.join(".git");
        fs::create_dir_all(proj_a.join(".skills")).unwrap();
        fs::create_dir_all(&proj_b).unwrap();
        fs::create_dir_all(&hidden).unwrap();

        fs::write(
            proj_a.join(".skills").join(".lockfile.json"),
            r#"{"lockfileVersion":1,"scaffoldVersion":"7.53.0","skills":[{"slug":"ratatui"},{"slug":"github"}]}"#,
        )
        .unwrap();

        let cfg = AppConfig {
            parent_folders: vec![parent],
            pinned_paths: vec![proj_b.clone()],
            ..Default::default()
        };

        let found = discover_projects(&cfg);
        assert_eq!(found.len(), 3);
        assert_eq!(found[0].name, "beta-site");
        assert_eq!(found[0].group, ProjectGroup::Pinned);

        assert_eq!(found[1].name, "alpha-app");
        assert!(matches!(found[1].group, ProjectGroup::ParentFolder(_)));
        let badge = found[1].scaffold_badge.as_ref().unwrap();
        assert_eq!(badge.scaffold_version.as_deref(), Some("7.53.0"));
        assert_eq!(badge.skill_count, 2);
        assert!(badge.has_lockfile);

        // Pinned projects still remain nested under their ParentFolder WD
        assert_eq!(found[2].name, "beta-site");
        assert!(matches!(found[2].group, ProjectGroup::ParentFolder(_)));

        let filtered = filter_projects(&found, "alp");
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].name, "alpha-app");

        // Search results deduplicate duplicate shortcut/parent entries and prefer ParentFolder context
        let filtered_beta = filter_projects(&found, "beta");
        assert_eq!(filtered_beta.len(), 1);
        assert!(matches!(
            filtered_beta[0].group,
            ProjectGroup::ParentFolder(_)
        ));
    }

    #[test]
    fn test_recent_and_pinned_projects_remain_visible_under_parent_wd() {
        let root = tempdir().unwrap();
        let parent = root.path().join("Projects");
        let app_dir = parent.join("my-app");
        let web_dir = parent.join("my-web");
        fs::create_dir_all(&app_dir).unwrap();
        fs::create_dir_all(&web_dir).unwrap();

        let cfg = AppConfig {
            parent_folders: vec![parent.clone()],
            pinned_paths: vec![app_dir],
            recent_projects: vec![web_dir],
            ..Default::default()
        };

        let found = discover_projects(&cfg);
        assert_eq!(found.len(), 4);
        assert_eq!(found[0].group, ProjectGroup::Pinned);
        assert_eq!(found[0].name, "my-app");
        assert_eq!(found[1].group, ProjectGroup::Recent);
        assert_eq!(found[1].name, "my-web");

        let under_parent: Vec<&str> = found
            .iter()
            .filter(|e| matches!(e.group, ProjectGroup::ParentFolder(_)))
            .map(|e| e.name.as_str())
            .collect();
        assert_eq!(under_parent, vec!["my-app", "my-web"]);

        let searched = filter_projects(&found, "web");
        assert_eq!(searched.len(), 1);
        assert_eq!(searched[0].name, "my-web");
        assert!(matches!(searched[0].group, ProjectGroup::ParentFolder(_)));
    }

    #[test]
    fn test_discover_projects_sorts_wd_then_project_case_insensitively() {
        let root = tempdir().unwrap();
        let wd_zeta = root.path().join("zeta").join("Projects");
        let wd_alpha = root.path().join("alpha").join("Projects");

        for sub in ["Tool", "api"] {
            fs::create_dir_all(wd_zeta.join(sub)).unwrap();
        }
        for sub in ["zebra", "Alpha", "beta"] {
            fs::create_dir_all(wd_alpha.join(sub)).unwrap();
        }

        // Configured in reverse alphabetical order
        let cfg = AppConfig {
            parent_folders: vec![wd_zeta.clone(), wd_alpha.clone()],
            ..Default::default()
        };

        let found = discover_projects(&cfg);
        let pairs: Vec<(String, String)> = found
            .iter()
            .map(|e| (e.group.header_label(), e.name.clone()))
            .collect();
        let alpha_hdr = wd_alpha.to_string_lossy().replace("\\\\?\\", "");
        let zeta_hdr = wd_zeta.to_string_lossy().replace("\\\\?\\", "");
        assert_eq!(
            pairs,
            vec![
                (alpha_hdr.clone(), "Alpha".to_string()),
                (alpha_hdr.clone(), "beta".to_string()),
                (alpha_hdr, "zebra".to_string()),
                (zeta_hdr.clone(), "api".to_string()),
                (zeta_hdr, "Tool".to_string()),
            ]
        );
    }

    #[test]
    fn test_discover_projects_caps_cockpit_recents_and_supports_zero() {
        let root = tempdir().unwrap();
        let parent = root.path().join("Projects");
        let mut dirs = Vec::new();
        for idx in 0..8 {
            let d = parent.join(format!("proj-{idx}"));
            fs::create_dir_all(&d).unwrap();
            dirs.push(d);
        }

        let mut cfg = AppConfig {
            parent_folders: vec![parent],
            pinned_paths: vec![dirs[0].clone()],
            ..Default::default()
        };
        for d in &dirs {
            cfg.record_recent_project(d);
        }

        let found = discover_projects(&cfg);
        let pinned_names: Vec<&str> = found
            .iter()
            .filter(|e| e.group == ProjectGroup::Pinned)
            .map(|e| e.name.as_str())
            .collect();
        assert_eq!(pinned_names, vec!["proj-0"]);

        let recent_names: Vec<&str> = found
            .iter()
            .filter(|e| e.group == ProjectGroup::Recent)
            .map(|e| e.name.as_str())
            .collect();
        // Default max_cockpit_recents is 5; pinned proj-0 does not consume a Recent slot.
        assert_eq!(
            recent_names,
            vec!["proj-7", "proj-6", "proj-5", "proj-4", "proj-3"]
        );

        let parent_count = found
            .iter()
            .filter(|e| matches!(e.group, ProjectGroup::ParentFolder(_)))
            .count();
        assert_eq!(parent_count, 8);

        // Setting max_cockpit_recents to 0 hides RECENT while preserving all ParentFolder entries.
        cfg.max_cockpit_recents = 0;
        let hidden_recents = discover_projects(&cfg);
        assert!(hidden_recents
            .iter()
            .all(|e| e.group != ProjectGroup::Recent));
        assert_eq!(
            hidden_recents
                .iter()
                .filter(|e| matches!(e.group, ProjectGroup::ParentFolder(_)))
                .count(),
            8
        );
    }

    #[test]
    fn test_zero_config_cwd_fallback_and_folder_suggestions() {
        let root = tempdir().unwrap();
        let home = root.path().join("home");
        let projects_root = home.join("Projects");
        let repo = projects_root.join("my-repo");
        fs::create_dir_all(repo.join(".git")).unwrap();
        fs::create_dir_all(home.join("code")).unwrap();

        let suggested = suggest_common_project_folders_in(Some(&home), Some(&repo));
        assert!(suggested.iter().any(|p| p == &projects_root));
        assert!(suggested.iter().any(|p| p == &home.join("code")));
        assert!(suggested.iter().any(|p| p == &repo));

        let empty_cfg = AppConfig::default();
        let entries = discover_projects(&empty_cfg);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].group, ProjectGroup::CurrentDir);
    }
}
