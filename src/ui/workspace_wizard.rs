use crate::discovery::{ProjectEntry, ProjectGroup};
use crate::harness::InstalledHarness;
use crate::theme::ResolvedTheme;
use crate::ui::centered_rect;
use crate::workspace::{SnapshotNode, SplitDirection};
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Block, BorderType, Borders, Clear, List, ListItem, ListState, Paragraph, Wrap,
};
use ratatui::Frame;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WorkspaceWizardStep {
    #[default]
    Name,
    Layout,
    Panes,
    Review,
}

impl WorkspaceWizardStep {
    pub fn index(&self) -> usize {
        match self {
            Self::Name => 0,
            Self::Layout => 1,
            Self::Panes => 2,
            Self::Review => 3,
        }
    }

    pub fn prev(&self) -> Option<Self> {
        match self {
            Self::Name => None,
            Self::Layout => Some(Self::Name),
            Self::Panes => Some(Self::Layout),
            Self::Review => Some(Self::Panes),
        }
    }

    pub fn next(&self) -> Option<Self> {
        match self {
            Self::Name => Some(Self::Layout),
            Self::Layout => Some(Self::Panes),
            Self::Panes => Some(Self::Review),
            Self::Review => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WizardLayoutTemplate {
    Solo,
    SplitVertical,
    SplitHorizontal,
    ThreePaneMainLeft,
    FourPaneGrid,
}

impl WizardLayoutTemplate {
    pub fn all() -> &'static [Self] {
        &[
            Self::Solo,
            Self::SplitVertical,
            Self::SplitHorizontal,
            Self::ThreePaneMainLeft,
            Self::FourPaneGrid,
        ]
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::Solo => "1 Pane (Solo)",
            Self::SplitVertical => "2 Panes (Side-by-Side)",
            Self::SplitHorizontal => "2 Panes (Stacked Top/Bottom)",
            Self::ThreePaneMainLeft => "3 Panes (Main Left + 2 Stacked)",
            Self::FourPaneGrid => "4 Panes (2x2 Grid)",
        }
    }

    pub fn pane_count(&self) -> usize {
        match self {
            Self::Solo => 1,
            Self::SplitVertical | Self::SplitHorizontal => 2,
            Self::ThreePaneMainLeft => 3,
            Self::FourPaneGrid => 4,
        }
    }

    pub fn supports_ratio(&self) -> bool {
        !matches!(self, Self::Solo)
    }

    pub fn ascii_diagram(&self, ratio: u16) -> Vec<String> {
        let p1 = ratio.clamp(20, 80);
        let p2 = 100 - p1;
        match self {
            Self::Solo => vec![
                "+------------------------------+".to_string(),
                "|                              |".to_string(),
                "|        Pane 1 (100%)         |".to_string(),
                "|                              |".to_string(),
                "+------------------------------+".to_string(),
            ],
            Self::SplitVertical => vec![
                "+--------------+---------------+".to_string(),
                "|              |               |".to_string(),
                format!("| Pane 1 ({:>2}%) | Pane 2 ({:>2}%)  |", p1, p2),
                "|              |               |".to_string(),
                "+--------------+---------------+".to_string(),
            ],
            Self::SplitHorizontal => vec![
                "+------------------------------+".to_string(),
                format!("|         Pane 1 ({:>2}%)         |", p1),
                "+------------------------------+".to_string(),
                format!("|         Pane 2 ({:>2}%)         |", p2),
                "+------------------------------+".to_string(),
            ],
            Self::ThreePaneMainLeft => vec![
                "+--------------+---------------+".to_string(),
                format!("|              | Pane 2 ({:>2}%)  |", p2),
                format!("| Pane 1 ({:>2}%) +---------------+", p1),
                "|              | Pane 3        |".to_string(),
                "+--------------+---------------+".to_string(),
            ],
            Self::FourPaneGrid => vec![
                "+--------------+---------------+".to_string(),
                format!("| Pane 1 ({:>2}%) | Pane 2 ({:>2}%)  |", p1, p2),
                "+--------------+---------------+".to_string(),
                "| Pane 3       | Pane 4        |".to_string(),
                "+--------------+---------------+".to_string(),
            ],
        }
    }

    pub fn build_snapshot_root(&self, split_ratio: u16) -> SnapshotNode {
        let ratio = split_ratio.clamp(20, 80);
        match self {
            Self::Solo => SnapshotNode::Leaf { session_idx: 0 },
            Self::SplitVertical => SnapshotNode::Split {
                direction: SplitDirection::Vertical,
                ratio,
                first: Box::new(SnapshotNode::Leaf { session_idx: 0 }),
                second: Box::new(SnapshotNode::Leaf { session_idx: 1 }),
            },
            Self::SplitHorizontal => SnapshotNode::Split {
                direction: SplitDirection::Horizontal,
                ratio,
                first: Box::new(SnapshotNode::Leaf { session_idx: 0 }),
                second: Box::new(SnapshotNode::Leaf { session_idx: 1 }),
            },
            Self::ThreePaneMainLeft => SnapshotNode::Split {
                direction: SplitDirection::Vertical,
                ratio,
                first: Box::new(SnapshotNode::Leaf { session_idx: 0 }),
                second: Box::new(SnapshotNode::Split {
                    direction: SplitDirection::Horizontal,
                    ratio: 50,
                    first: Box::new(SnapshotNode::Leaf { session_idx: 1 }),
                    second: Box::new(SnapshotNode::Leaf { session_idx: 2 }),
                }),
            },
            Self::FourPaneGrid => SnapshotNode::Split {
                direction: SplitDirection::Vertical,
                ratio,
                first: Box::new(SnapshotNode::Split {
                    direction: SplitDirection::Horizontal,
                    ratio: 50,
                    first: Box::new(SnapshotNode::Leaf { session_idx: 0 }),
                    second: Box::new(SnapshotNode::Leaf { session_idx: 2 }),
                }),
                second: Box::new(SnapshotNode::Split {
                    direction: SplitDirection::Horizontal,
                    ratio: 50,
                    first: Box::new(SnapshotNode::Leaf { session_idx: 1 }),
                    second: Box::new(SnapshotNode::Leaf { session_idx: 3 }),
                }),
            },
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct WizardPaneDraft {
    pub project_dir: Option<PathBuf>,
    pub harness_idx: usize,
    pub preset_idx: usize,
    pub extra_args_input: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceWizardState {
    pub step: WorkspaceWizardStep,
    pub name_input: String,
    pub layout_idx: usize,
    pub split_ratio: u16,
    pub panes: Vec<WizardPaneDraft>,
    pub active_pane: usize,
    pub project_list_idx: usize,
    pub editing_extra_args: bool,
    pub return_to_launcher: bool,
    pub pane_tab_rects: Vec<(usize, Rect)>,
    pub status_msg: Option<String>,
}

impl Default for WorkspaceWizardState {
    fn default() -> Self {
        Self::new(false)
    }
}

impl WorkspaceWizardState {
    pub fn new(return_to_launcher: bool) -> Self {
        Self {
            step: WorkspaceWizardStep::Name,
            name_input: String::new(),
            layout_idx: 1,
            split_ratio: 50,
            panes: Vec::new(),
            active_pane: 0,
            project_list_idx: 0,
            editing_extra_args: false,
            return_to_launcher,
            pane_tab_rects: Vec::new(),
            status_msg: None,
        }
    }

    pub fn selected_layout(&self) -> WizardLayoutTemplate {
        let all = WizardLayoutTemplate::all();
        all[self.layout_idx % all.len()]
    }

    pub fn ensure_pane_count(&mut self, default_dirs: &[PathBuf], default_harness_idx: usize) {
        let count = self.selected_layout().pane_count();
        while self.panes.len() < count {
            let idx = self.panes.len();
            let dir = default_dirs
                .get(idx)
                .cloned()
                .or_else(|| default_dirs.first().cloned());
            self.panes.push(WizardPaneDraft {
                project_dir: dir,
                harness_idx: default_harness_idx,
                preset_idx: 0,
                extra_args_input: String::new(),
            });
        }
        self.panes.truncate(count);
        if self.active_pane >= count {
            self.active_pane = count.saturating_sub(1);
        }
    }
}

pub fn render_workspace_wizard(
    frame: &mut Frame<'_>,
    area: Rect,
    state: &mut WorkspaceWizardState,
    projects: &[ProjectEntry],
    installed: &[InstalledHarness],
    theme: &ResolvedTheme,
) {
    state.pane_tab_rects.clear();
    let popup = centered_rect(86, 82, area);
    frame.render_widget(Clear, popup);

    let outer = Block::default()
        .title(" Create Workspace Wizard ")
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
            Constraint::Min(10),
            Constraint::Length(2),
        ])
        .split(inner);

    render_breadcrumbs(frame, chunks[0], state.step, theme);

    match state.step {
        WorkspaceWizardStep::Name => render_step_name(frame, chunks[1], state, theme),
        WorkspaceWizardStep::Layout => render_step_layout(frame, chunks[1], state, theme),
        WorkspaceWizardStep::Panes => {
            render_step_panes(frame, chunks[1], state, projects, installed, theme)
        }
        WorkspaceWizardStep::Review => {
            render_step_review(frame, chunks[1], state, installed, theme)
        }
    }

    let default_hint = match state.step {
        WorkspaceWizardStep::Name => {
            "Type workspace name | Enter: Next (Layout) | Esc: Cancel"
        }
        WorkspaceWizardStep::Layout => {
            "Up/Down: Template | -/+: Ratio | V: Toggle Vert/Horiz | Backspace: Back | Enter: Next (Panes) | Esc: Cancel"
        }
        WorkspaceWizardStep::Panes => {
            if state.editing_extra_args {
                "Type extra CLI flags (e.g. --continue) | Enter/Esc: Done editing args"
            } else {
                "Tab/1-4: Switch Pane | Up/Down: Set WD | B: Browse WD | H/Left/Right: Harness | P: Preset | A: Args | Backspace: Back | Enter: Review"
            }
        }
        WorkspaceWizardStep::Review => {
            "Enter: Save & Launch Now | S: Save Only (No Session Launch) | Backspace: Back | Esc: Cancel"
        }
    };
    let footer = state.status_msg.as_deref().unwrap_or(default_hint);
    frame.render_widget(
        Paragraph::new(footer)
            .wrap(Wrap { trim: true })
            .style(Style::default().fg(if state.status_msg.is_some() {
                theme.mux.status_waiting
            } else {
                theme.base.secondary
            })),
        chunks[2],
    );
}

fn render_breadcrumbs(
    frame: &mut Frame<'_>,
    area: Rect,
    step: WorkspaceWizardStep,
    theme: &ResolvedTheme,
) {
    let steps = [
        "1. Name",
        "2. Layout",
        "3. Configure Panes",
        "4. Review & Save",
    ];
    let active_idx = step.index();
    let mut spans = Vec::new();
    for (idx, label) in steps.iter().enumerate() {
        if idx > 0 {
            spans.push(Span::styled(
                "  |  ",
                Style::default().fg(theme.base.secondary),
            ));
        }
        let style = if idx == active_idx {
            Style::default()
                .bg(theme.base.primary)
                .fg(theme.base.bg)
                .add_modifier(Modifier::BOLD)
        } else if idx < active_idx {
            Style::default()
                .fg(theme.mux.status_running)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(theme.base.secondary)
        };
        spans.push(Span::styled(format!(" {} ", label), style));
    }
    frame.render_widget(Paragraph::new(Line::from(spans)), area);
}

fn render_step_name(
    frame: &mut Frame<'_>,
    area: Rect,
    state: &WorkspaceWizardState,
    theme: &ResolvedTheme,
) {
    let parts = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(4),
            Constraint::Length(3),
            Constraint::Min(3),
        ])
        .split(area);

    let intro = Paragraph::new(vec![
        Line::from(
            "Create a named multi-pane workspace directly without launching sessions first.",
        ),
        Line::from(""),
        Line::from("Examples: 'App + Companion Website', 'Full-Stack Trio', 'Backend + Monitor'"),
    ])
    .wrap(Wrap { trim: true })
    .style(Style::default().fg(theme.base.text));
    frame.render_widget(intro, parts[0]);

    let input_box = Paragraph::new(state.name_input.as_str()).block(
        Block::default()
            .title(" Workspace Name ")
            .borders(Borders::ALL)
            .border_style(Style::default().fg(theme.base.primary)),
    );
    frame.render_widget(input_box, parts[1]);

    let max_off = parts[1].width.saturating_sub(3) as usize;
    let cursor_off = state.name_input.chars().count().min(max_off) as u16;
    frame.set_cursor(parts[1].x + 1 + cursor_off, parts[1].y + 1);
}

fn render_step_layout(
    frame: &mut Frame<'_>,
    area: Rect,
    state: &WorkspaceWizardState,
    theme: &ResolvedTheme,
) {
    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(48), Constraint::Percentage(52)])
        .split(area);

    let templates = WizardLayoutTemplate::all();
    let items: Vec<ListItem<'_>> = templates
        .iter()
        .map(|tpl| ListItem::new(tpl.label()))
        .collect();
    let list = List::new(items)
        .block(
            Block::default()
                .title(" Pane Layout Templates ")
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
    ls.select(Some(state.layout_idx % templates.len()));
    frame.render_stateful_widget(list, cols[0], &mut ls);

    let selected = state.selected_layout();
    let p1_pct = state.split_ratio.clamp(20, 80);
    let p2_pct = 100 - p1_pct;
    let filled = (p1_pct / 5) as usize;
    let ratio_bar = format!("[{}{}]", "#".repeat(filled), "-".repeat(20 - filled));

    let mut preview_lines = Vec::new();
    preview_lines.push(Line::from(vec![
        Span::styled("Selected: ", Style::default().fg(theme.base.secondary)),
        Span::styled(
            selected.label(),
            Style::default()
                .fg(theme.base.primary)
                .add_modifier(Modifier::BOLD),
        ),
    ]));
    preview_lines.push(Line::from(format!(
        "Total Panes: {}",
        selected.pane_count()
    )));
    if selected.supports_ratio() {
        let bias_sides = match selected {
            WizardLayoutTemplate::SplitHorizontal => {
                format!("Top {}% / Bottom {}%", p1_pct, p2_pct)
            }
            _ => format!("Left {}% / Right {}%", p1_pct, p2_pct),
        };
        preview_lines.push(Line::from(vec![
            Span::styled(
                "Split Ratio [-/+]: ",
                Style::default().fg(theme.base.secondary),
            ),
            Span::styled(
                format!("{} {}", bias_sides, ratio_bar),
                Style::default()
                    .fg(theme.base.accent)
                    .add_modifier(Modifier::BOLD),
            ),
        ]));
    }
    if matches!(
        selected,
        WizardLayoutTemplate::SplitVertical | WizardLayoutTemplate::SplitHorizontal
    ) {
        preview_lines.push(Line::from(Span::styled(
            "Orientation [V]: Toggle Vertical / Horizontal",
            Style::default().fg(theme.base.secondary),
        )));
    }
    preview_lines.push(Line::from(""));
    for line in selected.ascii_diagram(state.split_ratio) {
        preview_lines.push(Line::from(Span::styled(
            line,
            Style::default().fg(theme.mux.status_running),
        )));
    }

    let preview = Paragraph::new(preview_lines)
        .wrap(Wrap { trim: true })
        .block(
            Block::default()
                .title(" Layout Preview ")
                .borders(Borders::ALL)
                .border_style(Style::default().fg(theme.mux.pane_border_inactive)),
        );
    frame.render_widget(preview, cols[1]);
}

