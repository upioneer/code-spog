use crate::config::normalize_project_key;
use crate::discovery::{ProjectEntry, ProjectGroup};
use crate::harness::InstalledHarness;
use crate::theme::ResolvedTheme;
use crate::workspace::{LayoutRecipe, SplitDirection};
use ratatui::layout::{Alignment, Constraint, Direction, Layout, Rect};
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
    pub has_last_session: bool,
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
            has_last_session: false,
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
    state.pane1_card_rect = None;
    state.pane2_card_rect = None;
    frame.render_widget(
        Block::default().style(Style::default().bg(theme.base.bg).fg(theme.base.text)),
        area,
    );

    let banner_height = if state.update_available.is_some() {
        5
    } else {
        4
    };
    let root = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(banner_height),
            Constraint::Min(10),
            Constraint::Length(1),
        ])
        .split(area);

    // Top Banner: Resume Last Session + Quick Actions + Missing Parent Warning
    let version = option_env!("GIT_VERSION").unwrap_or(env!("CARGO_PKG_VERSION"));
    let resume_hint = if state.has_last_session {
        "[R] Resume"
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
                "  |  [!] {} parent folder(s) missing (press F)",
                missing_parents.len()
            ),
            Style::default()
                .fg(theme.mux.status_waiting)
                .add_modifier(Modifier::BOLD),
        ));
    }

    let mut top_lines = vec![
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
            Span::raw(" | [Ctrl+N] New Project | "),
            Span::styled(
                "[F] Manage Working Dirs",
                Style::default()
                    .fg(theme.base.accent)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::raw(" | [W] Workspaces | [O] Settings | [?] Guide | [Q] Quit"),
        ]),
    ];
    if let Some(ver) = &state.update_available {
        top_lines.push(Line::from(Span::styled(
            format!(" [Update Available: v{} - Press U] ", ver),
            Style::default()
                .fg(theme.mux.status_running)
                .add_modifier(Modifier::BOLD),
        )));
    }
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

    let clamped_selected = state
        .selected_project_idx
        .min(filtered_projects.len().saturating_sub(1));
    let shown_recents = filtered_projects
        .iter()
        .filter(|p| p.group == ProjectGroup::Recent)
        .count();
    let search_empty = state.search_query.trim().is_empty();
    let mut selected_visual_row: Option<usize> = None;
    let items: Vec<ListItem<'_>> = if filtered_projects.is_empty() {
        vec![ListItem::new(
            "No projects found. Press [F] to add Working Dirs or [Ctrl+N] to create a project.",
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
        format!(" Projects ({}) ", unique_project_count)
    } else {
        format!(
            " Projects ({}) -> Pane {} WD ",
            unique_project_count,
            state.editing_pane + 1
        )
    };
    let list = List::new(items)
        .block(
            Block::default()
                .title(projects_title)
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
    if let Some(row) = selected_visual_row {
        ls.select(Some(row));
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
        render_solo_inspector(frame, cols[1], state, pane1_proj, installed, theme);
    } else {
        render_split_inspector(frame, cols[1], state, pane1_proj, installed, theme);
    }

    // Bottom status bar
    let default_footer = if recipe != LayoutRecipe::Solo {
        if state.editing_pane == 1 {
            "Pane 2 Mode | Up/Down/B: 2nd WD | -/+: Ratio | V: Vert/Horiz | H: Harness | P: Preset | A: Args | X: Reset | Tab: Pane 1 | Enter: Launch"
        } else {
            "Up/Down: Select | Tab: Pane 2 | L: Recipe | -/+: Ratio | V: Vert/Horiz | Ctrl+W: New WS | W: Workspaces | Enter: Launch"
        }
    } else {
        "Up/Down: Select | /: Search | Ctrl+W: New WS | B: Browse WD | S: Pin | L: Recipe | H: Harness | P: Preset | A: Args | Enter: Launch"
    };
    let footer = state.status_msg.as_deref().unwrap_or(default_footer);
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
    state: &CockpitState,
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
                    "WD Actions: [S] Unpin | [D/Del] Remove | [B] Browse Any WD | [F] Manage"
                }
                ProjectGroup::Recent => {
                    "WD Actions: [S] Pin | [D/Del] Remove Recent | [B] Browse Any WD | [F] Manage"
                }
                ProjectGroup::ParentFolder(_) => {
                    "WD Actions: [S] Pin | [B] Browse Any WD | [F] Manage Folders"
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

    // Card 3: Next Steps
    let next_lines = if is_missing {
        vec![Line::from(Span::styled(
            "Resolve the missing directory above ([C] Recreate, [E] Relink, or [D] Remove) before launching.",
            Style::default().fg(theme.mux.status_waiting),
        ))]
    } else {
        vec![
            Line::from(Span::styled(
                "[Enter] Launch Project into Active Workspace",
                Style::default()
                    .fg(theme.mux.status_running)
                    .add_modifier(Modifier::BOLD),
            )),
            Line::from(Span::styled(
                "[L] Add Split Pane  |  [Ctrl+W] Workspace Wizard  |  [?] Quick Guide",
                Style::default().fg(theme.base.secondary),
            )),
        ]
    };
    frame.render_widget(
        Paragraph::new(next_lines).wrap(Wrap { trim: true }).block(
            Block::default()
                .title(" Next Steps ")
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(Style::default().fg(if is_missing {
                    theme.mux.status_waiting
                } else {
                    theme.mux.status_running
                })),
        ),
        cards[2],
    );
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

    // Card 4: Next Steps
    let next_lines = if is_p1_missing {
        vec![Line::from(Span::styled(
            "Resolve the missing directory above before launching this split workspace.",
            Style::default().fg(theme.mux.status_waiting),
        ))]
    } else {
        vec![
            Line::from(Span::styled(
                "[Enter] Launch Split Workspace  |  [Tab] Switch Active Pane (1 <-> 2)",
                Style::default()
                    .fg(theme.mux.status_running)
                    .add_modifier(Modifier::BOLD),
            )),
            Line::from(Span::styled(
                "[Ctrl+W] Workspace Wizard (1-4 Panes)  |  [W] -> [N] Save Current Pair",
                Style::default().fg(theme.base.secondary),
            )),
        ]
    };
    frame.render_widget(
        Paragraph::new(next_lines).wrap(Wrap { trim: true }).block(
            Block::default()
                .title(" Next Steps ")
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(Style::default().fg(if is_p1_missing {
                    theme.mux.status_waiting
                } else {
                    theme.mux.status_running
                })),
        ),
        cards[3],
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
