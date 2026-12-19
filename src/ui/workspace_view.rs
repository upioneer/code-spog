use crate::config::AppPaths;
use crate::keybind::KeybindEngine;
use crate::session::{SessionPool, SessionStatus};
use crate::theme::ResolvedTheme;
use crate::ui::header::{render_unified_header, HeaderStage, HeaderTopRow, HEADER_HEIGHT};
use crate::ui::BRAILLE_SPINNER;
use crate::widgets::pty_view::{draw_pane_scrollbar, PtyView};
use crate::workspace::WorkspaceManager;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, List, ListItem, ListState, Paragraph};
use ratatui::Frame;

pub const WORKSPACE_TOP_CHROME_HEIGHT: u16 = HEADER_HEIGHT + 1;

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
    pub palette_button_rect: Option<Rect>,
    pub settings_button_rect: Option<Rect>,
    pub setup_button_rect: Option<Rect>,
    pub cockpit_button_rect: Option<Rect>,
    pub help_button_rect: Option<Rect>,
    pub quit_button_rect: Option<Rect>,
    pub update_button_rect: Option<Rect>,
    pub sidebar_area: Option<Rect>,
    pub sidebar_sessions_area: Option<Rect>,
    pub sidebar_workspaces_area: Option<Rect>,
    pub sidebar_session_row_rects: Vec<(usize, Rect)>,
    pub sidebar_workspace_row_rects: Vec<(usize, Rect)>,
    pub sidebar_sess_park_btn_rect: Option<Rect>,
    pub sidebar_sess_restart_btn_rect: Option<Rect>,
    pub sidebar_sess_kill_btn_rect: Option<Rect>,
    pub sidebar_sess_clean_btn_rect: Option<Rect>,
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
        Constraint::Length(HEADER_HEIGHT),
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

    render_workspace_header(
        frame,
        root[0],
        workspaces,
        pool,
        ui,
        ctx.update_available,
        theme,
    );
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
        ui.sidebar_sess_park_btn_rect = None;
        ui.sidebar_sess_restart_btn_rect = None;
        ui.sidebar_sess_kill_btn_rect = None;
        ui.sidebar_sess_clean_btn_rect = None;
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
            match ui.sidebar_section {
                SidebarFocus::Sessions => {
                    "Sessions: Section (Tab) | Focus (Enter) | Park (P) | Split (V) | Restart (R) | Kill (X) | Clean (C) | Back (Esc)"
                }
                SidebarFocus::Workspaces => {
                    "Workspaces: Section (Tab) | Swap (Enter) | Add (A) | Save (S) | Delete (D) | Back (Esc)"
                }
            }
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

