use crate::config::AppPaths;
use crate::keybind::KeybindEngine;
use crate::session::{SessionPool, SessionStatus};
use crate::theme::ResolvedTheme;
use crate::ui::BRAILLE_SPINNER;
use crate::widgets::pty_view::{draw_pane_scrollbar, PtyView};
use crate::workspace::WorkspaceManager;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, List, ListItem, ListState, Paragraph};
use ratatui::Frame;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SidebarFocus {
    #[default]
    Sessions,
    Workspaces,
}

#[derive(Debug, Clone, Default)]
pub struct WorkspaceUiState {
    pub sidebar_open: bool,
    pub sidebar_focused: bool,
    pub sidebar_section: SidebarFocus,
    pub selected_session_idx: usize,
    pub selected_workspace_idx: usize,
    pub toast: Option<String>,
    pub spinner_tick: usize,
    pub pane_rects: Vec<(String, Rect)>,
    pub tab_rects: Vec<(usize, Rect)>,
    pub tab_close_rects: Vec<(usize, Rect)>,
    pub sidebar_button_rect: Option<Rect>,
    pub new_tab_button_rect: Option<Rect>,
    pub split_button_rect: Option<Rect>,
    pub save_ws_button_rect: Option<Rect>,
    pub setup_button_rect: Option<Rect>,
    pub cockpit_button_rect: Option<Rect>,
    pub help_button_rect: Option<Rect>,
    pub update_button_rect: Option<Rect>,
    pub sidebar_area: Option<Rect>,
    pub sidebar_sessions_area: Option<Rect>,
    pub sidebar_workspaces_area: Option<Rect>,
    pub sidebar_session_row_rects: Vec<(usize, Rect)>,
    pub sidebar_workspace_row_rects: Vec<(usize, Rect)>,
    pub sidebar_ws_save_btn_rect: Option<Rect>,
    pub sidebar_ws_swap_btn_rect: Option<Rect>,
    pub sidebar_ws_add_btn_rect: Option<Rect>,
    pub scrollbar_drag: Option<String>,
}

pub struct WorkspaceRenderCtx<'a> {
    pub workspaces: &'a WorkspaceManager,
    pub pool: &'a SessionPool,
    pub keybinds: &'a KeybindEngine,
    pub paths: &'a AppPaths,
    pub show_bottom_bar: bool,
    pub update_available: Option<&'a str>,
    pub theme: &'a ResolvedTheme,
}

