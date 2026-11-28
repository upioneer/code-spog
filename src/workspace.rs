use crate::config::{write_atomic, AppPaths};
use crate::session::SessionPool;
use anyhow::{Context, Result};
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SplitDirection {
    Vertical,
    Horizontal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LayoutRecipe {
    #[default]
    Solo,
    TwinAgents,
    AgentPlusUtility,
}

impl LayoutRecipe {
    pub fn all() -> &'static [Self] {
        &[Self::Solo, Self::TwinAgents, Self::AgentPlusUtility]
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::Solo => "Solo (100%)",
            Self::TwinAgents => "Twin Agents (50/50)",
            Self::AgentPlusUtility => "Agent + Utility (70/30)",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LayoutNode {
    Leaf {
        session_id: String,
    },
    Split {
        direction: SplitDirection,
        ratio: u16,
        first: Box<LayoutNode>,
        second: Box<LayoutNode>,
    },
}

impl LayoutNode {
    pub fn compute_rects(&self, area: Rect) -> Vec<(String, Rect)> {
        if area.width == 0 || area.height == 0 {
            return Vec::new();
        }
        match self {
            Self::Leaf { session_id } => vec![(session_id.clone(), area)],
            Self::Split {
                direction,
                ratio,
                first,
                second,
            } => {
                let pct = (*ratio).clamp(15, 85);
                let dir = match direction {
                    SplitDirection::Vertical => Direction::Horizontal,
                    SplitDirection::Horizontal => Direction::Vertical,
                };
                let chunks = Layout::default()
                    .direction(dir)
                    .constraints([
                        Constraint::Percentage(pct),
                        Constraint::Percentage(100 - pct),
                    ])
                    .split(area);
                let mut out = first.compute_rects(chunks[0]);
                out.extend(second.compute_rects(chunks[1]));
                out
            }
        }
    }

    pub fn split_leaf(
        &mut self,
        target_id: &str,
        direction: SplitDirection,
        ratio: u16,
        new_id: String,
    ) -> bool {
        match self {
            Self::Leaf { session_id } if session_id == target_id => {
                let existing = Self::Leaf {
                    session_id: session_id.clone(),
                };
                let added = Self::Leaf { session_id: new_id };
                *self = Self::Split {
                    direction,
                    ratio: ratio.clamp(15, 85),
                    first: Box::new(existing),
                    second: Box::new(added),
                };
                true
            }
            Self::Leaf { .. } => false,
            Self::Split { first, second, .. } => {
                first.split_leaf(target_id, direction, ratio, new_id.clone())
                    || second.split_leaf(target_id, direction, ratio, new_id)
            }
        }
    }

    pub fn remove_leaf(&mut self, target_id: &str) -> bool {
        match self {
            Self::Leaf { .. } => false,
            Self::Split { first, second, .. } => {
                if matches!(first.as_ref(), Self::Leaf { session_id } if session_id == target_id) {
                    *self = second.as_ref().clone();
                    return true;
                }
                if matches!(second.as_ref(), Self::Leaf { session_id } if session_id == target_id) {
                    *self = first.as_ref().clone();
                    return true;
                }
                first.remove_leaf(target_id) || second.remove_leaf(target_id)
            }
        }
    }

    pub fn replace_session(&mut self, old_id: &str, new_id: &str) -> bool {
        match self {
            Self::Leaf { session_id } if session_id == old_id => {
                *session_id = new_id.to_string();
                true
            }
            Self::Leaf { .. } => false,
            Self::Split { first, second, .. } => {
                first.replace_session(old_id, new_id) || second.replace_session(old_id, new_id)
            }
        }
    }

    pub fn session_ids(&self) -> Vec<String> {
        match self {
            Self::Leaf { session_id } => vec![session_id.clone()],
            Self::Split { first, second, .. } => {
                let mut ids = first.session_ids();
                ids.extend(second.session_ids());
                ids
            }
        }
    }
}

#[derive(Debug, Clone)]
pub struct Tab {
    pub id: String,
    pub title: String,
    pub root: LayoutNode,
    pub focused_session_id: String,
}

impl Tab {
    pub fn next_pane(&mut self) {
        let ids = self.root.session_ids();
        if ids.len() <= 1 {
            return;
        }
        if let Some(idx) = ids.iter().position(|id| id == &self.focused_session_id) {
            self.focused_session_id = ids[(idx + 1) % ids.len()].clone();
        } else if let Some(first) = ids.first() {
            self.focused_session_id = first.clone();
        }
    }

    pub fn prev_pane(&mut self) {
        let ids = self.root.session_ids();
        if ids.len() <= 1 {
            return;
        }
        if let Some(idx) = ids.iter().position(|id| id == &self.focused_session_id) {
            let prev = idx.checked_sub(1).unwrap_or(ids.len() - 1);
            self.focused_session_id = ids[prev].clone();
        } else if let Some(first) = ids.first() {
            self.focused_session_id = first.clone();
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SessionSpecSnapshot {
    pub title: String,
    pub project_dir: PathBuf,
    pub harness_id: String,
    pub preset_name: String,
    #[serde(default)]
    pub extra_args: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SnapshotNode {
    Leaf {
        session_idx: usize,
    },
    Split {
        direction: SplitDirection,
        ratio: u16,
        first: Box<SnapshotNode>,
        second: Box<SnapshotNode>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TabSnapshot {
    pub title: String,
    pub root: SnapshotNode,
    pub focused_session_idx: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WorkspaceSnapshot {
    pub name: String,
    pub active_tab_idx: usize,
    pub tabs: Vec<TabSnapshot>,
    pub parked_session_indices: Vec<usize>,
    pub sessions: Vec<SessionSpecSnapshot>,
}

#[derive(Default)]
pub struct WorkspaceManager {
    pub tabs: Vec<Tab>,
    pub active_tab_idx: usize,
    pub parked_session_ids: Vec<String>,
    pub active_workspace_name: Option<String>,
    next_tab_seq: usize,
}

impl WorkspaceManager {
    pub fn allocate_tab_id(&mut self) -> String {
        let id = format!("tab-{}", self.next_tab_seq + 1);
        self.next_tab_seq += 1;
        id
    }

    pub fn active_tab(&self) -> Option<&Tab> {
        self.tabs.get(self.active_tab_idx)
    }

    pub fn active_tab_mut(&mut self) -> Option<&mut Tab> {
        self.tabs.get_mut(self.active_tab_idx)
    }

    pub fn focused_session_id(&self) -> Option<&str> {
        self.active_tab().map(|t| t.focused_session_id.as_str())
    }

    pub fn focus_session(&mut self, session_id: &str) -> bool {
        if let Some((tab_idx, _)) = self
            .tabs
            .iter()
            .enumerate()
            .find(|(_, t)| t.root.session_ids().iter().any(|s| s == session_id))
        {
            self.active_tab_idx = tab_idx;
            self.tabs[tab_idx].focused_session_id = session_id.to_string();
            return true;
        }
        false
    }

    pub fn park_session(&mut self, session_id: &str) -> bool {
        if let Some(tab_idx) = self
            .tabs
            .iter()
            .position(|t| t.root.session_ids().iter().any(|s| s == session_id))
        {
            let ids = self.tabs[tab_idx].root.session_ids();
            if ids.len() <= 1 {
                self.tabs.remove(tab_idx);
                if self.active_tab_idx >= self.tabs.len() && !self.tabs.is_empty() {
                    self.active_tab_idx = self.tabs.len() - 1;
                }
            } else {
                self.tabs[tab_idx].root.remove_leaf(session_id);
                if self.tabs[tab_idx].focused_session_id == session_id {
                    if let Some(first) = self.tabs[tab_idx].root.session_ids().first() {
                        self.tabs[tab_idx].focused_session_id = first.clone();
                    }
                }
            }
            if !self.parked_session_ids.iter().any(|id| id == session_id) {
                self.parked_session_ids.push(session_id.to_string());
            }
            return true;
        }
        false
    }

    pub fn unpark_to_new_tab(&mut self, session_id: String, title: String) {
        self.parked_session_ids.retain(|id| id != &session_id);
        let id = self.allocate_tab_id();
        self.tabs.push(Tab {
            id,
            title,
            root: LayoutNode::Leaf {
                session_id: session_id.clone(),
            },
            focused_session_id: session_id,
        });
        self.active_tab_idx = self.tabs.len() - 1;
    }

    pub fn remove_session_references(&mut self, session_id: &str) {
        self.parked_session_ids.retain(|id| id != session_id);
        let mut tab_idx = 0;
        while tab_idx < self.tabs.len() {
            let ids = self.tabs[tab_idx].root.session_ids();
            if ids.iter().any(|id| id == session_id) {
                if ids.len() <= 1 {
                    self.tabs.remove(tab_idx);
                    if self.active_tab_idx >= self.tabs.len() && !self.tabs.is_empty() {
                        self.active_tab_idx = self.tabs.len() - 1;
                    }
                    continue;
                } else {
                    self.tabs[tab_idx].root.remove_leaf(session_id);
                    if self.tabs[tab_idx].focused_session_id == session_id {
                        if let Some(first) = self.tabs[tab_idx].root.session_ids().first() {
                            self.tabs[tab_idx].focused_session_id = first.clone();
                        }
                    }
                }
            }
            tab_idx += 1;
        }
    }

    pub fn to_snapshot(&self, name: &str, pool: &SessionPool) -> WorkspaceSnapshot {
        let mut sessions = Vec::new();
        let mut index_of = std::collections::HashMap::new();

        for s in pool.ordered_sessions() {
            let idx = sessions.len();
            index_of.insert(s.id.clone(), idx);
            sessions.push(SessionSpecSnapshot {
                title: s.title.clone(),
                project_dir: s.project_dir.clone(),
                harness_id: s.harness_id.clone(),
                preset_name: s.preset_name.clone(),
                extra_args: s.extra_args.clone(),
            });
        }

        let tabs = self
            .tabs
            .iter()
            .filter_map(|tab| {
                let root = snapshot_node(&tab.root, &index_of)?;
                let focused_session_idx = *index_of.get(&tab.focused_session_id).unwrap_or(&0);
                Some(TabSnapshot {
                    title: tab.title.clone(),
                    root,
                    focused_session_idx,
                })
            })
            .collect();

        let parked_session_indices = self
            .parked_session_ids
            .iter()
            .filter_map(|id| index_of.get(id).copied())
            .collect();

        WorkspaceSnapshot {
            name: name.to_string(),
            active_tab_idx: self.active_tab_idx,
            tabs,
            parked_session_indices,
            sessions,
        }
    }

    pub fn save_last_session(&self, paths: &AppPaths, pool: &SessionPool) -> Result<()> {
        let snap = self.to_snapshot("Last Session", pool);
        let serialized = toml::to_string_pretty(&snap)?;
        write_atomic(&paths.last_session_file, &serialized)
    }

    pub fn load_last_session(paths: &AppPaths) -> Option<WorkspaceSnapshot> {
        read_snapshot(&paths.last_session_file)
    }

    pub fn save_named_workspace(
        &mut self,
        paths: &AppPaths,
        name: &str,
        pool: &SessionPool,
    ) -> Result<()> {
        let slug = slugify_workspace_name(name);
        let file = paths.workspaces_dir.join(format!("{}.toml", slug));
        let snap = self.to_snapshot(name, pool);
        let serialized = toml::to_string_pretty(&snap)?;
        write_atomic(&file, &serialized)?;
        self.active_workspace_name = Some(name.to_string());
        Ok(())
    }

    pub fn list_named_workspaces(paths: &AppPaths) -> Vec<(String, PathBuf, WorkspaceSnapshot)> {
        let mut out = Vec::new();
        if let Ok(entries) = fs::read_dir(&paths.workspaces_dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.extension().and_then(|e| e.to_str()) == Some("toml") {
                    if let Some(snap) = read_snapshot(&p) {
                        let slug = p
                            .file_stem()
                            .and_then(|s| s.to_str())
                            .unwrap_or("workspace")
                            .to_string();
                        out.push((slug, p, snap));
                    }
                }
            }
        }
        out.sort_by(|a, b| a.2.name.cmp(&b.2.name));
        out
    }

    pub fn delete_named_workspace(paths: &AppPaths, slug: &str) -> Result<()> {
        let file = paths.workspaces_dir.join(format!("{}.toml", slug));
        if file.exists() {
            fs::remove_file(&file)
                .with_context(|| format!("Failed to delete {}", file.display()))?;
        }
        Ok(())
    }
}

fn snapshot_node(
    node: &LayoutNode,
    index_of: &std::collections::HashMap<String, usize>,
) -> Option<SnapshotNode> {
    match node {
        LayoutNode::Leaf { session_id } => {
            let idx = *index_of.get(session_id)?;
            Some(SnapshotNode::Leaf { session_idx: idx })
        }
        LayoutNode::Split {
            direction,
            ratio,
            first,
            second,
        } => {
            let f = snapshot_node(first, index_of);
            let s = snapshot_node(second, index_of);
            match (f, s) {
                (Some(fn1), Some(fn2)) => Some(SnapshotNode::Split {
                    direction: *direction,
                    ratio: *ratio,
                    first: Box::new(fn1),
                    second: Box::new(fn2),
                }),
                (Some(fn1), None) => Some(fn1),
                (None, Some(fn2)) => Some(fn2),
                (None, None) => None,
            }
        }
    }
}

pub fn hydrate_layout_node(node: &SnapshotNode, session_ids: &[String]) -> Option<LayoutNode> {
    match node {
        SnapshotNode::Leaf { session_idx } => {
            session_ids.get(*session_idx).map(|id| LayoutNode::Leaf {
                session_id: id.clone(),
            })
        }
        SnapshotNode::Split {
            direction,
            ratio,
            first,
            second,
        } => {
            let f = hydrate_layout_node(first, session_ids)?;
            let s = hydrate_layout_node(second, session_ids)?;
            Some(LayoutNode::Split {
                direction: *direction,
                ratio: *ratio,
                first: Box::new(f),
                second: Box::new(s),
            })
        }
    }
}

fn read_snapshot(path: &Path) -> Option<WorkspaceSnapshot> {
    let raw = fs::read_to_string(path).ok()?;
    toml::from_str::<WorkspaceSnapshot>(&raw).ok()
}

pub fn slugify_workspace_name(name: &str) -> String {
    let slug: String = name
        .trim()
        .to_ascii_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    let trimmed = slug.trim_matches('_');
    if trimmed.is_empty() {
        "workspace".to_string()
    } else {
        trimmed.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn test_layout_tree_split_rect_and_remove() {
        let mut root = LayoutNode::Leaf {
            session_id: "s-1".to_string(),
        };
        assert!(root.split_leaf("s-1", SplitDirection::Vertical, 70, "s-2".to_string()));
        let rects = root.compute_rects(Rect::new(0, 0, 100, 40));
        assert_eq!(rects.len(), 2);
        assert_eq!(rects[0].0, "s-1");
        assert_eq!(rects[0].1.width, 70);
        assert_eq!(rects[1].0, "s-2");
        assert_eq!(rects[1].1.width, 30);

        assert!(root.remove_leaf("s-1"));
        assert_eq!(root.session_ids(), vec!["s-2".to_string()]);
    }

    #[test]
    fn test_snapshot_roundtrip_and_named_workspaces() {
        let tmp = tempdir().unwrap();
        let paths = AppPaths::from_root(tmp.path().to_path_buf());
        paths.ensure_dirs().unwrap();

        let snap = WorkspaceSnapshot {
            name: "Daily Flow".to_string(),
            active_tab_idx: 0,
            tabs: vec![TabSnapshot {
                title: "app".to_string(),
                root: SnapshotNode::Split {
                    direction: SplitDirection::Vertical,
                    ratio: 50,
                    first: Box::new(SnapshotNode::Leaf { session_idx: 0 }),
                    second: Box::new(SnapshotNode::Leaf { session_idx: 1 }),
                },
                focused_session_idx: 0,
            }],
            parked_session_indices: vec![],
            sessions: vec![
                SessionSpecSnapshot {
                    title: "app".to_string(),
                    project_dir: PathBuf::from("C:/dev/app"),
                    harness_id: "opencode".to_string(),
                    preset_name: "Default".to_string(),
                    extra_args: vec![],
                },
                SessionSpecSnapshot {
                    title: "shell".to_string(),
                    project_dir: PathBuf::from("C:/dev/app"),
                    harness_id: "pwsh".to_string(),
                    preset_name: "Default".to_string(),
                    extra_args: vec![],
                },
            ],
        };

        let file = paths.workspaces_dir.join("daily_flow.toml");
        write_atomic(&file, &toml::to_string_pretty(&snap).unwrap()).unwrap();
        let list = WorkspaceManager::list_named_workspaces(&paths);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].2, snap);

        WorkspaceManager::delete_named_workspace(&paths, "daily_flow").unwrap();
        assert!(WorkspaceManager::list_named_workspaces(&paths).is_empty());
    }
}
