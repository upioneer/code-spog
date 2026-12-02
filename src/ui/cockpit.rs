use crate::config::normalize_project_key;
use crate::discovery::{ProjectEntry, ProjectGroup};
use crate::harness::InstalledHarness;
use crate::theme::ResolvedTheme;
use crate::workspace::{LayoutRecipe, SplitDirection};
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, List, ListItem, ListState, Paragraph, Wrap};
use ratatui::Frame;
use std::path::PathBuf;

#[derive(Debug, Clone, Default)]
pub struct Pane2Config {
    pub project_dir: Option<PathBuf>,
    pub harness_idx: Option<usize>,
    pub preset_idx: usize,
    pub custom_args: Option<Vec<String>>,
}

#[derive(Debug, Clone)]
pub struct CockpitState {
    pub search_query: String,
    pub search_active: bool,
    pub selected_project_idx: usize,
    pub selected_recipe_idx: usize,
    pub split_ratio: u16,
    pub split_direction: SplitDirection,
    pub selected_harness_idx: usize,
    pub selected_preset_idx: usize,
    pub custom_args: Option<Vec<String>>,
    pub editing_pane: usize,
    pub pane1_locked_dir: Option<PathBuf>,
    pub pane2: Pane2Config,
    pub pane1_card_rect: Option<Rect>,
    pub pane2_card_rect: Option<Rect>,
    pub setup_nav_rect: Option<Rect>,
    pub workspace_nav_rect: Option<Rect>,
    pub resume_btn_rect: Option<Rect>,
    pub new_project_btn_rect: Option<Rect>,
    pub folders_btn_rect: Option<Rect>,
    pub workspaces_btn_rect: Option<Rect>,
    pub settings_btn_rect: Option<Rect>,
    pub guide_btn_rect: Option<Rect>,
    pub quit_btn_rect: Option<Rect>,
    pub update_btn_rect: Option<Rect>,
    pub search_box_rect: Option<Rect>,
    pub project_row_rects: Vec<(usize, Rect)>,
    pub launch_btn_rect: Option<Rect>,
    pub toggle_split_btn_rect: Option<Rect>,
    pub new_ws_btn_rect: Option<Rect>,
    pub has_last_session: bool,
    pub live_session_count: usize,
    pub has_parent_folders: bool,
    pub total_recents: usize,
    pub update_available: Option<String>,
    pub status_msg: Option<String>,
}

impl Default for CockpitState {
    fn default() -> Self {
        Self {
            search_query: String::new(),
            search_active: false,
            selected_project_idx: 0,
            selected_recipe_idx: 0,
            split_ratio: 50,
            split_direction: SplitDirection::Vertical,
            selected_harness_idx: 0,
            selected_preset_idx: 0,
            custom_args: None,
            editing_pane: 0,
            pane1_locked_dir: None,
            pane2: Pane2Config::default(),
            pane1_card_rect: None,
            pane2_card_rect: None,
            setup_nav_rect: None,
            workspace_nav_rect: None,
            resume_btn_rect: None,
            new_project_btn_rect: None,
            folders_btn_rect: None,
            workspaces_btn_rect: None,
            settings_btn_rect: None,
            guide_btn_rect: None,
            quit_btn_rect: None,
            update_btn_rect: None,
            search_box_rect: None,
            project_row_rects: Vec::new(),
            launch_btn_rect: None,
            toggle_split_btn_rect: None,
            new_ws_btn_rect: None,
            has_last_session: false,
            live_session_count: 0,
            has_parent_folders: false,
            total_recents: 0,
            update_available: None,
            status_msg: None,
        }
    }
}

impl CockpitState {
    pub fn selected_recipe(&self) -> LayoutRecipe {
        let recipes = LayoutRecipe::all();
        recipes[self.selected_recipe_idx % recipes.len()]
    }

    fn clear_hit_rects(&mut self) {
        self.pane1_card_rect = None;
        self.pane2_card_rect = None;
        self.setup_nav_rect = None;
        self.workspace_nav_rect = None;
        self.resume_btn_rect = None;
        self.new_project_btn_rect = None;
        self.folders_btn_rect = None;
        self.workspaces_btn_rect = None;
        self.settings_btn_rect = None;
        self.guide_btn_rect = None;
        self.quit_btn_rect = None;
        self.update_btn_rect = None;
        self.search_box_rect = None;
        self.project_row_rects.clear();
        self.launch_btn_rect = None;
        self.toggle_split_btn_rect = None;
        self.new_ws_btn_rect = None;
    }
}

/// Push a clickable text segment onto `spans` and record its exact 1-row `Rect`.
fn push_btn_span<'a>(
    spans: &mut Vec<Span<'a>>,
    cursor_x: &mut u16,
    y: u16,
    label: &'a str,
    style: Style,
) -> Rect {
    let w = label.chars().count() as u16;
    let rect = Rect::new(*cursor_x, y, w, 1);
    *cursor_x = cursor_x.saturating_add(w);
    spans.push(Span::styled(label, style));
    rect
}