pub fn render_workspace(
    frame: &mut Frame<'_>,
    area: Rect,
    ctx: &WorkspaceRenderCtx<'_>,
    ui: &mut WorkspaceUiState,
) {
    let workspaces = ctx.workspaces;
    let pool = ctx.pool;
    let keybinds = ctx.keybinds;
    let paths = ctx.paths;
    let show_bottom_bar = ctx.show_bottom_bar;
    let theme = ctx.theme;

    frame.render_widget(
        Block::default().style(Style::default().bg(theme.base.bg).fg(theme.base.text)),
        area,
    );

    let mut constraints = vec![
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Min(4),
    ];
    if show_bottom_bar {
        constraints.push(Constraint::Length(1));
    }
    let root = Layout::default()
        .direction(Direction::Vertical)
        .constraints(constraints)
        .split(area);

    render_controls_bar(frame, root[0], ui, ctx.update_available, theme);
    render_tab_bar(frame, root[1], workspaces, pool, ui, theme);

    let main_area = root[2];
    let viewport_area = if ui.sidebar_open && main_area.width >= 48 {
        let split = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Length(32), Constraint::Min(16)])
            .split(main_area);
        ui.sidebar_area = Some(split[0]);
        render_sidebar(frame, split[0], workspaces, pool, ui, paths, theme);
        split[1]
    } else {
        ui.sidebar_area = None;
        ui.sidebar_sessions_area = None;
        ui.sidebar_workspaces_area = None;
        ui.sidebar_session_row_rects.clear();
        ui.sidebar_workspace_row_rects.clear();
        ui.sidebar_ws_save_btn_rect = None;
        ui.sidebar_ws_swap_btn_rect = None;
        ui.sidebar_ws_add_btn_rect = None;
        main_area
    };

    ui.pane_rects.clear();
    if let Some(tab) = workspaces.active_tab() {
        let rects = tab.root.compute_rects(viewport_area);
        for (session_id, pane_rect) in rects {
            let focused = tab.focused_session_id == session_id && !ui.sidebar_focused;
            let border_color = if focused {
                theme.mux.pane_border_active
            } else {
                theme.mux.pane_border_inactive
            };

            let title = if let Some(s) = pool.get(&session_id) {
                let missing_tag = if s.dir_missing { " [MISSING DIR]" } else { "" };
                let scroll_offset = s.scrollback_offset();
                let scroll_tag = if scroll_offset > 0 {
                    format!(" [SCROLL +{}]", scroll_offset)
                } else {
                    String::new()
                };
                let exit_hint = match s.status {
                    SessionStatus::Exited(Some(c)) => {
                        format!(" EXITED({}) - Ctrl+Space x to close", c)
                    }
                    SessionStatus::Exited(None) => " EXITED - Ctrl+Space x to close".to_string(),
                    _ => String::new(),
                };
                format!(
                    " {} [{}] ({}){}{}{} ",
                    s.title,
                    s.harness_id,
                    s.status.label(),
                    missing_tag,
                    scroll_tag,
                    exit_hint
                )
            } else {
                format!(" {} ", session_id)
            };

            let block = Block::default()
                .title(title)
                .borders(Borders::ALL)
                .border_style(Style::default().fg(border_color));
            let inner = block.inner(pane_rect);
            frame.render_widget(block, pane_rect);

            if let Some(session) = pool.get(&session_id) {
                if let Ok(parser) = session.parser.lock() {
                    let view = PtyView {
                        screen: parser.screen(),
                        focused,
                        fallback_bg: theme.base.bg,
                        fallback_fg: theme.base.text,
                    };
                    frame.render_widget(view, inner);
                }
                draw_pane_scrollbar(
                    frame.buffer_mut(),
                    inner,
                    session.scrollback_offset(),
                    session.scrollback_max(),
                    Style::default()
                        .fg(theme.base.accent)
                        .add_modifier(Modifier::BOLD),
                );
            }
            ui.pane_rects.push((session_id, inner));
        }
    } else {
        let empty = Paragraph::new(
            "No active tabs. Press [c] for a new tab, [k] for Launcher, or click [+] / [Launcher] above.",
        )
        .style(Style::default().fg(theme.base.secondary));
        frame.render_widget(empty, viewport_area);
    }

    if show_bottom_bar && root.len() > 3 {
        let mode = keybinds.mode_label();
        let default_hint = if ui.sidebar_focused {
            "Sidebar: Section (Tab) | Select (Up/Down) | Swap/Focus (Enter) | Add (A) | Save (S) | Delete (D) | Back (Esc)"
        } else {
            "Ctrl+Space then: SplitV (|) | SplitH (_) | Resize ([/]) | Tab (C) | Close (X) | Save (W) | Sidebar (S) | Palette (P) | Launcher (K) | Quit (Q)"
        };
        let hint = ui.toast.as_deref().unwrap_or(default_hint);
        let bar = Line::from(vec![
            Span::styled(
                format!(" {} ", mode),
                Style::default()
                    .bg(theme.base.primary)
                    .fg(theme.base.bg)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::raw(" "),
            Span::styled(hint, Style::default().fg(theme.base.secondary)),
        ]);
        frame.render_widget(Paragraph::new(bar), root[3]);
    }
}

