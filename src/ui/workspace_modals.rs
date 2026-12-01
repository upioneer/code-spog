use crate::config::AppPaths;
use crate::discovery::{ProjectEntry, ProjectGroup};
use crate::harness::InstalledHarness;
use crate::theme::ResolvedTheme;
use crate::ui::centered_rect;
use crate::workspace::{SplitDirection, WorkspaceManager, WorkspaceSnapshot};
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Block, BorderType, Borders, Clear, List, ListItem, ListState, Paragraph, Wrap,
};
use ratatui::Frame;
use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct SplitWithProjectState {
    pub direction: SplitDirection,
    pub project_idx: usize,
    pub custom_dir: Option<PathBuf>,
    pub harness_idx: usize,
    pub preset_idx: usize,
    pub status_msg: Option<String>,
}

impl Default for SplitWithProjectState {
    fn default() -> Self {
        Self {
            direction: SplitDirection::Vertical,
            project_idx: 0,
            custom_dir: None,
            harness_idx: 0,
            preset_idx: 0,
            status_msg: None,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct WorkspacesLauncherState {
    pub selected_idx: usize,
    pub saving_cockpit: bool,
    pub save_name_input: String,
    pub status_msg: Option<String>,
}

#[derive(Debug, Clone)]
pub enum LauncherEntry {
    ActiveTabs {
        tab_count: usize,
    },
    LastSession(WorkspaceSnapshot),
    Named {
        slug: String,
        snap: WorkspaceSnapshot,
    },
}

pub fn build_launcher_entries(
    workspaces: &WorkspaceManager,
    paths: &AppPaths,
) -> Vec<LauncherEntry> {
    let mut entries = Vec::new();
    if !workspaces.tabs.is_empty() {
        entries.push(LauncherEntry::ActiveTabs {
            tab_count: workspaces.tabs.len(),
        });
    }
    if let Some(last) = WorkspaceManager::load_last_session(paths) {
        if !last.tabs.is_empty() {
            entries.push(LauncherEntry::LastSession(last));
        }
    }
    for (slug, _, snap) in WorkspaceManager::list_named_workspaces(paths) {
        entries.push(LauncherEntry::Named { slug, snap });
    }
    entries
}

pub fn render_split_with_project(
    frame: &mut Frame<'_>,
    area: Rect,
    state: &SplitWithProjectState,
    projects: &[ProjectEntry],
    installed: &[InstalledHarness],
    theme: &ResolvedTheme,
) {
    let popup = centered_rect(82, 76, area);
    frame.render_widget(Clear, popup);

    let outer = Block::default()
        .title(" Split Pane with Another WD / Harness ")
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

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(2),
            Constraint::Min(8),
            Constraint::Length(2),
        ])
        .split(inner);

    let dir_label = match state.direction {
        SplitDirection::Vertical => "Vertical Split (50/50 side-by-side)",
        SplitDirection::Horizontal => "Horizontal Split (50/50 top/bottom)",
    };
    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled(
                "Direction [Tab]: ",
                Style::default().fg(theme.base.secondary),
            ),
            Span::styled(
                dir_label,
                Style::default()
                    .fg(theme.base.primary)
                    .add_modifier(Modifier::BOLD),
            ),
        ])),
        chunks[0],
    );

    let body = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(52), Constraint::Percentage(48)])
        .split(chunks[1]);

    // Left: Projects grouped by full-path subheader
    let clamped_idx = state.project_idx.min(projects.len().saturating_sub(1));
    let mut selected_visual_row: Option<usize> = None;
    let list_items: Vec<ListItem<'_>> = if projects.is_empty() {
        vec![ListItem::new(
            "(no discovered WDs - press [B] to browse any folder)",
        )]
    } else {
        let mut out = Vec::new();
        let mut current_group: Option<&ProjectGroup> = None;
        for (idx, p) in projects.iter().enumerate() {
            if current_group != Some(&p.group) {
                out.push(ListItem::new(Line::from(Span::styled(
                    p.group.header_label(),
                    Style::default()
                        .fg(theme.base.accent)
                        .add_modifier(Modifier::BOLD),
                ))));
                current_group = Some(&p.group);
            }
            if state.custom_dir.is_none() && idx == clamped_idx {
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
                Style::default().fg(if p.missing {
                    theme.base.secondary
                } else {
                    theme.base.text
                }),
            ));
            out.push(ListItem::new(Line::from(spans)));
        }
        out
    };
    let list = List::new(list_items)
        .block(
            Block::default()
                .title(format!(" Working Directories ({}) ", projects.len()))
                .borders(Borders::ALL)
                .border_style(Style::default().fg(theme.mux.pane_border_inactive)),
        )
        .highlight_style(
            Style::default()
                .bg(theme.base.primary)
                .fg(theme.base.bg)
                .add_modifier(Modifier::BOLD),
        )
        .highlight_symbol("> ");
    let mut ls = ListState::default();
    if let Some(row) = selected_visual_row {
        ls.select(Some(row));
    }
    frame.render_stateful_widget(list, body[0], &mut ls);

    // Right: Selected Target Preview
    let selected_path = state
        .custom_dir
        .clone()
        .or_else(|| projects.get(clamped_idx).map(|p| p.path.clone()));
    let selected_harness = installed.get(state.harness_idx.min(installed.len().saturating_sub(1)));
    let (h_label, preset_name, cmd_preview) = if let Some(h) = selected_harness {
        let all = h.def.all_presets();
        let chosen = all.get(state.preset_idx % all.len().max(1)).copied();
        let p_name = chosen
            .map(|p| p.name.clone())
            .unwrap_or_else(|| "Default".to_string());
        let args = chosen.map(|p| p.args.as_slice()).unwrap_or(&[]);
        let cmd = if args.is_empty() {
            h.def.cmd.clone()
        } else {
            format!("{} {}", h.def.cmd, args.join(" "))
        };
        (h.def.display_name.clone(), p_name, cmd)
    } else {
        (
            "Default Shell".to_string(),
            "Default".to_string(),
            "shell".to_string(),
        )
    };

    let mut info = Vec::new();
    if let Some(dir) = &selected_path {
        let source_tag = if state.custom_dir.is_some() {
            "Target WD (Browsed): "
        } else {
            "Target WD: "
        };
        info.push(Line::from(vec![
            Span::styled(source_tag, Style::default().fg(theme.base.secondary)),
            Span::styled(
                dir.display().to_string(),
                Style::default()
                    .fg(theme.base.primary)
                    .add_modifier(Modifier::BOLD),
            ),
        ]));
        if !dir.is_dir() {
            info.push(Line::from(Span::styled(
                "[MISSING] Directory does not exist on disk.",
                Style::default()
                    .fg(theme.mux.status_waiting)
                    .add_modifier(Modifier::BOLD),
            )));
        }
    } else {
        info.push(Line::from(
            "No WD selected. Press [B] to browse any folder.",
        ));
    }
    info.push(Line::from(""));
    info.push(Line::from(vec![
        Span::styled(
            "Harness [H / Left / Right]: ",
            Style::default().fg(theme.base.secondary),
        ),
        Span::styled(
            h_label,
            Style::default()
                .fg(theme.base.primary)
                .add_modifier(Modifier::BOLD),
        ),
    ]));
    info.push(Line::from(vec![
        Span::styled("Preset [P]: ", Style::default().fg(theme.base.secondary)),
        Span::styled(
            preset_name,
            Style::default()
                .fg(theme.base.accent)
                .add_modifier(Modifier::BOLD),
        ),
    ]));
    info.push(Line::from(vec![
        Span::styled("Command: ", Style::default().fg(theme.base.secondary)),
        Span::styled(
            cmd_preview,
            Style::default()
                .fg(theme.mux.status_running)
                .add_modifier(Modifier::BOLD),
        ),
    ]));
    info.push(Line::from(""));
    info.push(Line::from(Span::styled(
        "Press [B] to browse any arbitrary folder outside the list.",
        Style::default().fg(theme.base.secondary),
    )));
    info.push(Line::from(Span::styled(
        "Press [Enter] to split focused pane into this WD.",
        Style::default().fg(theme.mux.status_running),
    )));

    let detail = Paragraph::new(info).wrap(Wrap { trim: true }).block(
        Block::default()
            .title(" New Split Pane Config ")
            .borders(Borders::ALL)
            .border_style(Style::default().fg(theme.mux.pane_border_inactive)),
    );
    frame.render_widget(detail, body[1]);

    let footer = state.status_msg.as_deref().unwrap_or(
        "Up/Down: Project | Tab: Split Dir | H/Left/Right: Harness | P: Preset | B: Browse WD | Enter: Split | Esc: Cancel",
    );
    frame.render_widget(
        Paragraph::new(footer)
            .wrap(Wrap { trim: true })
            .style(Style::default().fg(theme.base.secondary)),
        chunks[2],
    );
}

