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
    ParentFolder(String),
}

impl ProjectGroup {
    pub fn label(&self) -> String {
        match self {
            Self::Pinned => "PINNED".to_string(),
            Self::Recent => "RECENT".to_string(),
            Self::ParentFolder(name) => format!("FOLDER: {}", name),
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

/// Discovers projects from Pinned, Recent, and depth-1 Parent Folders.
/// Pinned and Recent paths that no longer exist on disk are retained with `missing = true`.
pub fn discover_projects(config: &AppConfig) -> Vec<ProjectEntry> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();

    for p in &config.pinned_paths {
        let key = normalize_project_key(p);
        if seen.insert(key) {
            out.push(build_entry(p, ProjectGroup::Pinned));
        }
    }

    for p in &config.recent_projects {
        let key = normalize_project_key(p);
        if seen.insert(key) {
            out.push(build_entry(p, ProjectGroup::Recent));
        }
    }

    for parent in &config.parent_folders {
        if !parent.is_dir() {
            continue;
        }
        let parent_name = parent
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("projects")
            .to_string();

        if let Ok(entries) = fs::read_dir(parent) {
            let mut subdirs: Vec<PathBuf> = entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.is_dir() && !is_ignored_dir(p))
                .collect();
            subdirs.sort();
            for sub in subdirs {
                let key = normalize_project_key(&sub);
                if seen.insert(key) {
                    out.push(build_entry(
                        &sub,
                        ProjectGroup::ParentFolder(parent_name.clone()),
                    ));
                }
            }
        }
    }

    out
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
    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.name.cmp(&b.1.name)));
    scored.into_iter().map(|(_, p)| p).collect()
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
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].name, "beta-site");
        assert_eq!(found[0].group, ProjectGroup::Pinned);

        assert_eq!(found[1].name, "alpha-app");
        let badge = found[1].scaffold_badge.as_ref().unwrap();
        assert_eq!(badge.scaffold_version.as_deref(), Some("7.53.0"));
        assert_eq!(badge.skill_count, 2);
        assert!(badge.has_lockfile);

        let filtered = filter_projects(&found, "alp");
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].name, "alpha-app");
    }
}