fn render_controls_bar(
    frame: &mut Frame<'_>,
    area: Rect,
    ui: &mut WorkspaceUiState,
    update_available: Option<&str>,
    theme: &ResolvedTheme,
) {
    ui.split_button_rect = None;
    ui.help_button_rect = None;
    ui.setup_button_rect = None;
    ui.cockpit_button_rect = None;
    ui.update_button_rect = None;

    let mut spans = Vec::new();
    let mut cursor_x = area.x;

    // Unified Label (Key) left controls
    let sb_label = if ui.sidebar_open {
        " [=Sidebar (S)] "
    } else {
        " [Sidebar (S)] "
    };
    let sb_len = sb_label.len() as u16;
    ui.sidebar_button_rect = Some(Rect::new(cursor_x, area.y, sb_len, 1));
    cursor_x = cursor_x.saturating_add(sb_len);
    spans.push(Span::styled(
        sb_label,
        Style::default()
            .fg(theme.base.accent)
            .add_modifier(Modifier::BOLD),
    ));

    let split_label = " [Split (|)] ";
    let split_w = split_label.len() as u16;
    ui.split_button_rect = Some(Rect::new(cursor_x, area.y, split_w, 1));
    cursor_x = cursor_x.saturating_add(split_w);
    spans.push(Span::styled(
        split_label,
        Style::default()
            .fg(theme.base.primary)
            .add_modifier(Modifier::BOLD),
    ));

    let save_label = " [Save WS (W)] ";
    let save_w = save_label.len() as u16;
    ui.save_ws_button_rect = Some(Rect::new(cursor_x, area.y, save_w, 1));
    cursor_x = cursor_x.saturating_add(save_w);
    spans.push(Span::styled(
        save_label,
        Style::default()
            .fg(theme.base.accent)
            .add_modifier(Modifier::BOLD),
    ));

    let help_label = " [Guide (?)] ";
    let help_w = help_label.len() as u16;
    ui.help_button_rect = Some(Rect::new(cursor_x, area.y, help_w, 1));
    cursor_x = cursor_x.saturating_add(help_w);
    spans.push(Span::styled(
        help_label,
        Style::default()
            .fg(theme.base.accent)
            .add_modifier(Modifier::BOLD),
    ));

    if let Some(ver) = update_available {
        let upd_label = format!(" [Update v{} (U)] ", ver);
        let upd_w = upd_label.len() as u16;
        ui.update_button_rect = Some(Rect::new(cursor_x, area.y, upd_w, 1));
        cursor_x = cursor_x.saturating_add(upd_w);
        spans.push(Span::styled(
            upd_label,
            Style::default()
                .fg(theme.mux.status_running)
                .add_modifier(Modifier::BOLD),
        ));
    }

    // Normalized top-right 3-stage navigation pill
    let stage1 = " Setup ";
    let sep = " • ";
    let stage2 = " Launcher ";
    let stage3 = " [Workspace] ";
    let full_w = (stage1.chars().count()
        + sep.chars().count()
        + stage2.chars().count()
        + sep.chars().count()
        + stage3.chars().count()) as u16;
    let compact_w = (stage2.chars().count() + sep.chars().count() + stage3.chars().count()) as u16;
    let right_end = area.x.saturating_add(area.width);

    if cursor_x.saturating_add(2 + full_w) <= right_end {
        let nav_x = right_end.saturating_sub(full_w);
        let filler = nav_x.saturating_sub(cursor_x) as usize;
        if filler > 0 {
            spans.push(Span::raw(" ".repeat(filler)));
            cursor_x = nav_x;
        }
        let s1_w = stage1.chars().count() as u16;
        ui.setup_button_rect = Some(Rect::new(cursor_x, area.y, s1_w, 1));
        cursor_x = cursor_x.saturating_add(s1_w);
        spans.push(Span::styled(
            stage1,
            Style::default().fg(theme.base.secondary),
        ));

        cursor_x = cursor_x.saturating_add(sep.chars().count() as u16);
        spans.push(Span::styled(sep, Style::default().fg(theme.base.secondary)));

        let s2_w = stage2.chars().count() as u16;
        ui.cockpit_button_rect = Some(Rect::new(cursor_x, area.y, s2_w, 1));
        spans.push(Span::styled(
            stage2,
            Style::default()
                .fg(theme.base.accent)
                .add_modifier(Modifier::BOLD),
        ));

        spans.push(Span::styled(sep, Style::default().fg(theme.base.secondary)));
        spans.push(Span::styled(
            stage3,
            Style::default()
                .bg(theme.base.primary)
                .fg(theme.base.bg)
                .add_modifier(Modifier::BOLD),
        ));
    } else if cursor_x.saturating_add(1 + compact_w) <= right_end {
        let nav_x = right_end.saturating_sub(compact_w);
        let filler = nav_x.saturating_sub(cursor_x) as usize;
        if filler > 0 {
            spans.push(Span::raw(" ".repeat(filler)));
            cursor_x = nav_x;
        }
        let s2_w = stage2.chars().count() as u16;
        ui.cockpit_button_rect = Some(Rect::new(cursor_x, area.y, s2_w, 1));
        spans.push(Span::styled(
            stage2,
            Style::default()
                .fg(theme.base.accent)
                .add_modifier(Modifier::BOLD),
        ));
        spans.push(Span::styled(sep, Style::default().fg(theme.base.secondary)));
        spans.push(Span::styled(
            stage3,
            Style::default()
                .bg(theme.base.primary)
                .fg(theme.base.bg)
                .add_modifier(Modifier::BOLD),
        ));
    } else {
        let launcher_label = " [Launcher (K)] ";
        let launcher_w = launcher_label.len() as u16;
        ui.cockpit_button_rect = Some(Rect::new(cursor_x, area.y, launcher_w, 1));
        spans.push(Span::styled(
            launcher_label,
            Style::default()
                .fg(theme.base.accent)
                .add_modifier(Modifier::BOLD),
        ));
    }

    frame.render_widget(Paragraph::new(Line::from(spans)), area);
}