fn render_workspace_header(
    frame: &mut Frame<'_>,
    area: Rect,
    workspaces: &WorkspaceManager,
    pool: &SessionPool,
    ui: &mut WorkspaceUiState,
    update_available: Option<&str>,
    theme: &ResolvedTheme,
) {
    ui.sidebar_button_rect = None;
    ui.split_button_rect = None;
    ui.save_ws_button_rect = None;
    ui.palette_button_rect = None;
    ui.settings_button_rect = None;
    ui.help_button_rect = None;
    ui.quit_button_rect = None;
    ui.setup_button_rect = None;
    ui.cockpit_button_rect = None;
    ui.update_button_rect = None;

    let ws_tag = workspaces
        .active_workspace_name
        .as_deref()
        .map(|name| format!("  |  WS: {}", name));
    let top = HeaderTopRow {
        active_stage: HeaderStage::Workspace,
        live_session_count: pool.ordered_sessions().len(),
        update_available,
        extra_status: ws_tag
            .as_deref()
            .map(|tag| (tag, Style::default().fg(theme.base.accent))),
    };

    let sb_label = if ui.sidebar_open {
        " [=Sidebar (S)] "
    } else {
        " [Sidebar (S)] "
    };

    let nav = render_unified_header(frame, area, &top, theme, |tb| {
        ui.sidebar_button_rect = tb.push_button(
            sb_label,
            Style::default()
                .fg(theme.base.accent)
                .add_modifier(Modifier::BOLD),
        );
        ui.split_button_rect = tb.push_button(
            " [Split (|)] ",
            Style::default()
                .fg(theme.base.primary)
                .add_modifier(Modifier::BOLD),
        );
        ui.save_ws_button_rect = tb.push_button(
            " [Save WS (W)] ",
            Style::default()
                .fg(theme.base.accent)
                .add_modifier(Modifier::BOLD),
        );
        ui.palette_button_rect =
            tb.push_button(" [Palette (P)] ", Style::default().fg(theme.base.text));
        ui.settings_button_rect =
            tb.push_button(" [Settings (,)] ", Style::default().fg(theme.base.text));
        ui.help_button_rect =
            tb.push_button(" [Guide (?)] ", Style::default().fg(theme.base.accent));
        ui.quit_button_rect =
            tb.push_button(" [Quit (Q)] ", Style::default().fg(theme.base.secondary));
    });
    ui.setup_button_rect = nav.setup;
    ui.cockpit_button_rect = nav.launcher;
    ui.update_button_rect = nav.update;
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
    ui.sidebar_sess_park_btn_rect = None;
    ui.sidebar_sess_restart_btn_rect = None;
    ui.sidebar_sess_kill_btn_rect = None;
    ui.sidebar_sess_clean_btn_rect = None;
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
    let focused_id = workspaces.focused_session_id();
    let sess_items: Vec<ListItem<'_>> = if sessions.is_empty() {
        vec![ListItem::new("(no running sessions)")]
    } else {
        sessions
            .iter()
            .map(|s| {
                let parked = workspaces.parked_session_ids.iter().any(|id| id == &s.id);
                let shelved_ws = workspaces.shelved_workspace_for_session(&s.id);
                let is_focused = focused_id == Some(s.id.as_str());
                let (tag, style) = if matches!(s.status, SessionStatus::Exited(_)) {
                    (
                        "[EXIT]".to_string(),
                        Style::default().fg(theme.base.secondary),
                    )
                } else if parked {
                    (
                        "[PARK]".to_string(),
                        Style::default().fg(theme.mux.status_waiting),
                    )
                } else if let Some(ws_name) = shelved_ws {
                    let short: String = ws_name.chars().take(6).collect();
                    (
                        format!("[BG:{}]", short),
                        Style::default().fg(theme.base.accent),
                    )
                } else if is_focused {
                    (
                        "[*]".to_string(),
                        Style::default()
                            .fg(theme.mux.status_running)
                            .add_modifier(Modifier::BOLD),
                    )
                } else {
                    ("[OPEN]".to_string(), Style::default().fg(theme.base.text))
                };
                ListItem::new(format!("{} {} ({})", tag, s.title, s.harness_id)).style(style)
            })
            .collect()
    };
    let sess_is_focused = ui.sidebar_focused && ui.sidebar_section == SidebarFocus::Sessions;
    let sess_border = if sess_is_focused {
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
    frame.render_widget(sess_block, chunks[0]);

    if sess_inner.height > 0 {
        let sess_parts = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Min(1), Constraint::Length(1)])
            .split(sess_inner);
        let sess_highlight = if sess_is_focused {
            Style::default()
                .bg(theme.base.primary)
                .fg(theme.base.bg)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default()
                .bg(theme.mux.sidebar_bg)
                .add_modifier(Modifier::BOLD)
        };
        let sess_list = List::new(sess_items)
            .style(Style::default().bg(theme.mux.sidebar_bg))
            .highlight_style(sess_highlight);
        let mut sess_state = ListState::default();
        if sess_count > 0 {
            sess_state.select(Some(ui.selected_session_idx.min(sess_count - 1)));
        }
        frame.render_stateful_widget(sess_list, sess_parts[0], &mut sess_state);
        if sess_count > 0 {
            let vis = sess_parts[0].height as usize;
            let off = sess_state.offset();
            for (row_offset, idx) in (off..sess_count.min(off + vis)).enumerate() {
                ui.sidebar_session_row_rects.push((
                    idx,
                    Rect::new(
                        sess_parts[0].x,
                        sess_parts[0].y + row_offset as u16,
                        sess_parts[0].width,
                        1,
                    ),
                ));
            }

            let sel_sess = sessions
                .get(ui.selected_session_idx.min(sess_count - 1))
                .copied();
            let sel_exited = sel_sess.is_some_and(|s| matches!(s.status, SessionStatus::Exited(_)));
            let sel_parked = sel_sess
                .is_some_and(|s| workspaces.parked_session_ids.iter().any(|id| id == &s.id));

            let mut bx = sess_parts[1].x;
            let by = sess_parts[1].y;
            let mut s_spans = Vec::new();
            if sel_exited {
                let rst_lbl = "[Rst(R)]";
                let w = rst_lbl.len() as u16;
                ui.sidebar_sess_restart_btn_rect = Some(Rect::new(bx, by, w, 1));
                bx = bx.saturating_add(w + 1);
                s_spans.push(Span::styled(
                    rst_lbl,
                    Style::default()
                        .fg(theme.base.primary)
                        .add_modifier(Modifier::BOLD),
                ));
                s_spans.push(Span::raw(" "));

                let kill_lbl = "[Kill(X)]";
                let kw = kill_lbl.len() as u16;
                ui.sidebar_sess_kill_btn_rect = Some(Rect::new(bx, by, kw, 1));
                bx = bx.saturating_add(kw + 1);
                s_spans.push(Span::styled(
                    kill_lbl,
                    Style::default()
                        .fg(theme.mux.status_waiting)
                        .add_modifier(Modifier::BOLD),
                ));
                s_spans.push(Span::raw(" "));

                let cln_lbl = "[Clean(C)]";
                let cw = cln_lbl.len() as u16;
                ui.sidebar_sess_clean_btn_rect = Some(Rect::new(bx, by, cw, 1));
                s_spans.push(Span::styled(
                    cln_lbl,
                    Style::default()
                        .fg(theme.base.accent)
                        .add_modifier(Modifier::BOLD),
                ));
            } else {
                let park_lbl = if sel_parked { "[Open]" } else { "[Park(P)]" };
                let pw = park_lbl.len() as u16;
                ui.sidebar_sess_park_btn_rect = Some(Rect::new(bx, by, pw, 1));
                bx = bx.saturating_add(pw + 1);
                s_spans.push(Span::styled(
                    park_lbl,
                    Style::default()
                        .fg(theme.base.accent)
                        .add_modifier(Modifier::BOLD),
                ));
                s_spans.push(Span::raw(" "));

                let kill_lbl = "[Kill(X)]";
                let kw = kill_lbl.len() as u16;
                ui.sidebar_sess_kill_btn_rect = Some(Rect::new(bx, by, kw, 1));
                bx = bx.saturating_add(kw + 1);
                s_spans.push(Span::styled(
                    kill_lbl,
                    Style::default()
                        .fg(theme.mux.status_waiting)
                        .add_modifier(Modifier::BOLD),
                ));
                s_spans.push(Span::raw(" "));

                let rst_lbl = "[Rst(R)]";
                let rw = rst_lbl.len() as u16;
                ui.sidebar_sess_restart_btn_rect = Some(Rect::new(bx, by, rw, 1));
                s_spans.push(Span::styled(
                    rst_lbl,
                    Style::default()
                        .fg(theme.base.primary)
                        .add_modifier(Modifier::BOLD),
                ));
            }
            frame.render_widget(
                Paragraph::new(Line::from(s_spans))
                    .style(Style::default().bg(theme.mux.sidebar_bg)),
                sess_parts[1],
            );
        }
    }

    let named = WorkspaceManager::list_named_workspaces(paths);
    let unsaved = workspaces.is_current_session_unsaved();
    let row0_item = if unsaved {
        ListItem::new("Current Unsaved Session [*]").style(
            Style::default()
                .fg(theme.mux.status_waiting)
                .add_modifier(Modifier::BOLD),
        )
    } else {
        ListItem::new("Last Session (saved)").style(Style::default().fg(theme.base.secondary))
    };
    let mut ws_items = vec![row0_item];
    let mut active_named_row: Option<usize> = None;
    for (i, (_, _, snap)) in named.iter().enumerate() {
        let is_active = workspaces.is_active_workspace_name(&snap.name);
        if is_active {
            active_named_row = Some(i + 1);
        }
        let status_tag = if is_active && workspaces.dirty_since_save {
            " [active*]"
        } else if is_active {
            " [active]"
        } else if workspaces.is_shelved(&snap.name) {
            " [live]"
        } else {
            ""
        };
        let row_style = if is_active && workspaces.dirty_since_save {
            Style::default().fg(theme.mux.status_waiting)
        } else if is_active {
            Style::default()
                .fg(theme.mux.status_running)
                .add_modifier(Modifier::BOLD)
        } else if workspaces.is_shelved(&snap.name) {
            Style::default().fg(theme.base.accent)
        } else {
            Style::default().fg(theme.base.text)
        };
        ws_items.push(
            ListItem::new(format!(
                "{} ({} tabs){}",
                snap.name,
                snap.tabs.len(),
                status_tag
            ))
            .style(row_style),
        );
    }
    let selected_ws_idx = ui.selected_workspace_idx.min(named.len());
    let can_add = selected_ws_idx > 0
        && named
            .get(selected_ws_idx - 1)
            .is_some_and(|(_, _, snap)| !workspaces.is_active_workspace_name(&snap.name));
    let can_swap = (selected_ws_idx == 0 && !unsaved) || can_add;
    let ws_is_focused = ui.sidebar_focused && ui.sidebar_section == SidebarFocus::Workspaces;
    let ws_title = " Workspaces ";
    let ws_border = if ws_is_focused {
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
        let (ws_highlight_idx, ws_highlight_style) = if ws_is_focused {
            (
                Some(selected_ws_idx),
                Style::default()
                    .bg(theme.base.primary)
                    .fg(theme.base.bg)
                    .add_modifier(Modifier::BOLD),
            )
        } else if unsaved {
            (
                Some(0),
                Style::default()
                    .bg(theme.mux.status_waiting)
                    .fg(theme.base.bg)
                    .add_modifier(Modifier::BOLD),
            )
        } else {
            (
                active_named_row,
                Style::default()
                    .bg(theme.mux.sidebar_bg)
                    .fg(theme.mux.status_running)
                    .add_modifier(Modifier::BOLD),
            )
        };
        let ws_list = List::new(ws_items)
            .style(Style::default().bg(theme.mux.sidebar_bg))
            .highlight_style(ws_highlight_style);
        let mut ws_state = ListState::default();
        ws_state.select(ws_highlight_idx);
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
