use crate::config::{write_atomic, AppPaths};
use crate::session::SessionPool;
use anyhow::{Context, Result};
use ratatui::layout::Rect;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum SplitDirection {
    #[default]
    Vertical,
    Horizontal,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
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

    pub fn to_index(self) -> usize {
        match self {
            Self::Solo => 0,
            Self::TwinAgents => 1,
            Self::AgentPlusUtility => 2,
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::Solo => "Solo (100%)",
            Self::TwinAgents => "Twin Agents",
            Self::AgentPlusUtility => "Agent + Utility",
        }
    }

    pub fn default_ratio(&self) -> u16 {
        match self {
            Self::Solo => 100,
            Self::TwinAgents => 50,
            Self::AgentPlusUtility => 70,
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
                let (first_rect, second_rect) = match direction {
                    SplitDirection::Vertical => {
                        if area.width <= 1 {
                            (area, Rect::new(area.x, area.y, 0, area.height))
                        } else {
                            let first_w = ((u32::from(area.width) * u32::from(pct)) / 100) as u16;
                            let first_w = first_w.clamp(1, area.width - 1);
                            let second_w = area.width - first_w;
                            (
                                Rect::new(area.x, area.y, first_w, area.height),
                                Rect::new(area.x + first_w, area.y, second_w, area.height),
                            )
                        }
                    }
                    SplitDirection::Horizontal => {
                        if area.height <= 1 {
                            (area, Rect::new(area.x, area.y, area.width, 0))
                        } else {
                            let first_h = ((u32::from(area.height) * u32::from(pct)) / 100) as u16;
                            let first_h = first_h.clamp(1, area.height - 1);
                            let second_h = area.height - first_h;
                            (
                                Rect::new(area.x, area.y, area.width, first_h),
                                Rect::new(area.x, area.y + first_h, area.width, second_h),
                            )
                        }
                    }
                };
                let mut out = first.compute_rects(first_rect);
                out.extend(second.compute_rects(second_rect));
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

    pub fn contains_session(&self, target_id: &str) -> bool {
        match self {
            Self::Leaf { session_id } => session_id == target_id,
            Self::Split { first, second, .. } => {
                first.contains_session(target_id) || second.contains_session(target_id)
            }
        }
    }

    pub fn resize_pane(&mut self, target_session_id: &str, delta: i16) -> Option<u16> {
        match self {
            Self::Leaf { .. } => None,
            Self::Split {
                ratio,
                first,
                second,
                ..
            } => {
                if let Some(pct) = first.resize_pane(target_session_id, delta) {
                    return Some(pct);
                }
                if let Some(pct) = second.resize_pane(target_session_id, delta) {
                    return Some(pct);
                }
                if first.contains_session(target_session_id) {
                    *ratio = (*ratio as i16 + delta).clamp(20, 80) as u16;
                    return Some(*ratio);
                }
                if second.contains_session(target_session_id) {
                    *ratio = (*ratio as i16 - delta).clamp(20, 80) as u16;
                    return Some(100 - *ratio);
                }
                None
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

pub const LAST_SESSION_NAME: &str = "Last Session";

/// A hidden workspace whose sessions stay alive in the pool.
#[derive(Debug, Clone, Default)]
pub struct ShelvedWorkspace {
    pub display_name: String,
    pub tabs: Vec<Tab>,
    pub active_tab_idx: usize,
    pub parked_session_ids: Vec<String>,
}

#[derive(Default)]
pub struct WorkspaceManager {
    pub tabs: Vec<Tab>,
    pub active_tab_idx: usize,
    pub parked_session_ids: Vec<String>,
    pub active_workspace_name: Option<String>,
    pub dirty_since_save: bool,
    next_tab_seq: usize,
    shelved: std::collections::HashMap<String, ShelvedWorkspace>,
}

impl WorkspaceManager {
    pub fn is_active_workspace_name(&self, name: &str) -> bool {
        self.active_workspace_name
            .as_deref()
            .is_some_and(|active| active.eq_ignore_ascii_case(name))
    }

    pub fn is_current_session_unsaved(&self) -> bool {
        if self.tabs.is_empty() {
            return false;
        }
        self.dirty_since_save
            || self
                .active_workspace_name
                .as_deref()
                .is_none_or(|n| n.eq_ignore_ascii_case(LAST_SESSION_NAME))
    }

    pub fn is_shelved(&self, name: &str) -> bool {
        self.shelved.contains_key(&Self::shelve_key(name))
    }

    pub fn replace_session_id(&mut self, old_id: &str, new_id: &str) {
        replace_session_in_view(&mut self.tabs, &mut self.parked_session_ids, old_id, new_id);
        for view in self.shelved.values_mut() {
            replace_session_in_view(&mut view.tabs, &mut view.parked_session_ids, old_id, new_id);
        }
    }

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

    fn shelve_key(name: &str) -> String {
        name.to_ascii_lowercase()
    }

    /// Parks the live view under its workspace name so its agents keep
    /// running while hidden. Anonymous views have no address and are left
    /// in place for the caller to handle.
    pub fn shelve_active_view(&mut self) {
        let Some(name) = self.active_workspace_name.clone() else {
            return;
        };
        if self.tabs.is_empty() {
            return;
        }
        let view = ShelvedWorkspace {
            display_name: name.clone(),
            tabs: std::mem::take(&mut self.tabs),
            active_tab_idx: self.active_tab_idx,
            parked_session_ids: std::mem::take(&mut self.parked_session_ids),
        };
        self.shelved.insert(Self::shelve_key(&name), view);
        self.active_tab_idx = 0;
    }

    /// Restores a shelved live view, replacing the current tabs.
    pub fn restore_shelved(&mut self, name: &str) -> bool {
        let Some(view) = self.shelved.remove(&Self::shelve_key(name)) else {
            return false;
        };
        self.tabs = view.tabs;
        self.active_tab_idx = view.active_tab_idx.min(self.tabs.len().saturating_sub(1));
        self.parked_session_ids = view.parked_session_ids;
        self.dirty_since_save = false;
        true
    }

    pub fn drop_shelved(&mut self, name: &str) {
        self.shelved.remove(&Self::shelve_key(name));
    }

    /// Display name of the hidden workspace holding a session, if any.
    pub fn shelved_workspace_for_session(&self, session_id: &str) -> Option<String> {
        self.shelved
            .values()
            .find(|view| {
                view.parked_session_ids.iter().any(|id| id == session_id)
                    || view
                        .tabs
                        .iter()
                        .any(|tab| tab.root.session_ids().iter().any(|s| s == session_id))
            })
            .map(|view| view.display_name.clone())
    }

    pub fn remove_session_references(&mut self, session_id: &str) {
        purge_session_from_view(
            &mut self.tabs,
            &mut self.active_tab_idx,
            &mut self.parked_session_ids,
            session_id,
        );
        let mut emptied = Vec::new();
        for (key, view) in self.shelved.iter_mut() {
            purge_session_from_view(
                &mut view.tabs,
                &mut view.active_tab_idx,
                &mut view.parked_session_ids,
                session_id,
            );
            if view.tabs.is_empty() && view.parked_session_ids.is_empty() {
                emptied.push(key.clone());
            }
        }
        for key in emptied {
            self.shelved.remove(&key);
        }
    }

    pub fn to_snapshot(&self, name: &str, pool: &SessionPool) -> WorkspaceSnapshot {
        let mut sessions = Vec::new();
        let mut index_of = std::collections::HashMap::new();

        // Only sessions reachable from this view belong in its snapshot;
        // hidden workspaces keep their own live sessions in the pool.
        let mut referenced = std::collections::HashSet::new();
        for tab in &self.tabs {
            for id in tab.root.session_ids() {
                referenced.insert(id);
            }
            referenced.insert(tab.focused_session_id.clone());
        }
        for id in &self.parked_session_ids {
            referenced.insert(id.clone());
        }

        for s in pool.ordered_sessions() {
            if !referenced.contains(&s.id) {
                continue;
            }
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
        let snap = self.to_snapshot(LAST_SESSION_NAME, pool);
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
        let snap = self.to_snapshot(name, pool);
        Self::save_snapshot_as_named(paths, &snap)?;
        self.active_workspace_name = Some(name.to_string());
        self.dirty_since_save = false;
        Ok(())
    }

    pub fn save_snapshot_as_named(paths: &AppPaths, snap: &WorkspaceSnapshot) -> Result<()> {
        let slug = slugify_workspace_name(&snap.name);
        let file = paths.workspaces_dir.join(format!("{}.toml", slug));
        let serialized = toml::to_string_pretty(snap)?;
        write_atomic(&file, &serialized)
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
        out.sort_by(|a, b| {
            a.2.name
                .to_ascii_lowercase()
                .cmp(&b.2.name.to_ascii_lowercase())
                .then_with(|| a.2.name.cmp(&b.2.name))
        });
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

fn replace_session_in_node(node: &mut LayoutNode, old_id: &str, new_id: &str) {
    match node {
        LayoutNode::Leaf { session_id } => {
            if session_id == old_id {
                *session_id = new_id.to_string();
            }
        }
        LayoutNode::Split { first, second, .. } => {
            replace_session_in_node(first, old_id, new_id);
            replace_session_in_node(second, old_id, new_id);
        }
    }
}

fn replace_session_in_view(tabs: &mut [Tab], parked: &mut [String], old_id: &str, new_id: &str) {
    for id in parked.iter_mut() {
        if id == old_id {
            *id = new_id.to_string();
        }
    }
    for tab in tabs.iter_mut() {
        replace_session_in_node(&mut tab.root, old_id, new_id);
        if tab.focused_session_id == old_id {
            tab.focused_session_id = new_id.to_string();
        }
    }
}

fn purge_session_from_view(
    tabs: &mut Vec<Tab>,
    active_idx: &mut usize,
    parked: &mut Vec<String>,
    session_id: &str,
) {
    parked.retain(|id| id != session_id);
    let mut tab_idx = 0;
    while tab_idx < tabs.len() {
        let ids = tabs[tab_idx].root.session_ids();
        if ids.iter().any(|id| id == session_id) {
            if ids.len() <= 1 {
                tabs.remove(tab_idx);
                if *active_idx >= tabs.len() && !tabs.is_empty() {
                    *active_idx = tabs.len() - 1;
                }
                continue;
            } else {
                tabs[tab_idx].root.remove_leaf(session_id);
                if tabs[tab_idx].focused_session_id == session_id {
                    if let Some(first) = tabs[tab_idx].root.session_ids().first() {
                        tabs[tab_idx].focused_session_id = first.clone();
                    }
                }
            }
        }
        tab_idx += 1;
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
    fn test_layout_tree_resize_pane_clamps_and_targets_nearest_split() {
        let mut leaf = LayoutNode::Leaf {
            session_id: "s-only".to_string(),
        };
        assert_eq!(leaf.resize_pane("s-only", 5), None);

        let mut root = LayoutNode::Leaf {
            session_id: "s-1".to_string(),
        };
        assert!(root.split_leaf("s-1", SplitDirection::Vertical, 50, "s-2".to_string()));

        assert_eq!(root.resize_pane("s-1", 5), Some(55));
        assert_eq!(root.resize_pane("s-2", 5), Some(50));
        assert_eq!(root.resize_pane("s-2", 5), Some(55));

        for _ in 0..10 {
            root.resize_pane("s-1", 5);
        }
        assert_eq!(root.resize_pane("s-1", 5), Some(80));
        for _ in 0..15 {
            root.resize_pane("s-1", -5);
        }
        assert_eq!(root.resize_pane("s-1", -5), Some(20));

        // Nested split: resizing inner leaf must target inner split even at clamp bounds.
        assert!(root.split_leaf("s-2", SplitDirection::Horizontal, 50, "s-3".to_string()));
        assert_eq!(root.resize_pane("s-2", 5), Some(55));
        for _ in 0..10 {
            root.resize_pane("s-2", 5);
        }
        assert_eq!(root.resize_pane("s-2", 5), Some(80));
        if let LayoutNode::Split { ratio, .. } = &root {
            assert_eq!(*ratio, 20);
        } else {
            panic!("expected outer split");
        }
    }

    #[test]
    fn test_compute_rects_respects_20_80_and_80_20_bias_vertical_and_horizontal() {
        let area = Rect::new(0, 0, 100, 40);

        let v_20 = LayoutNode::Split {
            direction: SplitDirection::Vertical,
            ratio: 20,
            first: Box::new(LayoutNode::Leaf {
                session_id: "p1".to_string(),
            }),
            second: Box::new(LayoutNode::Leaf {
                session_id: "p2".to_string(),
            }),
        };
        let rects = v_20.compute_rects(area);
        assert_eq!(rects[0].1, Rect::new(0, 0, 20, 40));
        assert_eq!(rects[1].1, Rect::new(20, 0, 80, 40));

        let v_80 = LayoutNode::Split {
            direction: SplitDirection::Vertical,
            ratio: 80,
            first: Box::new(LayoutNode::Leaf {
                session_id: "p1".to_string(),
            }),
            second: Box::new(LayoutNode::Leaf {
                session_id: "p2".to_string(),
            }),
        };
        let rects = v_80.compute_rects(area);
        assert_eq!(rects[0].1, Rect::new(0, 0, 80, 40));
        assert_eq!(rects[1].1, Rect::new(80, 0, 20, 40));

        let h_20 = LayoutNode::Split {
            direction: SplitDirection::Horizontal,
            ratio: 20,
            first: Box::new(LayoutNode::Leaf {
                session_id: "p1".to_string(),
            }),
            second: Box::new(LayoutNode::Leaf {
                session_id: "p2".to_string(),
            }),
        };
        let rects = h_20.compute_rects(area);
        assert_eq!(rects[0].1, Rect::new(0, 0, 100, 8));
        assert_eq!(rects[1].1, Rect::new(0, 8, 100, 32));

        let h_80 = LayoutNode::Split {
            direction: SplitDirection::Horizontal,
            ratio: 80,
            first: Box::new(LayoutNode::Leaf {
                session_id: "p1".to_string(),
            }),
            second: Box::new(LayoutNode::Leaf {
                session_id: "p2".to_string(),
            }),
        };
        let rects = h_80.compute_rects(area);
        assert_eq!(rects[0].1, Rect::new(0, 0, 100, 32));
        assert_eq!(rects[1].1, Rect::new(0, 32, 100, 8));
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