fn render_tab_bar(
    frame: &mut Frame<'_>,
    area: Rect,
    workspaces: &WorkspaceManager,
    pool: &SessionPool,
    ui: &mut WorkspaceUiState,
    theme: &ResolvedTheme,
) {
    ui.tab_rects.clear();
    ui.tab_close_rects.clear();
    let spinner = BRAILLE_SPINNER[ui.spinner_tick % BRAILLE_SPINNER.len()];

    let mut spans = Vec::new();
    let mut cursor_x = area.x;

    let prefix = " Tabs: ";
    cursor_x = cursor_x.saturating_add(prefix.len() as u16);
    spans.push(Span::styled(
        prefix,
        Style::default()
            .fg(theme.base.secondary)
            .bg(theme.mux.sidebar_bg),
    ));

    for (idx, tab) in workspaces.tabs.iter().enumerate() {
        let is_active = idx == workspaces.active_tab_idx;
        let status_dot = pool
            .get(&tab.focused_session_id)
            .map(|s| match s.status {
                SessionStatus::Running => (spinner, theme.mux.status_running),
                SessionStatus::Waiting => ("*", theme.mux.status_waiting),
                SessionStatus::Idle => ("-", theme.mux.status_idle),
                SessionStatus::Exited(_) => ("x", theme.base.secondary),
            })
            .unwrap_or(("-", theme.base.secondary));

        let label = format!(" {}:{} {} ", idx + 1, tab.title, status_dot.0);
        let label_w = label.chars().count() as u16;
        let close_label = "[x] ";
        let close_w = close_label.len() as u16;

        ui.tab_rects
            .push((idx, Rect::new(cursor_x, area.y, label_w, 1)));
        ui.tab_close_rects
            .push((idx, Rect::new(cursor_x + label_w, area.y, close_w, 1)));
        cursor_x = cursor_x.saturating_add(label_w + close_w);

        let style = if is_active {
            Style::default()
                .bg(theme.base.primary)
                .fg(theme.base.bg)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(status_dot.1).bg(theme.mux.sidebar_bg)
        };
        let close_style = if is_active {
            Style::default()
                .bg(theme.base.primary)
                .fg(theme.base.bg)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default()
                .fg(theme.base.secondary)
                .bg(theme.mux.sidebar_bg)
        };

        spans.push(Span::styled(label, style));
        spans.push(Span::styled(close_label, close_style));
        spans.push(Span::styled(" ", Style::default().bg(theme.mux.sidebar_bg)));
        cursor_x = cursor_x.saturating_add(1);
    }

    let plus_label = " [+] ";
    let plus_w = plus_label.len() as u16;
    ui.new_tab_button_rect = Some(Rect::new(cursor_x, area.y, plus_w, 1));
    spans.push(Span::styled(
        plus_label,
        Style::default()
            .fg(theme.mux.status_running)
            .bg(theme.mux.sidebar_bg)
            .add_modifier(Modifier::BOLD),
    ));

    frame.render_widget(
        Paragraph::new(Line::from(spans)).style(Style::default().bg(theme.mux.sidebar_bg)),
        area,
    );
}

