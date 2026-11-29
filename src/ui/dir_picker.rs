use crate::theme::ResolvedTheme;
use crate::ui::centered_rect;
use crate::ui::workspace_wizard::WorkspaceWizardState;
use crate::workspace::SplitDirection;
use anyhow::Result;
use directories::BaseDirs;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Clear, List, ListItem, ListState, Paragraph};
use ratatui::Frame;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DirectoryPickerFocus {
    #[default]
    BrowserList,
    PathBar,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DirectoryPickerTarget {
    OnboardingParentFolder,
    OnboardingPinnedPath,
    ManageAddParentFolder {
        return_to_settings: bool,
    },
    ManageAddPinnedPath {
        return_to_settings: bool,
    },
    ManageRelinkParentFolder {
        idx: usize,
        return_to_settings: bool,
    },
    ManageRelinkPinnedPath {
        idx: usize,
        return_to_settings: bool,
    },
    ManageRelinkRecentPath {
        idx: usize,
        return_to_settings: bool,
    },
    CockpitRelinkProject(PathBuf),
    CockpitOpenFolder,
    CockpitSetPane2Dir,
    WorkspaceOpenFolder,
    SplitModalBrowseDir {
        direction: SplitDirection,
        harness_idx: usize,
        preset_idx: usize,
    },
    WorkspaceWizardBrowseDir(Box<WorkspaceWizardState>),
    NewProjectParent,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PickerEntry {
    Parent,
    SelectCurrent,
    CreateNew,
    SwitchDrives,
    Drive(PathBuf),
    Subdir(String),
}

impl PickerEntry {
    pub fn display_label(&self) -> String {
        match self {
            Self::Parent => "[UP]  ..".to_string(),
            Self::SelectCurrent => "[SEL] Select This Folder".to_string(),
            Self::CreateNew => "[NEW] Create New Folder".to_string(),
            Self::SwitchDrives => "[DRV] Switch Drive / Root".to_string(),
            Self::Drive(p) => format!("[DRV] {}", p.display()),
            Self::Subdir(name) => format!("[DIR] {}", name),
        }
    }

    pub fn search_key(&self) -> &str {
        match self {
            Self::Subdir(name) => name.as_str(),
            Self::Parent => "..",
            _ => "",
        }
    }
}

#[derive(Debug, Clone)]
pub struct DirectoryPickerState {
    pub title: String,
    pub target: DirectoryPickerTarget,
    pub current_dir: PathBuf,
    pub showing_drives: bool,
    pub items: Vec<PickerEntry>,
    pub selected_idx: usize,
    pub focus: DirectoryPickerFocus,
    pub path_input: String,
    pub creating_folder: bool,
    pub new_folder_name: String,
    pub pending_create_path: Option<PathBuf>,
    pub typeahead: String,
    pub last_typeahead: Instant,
    pub status_msg: Option<String>,
    pub path_bar_rect: Option<Rect>,
    pub list_rect: Option<Rect>,
}

impl DirectoryPickerState {
    pub fn open(
        title: impl Into<String>,
        initial_dir: &Path,
        target: DirectoryPickerTarget,
    ) -> Self {
        let start = if initial_dir.is_dir() {
            initial_dir.to_path_buf()
        } else if let Some(anc) = nearest_existing_ancestor(initial_dir) {
            anc
        } else {
            std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
        };

        let mut state = Self {
            title: title.into(),
            target,
            path_input: clean_display_path(&start),
            current_dir: start,
            showing_drives: false,
            items: Vec::new(),
            selected_idx: 1,
            focus: DirectoryPickerFocus::BrowserList,
            creating_folder: false,
            new_folder_name: String::new(),
            pending_create_path: None,
            typeahead: String::new(),
            last_typeahead: Instant::now(),
            status_msg: None,
            path_bar_rect: None,
            list_rect: None,
        };
        state.load_directory();
        state
    }

    pub fn load_directory(&mut self) {
        self.items.clear();
        if self.showing_drives {
            for drv in list_available_drives() {
                self.items.push(PickerEntry::Drive(drv));
            }
            self.selected_idx = 0;
            return;
        }

        if self.current_dir.parent().is_some() {
            self.items.push(PickerEntry::Parent);
        } else {
            self.items.push(PickerEntry::SwitchDrives);
        }
        self.items.push(PickerEntry::SelectCurrent);
        self.items.push(PickerEntry::CreateNew);

        if let Ok(entries) = fs::read_dir(&self.current_dir) {
            let mut dirs: Vec<String> = entries
                .flatten()
                .filter_map(|e| {
                    let is_dir = e.file_type().map(|ft| ft.is_dir()).unwrap_or(false);
                    if is_dir {
                        Some(e.file_name().to_string_lossy().to_string())
                    } else {
                        None
                    }
                })
                .collect();
            dirs.sort_by_key(|a| a.to_ascii_lowercase());
            for d in dirs {
                self.items.push(PickerEntry::Subdir(d));
            }
        }

        self.selected_idx = if self.items.len() > 1 { 1 } else { 0 };
        self.path_input = clean_display_path(&self.current_dir);
    }

    pub fn go_parent(&mut self) {
        self.pending_create_path = None;
        if let Some(parent) = self.current_dir.parent() {
            self.current_dir = parent.to_path_buf();
            self.showing_drives = false;
            self.load_directory();
        } else {
            self.showing_drives = true;
            self.load_directory();
        }
    }

    pub fn apply_path_text(&mut self, text: &str) {
        let first_line = text.lines().next().unwrap_or("").trim().to_string();
        if !first_line.is_empty() {
            self.path_input = first_line;
            self.pending_create_path = None;
            self.status_msg = None;
        }
    }

    pub fn paste_from_clipboard(&mut self) {
        match arboard::Clipboard::new().and_then(|mut cb| cb.get_text()) {
            Ok(txt) => {
                let cleaned = txt.lines().next().unwrap_or("").trim();
                if cleaned.is_empty() {
                    self.status_msg = Some("Clipboard has no text to paste.".to_string());
                } else {
                    self.path_input = cleaned.to_string();
                    self.pending_create_path = None;
                    self.focus = DirectoryPickerFocus::PathBar;
                    self.status_msg =
                        Some("Pasted path from clipboard (Enter to go or create).".to_string());
                }
            }
            Err(err) => {
                self.status_msg = Some(format!("Clipboard unavailable: {}", err));
            }
        }
    }

    /// Evaluates the path bar on Enter:
    /// * Existing directory -> navigates into it (or confirms if already at that folder).
    /// * Non-existent path -> snaps browser to nearest existing ancestor and arms `pending_create_path`.
    pub fn submit_path_bar(&mut self) -> Option<PathBuf> {
        let sanitized = sanitize_user_path(&self.path_input);
        if sanitized.as_os_str().is_empty() {
            self.status_msg = Some("Enter or paste a directory path.".to_string());
            return None;
        }

        if sanitized.is_dir() {
            self.pending_create_path = None;
            let same_dir = same_path(&sanitized, &self.current_dir);
            if same_dir {
                return Some(sanitized);
            }
            self.current_dir = sanitized;
            self.showing_drives = false;
            self.load_directory();
            self.status_msg =
                Some("Navigated to directory (Enter again or [SEL] to confirm).".to_string());
            return None;
        }

        if sanitized.is_file() {
            if let Some(parent) = sanitized.parent() {
                self.current_dir = parent.to_path_buf();
                self.showing_drives = false;
                self.load_directory();
                self.status_msg =
                    Some("Path is a file; navigated to its parent folder.".to_string());
            }
            return None;
        }

        // Non-existent path: snap browser to nearest existing ancestor and offer Create & Select.
        if let Some(ancestor) = nearest_existing_ancestor(&sanitized) {
            self.current_dir = ancestor;
            self.showing_drives = false;
            self.load_directory();
            self.path_input = clean_display_path(&sanitized);
        }
        self.pending_create_path = Some(sanitized);
        self.status_msg = None;
        None
    }

    pub fn confirm_create_pending(&mut self) -> Result<Option<PathBuf>> {
        if let Some(target) = self.pending_create_path.take() {
            fs::create_dir_all(&target)?;
            self.current_dir = target.clone();
            self.load_directory();
            return Ok(Some(target));
        }
        Ok(None)
    }

    pub fn activate_selected(&mut self) -> Option<PathBuf> {
        let entry = self.items.get(self.selected_idx)?.clone();
        self.pending_create_path = None;
        match entry {
            PickerEntry::Parent => {
                self.go_parent();
                None
            }
            PickerEntry::SwitchDrives => {
                self.showing_drives = true;
                self.load_directory();
                None
            }
            PickerEntry::SelectCurrent => Some(self.current_dir.clone()),
            PickerEntry::CreateNew => {
                self.creating_folder = true;
                self.new_folder_name.clear();
                self.status_msg = None;
                None
            }
            PickerEntry::Drive(drv) => {
                self.current_dir = drv;
                self.showing_drives = false;
                self.load_directory();
                None
            }
            PickerEntry::Subdir(name) => {
                let next = self.current_dir.join(name);
                if next.is_dir() {
                    self.current_dir = next;
                    self.showing_drives = false;
                    self.load_directory();
                }
                None
            }
        }
    }

    pub fn typeahead_jump(&mut self, c: char) {
        let now = Instant::now();
        if now.duration_since(self.last_typeahead).as_secs() >= 1 {
            self.typeahead.clear();
        }
        self.typeahead.push(c.to_ascii_lowercase());
        self.last_typeahead = now;

        if let Some((idx, _)) = self.items.iter().enumerate().find(|(_, item)| {
            let key = item.search_key().to_ascii_lowercase();
            !key.is_empty() && key.starts_with(&self.typeahead)
        }) {
            self.selected_idx = idx;
        }
    }
}

/// Trims whitespace, strips surrounding quotes (`"..."`), and expands leading `~`.
pub fn sanitize_user_path(raw: &str) -> PathBuf {
    let mut s = raw.trim();
    if (s.starts_with('"') && s.ends_with('"') && s.len() >= 2)
        || (s.starts_with('\'') && s.ends_with('\'') && s.len() >= 2)
    {
        s = s[1..s.len() - 1].trim();
    }

    if s == "~" {
        if let Some(base) = BaseDirs::new() {
            return base.home_dir().to_path_buf();
        }
    } else if let Some(rest) = s.strip_prefix("~/").or_else(|| s.strip_prefix("~\\")) {
        if let Some(base) = BaseDirs::new() {
            return base.home_dir().join(rest);
        }
    }

    PathBuf::from(s)
}

/// Walks up `path` to find the nearest existing directory on disk.
pub fn nearest_existing_ancestor(path: &Path) -> Option<PathBuf> {
    for anc in path.ancestors() {
        if !anc.as_os_str().is_empty() && anc.is_dir() {
            return Some(anc.to_path_buf());
        }
    }
    None
}

pub fn list_available_drives() -> Vec<PathBuf> {
    #[cfg(windows)]
    {
        let mut drives = Vec::new();
        for letter in b'A'..=b'Z' {
            let root = PathBuf::from(format!("{}:\\", letter as char));
            if root.exists() {
                drives.push(root);
            }
        }
        drives
    }
    #[cfg(not(windows))]
    {
        vec![PathBuf::from("/")]
    }
}

pub fn clean_display_path(path: &Path) -> String {
    path.to_string_lossy().replace("\\\\?\\", "")
}

fn same_path(a: &Path, b: &Path) -> bool {
    let sa = a.to_string_lossy().replace('\\', "/");
    let sb = b.to_string_lossy().replace('\\', "/");
    sa.trim_end_matches('/')
        .eq_ignore_ascii_case(sb.trim_end_matches('/'))
}

pub fn render_directory_picker(
    frame: &mut Frame<'_>,
    area: Rect,
    state: &mut DirectoryPickerState,
    theme: &ResolvedTheme,
) {
    let popup = centered_rect(76, 74, area);
    frame.render_widget(Clear, popup);

    let outer = Block::default()
        .title(format!(" {} ", state.title))
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(theme.base.primary))
        .style(
            Style::default()
                .bg(theme.mux.sidebar_bg)
                .fg(theme.base.text),
        );
    let inner = outer.inner(popup);
    frame.render_widget(outer, popup);

    let has_banner = state.pending_create_path.is_some() || state.creating_folder;
    let banner_h = if has_banner { 3 } else { 0 };
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Length(banner_h),
            Constraint::Min(5),
            Constraint::Length(2),
        ])
        .split(inner);

    // 1. Free-form Path Bar (supports typing, Ctrl+V, and terminal paste)
    state.path_bar_rect = Some(chunks[0]);
    let bar_focused = state.focus == DirectoryPickerFocus::PathBar;
    let bar_border = if bar_focused {
        theme.base.primary
    } else {
        theme.mux.pane_border_inactive
    };
    let bar_title = if bar_focused {
        " Path Bar (Editing | Enter: Go/Create | Ctrl+V: Paste | Tab: Browse) "
    } else {
        " Path Bar (Tab or Click to type/paste path | Ctrl+V: Paste) "
    };
    let path_widget = Paragraph::new(state.path_input.as_str()).block(
        Block::default()
            .title(bar_title)
            .borders(Borders::ALL)
            .border_style(Style::default().fg(bar_border)),
    );
    frame.render_widget(path_widget, chunks[0]);
    if bar_focused && !state.creating_folder {
        let max_offset = chunks[0].width.saturating_sub(3) as usize;
        let offset = state.path_input.chars().count().min(max_offset) as u16;
        frame.set_cursor(chunks[0].x + 1 + offset, chunks[0].y + 1);
    }

    // 2. Optional Banner: Missing Path Create Prompt or New Subfolder Prompt
    if let Some(pending) = &state.pending_create_path {
        let banner = Paragraph::new(Line::from(vec![
            Span::styled(
                "[MISSING PATH] ",
                Style::default()
                    .fg(theme.mux.status_waiting)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::raw(format!("{}  |  ", pending.display())),
            Span::styled(
                "[C] Create & Select",
                Style::default()
                    .fg(theme.mux.status_running)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::raw("  |  [Esc] Keep Editing"),
        ]))
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(Style::default().fg(theme.mux.status_waiting)),
        );
        frame.render_widget(banner, chunks[1]);
    } else if state.creating_folder {
        let banner = Paragraph::new(format!("New folder name: {}", state.new_folder_name)).block(
            Block::default()
                .title(" Create Subfolder (Enter: Create, Esc: Cancel) ")
                .borders(Borders::ALL)
                .border_style(Style::default().fg(theme.mux.status_running)),
        );
        frame.render_widget(banner, chunks[1]);
        frame.set_cursor(
            chunks[1].x + 18 + state.new_folder_name.chars().count() as u16,
            chunks[1].y + 1,
        );
    }

    // 3. Folder List
    state.list_rect = Some(chunks[2]);
    let list_border = if state.focus == DirectoryPickerFocus::BrowserList {
        theme.base.primary
    } else {
        theme.mux.pane_border_inactive
    };
    let list_title = if state.showing_drives {
        " Available Drives / Roots ".to_string()
    } else {
        format!(" Folder: {} ", clean_display_path(&state.current_dir))
    };
    let list_items: Vec<ListItem<'_>> = state
        .items
        .iter()
        .map(|entry| ListItem::new(entry.display_label()))
        .collect();
    let list = List::new(list_items)
        .block(
            Block::default()
                .title(list_title)
                .borders(Borders::ALL)
                .border_style(Style::default().fg(list_border)),
        )
        .highlight_style(
            Style::default()
                .bg(theme.base.primary)
                .fg(theme.base.bg)
                .add_modifier(Modifier::BOLD),
        )
        .highlight_symbol("> ");
    let mut ls = ListState::default();
    if !state.items.is_empty() {
        ls.select(Some(state.selected_idx.min(state.items.len() - 1)));
    }
    frame.render_stateful_widget(list, chunks[2], &mut ls);

    // 4. Footer Hints
    let footer_text = state.status_msg.as_deref().unwrap_or(
        "Up/Down: Navigate | Enter: Open/Select | Space: Select Current | Backspace: Up | Tab: Path Bar | Ctrl+V: Paste | Esc: Cancel",
    );
    frame.render_widget(
        Paragraph::new(footer_text).style(Style::default().fg(theme.base.secondary)),
        chunks[3],
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn test_sanitize_user_path_strips_quotes_and_expands_tilde() {
        let quoted = sanitize_user_path("  \"C:\\dev\\Projects\\code-spog\"  ");
        assert_eq!(quoted, PathBuf::from("C:\\dev\\Projects\\code-spog"));

        let single_quoted = sanitize_user_path("'~/projects'");
        assert!(!single_quoted.to_string_lossy().contains('\''));
        if let Some(base) = BaseDirs::new() {
            assert_eq!(single_quoted, base.home_dir().join("projects"));
        }
    }

    #[test]
    fn test_nearest_ancestor_and_missing_path_create_flow() {
        let tmp = tempdir().unwrap();
        let existing = tmp.path().join("workspace");
        fs::create_dir_all(&existing).unwrap();
        let missing = existing.join("nested").join("new-repo");

        let anc = nearest_existing_ancestor(&missing).unwrap();
        assert_eq!(anc, existing);

        let mut picker = DirectoryPickerState::open(
            "Select Folder",
            tmp.path(),
            DirectoryPickerTarget::OnboardingParentFolder,
        );
        picker.apply_path_text(&missing.to_string_lossy());
        assert!(picker.submit_path_bar().is_none());
        assert_eq!(picker.pending_create_path.as_ref(), Some(&missing));
        assert!(same_path(&picker.current_dir, &existing));

        let created = picker.confirm_create_pending().unwrap().unwrap();
        assert_eq!(created, missing);
        assert!(missing.is_dir());
    }
}