pub fn render_cockpit(
    frame: &mut Frame<'_>,
    area: Rect,
    state: &mut CockpitState,
    filtered_projects: &[&ProjectEntry],
    missing_parents: &[PathBuf],
    installed: &[InstalledHarness],
    theme: &ResolvedTheme,
) {
    state.clear_hit_rects();
    frame.render_widget(
        Block::default().style(Style::default().bg(theme.base.bg).fg(theme.base.text)),
        area,
    );

    let root = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(4),
            Constraint::Min(10),
            Constraint::Length(1),
        ])
        .split(area);

    // Top Banner: Brand + 3-Stage Breadcrumb + Clickable Action Bar
    let banner_block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(theme.mux.pane_border_active));
    let banner_inner = banner_block.inner(root[0]);
    frame.render_widget(banner_block, root[0]);

    let version = option_env!("GIT_VERSION").unwrap_or(env!("CARGO_PKG_VERSION"));
    let mut row1_spans = Vec::new();
    let mut x1 = banner_inner.x;
    let y1 = banner_inner.y;

    let brand = format!(" CODE SPOG v{} ", version);
    x1 = x1.saturating_add(brand.chars().count() as u16);
    row1_spans.push(Span::styled(
        brand,
        Style::default()
            .bg(theme.base.primary)
            .fg(theme.base.bg)
            .add_modifier(Modifier::BOLD),
    ));

    if let Some(ver) = &state.update_available {
        let sep = " | ";
        x1 = x1.saturating_add(sep.len() as u16);
        row1_spans.push(Span::styled(sep, Style::default().fg(theme.base.secondary)));
        let upd_lbl = format!(" [Update v{} (U)] ", ver);
        let upd_w = upd_lbl.chars().count() as u16;
        state.update_btn_rect = Some(Rect::new(x1, y1, upd_w, 1));
        x1 = x1.saturating_add(upd_w);
        row1_spans.push(Span::styled(
            upd_lbl,
            Style::default()
                .bg(theme.mux.status_running)
                .fg(theme.base.bg)
                .add_modifier(Modifier::BOLD),
        ));
    } else {
        let theme_info = format!("  |  Theme: {}", theme.base.name);
        x1 = x1.saturating_add(theme_info.chars().count() as u16);
        row1_spans.push(Span::styled(
            theme_info,
            Style::default().fg(theme.base.secondary),
        ));
    }
    if !missing_parents.is_empty() {
        let warn = format!("  |  [!] {} missing", missing_parents.len());
        x1 = x1.saturating_add(warn.chars().count() as u16);
        row1_spans.push(Span::styled(
            warn,
            Style::default()
                .fg(theme.mux.status_waiting)
                .add_modifier(Modifier::BOLD),
        ));
    }

    // Normalized top-right 3-stage navigation pill
    let stage1_lbl = " Setup ";
    let sep_lbl = " • ";
    let stage2_lbl = " [Launcher] ";
    let ws_lbl = if state.live_session_count > 0 {
        format!(" Workspace ({} live) ", state.live_session_count)
    } else {
        " Workspace ".to_string()
    };
    let nav_w = (stage1_lbl.chars().count()
        + sep_lbl.chars().count()
        + stage2_lbl.chars().count()
        + sep_lbl.chars().count()
        + ws_lbl.chars().count()) as u16;
    let right_end = banner_inner.x.saturating_add(banner_inner.width);
    let nav_x = right_end.saturating_sub(nav_w).max(x1.saturating_add(2));
    let filler_len = nav_x.saturating_sub(x1) as usize;
    if filler_len > 0 {
        row1_spans.push(Span::raw(" ".repeat(filler_len)));
        x1 = nav_x;
    }

    let setup_rect = push_btn_span(
        &mut row1_spans,
        &mut x1,
        y1,
        stage1_lbl,
        Style::default().fg(theme.base.secondary),
    );
    state.setup_nav_rect = Some(setup_rect);
    x1 = x1.saturating_add(sep_lbl.chars().count() as u16);
    row1_spans.push(Span::styled(
        sep_lbl,
        Style::default().fg(theme.base.secondary),
    ));

    x1 = x1.saturating_add(stage2_lbl.chars().count() as u16);
    row1_spans.push(Span::styled(
        stage2_lbl,
        Style::default()
            .bg(theme.base.primary)
            .fg(theme.base.bg)
            .add_modifier(Modifier::BOLD),
    ));
    x1 = x1.saturating_add(sep_lbl.chars().count() as u16);
    row1_spans.push(Span::styled(
        sep_lbl,
        Style::default().fg(theme.base.secondary),
    ));

    let ws_style = if state.live_session_count > 0 {
        Style::default()
            .fg(theme.mux.status_running)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(theme.base.secondary)
    };
    let ws_w = ws_lbl.chars().count() as u16;
    state.workspace_nav_rect = Some(Rect::new(x1, y1, ws_w, 1));
    row1_spans.push(Span::styled(ws_lbl, ws_style));

    // Row 2: Clickable Launcher Toolbar
    let mut row2_spans = Vec::new();
    let mut x2 = banner_inner.x;
    let y2 = banner_inner.y.saturating_add(1);

    let resume_lbl = if state.has_last_session {
        " [Resume (R)] "
    } else {
        " [No Last Session] "
    };
    let resume_style = if state.has_last_session {
        Style::default()
            .fg(theme.mux.status_running)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(theme.base.secondary)
    };
    state.resume_btn_rect = Some(push_btn_span(
        &mut row2_spans,
        &mut x2,
        y2,
        resume_lbl,
        resume_style,
    ));

    let pipe = "|";
    x2 = x2.saturating_add(1);
    row2_spans.push(Span::styled(
        pipe,
        Style::default().fg(theme.base.secondary),
    ));
    state.new_project_btn_rect = Some(push_btn_span(
        &mut row2_spans,
        &mut x2,
        y2,
        " [+ New Project] ",
        Style::default().fg(theme.base.text),
    ));

    x2 = x2.saturating_add(1);
    row2_spans.push(Span::styled(
        pipe,
        Style::default().fg(theme.base.secondary),
    ));
    let folders_style = if !state.has_parent_folders || !missing_parents.is_empty() {
        Style::default()
            .fg(theme.base.primary)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default()
            .fg(theme.base.accent)
            .add_modifier(Modifier::BOLD)
    };
    state.folders_btn_rect = Some(push_btn_span(
        &mut row2_spans,
        &mut x2,
        y2,
        " [Folders (F)] ",
        folders_style,
    ));

    x2 = x2.saturating_add(1);
    row2_spans.push(Span::styled(
        pipe,
        Style::default().fg(theme.base.secondary),
    ));
    state.workspaces_btn_rect = Some(push_btn_span(
        &mut row2_spans,
        &mut x2,
        y2,
        " [Workspaces (W)] ",
        Style::default().fg(theme.base.text),
    ));

    x2 = x2.saturating_add(1);
    row2_spans.push(Span::styled(
        pipe,
        Style::default().fg(theme.base.secondary),
    ));
    state.settings_btn_rect = Some(push_btn_span(
        &mut row2_spans,
        &mut x2,
        y2,
        " [Settings (O)] ",
        Style::default().fg(theme.base.text),
    ));

    x2 = x2.saturating_add(1);
    row2_spans.push(Span::styled(
        pipe,
        Style::default().fg(theme.base.secondary),
    ));
    state.guide_btn_rect = Some(push_btn_span(
        &mut row2_spans,
        &mut x2,
        y2,
        " [? Guide] ",
        Style::default().fg(theme.base.accent),
    ));

    x2 = x2.saturating_add(1);
    row2_spans.push(Span::styled(
        pipe,
        Style::default().fg(theme.base.secondary),
    ));
    state.quit_btn_rect = Some(push_btn_span(
        &mut row2_spans,
        &mut x2,
        y2,
        " [Quit (Q)] ",
        Style::default().fg(theme.base.secondary),
    ));

    frame.render_widget(
        Paragraph::new(vec![Line::from(row1_spans), Line::from(row2_spans)]),
        banner_inner,
    );

    // Split Body: Column X (Projects 52%) | Column Y (Configure & Launch 48%)
    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(52), Constraint::Percentage(48)])
        .split(root[1]);

    // Column X: Search + Project List + Local Keybind Bar
    let left_chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Min(5),
            Constraint::Length(1),
        ])
        .split(cols[0]);

    let search_border = if state.search_active {
        theme.base.primary
    } else {
        theme.mux.pane_border_inactive
    };
    state.search_box_rect = Some(left_chunks[0]);
    let search_box = Paragraph::new(state.search_query.as_str()).block(
        Block::default()
            .title(" Fuzzy Search (/ or click to filter, Esc to clear) ")
            .borders(Borders::ALL)
            .border_style(Style::default().fg(search_border)),
    );
    frame.render_widget(search_box, left_chunks[0]);
    if state.search_active {
        frame.set_cursor(
            left_chunks[0].x + 1 + state.search_query.len() as u16,
            left_chunks[0].y + 1,
        );
    }

    let clamped_selected = state
        .selected_project_idx
        .min(filtered_projects.len().saturating_sub(1));
    let shown_recents = filtered_projects
        .iter()
        .filter(|p| p.group == ProjectGroup::Recent)
        .count();
    let search_empty = state.search_query.trim().is_empty();
    let mut selected_visual_row: Option<usize> = None;
    let mut item_to_proj_idx: Vec<Option<usize>> = Vec::new();
    let items: Vec<ListItem<'_>> = if filtered_projects.is_empty() {
        item_to_proj_idx.push(None);
        vec![ListItem::new(
            "No projects found. Click [Folders (F)] above to add project roots.",
        )]
    } else {
        let mut out = Vec::new();
        let mut current_group: Option<&ProjectGroup> = None;
        for (proj_idx, p) in filtered_projects.iter().enumerate() {
            if current_group != Some(&p.group) {
                let header_label = match &p.group {
                    ProjectGroup::Recent if search_empty => {
                        if state.total_recents > shown_recents {
                            format!(
                                "RECENT ({} of {} | [F] all, [D/Del] remove)",
                                shown_recents, state.total_recents
                            )
                        } else {
                            format!("RECENT ({} | [D/Del] remove)", shown_recents)
                        }
                    }
                    _ => p.group.header_label(),
                };
                out.push(ListItem::new(Line::from(Span::styled(
                    header_label,
                    Style::default()
                        .fg(theme.base.accent)
                        .add_modifier(Modifier::BOLD),
                ))));
                item_to_proj_idx.push(None);
                current_group = Some(&p.group);
            }

            if proj_idx == clamped_selected {
                selected_visual_row = Some(out.len());
            }

            let mut spans = vec![Span::raw("  ")];
            if p.missing {
                spans.push(Span::styled(
                    "[MISSING] ",
                    Style::default()
                        .fg(theme.mux.status_waiting)
                        .add_modifier(Modifier::BOLD),
                ));
            }
            spans.push(Span::styled(
                p.name.clone(),
                Style::default()
                    .fg(if p.missing {
                        theme.base.secondary
                    } else {
                        theme.base.text
                    })
                    .add_modifier(Modifier::BOLD),
            ));
            if let Some(branch) = &p.git_branch {
                let dirty_mark = if p.git_dirty { "*" } else { "" };
                spans.push(Span::styled(
                    format!(" ({}{})", branch, dirty_mark),
                    Style::default().fg(theme.base.accent),
                ));
            }
            out.push(ListItem::new(Line::from(spans)));
            item_to_proj_idx.push(Some(proj_idx));
        }
        out
    };

    let recipe = state.selected_recipe();
    let unique_project_count = {
        let mut unique = std::collections::HashSet::new();
        for p in filtered_projects {
            unique.insert(normalize_project_key(&p.path).to_ascii_lowercase());
        }
        unique.len()
    };
    let projects_title = if recipe == LayoutRecipe::Solo {
        if !state.has_parent_folders {
            format!(
                " Projects ({}) - Click [Folders] to add roots ",
                unique_project_count
            )
        } else {
            format!(" Projects ({}) ", unique_project_count)
        }
    } else {
        format!(
            " Projects ({}) -> Pane {} WD ",
            unique_project_count,
            state.editing_pane + 1
        )
    };
    let list_block = Block::default()
        .title(projects_title)
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(theme.mux.pane_border_inactive));
    let list_inner = list_block.inner(left_chunks[1]);
    let list = List::new(items)
        .block(list_block)
        .highlight_style(
            Style::default()
                .bg(theme.mux.sidebar_bg)
                .fg(theme.base.primary)
                .add_modifier(Modifier::BOLD),
        )
        .highlight_symbol("> ");
    let mut ls = ListState::default();
    if let Some(row) = selected_visual_row {
        ls.select(Some(row));
    }
    frame.render_stateful_widget(list, left_chunks[1], &mut ls);

    let vis_rows = list_inner.height as usize;
    let scroll_off = ls.offset();
    for (row_offset, maybe_proj) in item_to_proj_idx
        .iter()
        .skip(scroll_off)
        .take(vis_rows)
        .enumerate()
    {
        if let Some(proj_idx) = maybe_proj {
            state.project_row_rects.push((
                *proj_idx,
                Rect::new(
                    list_inner.x,
                    list_inner.y + row_offset as u16,
                    list_inner.width,
                    1,
                ),
            ));
        }
    }

    frame.render_widget(
        Paragraph::new(
            "Projects: Select (Up/Down) | Search (/) | Pin (S) | Browse (B) | Remove (D)",
        )
        .style(Style::default().fg(theme.base.secondary)),
        left_chunks[2],
    );

    // Column Y: Inspector + Local Keybind Bar
    let right_chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(9), Constraint::Length(1)])
        .split(cols[1]);

    let selected_proj = filtered_projects
        .get(
            state
                .selected_project_idx
                .min(filtered_projects.len().saturating_sub(1)),
        )
        .copied();
    let pane1_proj: Option<&ProjectEntry> = if state.editing_pane == 1 {
        state
            .pane1_locked_dir
            .as_ref()
            .and_then(|locked| {
                let key = normalize_project_key(locked);
                filtered_projects
                    .iter()
                    .find(|p| normalize_project_key(&p.path).eq_ignore_ascii_case(&key))
                    .copied()
            })
            .or(selected_proj)
    } else {
        selected_proj
    };

    if recipe == LayoutRecipe::Solo {
        render_solo_inspector(frame, right_chunks[0], state, pane1_proj, installed, theme);
    } else {
        render_split_inspector(frame, right_chunks[0], state, pane1_proj, installed, theme);
    }

    let right_local_bar = if recipe == LayoutRecipe::Solo {
        "Config: Agent (H) | Preset (P) | Args (A) | Split (L) | Launch (Enter)"
    } else {
        "Config: Pane (Tab) | Recipe (L) | Ratio (-/+) | Orient (V) | Agent (H) | Args (P/A)"
    };
    frame.render_widget(
        Paragraph::new(right_local_bar).style(Style::default().fg(theme.base.secondary)),
        right_chunks[1],
    );

    // Bottom status bar
    let footer = state
        .status_msg
        .as_deref()
        .unwrap_or("Click any project, pane card, or toolbar button  |  [Enter] Launch Workspace  |  [?] Quick Guide");
    frame.render_widget(
        Paragraph::new(footer).style(Style::default().fg(theme.base.secondary)),
        root[2],
    );
}