pub fn render_workspaces_launcher(
    frame: &mut Frame<'_>,
    area: Rect,
    state: &WorkspacesLauncherState,
    workspaces: &WorkspaceManager,
    paths: &AppPaths,
    theme: &ResolvedTheme,
) {
    let popup = centered_rect(82, 76, area);
    frame.render_widget(Clear, popup);

    let outer = Block::default()
        .title(" Workspaces Launcher (Saved Multi-WD Layouts) ")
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

    let save_box_h = if state.saving_cockpit { 3 } else { 0 };
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Min(8),
            Constraint::Length(save_box_h),
            Constraint::Length(2),
        ])
        .split(inner);

    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(42), Constraint::Percentage(58)])
        .split(chunks[0]);

    let entries = build_launcher_entries(workspaces, paths);
    let list_items: Vec<ListItem<'_>> = if entries.is_empty() {
        vec![ListItem::new(
            "(no saved workspaces yet - press C for Wizard or N to save current setup)",
        )]
    } else {
        entries
            .iter()
            .map(|e| match e {
                LauncherEntry::ActiveTabs { tab_count } => ListItem::new(format!(
                    "[*] Active Workspace ({} tab{})",
                    tab_count,
                    if *tab_count == 1 { "" } else { "s" }
                )),
                LauncherEntry::LastSession(snap) => {
                    ListItem::new(format!("[R] Last Session ({} panes)", snap.sessions.len()))
                }
                LauncherEntry::Named { snap, .. } => {
                    let active_tag = if workspaces.is_active_workspace_name(&snap.name) {
                        " [active]"
                    } else {
                        ""
                    };
                    ListItem::new(format!(
                        "[WS] {} ({}t / {}p){}",
                        snap.name,
                        snap.tabs.len(),
                        snap.sessions.len(),
                        active_tag
                    ))
                }
            })
            .collect()
    };

    let list = List::new(list_items)
        .block(
            Block::default()
                .title(format!(" Workspaces ({}) ", entries.len()))
                .borders(Borders::ALL)
                .border_style(Style::default().fg(theme.mux.pane_border_inactive)),
        )
        .highlight_style(
            Style::default()
                .bg(theme.base.primary)
                .fg(theme.base.bg)
                .add_modifier(Modifier::BOLD),
        )
        .highlight_symbol("> ");
    let mut ls = ListState::default();
    if !entries.is_empty() {
        ls.select(Some(state.selected_idx.min(entries.len() - 1)));
    }
    frame.render_stateful_widget(list, cols[0], &mut ls);

    // Right: Selected Workspace Preview
    let mut preview_lines = Vec::new();
    let selected_entry = entries.get(state.selected_idx.min(entries.len().saturating_sub(1)));
    match selected_entry {
        Some(LauncherEntry::ActiveTabs { tab_count }) => {
            preview_lines.push(Line::from(Span::styled(
                format!(
                    "Return to currently running workspace ({} tab(s))",
                    tab_count
                ),
                Style::default()
                    .fg(theme.mux.status_running)
                    .add_modifier(Modifier::BOLD),
            )));
            preview_lines.push(Line::from(""));
            for (i, tab) in workspaces.tabs.iter().enumerate() {
                preview_lines.push(Line::from(format!(
                    "Tab {}: {} ({} pane(s))",
                    i + 1,
                    tab.title,
                    tab.root.session_ids().len()
                )));
            }
        }
        Some(LauncherEntry::LastSession(snap)) | Some(LauncherEntry::Named { snap, .. }) => {
            preview_lines.push(Line::from(vec![
                Span::styled("Workspace: ", Style::default().fg(theme.base.secondary)),
                Span::styled(
                    &snap.name,
                    Style::default()
                        .fg(theme.base.primary)
                        .add_modifier(Modifier::BOLD),
                ),
            ]));
            preview_lines.push(Line::from(format!(
                "Tabs: {}  |  Total Panes: {}",
                snap.tabs.len(),
                snap.sessions.len()
            )));
            preview_lines.push(Line::from(""));
            for (idx, sess) in snap.sessions.iter().enumerate() {
                let missing_tag = if sess.project_dir.is_dir() {
                    ""
                } else {
                    " [MISSING]"
                };
                let args_str = if sess.extra_args.is_empty() {
                    sess.preset_name.clone()
                } else {
                    format!("{} ({})", sess.preset_name, sess.extra_args.join(" "))
                };
                preview_lines.push(Line::from(vec![
                    Span::styled(
                        format!("Pane {}: ", idx + 1),
                        Style::default().fg(theme.base.secondary),
                    ),
                    Span::styled(
                        format!("{} [{}]", sess.harness_id, args_str),
                        Style::default().fg(theme.base.accent),
                    ),
                ]));
                preview_lines.push(Line::from(Span::styled(
                    format!("  {}{}", sess.project_dir.display(), missing_tag),
                    Style::default().fg(if missing_tag.is_empty() {
                        theme.base.text
                    } else {
                        theme.mux.status_waiting
                    }),
                )));
            }
        }
        None => {
            preview_lines.push(Line::from(
                "Press [C] to open the Create Workspace Wizard (define panes, harnesses & WDs directly), or [N] to save your current Cockpit setup.",
            ));
            preview_lines.push(Line::from(""));
            preview_lines.push(Line::from(
                "Tip: In Cockpit, pick Twin Agents [L], press [Tab] to configure Pane 2 (e.g. Companion Website), then save here.",
            ));
        }
    }

    let preview = Paragraph::new(preview_lines)
        .wrap(Wrap { trim: true })
        .block(
            Block::default()
                .title(" Workspace Preview ")
                .borders(Borders::ALL)
                .border_style(Style::default().fg(theme.mux.pane_border_inactive)),
        );
    frame.render_widget(preview, cols[1]);

    if state.saving_cockpit {
        let save_box = Paragraph::new(state.save_name_input.as_str()).block(
            Block::default()
                .title(" Save Current Setup as Named Workspace (Enter: Save, Esc: Cancel) ")
                .borders(Borders::ALL)
                .border_style(Style::default().fg(theme.mux.status_running)),
        );
        frame.render_widget(save_box, chunks[1]);
        let max_off = chunks[1].width.saturating_sub(3) as usize;
        let off = state.save_name_input.chars().count().min(max_off) as u16;
        frame.set_cursor(chunks[1].x + 1 + off, chunks[1].y + 1);
    }

    let can_add = matches!(
        selected_entry,
        Some(LauncherEntry::Named { snap, .. })
            if !workspaces.tabs.is_empty() && !workspaces.is_active_workspace_name(&snap.name)
    );
    let default_hint = if state.saving_cockpit {
        "Type workspace name (e.g. 'App + Website') | Enter: Save | Esc: Cancel"
    } else if can_add {
        "Enter: Launch | A: Add | C: Create Wizard | N: Save Current Setup | D: Delete Saved | Esc: Close"
    } else {
        "Enter: Launch | C: Create Wizard | N: Save Current Setup | D: Delete Saved | Esc: Close"
    };
    let footer = state.status_msg.as_deref().unwrap_or(default_hint);
    frame.render_widget(
        Paragraph::new(footer)
            .wrap(Wrap { trim: true })
            .style(Style::default().fg(theme.base.secondary)),
        chunks[2],
    );
}
