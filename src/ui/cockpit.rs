use crate::discovery::ProjectEntry;
use crate::harness::InstalledHarness;
use crate::theme::ResolvedTheme;
use crate::workspace::LayoutRecipe;
use ratatui::layout::{Alignment, Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, List, ListItem, ListState, Paragraph, Wrap};
use ratatui::Frame;
use std::path::PathBuf;

#[derive(Debug, Clone, Default)]
pub struct CockpitState {
    pub search_query: String,
    pub search_active: bool,
    pub selected_project_idx: usize,
    pub selected_recipe_idx: usize,
    pub selected_harness_idx: usize,
    pub selected_preset_idx: usize,
    pub has_last_session: bool,
    pub status_msg: Option<String>,
}

impl CockpitState {
    pub fn selected_recipe(&self) -> LayoutRecipe {
        let recipes = LayoutRecipe::all();
        recipes[self.selected_recipe_idx % recipes.len()]
    }
}

pub fn render_cockpit(
    frame: &mut Frame<'_>,
    area: Rect,
    state: &CockpitState,
    filtered_projects: &[&ProjectEntry],
    missing_parents: &[PathBuf],
    installed: &[InstalledHarness],
    theme: &ResolvedTheme,
) {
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

    // Top Banner: Resume Last Session + Quick Actions + Missing Parent Warning
    let version = option_env!("GIT_VERSION").unwrap_or(env!("CARGO_PKG_VERSION"));
    let resume_hint = if state.has_last_session {
        "[R] Resume Last Session"
    } else {
        "[No Previous Session]"
    };
    let mut row1_spans = vec![
        Span::styled(
            format!(" CODE SPOG v{} ", version),
            Style::default()
                .bg(theme.base.primary)
                .fg(theme.base.bg)
                .add_modifier(Modifier::BOLD),
        ),
        Span::raw("  Single Pane of Glass for CLI Coding Agents  |  Theme: "),
        Span::styled(
            &theme.base.name,
            Style::default()
                .fg(theme.base.accent)
                .add_modifier(Modifier::BOLD),
        ),
    ];
    if !missing_parents.is_empty() {
        row1_spans.push(Span::styled(
            format!(
                "  |  [!] {} parent folder(s) missing (press O)",
                missing_parents.len()
            ),
            Style::default()
                .fg(theme.mux.status_waiting)
                .add_modifier(Modifier::BOLD),
        ));
    }

    let top_lines = vec![
        Line::from(row1_spans),
        Line::from(vec![
            Span::styled(
                format!(" {} ", resume_hint),
                Style::default()
                    .fg(if state.has_last_session {
                        theme.mux.status_running
                    } else {
                        theme.base.secondary
                    })
                    .add_modifier(Modifier::BOLD),
            ),
            Span::raw("  |  [Ctrl+N] New Project  |  [W] Workspaces  |  [O] Settings  |  [Q] Quit"),
        ]),
    ];
    let banner = Paragraph::new(top_lines).alignment(Alignment::Left).block(
        Block::default()
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(Style::default().fg(theme.mux.pane_border_active)),
    );
    frame.render_widget(banner, root[0]);

    // Split Body: Left Fuzzy Picker (52%) | Right Inspector (48%)
    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(52), Constraint::Percentage(48)])
        .split(root[1]);

    // Left Column: Search + Project List
    let left_chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(3), Constraint::Min(6)])
        .split(cols[0]);

    let search_border = if state.search_active {
        theme.base.primary
    } else {
        theme.mux.pane_border_inactive
    };
    let search_box = Paragraph::new(state.search_query.as_str()).block(
        Block::default()
            .title(" Fuzzy Search (/ to filter, Esc to clear) ")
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

    let items: Vec<ListItem<'_>> = if filtered_projects.is_empty() {
        vec![ListItem::new(
            "No projects found. Press [Ctrl+N] to create one or [O] for Settings.",
        )]
    } else {
        filtered_projects
            .iter()
            .map(|p| {
                let mut spans = vec![Span::styled(
                    format!("[{}] ", p.group.label()),
                    Style::default().fg(theme.base.secondary),
                )];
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
                ListItem::new(Line::from(spans))
            })
            .collect()
    };

    let list = List::new(items)
        .block(
            Block::default()
                .title(format!(" Projects ({}) ", filtered_projects.len()))
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(Style::default().fg(theme.mux.pane_border_inactive)),
        )
        .highlight_style(
            Style::default()
                .bg(theme.mux.sidebar_bg)
                .fg(theme.base.primary)
                .add_modifier(Modifier::BOLD),
        )
        .highlight_symbol("> ");
    let mut ls = ListState::default();
    if !filtered_projects.is_empty() {
        ls.select(Some(
            state.selected_project_idx.min(filtered_projects.len() - 1),
        ));
    }
    frame.render_stateful_widget(list, left_chunks[1], &mut ls);

    // Right Column: Inspector
    let selected_proj = filtered_projects
        .get(
            state
                .selected_project_idx
                .min(filtered_projects.len().saturating_sub(1)),
        )
        .copied();
    let selected_harness = installed.get(
        state
            .selected_harness_idx
            .min(installed.len().saturating_sub(1)),
    );
    let preset_name = selected_harness
        .and_then(|h| {
            let all = h.def.all_presets();
            all.get(state.selected_preset_idx % all.len().max(1))
                .map(|p| p.name.clone())
        })
        .unwrap_or_else(|| "Default".to_string());

    let mut info_lines = Vec::new();
    if let Some(proj) = selected_proj {
        info_lines.push(Line::from(vec![
            Span::styled("Project: ", Style::default().fg(theme.base.secondary)),
            Span::styled(
                &proj.name,
                Style::default()
                    .fg(theme.base.primary)
                    .add_modifier(Modifier::BOLD),
            ),
        ]));
        info_lines.push(Line::from(vec![
            Span::styled("Path: ", Style::default().fg(theme.base.secondary)),
            Span::raw(proj.path.to_string_lossy().to_string()),
        ]));
        if proj.missing {
            info_lines.push(Line::from(""));
            info_lines.push(Line::from(Span::styled(
                "Status: [MISSING] Directory no longer exists on disk.",
                Style::default()
                    .fg(theme.mux.status_waiting)
                    .add_modifier(Modifier::BOLD),
            )));
            info_lines.push(Line::from(Span::styled(
                "Actions: [C] Recreate Directory | [E] Relink via Picker | [D] Remove from List",
                Style::default().fg(theme.base.primary),
            )));
        } else {
            let git_text = match &proj.git_branch {
                Some(b) => format!("{} ({})", b, if proj.git_dirty { "dirty" } else { "clean" }),
                None => "Not a git repo".to_string(),
            };
            info_lines.push(Line::from(vec![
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
            info_lines.push(Line::from(vec![
                Span::styled("Scaffold: ", Style::default().fg(theme.base.secondary)),
                Span::styled(badge_text, Style::default().fg(theme.mux.status_running)),
            ]));
        }
    } else {
        info_lines.push(Line::from("No project selected."));
    }

    info_lines.push(Line::from(""));
    info_lines.push(Line::from(vec![
        Span::styled(
            "Layout Recipe [L]: ",
            Style::default().fg(theme.base.secondary),
        ),
        Span::styled(
            state.selected_recipe().label(),
            Style::default()
                .fg(theme.base.primary)
                .add_modifier(Modifier::BOLD),
        ),
    ]));
    info_lines.push(Line::from(vec![
        Span::styled(
            "Harness [H / Left / Right]: ",
            Style::default().fg(theme.base.secondary),
        ),
        Span::styled(
            selected_harness
                .map(|h| format!("{} ({})", h.def.display_name, h.def.id))
                .unwrap_or_else(|| "None detected".to_string()),
            Style::default()
                .fg(theme.base.primary)
                .add_modifier(Modifier::BOLD),
        ),
    ]));
    info_lines.push(Line::from(vec![
        Span::styled(
            "Argument Preset [P]: ",
            Style::default().fg(theme.base.secondary),
        ),
        Span::styled(
            preset_name,
            Style::default()
                .fg(theme.base.accent)
                .add_modifier(Modifier::BOLD),
        ),
    ]));
    info_lines.push(Line::from(""));
    if !selected_proj.map(|p| p.missing).unwrap_or(false) {
        info_lines.push(Line::from(Span::styled(
            "Press [Enter] to launch selected project into Active Workspace.",
            Style::default().fg(theme.mux.status_running),
        )));
    }

    let inspector = Paragraph::new(info_lines).wrap(Wrap { trim: true }).block(
        Block::default()
            .title(" Launch Inspector ")
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(Style::default().fg(theme.mux.pane_border_inactive)),
    );
    frame.render_widget(inspector, cols[1]);

    // Bottom status bar
    let footer = state
        .status_msg
        .as_deref()
        .unwrap_or("Up/Down: Select | /: Search | L: Recipe | H: Harness | P: Preset | R: Resume | Enter: Launch");
    frame.render_widget(
        Paragraph::new(footer).style(Style::default().fg(theme.base.secondary)),
        root[2],
    );
}