fn resolved_pane1_path(state: &CockpitState, proj: &ProjectEntry) -> PathBuf {
    if state.editing_pane == 1 {
        state
            .pane1_locked_dir
            .as_ref()
            .filter(|locked| {
                !normalize_project_key(locked)
                    .eq_ignore_ascii_case(&normalize_project_key(&proj.path))
            })
            .cloned()
            .unwrap_or_else(|| proj.path.clone())
    } else {
        proj.path.clone()
    }
}

fn render_solo_inspector(
    frame: &mut Frame<'_>,
    area: Rect,
    state: &mut CockpitState,
    pane1_proj: Option<&ProjectEntry>,
    installed: &[InstalledHarness],
    theme: &ResolvedTheme,
) {
    let cards = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Min(7),
            Constraint::Length(6),
            Constraint::Length(4),
        ])
        .split(area);

    // Card 1: Global Working Directory & Repo Status
    let mut wd_lines = Vec::new();
    let is_missing = pane1_proj.map(|p| p.missing).unwrap_or(false);
    if let Some(proj) = pane1_proj {
        let p1_path = resolved_pane1_path(state, proj);
        wd_lines.push(Line::from(vec![
            Span::styled("Project: ", Style::default().fg(theme.base.secondary)),
            Span::styled(
                p1_path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or(&proj.name)
                    .to_string(),
                Style::default()
                    .fg(theme.base.primary)
                    .add_modifier(Modifier::BOLD),
            ),
        ]));
        wd_lines.push(Line::from(vec![
            Span::styled("Path: ", Style::default().fg(theme.base.secondary)),
            Span::raw(p1_path.to_string_lossy().to_string()),
        ]));
        if proj.missing {
            wd_lines.push(Line::from(Span::styled(
                "Status: [MISSING] Directory no longer exists on disk.",
                Style::default()
                    .fg(theme.mux.status_waiting)
                    .add_modifier(Modifier::BOLD),
            )));
            wd_lines.push(Line::from(Span::styled(
                "Fix: [C] Recreate | [E] Relink via Picker | [D] Remove",
                Style::default().fg(theme.base.primary),
            )));
        } else {
            let git_text = match &proj.git_branch {
                Some(b) => format!("{} ({})", b, if proj.git_dirty { "dirty" } else { "clean" }),
                None => "Not a git repo".to_string(),
            };
            wd_lines.push(Line::from(vec![
                Span::styled("Git: ", Style::default().fg(theme.base.secondary)),
                Span::styled(git_text, Style::default().fg(theme.base.accent)),
            ]));
            let badge_text = match &proj.scaffold_badge {
                Some(b) => format!(
                    "code-scaffold {} | {} skills{}",
                    b.scaffold_version.as_deref().unwrap_or("detected"),
                    b.skill_count,
                    if b.has_lockfile { "" } else { " (no lockfile)" }
                ),
                None => "No .skills folder".to_string(),
            };
            wd_lines.push(Line::from(vec![
                Span::styled("Scaffold: ", Style::default().fg(theme.base.secondary)),
                Span::styled(badge_text, Style::default().fg(theme.mux.status_running)),
            ]));
            let wd_actions = match &proj.group {
                ProjectGroup::Pinned => {
                    "WD Actions: [S] Unpin | [D/Del] Remove | [B] Browse Any WD | [F] Folders"
                }
                ProjectGroup::Recent => {
                    "WD Actions: [S] Pin | [D/Del] Remove Recent | [B] Browse Any WD | [F] Folders"
                }
                ProjectGroup::ParentFolder(_) => {
                    "WD Actions: [S] Pin | [B] Browse Any WD | [F] Manage Folders"
                }
                ProjectGroup::CurrentDir => {
                    "WD Actions: Click [Folders (F)] to add project roots for 1-click access"
                }
            };
            wd_lines.push(Line::from(Span::styled(
                wd_actions,
                Style::default().fg(theme.base.secondary),
            )));
        }
    } else {
        wd_lines.push(Line::from(
            "No project selected. Press [F] to add Parent Folders or [B] to browse any WD.",
        ));
    }

    frame.render_widget(
        Paragraph::new(wd_lines).wrap(Wrap { trim: true }).block(
            Block::default()
                .title(" Project & Working Directory ")
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(Style::default().fg(theme.mux.pane_border_active)),
        ),
        cards[0],
    );

    // Card 2: Launch Configuration
    let (harness1_label, preset1_name, preview1_cmd) = format_harness_cmd(
        installed,
        state.selected_harness_idx,
        state.selected_preset_idx,
        state.custom_args.as_deref(),
    );
    let config_lines = vec![
        Line::from(vec![
            Span::styled(
                "Layout Recipe [L]: ",
                Style::default().fg(theme.base.secondary),
            ),
            Span::styled(
                "Solo (100%)  (press [L] to add split pane)",
                Style::default()
                    .fg(theme.base.primary)
                    .add_modifier(Modifier::BOLD),
            ),
        ]),
        Line::from(vec![
            Span::styled(
                "Harness [H / Left / Right]: ",
                Style::default().fg(theme.base.secondary),
            ),
            Span::styled(
                harness1_label,
                Style::default()
                    .fg(theme.base.primary)
                    .add_modifier(Modifier::BOLD),
            ),
        ]),
        Line::from(vec![
            Span::styled(
                "Preset [P] | Custom Args [A]: ",
                Style::default().fg(theme.base.secondary),
            ),
            Span::styled(
                preset1_name,
                Style::default()
                    .fg(theme.base.accent)
                    .add_modifier(Modifier::BOLD),
            ),
        ]),
        Line::from(vec![
            Span::styled("Command: ", Style::default().fg(theme.base.secondary)),
            Span::styled(
                preview1_cmd,
                Style::default()
                    .fg(theme.mux.status_running)
                    .add_modifier(Modifier::BOLD),
            ),
        ]),
    ];
    frame.render_widget(
        Paragraph::new(config_lines)
            .wrap(Wrap { trim: true })
            .block(
                Block::default()
                    .title(" Launch Configuration ")
                    .borders(Borders::ALL)
                    .border_type(BorderType::Rounded)
                    .border_style(Style::default().fg(theme.mux.pane_border_inactive)),
            ),
        cards[1],
    );

    // Card 3: Next Steps (Clickable Primary Actions)
    render_next_steps_card(frame, cards[2], state, is_missing, true, theme);
}