fn render_step_panes(
    frame: &mut Frame<'_>,
    area: Rect,
    state: &mut WorkspaceWizardState,
    projects: &[ProjectEntry],
    installed: &[InstalledHarness],
    theme: &ResolvedTheme,
) {
    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(46), Constraint::Percentage(54)])
        .split(area);

    // Left: Grouped Working Directories
    let clamped_idx = state.project_list_idx.min(projects.len().saturating_sub(1));
    let mut selected_visual_row: Option<usize> = None;
    let items: Vec<ListItem<'_>> = if projects.is_empty() {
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
            if idx == clamped_idx {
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

    let wd_list = List::new(items)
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
    frame.render_stateful_widget(wd_list, cols[0], &mut ls);

    // Right: Active Pane Configuration + All Panes Summary
    let pane_count = state.panes.len().max(1);
    let active_idx = state.active_pane.min(pane_count - 1);
    let mut info = Vec::new();

    let detail_block = Block::default()
        .title(format!(
            " Configure Pane {} of {} (Click tab or Tab) ",
            active_idx + 1,
            pane_count
        ))
        .borders(Borders::ALL)
        .border_style(Style::default().fg(theme.base.accent));
    let detail_inner = detail_block.inner(cols[1]);

    let mut tab_spans = Vec::new();
    let mut cursor_x = detail_inner.x;
    for i in 0..state.panes.len() {
        if i > 0 {
            tab_spans.push(Span::raw(" "));
            cursor_x = cursor_x.saturating_add(1);
        }
        let is_active = i == active_idx;
        let label = format!(" Pane {} ", i + 1);
        let label_w = label.chars().count() as u16;
        if cursor_x < detail_inner.x + detail_inner.width && detail_inner.height > 0 {
            state
                .pane_tab_rects
                .push((i, Rect::new(cursor_x, detail_inner.y, label_w, 1)));
        }
        cursor_x = cursor_x.saturating_add(label_w);
        let style = if is_active {
            Style::default()
                .bg(theme.base.primary)
                .fg(theme.base.bg)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default()
                .fg(theme.base.secondary)
                .bg(theme.mux.sidebar_bg)
        };
        tab_spans.push(Span::styled(label, style));
    }
    info.push(Line::from(tab_spans));
    info.push(Line::from(""));

    if let Some(pane) = state.panes.get(active_idx) {
        let wd_str = pane
            .project_dir
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "(Not set - Up/Down or press [B] to browse)".to_string());
        info.push(Line::from(vec![
            Span::styled("Pane WD: ", Style::default().fg(theme.base.secondary)),
            Span::styled(
                wd_str,
                Style::default()
                    .fg(theme.base.primary)
                    .add_modifier(Modifier::BOLD),
            ),
        ]));

        let (h_name, preset_name, cmd_preview) = format_pane_preview(pane, installed);
        info.push(Line::from(vec![
            Span::styled(
                "Harness [H / Left / Right]: ",
                Style::default().fg(theme.base.secondary),
            ),
            Span::styled(
                h_name,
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

        let args_display = if pane.extra_args_input.trim().is_empty() {
            if state.editing_extra_args {
                "_".to_string()
            } else {
                "(none)".to_string()
            }
        } else if state.editing_extra_args {
            format!("{}_", pane.extra_args_input)
        } else {
            pane.extra_args_input.clone()
        };
        info.push(Line::from(vec![
            Span::styled(
                if state.editing_extra_args {
                    "Extra Args [EDITING - Enter to finish]: "
                } else {
                    "Extra Args [A]: "
                },
                Style::default().fg(if state.editing_extra_args {
                    theme.mux.status_running
                } else {
                    theme.base.secondary
                }),
            ),
            Span::styled(
                args_display,
                Style::default().fg(if state.editing_extra_args {
                    theme.base.primary
                } else {
                    theme.base.text
                }),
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
    }

    info.push(Line::from(""));
    info.push(Line::from(Span::styled(
        "--- All Panes Overview ---",
        Style::default()
            .fg(theme.base.accent)
            .add_modifier(Modifier::BOLD),
    )));
    for (idx, pane) in state.panes.iter().enumerate() {
        let (h_name, preset_name, _) = format_pane_preview(pane, installed);
        let wd_short = pane
            .project_dir
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "(unset)".to_string());
        info.push(Line::from(vec![
            Span::styled(
                format!("P{}: ", idx + 1),
                Style::default()
                    .fg(if idx == active_idx {
                        theme.base.primary
                    } else {
                        theme.base.secondary
                    })
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!("{} [{}] -> ", h_name, preset_name),
                Style::default(),
            ),
            Span::raw(wd_short),
        ]));
    }

    let detail = Paragraph::new(info)
        .wrap(Wrap { trim: true })
        .block(detail_block);
    frame.render_widget(detail, cols[1]);
}

fn render_step_review(
    frame: &mut Frame<'_>,
    area: Rect,
    state: &WorkspaceWizardState,
    installed: &[InstalledHarness],
    theme: &ResolvedTheme,
) {
    let layout = state.selected_layout();
    let p1_pct = state.split_ratio.clamp(20, 80);
    let mut lines = Vec::new();
    lines.push(Line::from(vec![
        Span::styled(
            "Workspace Name: ",
            Style::default().fg(theme.base.secondary),
        ),
        Span::styled(
            state.name_input.trim(),
            Style::default()
                .fg(theme.base.primary)
                .add_modifier(Modifier::BOLD),
        ),
    ]));
    let ratio_desc = if layout.supports_ratio() {
        format!("{} ({}/{})", layout.label(), p1_pct, 100 - p1_pct)
    } else {
        layout.label().to_string()
    };
    lines.push(Line::from(vec![
        Span::styled("Layout: ", Style::default().fg(theme.base.secondary)),
        Span::styled(ratio_desc, Style::default().fg(theme.base.accent)),
    ]));
    lines.push(Line::from(""));

    for (idx, pane) in state.panes.iter().enumerate() {
        let (h_name, preset_name, cmd_preview) = format_pane_preview(pane, installed);
        let (wd_text, missing) = match &pane.project_dir {
            Some(p) => (p.display().to_string(), !p.is_dir()),
            None => ("(No WD set)".to_string(), true),
        };
        lines.push(Line::from(vec![
            Span::styled(
                format!("Pane {}: ", idx + 1),
                Style::default()
                    .fg(theme.base.primary)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!("{} [{}]  |  {}", h_name, preset_name, cmd_preview),
                Style::default().fg(theme.base.accent),
            ),
        ]));
        lines.push(Line::from(Span::styled(
            if missing {
                format!("  {} [MISSING]", wd_text)
            } else {
                format!("  {}", wd_text)
            },
            Style::default().fg(if missing {
                theme.mux.status_waiting
            } else {
                theme.base.text
            }),
        )));
    }

    lines.push(Line::from(""));
    lines.push(Line::from(vec![
        Span::styled(
            "[Enter] Save & Launch Workspace Now",
            Style::default()
                .fg(theme.mux.status_running)
                .add_modifier(Modifier::BOLD),
        ),
        Span::raw("   |   "),
        Span::styled(
            "[S] Save Only (Without Launching)",
            Style::default()
                .fg(theme.base.primary)
                .add_modifier(Modifier::BOLD),
        ),
    ]));

    let box_widget = Paragraph::new(lines).wrap(Wrap { trim: true }).block(
        Block::default()
            .title(" Review Workspace Configuration ")
            .borders(Borders::ALL)
            .border_style(Style::default().fg(theme.mux.pane_border_inactive)),
    );
    frame.render_widget(box_widget, area);
}

fn format_pane_preview(
    pane: &WizardPaneDraft,
    installed: &[InstalledHarness],
) -> (String, String, String) {
    let Some(h) = installed.get(pane.harness_idx.min(installed.len().saturating_sub(1))) else {
        return (
            "Default Shell".to_string(),
            "Default".to_string(),
            "shell".to_string(),
        );
    };
    let all = h.def.all_presets();
    let chosen = all.get(pane.preset_idx % all.len().max(1)).copied();
    let p_name = chosen
        .map(|p| p.name.clone())
        .unwrap_or_else(|| "Default".to_string());
    let mut args = chosen.map(|p| p.args.clone()).unwrap_or_default();
    let extra = crate::harness::split_shell_args(&pane.extra_args_input);
    args.extend(extra);
    let cmd = if args.is_empty() {
        h.def.cmd.clone()
    } else {
        format!("{} {}", h.def.cmd, args.join(" "))
    };
    (h.def.display_name.clone(), p_name, cmd)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workspace::LayoutNode;
    use std::collections::HashMap;

    fn materialize_layout(node: &SnapshotNode) -> LayoutNode {
        match node {
            SnapshotNode::Leaf { session_idx } => LayoutNode::Leaf {
                session_id: format!("s-{}", session_idx + 1),
            },
            SnapshotNode::Split {
                direction,
                ratio,
                first,
                second,
            } => LayoutNode::Split {
                direction: *direction,
                ratio: *ratio,
                first: Box::new(materialize_layout(first)),
                second: Box::new(materialize_layout(second)),
            },
        }
    }

    #[test]
    fn test_wizard_layout_templates_build_valid_snapshot_trees() {
        for tpl in WizardLayoutTemplate::all() {
            let snap = tpl.build_snapshot_root(60);
            let layout = materialize_layout(&snap);
            let rects = layout.compute_rects(Rect::new(0, 0, 120, 40));
            assert_eq!(rects.len(), tpl.pane_count());
            let map: HashMap<String, Rect> = rects.into_iter().collect();
            for idx in 0..tpl.pane_count() {
                let id = format!("s-{}", idx + 1);
                let rect = map.get(&id).unwrap_or_else(|| panic!("missing {}", id));
                assert!(rect.width > 0);
                assert!(rect.height > 0);
            }
        }

        // Clamps below 20 and above 80
        match WizardLayoutTemplate::SplitVertical.build_snapshot_root(5) {
            SnapshotNode::Split { ratio, .. } => assert_eq!(ratio, 20),
            _ => panic!("expected split"),
        }
        match WizardLayoutTemplate::SplitHorizontal.build_snapshot_root(95) {
            SnapshotNode::Split { ratio, .. } => assert_eq!(ratio, 80),
            _ => panic!("expected split"),
        }
    }
}