fn render_sidebar(
    frame: &mut Frame<'_>,
    area: Rect,
    workspaces: &WorkspaceManager,
    pool: &SessionPool,
    ui: &mut WorkspaceUiState,
    paths: &AppPaths,
    theme: &ResolvedTheme,
) {
    ui.sidebar_session_row_rects.clear();
    ui.sidebar_workspace_row_rects.clear();
    ui.sidebar_ws_save_btn_rect = None;
    ui.sidebar_ws_swap_btn_rect = None;
    ui.sidebar_ws_add_btn_rect = None;

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Percentage(55), Constraint::Percentage(45)])
        .split(area);
    ui.sidebar_sessions_area = Some(chunks[0]);
    ui.sidebar_workspaces_area = Some(chunks[1]);

    let sessions = pool.ordered_sessions();
    let sess_count = sessions.len();
    let sess_items: Vec<ListItem<'_>> = if sessions.is_empty() {
        vec![ListItem::new("(no running sessions)")]
    } else {
        sessions
            .iter()
            .map(|s| {
                let parked = workspaces.parked_session_ids.iter().any(|id| id == &s.id);
                let tag = if parked { "PARK" } else { s.status.label() };
                ListItem::new(format!("[{}] {} ({})", tag, s.title, s.harness_id))
            })
            .collect()
    };
    let sess_border = if ui.sidebar_focused && ui.sidebar_section == SidebarFocus::Sessions {
        theme.mux.pane_border_active
    } else {
        theme.mux.pane_border_inactive
    };
    let sess_block = Block::default()
        .title(format!(" Active Sessions ({}) ", sess_count))
        .borders(Borders::ALL)
        .border_style(Style::default().fg(sess_border))
        .style(Style::default().bg(theme.mux.sidebar_bg));
    let sess_inner = sess_block.inner(chunks[0]);
    let sess_list = List::new(sess_items).block(sess_block).highlight_style(
        Style::default()
            .bg(theme.base.primary)
            .fg(theme.base.bg)
            .add_modifier(Modifier::BOLD),
    );
    let mut sess_state = ListState::default();
    if sess_count > 0 {
        sess_state.select(Some(ui.selected_session_idx.min(sess_count - 1)));
    }
    frame.render_stateful_widget(sess_list, chunks[0], &mut sess_state);
    if sess_count > 0 {
        let vis = sess_inner.height as usize;
        let off = sess_state.offset();
        for (row_offset, idx) in (off..sess_count.min(off + vis)).enumerate() {
            ui.sidebar_session_row_rects.push((
                idx,
                Rect::new(
                    sess_inner.x,
                    sess_inner.y + row_offset as u16,
                    sess_inner.width,
                    1,
                ),
            ));
        }
    }

    let named = WorkspaceManager::list_named_workspaces(paths);
    let mut ws_items = vec![ListItem::new("Last Session (auto-saved)")];
    for (_, _, snap) in &named {
        let active_tag = if workspaces.is_active_workspace_name(&snap.name) {
            " [active]"
        } else {
            ""
        };
        ws_items.push(ListItem::new(format!(
            "{} ({} tabs){}",
            snap.name,
            snap.tabs.len(),
            active_tag
        )));
    }
    let selected_ws_idx = ui.selected_workspace_idx.min(named.len());
    let can_add = selected_ws_idx > 0
        && named
            .get(selected_ws_idx - 1)
            .is_some_and(|(_, _, snap)| !workspaces.is_active_workspace_name(&snap.name));
    let can_swap = selected_ws_idx == 0 || can_add;
    let ws_title = " Workspaces ";
    let ws_border = if ui.sidebar_focused && ui.sidebar_section == SidebarFocus::Workspaces {
        theme.mux.pane_border_active
    } else {
        theme.mux.pane_border_inactive
    };
    let ws_block = Block::default()
        .title(ws_title)
        .borders(Borders::ALL)
        .border_style(Style::default().fg(ws_border))
        .style(Style::default().bg(theme.mux.sidebar_bg));
    let ws_inner = ws_block.inner(chunks[1]);
    frame.render_widget(ws_block, chunks[1]);

    if ws_inner.height > 0 {
        let ws_parts = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Min(1), Constraint::Length(1)])
            .split(ws_inner);

        let ws_count = ws_items.len();
        let ws_list = List::new(ws_items)
            .style(Style::default().bg(theme.mux.sidebar_bg))
            .highlight_style(
                Style::default()
                    .bg(theme.base.primary)
                    .fg(theme.base.bg)
                    .add_modifier(Modifier::BOLD),
            );
        let mut ws_state = ListState::default();
        ws_state.select(Some(selected_ws_idx));
        frame.render_stateful_widget(ws_list, ws_parts[0], &mut ws_state);

        let vis = ws_parts[0].height as usize;
        let off = ws_state.offset();
        for (row_offset, idx) in (off..ws_count.min(off + vis)).enumerate() {
            ui.sidebar_workspace_row_rects.push((
                idx,
                Rect::new(
                    ws_parts[0].x,
                    ws_parts[0].y + row_offset as u16,
                    ws_parts[0].width,
                    1,
                ),
            ));
        }

        let mut bx = ws_parts[1].x;
        let by = ws_parts[1].y;
        let mut btn_spans = Vec::new();
        let save_lbl = "[Save (S)]";
        let save_w = save_lbl.len() as u16;
        ui.sidebar_ws_save_btn_rect = Some(Rect::new(bx, by, save_w, 1));
        bx = bx.saturating_add(save_w);
        btn_spans.push(Span::styled(
            save_lbl,
            Style::default()
                .fg(theme.base.accent)
                .add_modifier(Modifier::BOLD),
        ));

        if can_swap {
            btn_spans.push(Span::raw(" "));
            bx = bx.saturating_add(1);
            let swap_lbl = if can_add { "[Swap]" } else { "[Swap (Enter)]" };
            let swap_w = swap_lbl.len() as u16;
            ui.sidebar_ws_swap_btn_rect = Some(Rect::new(bx, by, swap_w, 1));
            bx = bx.saturating_add(swap_w);
            btn_spans.push(Span::styled(
                swap_lbl,
                Style::default()
                    .fg(theme.base.primary)
                    .add_modifier(Modifier::BOLD),
            ));
        }

        if can_add {
            btn_spans.push(Span::raw(" "));
            bx = bx.saturating_add(1);
            let add_lbl = "[Add (A)]";
            let add_w = add_lbl.len() as u16;
            ui.sidebar_ws_add_btn_rect = Some(Rect::new(bx, by, add_w, 1));
            let _ = bx;
            btn_spans.push(Span::styled(
                add_lbl,
                Style::default()
                    .fg(theme.mux.status_running)
                    .add_modifier(Modifier::BOLD),
            ));
        }

        frame.render_widget(
            Paragraph::new(Line::from(btn_spans)).style(Style::default().bg(theme.mux.sidebar_bg)),
            ws_parts[1],
        );
    }
}