fn render_split_inspector(
    frame: &mut Frame<'_>,
    area: Rect,
    state: &mut CockpitState,
    pane1_proj: Option<&ProjectEntry>,
    installed: &[InstalledHarness],
    theme: &ResolvedTheme,
) {
    let recipe = state.selected_recipe();
    let p1_pct = state.split_ratio.clamp(20, 80);
    let p2_pct = 100 - p1_pct;
    let (p1_pos, p2_pos) = match state.split_direction {
        SplitDirection::Vertical => ("Left", "Right"),
        SplitDirection::Horizontal => ("Top", "Bottom"),
    };

    let cards = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(5),
            Constraint::Min(6),
            Constraint::Min(6),
            Constraint::Length(4),
        ])
        .split(area);

    // Card 1: Global Split Layout
    let filled = (p1_pct / 5) as usize;
    let bar = format!("[{}{}]", "#".repeat(filled), "-".repeat(20 - filled));
    let orientation_label = match state.split_direction {
        SplitDirection::Vertical => format!("Vertical (Left {}% / Right {}%)", p1_pct, p2_pct),
        SplitDirection::Horizontal => {
            format!("Horizontal (Top {}% / Bottom {}%)", p1_pct, p2_pct)
        }
    };
    let layout_lines = vec![
        Line::from(vec![
            Span::styled(
                "Layout Recipe [L]: ",
                Style::default().fg(theme.base.secondary),
            ),
            Span::styled(
                recipe.label(),
                Style::default()
                    .fg(theme.base.primary)
                    .add_modifier(Modifier::BOLD),
            ),
        ]),
        Line::from(vec![
            Span::styled(
                "Split Ratio [-/+]: ",
                Style::default().fg(theme.base.secondary),
            ),
            Span::styled(
                format!("{}/{} {}", p1_pct, p2_pct, bar),
                Style::default()
                    .fg(theme.base.accent)
                    .add_modifier(Modifier::BOLD),
            ),
        ]),
        Line::from(vec![
            Span::styled(
                "Orientation [V]: ",
                Style::default().fg(theme.base.secondary),
            ),
            Span::styled(
                orientation_label,
                Style::default()
                    .fg(theme.base.primary)
                    .add_modifier(Modifier::BOLD),
            ),
        ]),
    ];
    frame.render_widget(
        Paragraph::new(layout_lines)
            .wrap(Wrap { trim: true })
            .block(
                Block::default()
                    .title(" Split Layout (Global) ")
                    .borders(Borders::ALL)
                    .border_type(BorderType::Rounded)
                    .border_style(Style::default().fg(theme.mux.pane_border_inactive)),
            ),
        cards[0],
    );

    // Card 2: Pane 1 Configuration
    let (harness1_label, preset1_name, preview1_cmd) = format_harness_cmd(
        installed,
        state.selected_harness_idx,
        state.selected_preset_idx,
        state.custom_args.as_deref(),
    );
    let mut pane1_lines = Vec::new();
    let is_p1_missing = pane1_proj.map(|p| p.missing).unwrap_or(false);
    if let Some(proj) = pane1_proj {
        let p1_path = resolved_pane1_path(state, proj);
        pane1_lines.push(Line::from(vec![
            Span::styled("Working Dir: ", Style::default().fg(theme.base.secondary)),
            Span::styled(
                p1_path.to_string_lossy().to_string(),
                Style::default().fg(if is_p1_missing {
                    theme.mux.status_waiting
                } else {
                    theme.base.text
                }),
            ),
        ]));
        if proj.missing {
            pane1_lines.push(Line::from(Span::styled(
                "[MISSING] Press [C] Recreate, [E] Relink, or [D] Remove.",
                Style::default().fg(theme.mux.status_waiting),
            )));
        }
    } else {
        pane1_lines.push(Line::from(
            "Working Dir: None selected (press [B] to browse any WD)",
        ));
    }
    pane1_lines.push(Line::from(vec![
        Span::styled("Harness [H]: ", Style::default().fg(theme.base.secondary)),
        Span::styled(
            harness1_label,
            Style::default()
                .fg(theme.base.primary)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            "  |  Preset [P]: ",
            Style::default().fg(theme.base.secondary),
        ),
        Span::styled(preset1_name, Style::default().fg(theme.base.accent)),
    ]));
    pane1_lines.push(Line::from(vec![
        Span::styled("Command: ", Style::default().fg(theme.base.secondary)),
        Span::styled(preview1_cmd, Style::default().fg(theme.mux.status_running)),
    ]));
    pane1_lines.push(Line::from(Span::styled(
        if state.editing_pane == 0
            && matches!(pane1_proj.map(|p| &p.group), Some(ProjectGroup::Recent))
        {
            "Up/Down/[B] WD | [D/Del] Rm Recent | [H] Harness"
        } else if state.editing_pane == 0 {
            "Up/Down/[B] WD | [H] Harness | [P]/[A] Args"
        } else {
            "Click or press [Tab] to edit Pane 1"
        },
        Style::default().fg(if state.editing_pane == 0 {
            theme.mux.pane_border_active
        } else {
            theme.base.secondary
        }),
    )));

    let pane1_title = if state.editing_pane == 0 {
        format!(" Pane 1 - {} ({}%) [ACTIVE] ", p1_pos, p1_pct)
    } else {
        format!(" Pane 1 - {} ({}%) (Click / Tab to edit) ", p1_pos, p1_pct)
    };
    state.pane1_card_rect = Some(cards[1]);
    frame.render_widget(
        Paragraph::new(pane1_lines).wrap(Wrap { trim: true }).block(
            Block::default()
                .title(pane1_title)
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(Style::default().fg(if state.editing_pane == 0 {
                    theme.mux.pane_border_active
                } else {
                    theme.mux.pane_border_inactive
                })),
        ),
        cards[1],
    );

    // Card 3: Pane 2 Configuration
    let wd2_text = match &state.pane2.project_dir {
        Some(p) => p.to_string_lossy().to_string(),
        None => "(Same as Pane 1 - select Pane 2 to pick 2nd WD)".to_string(),
    };
    let (h2_label, p2_label, cmd2_label) = if let Some(h2_idx) = state.pane2.harness_idx {
        format_harness_cmd(
            installed,
            h2_idx,
            state.pane2.preset_idx,
            state.pane2.custom_args.as_deref(),
        )
    } else {
        match recipe {
            LayoutRecipe::TwinAgents => {
                let (_, p1_name, cmd1) = format_harness_cmd(
                    installed,
                    state.selected_harness_idx,
                    state.selected_preset_idx,
                    state
                        .pane2
                        .custom_args
                        .as_deref()
                        .or(state.custom_args.as_deref()),
                );
                ("(Same as Pane 1)".to_string(), p1_name, cmd1)
            }
            LayoutRecipe::AgentPlusUtility => (
                "(Utility Shell)".to_string(),
                "Default".to_string(),
                "pwsh / shell".to_string(),
            ),
            LayoutRecipe::Solo => unreachable!(),
        }
    };
    let pane2_lines = vec![
        Line::from(vec![
            Span::styled("Working Dir: ", Style::default().fg(theme.base.secondary)),
            Span::styled(
                wd2_text,
                Style::default().fg(if state.pane2.project_dir.is_some() {
                    theme.base.text
                } else {
                    theme.base.secondary
                }),
            ),
        ]),
        Line::from(vec![
            Span::styled("Harness [H]: ", Style::default().fg(theme.base.secondary)),
            Span::styled(
                h2_label,
                Style::default()
                    .fg(theme.base.primary)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                "  |  Preset [P]: ",
                Style::default().fg(theme.base.secondary),
            ),
            Span::styled(p2_label, Style::default().fg(theme.base.accent)),
        ]),
        Line::from(vec![
            Span::styled("Command: ", Style::default().fg(theme.base.secondary)),
            Span::styled(cmd2_label, Style::default().fg(theme.mux.status_running)),
        ]),
        Line::from(Span::styled(
            if state.editing_pane == 1 {
                "Up/Down/[B] 2nd WD | [H] Harness | [P]/[A] Args | [X] Reset"
            } else {
                "Click or press [Tab] to edit Pane 2"
            },
            Style::default().fg(if state.editing_pane == 1 {
                theme.mux.pane_border_active
            } else {
                theme.base.secondary
            }),
        )),
    ];

    let pane2_title = if state.editing_pane == 1 {
        format!(" Pane 2 - {} ({}%) [ACTIVE] ", p2_pos, p2_pct)
    } else {
        format!(" Pane 2 - {} ({}%) (Click / Tab to edit) ", p2_pos, p2_pct)
    };
    state.pane2_card_rect = Some(cards[2]);
    frame.render_widget(
        Paragraph::new(pane2_lines).wrap(Wrap { trim: true }).block(
            Block::default()
                .title(pane2_title)
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(Style::default().fg(if state.editing_pane == 1 {
                    theme.mux.pane_border_active
                } else {
                    theme.mux.pane_border_inactive
                })),
        ),
        cards[2],
    );

    // Card 4: Next Steps (Clickable Primary Actions)
    render_next_steps_card(frame, cards[3], state, is_p1_missing, false, theme);
}

