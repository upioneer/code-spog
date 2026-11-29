use crate::config::AppPaths;
use crate::keybind::KeybindEngine;
use crate::session::{SessionPool, SessionStatus};
use crate::theme::ResolvedTheme;
use crate::ui::BRAILLE_SPINNER;
use crate::widgets::pty_view::PtyView;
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
    pub save_ws_button_rect: Option<Rect>,
    pub cockpit_button_rect: Option<Rect>,
    pub update_button_rect: Option<Rect>,
    pub sidebar_area: Option<Rect>,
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

    let mut constraints = vec![Constraint::Length(1), Constraint::Min(4)];
    if show_bottom_bar {
        constraints.push(Constraint::Length(1));
    }
    let root = Layout::default()
        .direction(Direction::Vertical)
        .constraints(constraints)
        .split(area);

    render_top_bar(
        frame,
        root[0],
        workspaces,
        pool,
        ui,
        ctx.update_available,
        theme,
    );

    let main_area = root[1];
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
            }
            ui.pane_rects.push((session_id, inner));
        }
    } else {
        let empty = Paragraph::new(
            "No active tabs. Press [c] for a new tab, [k] for Launch Cockpit, or click [+] / [Cockpit] above.",
        )
        .style(Style::default().fg(theme.base.secondary));
        frame.render_widget(empty, viewport_area);
    }

    if show_bottom_bar && root.len() > 2 {
        let mode = keybinds.mode_label();
        let hint = ui.toast.as_deref().unwrap_or(
            "Ctrl+Space: | SplitV | _ SplitH | [/] Resize | c Tab | x Close | w Save | s Side | p Palette | k Cockpit | q Quit",
        );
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
        frame.render_widget(Paragraph::new(bar), root[2]);
    }
}

fn render_top_bar(
    frame: &mut Frame<'_>,
    area: Rect,
    workspaces: &WorkspaceManager,
    pool: &SessionPool,
    ui: &mut WorkspaceUiState,
    update_available: Option<&str>,
    theme: &ResolvedTheme,
) {
    ui.tab_rects.clear();
    ui.tab_close_rects.clear();
    let spinner = BRAILLE_SPINNER[ui.spinner_tick % BRAILLE_SPINNER.len()];

    let mut spans = Vec::new();
    let mut cursor_x = area.x;

    // Sidebar toggle button
    let sb_label = if ui.sidebar_open {
        " [=Sidebar] "
    } else {
        " [Sidebar] "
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
        spans.push(Span::raw(" "));
        cursor_x = cursor_x.saturating_add(1);
    }

    let plus_label = " [+] ";
    let plus_w = plus_label.len() as u16;
    ui.new_tab_button_rect = Some(Rect::new(cursor_x, area.y, plus_w, 1));
    cursor_x = cursor_x.saturating_add(plus_w);
    spans.push(Span::styled(
        plus_label,
        Style::default()
            .fg(theme.mux.status_running)
            .add_modifier(Modifier::BOLD),
    ));

    let save_label = " [Save WS] ";
    let save_w = save_label.len() as u16;
    ui.save_ws_button_rect = Some(Rect::new(cursor_x, area.y, save_w, 1));
    cursor_x = cursor_x.saturating_add(save_w);
    spans.push(Span::styled(
        save_label,
        Style::default()
            .fg(theme.base.accent)
            .add_modifier(Modifier::BOLD),
    ));

    let cockpit_label = " [Cockpit] ";
    let cockpit_w = cockpit_label.len() as u16;
    ui.cockpit_button_rect = Some(Rect::new(cursor_x, area.y, cockpit_w, 1));
    cursor_x = cursor_x.saturating_add(cockpit_w);
    spans.push(Span::styled(
        cockpit_label,
        Style::default()
            .fg(theme.base.secondary)
            .add_modifier(Modifier::BOLD),
    ));

    if let Some(ver) = update_available {
        let upd_label = format!(" [Update v{}] ", ver);
        let upd_w = upd_label.len() as u16;
        ui.update_button_rect = Some(Rect::new(cursor_x, area.y, upd_w, 1));
        spans.push(Span::styled(
            upd_label,
            Style::default()
                .fg(theme.mux.status_running)
                .add_modifier(Modifier::BOLD),
        ));
    } else {
        ui.update_button_rect = None;
    }

    frame.render_widget(Paragraph::new(Line::from(spans)), area);
}

fn render_sidebar(
    frame: &mut Frame<'_>,
    area: Rect,
    workspaces: &WorkspaceManager,
    pool: &SessionPool,
    ui: &WorkspaceUiState,
    paths: &AppPaths,
    theme: &ResolvedTheme,
) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Percentage(55), Constraint::Percentage(45)])
        .split(area);

    let sessions = pool.ordered_sessions();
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
    let sess_list = List::new(sess_items)
        .block(
            Block::default()
                .title(format!(" Active Sessions ({}) ", sessions.len()))
                .borders(Borders::ALL)
                .border_style(Style::default().fg(sess_border))
                .style(Style::default().bg(theme.mux.sidebar_bg)),
        )
        .highlight_style(
            Style::default()
                .bg(theme.base.primary)
                .fg(theme.base.bg)
                .add_modifier(Modifier::BOLD),
        );
    let mut sess_state = ListState::default();
    if !sessions.is_empty() {
        sess_state.select(Some(ui.selected_session_idx.min(sessions.len() - 1)));
    }
    frame.render_stateful_widget(sess_list, chunks[0], &mut sess_state);

    let named = WorkspaceManager::list_named_workspaces(paths);
    let mut ws_items = vec![ListItem::new("Last Session (auto-saved)")];
    for (_, _, snap) in &named {
        ws_items.push(ListItem::new(format!(
            "{} ({} tabs)",
            snap.name,
            snap.tabs.len()
        )));
    }
    let ws_border = if ui.sidebar_focused && ui.sidebar_section == SidebarFocus::Workspaces {
        theme.mux.pane_border_active
    } else {
        theme.mux.pane_border_inactive
    };
    let ws_list = List::new(ws_items)
        .block(
            Block::default()
                .title(" Workspaces (S:Save M:Merge) ")
                .borders(Borders::ALL)
                .border_style(Style::default().fg(ws_border))
                .style(Style::default().bg(theme.mux.sidebar_bg)),
        )
        .highlight_style(
            Style::default()
                .bg(theme.base.primary)
                .fg(theme.base.bg)
                .add_modifier(Modifier::BOLD),
        );
    let mut ws_state = ListState::default();
    ws_state.select(Some(ui.selected_workspace_idx.min(named.len())));
    frame.render_stateful_widget(ws_list, chunks[1], &mut ws_state);
}