fn render_next_steps_card(
    frame: &mut Frame<'_>,
    area: Rect,
    state: &mut CockpitState,
    is_missing: bool,
    is_solo: bool,
    theme: &ResolvedTheme,
) {
    let block = Block::default()
        .title(" Next Steps ")
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(if is_missing {
            theme.mux.status_waiting
        } else {
            theme.mux.status_running
        }));
    let inner = block.inner(area);
    frame.render_widget(block, area);

    if is_missing {
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                "Resolve the missing directory above ([C] Recreate, [E] Relink, or [D] Remove) before launching.",
                Style::default().fg(theme.mux.status_waiting),
            )))
            .wrap(Wrap { trim: true }),
            inner,
        );
        return;
    }

    let mut btn_spans = Vec::new();
    let mut bx = inner.x;
    let by = inner.y;

    let launch_lbl = if is_solo {
        " [ Launch (Enter) ] "
    } else {
        " [ Launch Split (Enter) ] "
    };
    state.launch_btn_rect = Some(push_btn_span(
        &mut btn_spans,
        &mut bx,
        by,
        launch_lbl,
        Style::default()
            .bg(theme.mux.status_running)
            .fg(theme.base.bg)
            .add_modifier(Modifier::BOLD),
    ));
    btn_spans.push(Span::raw(" "));
    bx = bx.saturating_add(1);

    let split_lbl = if is_solo {
        " [+ Split (L)] "
    } else {
        " [Layout (L)] "
    };
    state.toggle_split_btn_rect = Some(push_btn_span(
        &mut btn_spans,
        &mut bx,
        by,
        split_lbl,
        Style::default()
            .fg(theme.base.primary)
            .add_modifier(Modifier::BOLD),
    ));
    btn_spans.push(Span::raw(" "));
    bx = bx.saturating_add(1);

    state.new_ws_btn_rect = Some(push_btn_span(
        &mut btn_spans,
        &mut bx,
        by,
        " [New WS (Ctrl+W)] ",
        Style::default().fg(theme.base.accent),
    ));

    let hint_line = if is_solo {
        Line::from(Span::styled(
            "Click a button above, pick a project on the left, or press [Enter]",
            Style::default().fg(theme.base.secondary),
        ))
    } else {
        Line::from(Span::styled(
            "Click Pane 1 or Pane 2 above to configure each side, then Launch",
            Style::default().fg(theme.base.secondary),
        ))
    };

    frame.render_widget(
        Paragraph::new(vec![Line::from(btn_spans), hint_line]).wrap(Wrap { trim: true }),
        inner,
    );
}

fn format_harness_cmd(
    installed: &[InstalledHarness],
    harness_idx: usize,
    preset_idx: usize,
    custom_args: Option<&[String]>,
) -> (String, String, String) {
    let Some(h) = installed.get(harness_idx.min(installed.len().saturating_sub(1))) else {
        return (
            "None detected".to_string(),
            "Default".to_string(),
            "(none)".to_string(),
        );
    };
    let h_label = h.def.display_name.clone();
    if let Some(custom) = custom_args {
        let cmd = if custom.is_empty() {
            h.def.cmd.clone()
        } else {
            format!("{} {}", h.def.cmd, custom.join(" "))
        };
        (h_label, "Custom (Builder)".to_string(), cmd)
    } else {
        let all = h.def.all_presets();
        let chosen = all.get(preset_idx % all.len().max(1)).copied();
        let p_name = chosen
            .map(|p| p.name.clone())
            .unwrap_or_else(|| "Default".to_string());
        let args = chosen.map(|p| p.args.as_slice()).unwrap_or(&[]);
        let cmd = if args.is_empty() {
            h.def.cmd.clone()
        } else {
            format!("{} {}", h.def.cmd, args.join(" "))
        };
        (h_label, p_name, cmd)
    }
}
