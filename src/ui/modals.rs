use crate::config::{AppConfig, AppPaths};
use crate::discovery::{missing_parent_folders, ProjectEntry};
use crate::harness::{HarnessRegistry, InstalledHarness};
use crate::theme::ResolvedTheme;
use crate::ui::arg_builder::{render_arg_builder, ArgumentBuilderState};
use crate::ui::centered_rect;
use crate::ui::dir_picker::{render_directory_picker, DirectoryPickerState};
use crate::ui::guide::render_quick_guide_modal;
use crate::ui::workspace_modals::{
    render_split_with_project, render_workspaces_launcher, SplitWithProjectState,
    WorkspacesLauncherState,
};
use crate::ui::workspace_wizard::{render_workspace_wizard, WorkspaceWizardState};
use crate::workspace::WorkspaceManager;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Block, BorderType, Borders, Clear, List, ListItem, ListState, Paragraph, Wrap,
};
use ratatui::Frame;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateModalPhase {
    Checking,
    Available {
        latest: String,
    },
    UpToDate,
    Downloading {
        target_version: Option<String>,
    },
    Complete {
        from_version: String,
        to_version: String,
        sibling_note: Option<String>,
    },
    Failed {
        error: String,
    },
}

#[derive(Debug, Clone)]
pub enum ActiveModal {
    NewProject {
        name_input: String,
        parent_idx: usize,
        scaffold_detected: bool,
        launch_scaffold: bool,
        downloading: bool,
        status_msg: Option<String>,
    },
    SaveWorkspace {
        name_input: String,
    },
    CommandPalette {
        query: String,
        selected_idx: usize,
    },
    Settings {
        selected_row: usize,
    },
    SwapHarness {
        selected_idx: usize,
    },
    ManageFolders {
        section: usize,
        selected_idx: usize,
        return_to_settings: bool,
        status_msg: Option<String>,
    },
    SelfUpdate {
        phase: UpdateModalPhase,
    },
    DirectoryPicker(Box<DirectoryPickerState>),
    ArgumentBuilder(Box<ArgumentBuilderState>),
    SplitWithProject(Box<SplitWithProjectState>),
    WorkspacesLauncher(Box<WorkspacesLauncherState>),
    WorkspaceWizard(Box<WorkspaceWizardState>),
    QuickGuide {
        selected_idx: usize,
    },
}

pub const PALETTE_COMMANDS: [(&str, &str); 23] = [
    ("cockpit", "Return to Launcher (Configure & Launch)"),
    ("workspaces", "Open Saved Workspaces Launcher"),
    ("create_workspace", "Create New Workspace (Wizard)"),
    ("guide", "Open Interactive Quick Guide & Shortcuts"),
    (
        "manage_folders",
        "Manage Working Directories (Parent / Pinned / Recent)",
    ),
    ("open_folder", "Browse / Open Working Directory"),
    ("edit_args", "Open Interactive Argument Builder"),
    ("new_tab", "New Tab (Default Shell / Harness)"),
    ("close_pane", "Close Focused Pane"),
    ("close_tab", "Close Active Tab"),
    ("split_v", "Split Pane Vertically (50/50)"),
    ("split_h", "Split Pane Horizontally (50/50)"),
    ("resize_grow", "Grow Focused Pane (+5%)"),
    ("resize_shrink", "Shrink Focused Pane (-5%)"),
    (
        "split_v_project",
        "Split Pane Vertically with Another WD / Harness",
    ),
    (
        "split_h_project",
        "Split Pane Horizontally with Another WD / Harness",
    ),
    ("smart_paste", "Smart Clipboard Paste (Image/Path/Text)"),
    ("save_ws", "Save Current Layout as Named Workspace"),
    ("swap_harness", "Swap Focused Pane Harness"),
    ("toggle_sidebar", "Toggle Sessions & Workspaces Sidebar"),
    ("settings", "Open Settings & Theme Controls"),
    ("self_update", "Check for / Install In-Place Update"),
    ("quit", "Quit Code SPOG"),
];

pub fn filtered_palette(query: &str) -> Vec<(&'static str, &'static str)> {
    let q = query.trim().to_ascii_lowercase();
    PALETTE_COMMANDS
        .iter()
        .copied()
        .filter(|(id, label)| {
            q.is_empty() || id.contains(&q) || label.to_ascii_lowercase().contains(&q)
        })
        .collect()
}

pub struct ModalRenderCtx<'a> {
    pub config: &'a AppConfig,
    pub paths: &'a AppPaths,
    pub registry: &'a HarnessRegistry,
    pub installed: &'a [InstalledHarness],
    pub projects: &'a [ProjectEntry],
    pub workspaces: &'a WorkspaceManager,
    pub update_available: Option<&'a str>,
    pub path_in_env: bool,
    pub theme: &'a ResolvedTheme,
}

pub fn render_modal(
    frame: &mut Frame<'_>,
    area: Rect,
    modal: &mut ActiveModal,
    ctx: &ModalRenderCtx<'_>,
) {
    let config = ctx.config;
    let registry = ctx.registry;
    let installed = ctx.installed;
    let update_available = ctx.update_available;
    let path_in_env = ctx.path_in_env;
    let theme = ctx.theme;

    if let ActiveModal::DirectoryPicker(picker) = modal {
        render_directory_picker(frame, area, picker, theme);
        return;
    }
    if let ActiveModal::ArgumentBuilder(builder) = modal {
        let def = registry.find(&builder.harness_id);
        render_arg_builder(frame, area, builder, def, theme);
        return;
    }
    if let ActiveModal::SplitWithProject(split) = modal {
        render_split_with_project(frame, area, split, ctx.projects, installed, theme);
        return;
    }
    if let ActiveModal::WorkspacesLauncher(ws) = modal {
        render_workspaces_launcher(frame, area, ws, ctx.workspaces, ctx.paths, theme);
        return;
    }
    if let ActiveModal::WorkspaceWizard(wiz) = modal {
        render_workspace_wizard(frame, area, wiz, ctx.projects, installed, theme);
        return;
    }
    if let ActiveModal::QuickGuide { selected_idx } = modal {
        render_quick_guide_modal(
            frame,
            area,
            *selected_idx,
            &config.reviewed_guide_topics,
            theme,
        );
        return;
    }

    let popup = centered_rect(68, 62, area);
    frame.render_widget(Clear, popup);

    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(theme.base.primary))
        .style(
            Style::default()
                .bg(theme.mux.sidebar_bg)
                .fg(theme.base.text),
        );

    match modal {
        ActiveModal::NewProject {
            name_input,
            parent_idx,
            scaffold_detected,
            launch_scaffold,
            downloading,
            status_msg,
        } => {
            let block = block.title(" Greenfield New Project (Ctrl+N) ");
            let inner = block.inner(popup);
            frame.render_widget(block, popup);

            let parent_display = config
                .parent_folders
                .get(*parent_idx)
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_else(|| {
                    std::env::current_dir()
                        .map(|p| p.to_string_lossy().to_string())
                        .unwrap_or_else(|_| ".".to_string())
                });

            let scaffold_line = if *downloading {
                "Downloading latest code-scaffold binary...".to_string()
            } else if *scaffold_detected {
                format!(
                    "code-scaffold detected | Launch wizard in pane: {} (Tab to toggle)",
                    if *launch_scaffold { "YES" } else { "NO" }
                )
            } else {
                "code-scaffold not found on PATH | Press [Ctrl+D] to download or [Enter] to skip"
                    .to_string()
            };

            let lines = vec![
                Line::from(vec![
                    Span::styled(
                        "Parent Folder [Up/Down, Ctrl+B Browse]: ",
                        Style::default().fg(theme.base.secondary),
                    ),
                    Span::styled(parent_display, Style::default().fg(theme.base.accent)),
                ]),
                Line::from(""),
                Line::from(vec![
                    Span::styled(
                        "Directory Name: ",
                        Style::default().fg(theme.base.secondary),
                    ),
                    Span::styled(
                        name_input.as_str(),
                        Style::default()
                            .fg(theme.base.primary)
                            .add_modifier(Modifier::BOLD),
                    ),
                ]),
                Line::from(""),
                Line::from(Span::styled(
                    scaffold_line,
                    Style::default().fg(theme.mux.status_running),
                )),
                Line::from(""),
                Line::from(Span::styled(
                    status_msg
                        .as_deref()
                        .unwrap_or("Enter: Create & Launch | Ctrl+B: Pick Parent | Esc: Cancel"),
                    Style::default().fg(theme.base.secondary),
                )),
            ];
            frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: true }), inner);
            frame.set_cursor(inner.x + 16 + name_input.len() as u16, inner.y + 2);
        }
        ActiveModal::SaveWorkspace { name_input } => {
            let block = block.title(" Save Named Workspace ");
            let inner = block.inner(popup);
            frame.render_widget(block, popup);
            let lines = vec![
                Line::from("Enter a workspace name to persist tabs, split ratios, and harnesses:"),
                Line::from(""),
                Line::from(Span::styled(
                    name_input.as_str(),
                    Style::default()
                        .fg(theme.base.primary)
                        .add_modifier(Modifier::BOLD),
                )),
                Line::from(""),
                Line::from(Span::styled(
                    "Enter: Save | Esc: Cancel",
                    Style::default().fg(theme.base.secondary),
                )),
            ];
            frame.render_widget(Paragraph::new(lines), inner);
            frame.set_cursor(inner.x + name_input.len() as u16, inner.y + 2);
        }
        ActiveModal::CommandPalette {
            query,
            selected_idx,
        } => {
            let block = block.title(" Command Palette ");
            let inner = block.inner(popup);
            frame.render_widget(block, popup);
            let chunks = Layout::default()
                .direction(Direction::Vertical)
                .constraints([Constraint::Length(2), Constraint::Min(4)])
                .split(inner);

            frame.render_widget(
                Paragraph::new(format!("> {}", query))
                    .style(Style::default().fg(theme.base.primary)),
                chunks[0],
            );
            frame.set_cursor(chunks[0].x + 2 + query.len() as u16, chunks[0].y);

            let matches = filtered_palette(query);
            let items: Vec<ListItem<'_>> = matches
                .iter()
                .map(|(_, label)| ListItem::new(*label))
                .collect();
            let list = List::new(items)
                .highlight_style(
                    Style::default()
                        .bg(theme.base.primary)
                        .fg(theme.base.bg)
                        .add_modifier(Modifier::BOLD),
                )
                .highlight_symbol("> ");
            let mut ls = ListState::default();
            if !matches.is_empty() {
                ls.select(Some((*selected_idx).min(matches.len() - 1)));
            }
            frame.render_stateful_widget(list, chunks[1], &mut ls);
        }
        ActiveModal::Settings { selected_row } => {
            let block = block.title(" Settings (Up/Down + Enter/Left/Right, Esc to close) ");
            let inner = block.inner(popup);
            frame.render_widget(block, popup);

            let missing_cnt = missing_parent_folders(config).len()
                + config.pinned_paths.iter().filter(|p| !p.is_dir()).count();
            let recents_cap_label = if config.max_cockpit_recents == 0 {
                "Cockpit Recent WDs Limit: Hidden (0) (Left/Right: 0-20)".to_string()
            } else {
                format!(
                    "Cockpit Recent WDs Limit: {} (Left/Right: 0-20)",
                    config.max_cockpit_recents
                )
            };
            let folders_label = if missing_cnt > 0 {
                format!(
                    "Manage Working Dirs (Parent / Pinned / Recent) [{} MISSING]",
                    missing_cnt
                )
            } else {
                "Manage Working Dirs (Parent / Pinned / Recent)".to_string()
            };

            let update_label = match update_available {
                Some(ver) => format!("Install Available Update (v{})", ver),
                None => format!(
                    "Check for Updates (current v{})",
                    option_env!("GIT_VERSION").unwrap_or(env!("CARGO_PKG_VERSION"))
                ),
            };

            let path_label = if path_in_env {
                "System PATH: Detected (code-spog / spog available)".to_string()
            } else if cfg!(windows) {
                "Add Code SPOG to Windows User PATH".to_string()
            } else {
                "Copy Linux/macOS PATH Install Command".to_string()
            };

            let rows = [
                format!("Theme: {} (Left/Right to cycle)", theme.base.name),
                format!(
                    "Sync code-scaffold theme: {}",
                    if config.theme_sync_code_scaffold {
                        "ON"
                    } else {
                        "OFF"
                    }
                ),
                format!("Keymap Preset: {:?}", config.keymap_preset),
                format!("Clipboard Mode: {:?}", config.clipboard.storage_mode),
                format!(
                    "Bottom Hint Bar: {}",
                    if config.show_bottom_bar {
                        "Visible"
                    } else {
                        "Hidden"
                    }
                ),
                recents_cap_label,
                format!(
                    "Startup Landing: {} (Left/Right to cycle)",
                    config.landing_screen.label()
                ),
                folders_label,
                "Run Setup Wizard Again".to_string(),
                update_label,
                path_label,
                "Quick Guide & Field Reference (Enter to open)".to_string(),
            ];
            let items: Vec<ListItem<'_>> = rows.into_iter().map(ListItem::new).collect();
            let list = List::new(items)
                .highlight_style(
                    Style::default()
                        .bg(theme.base.primary)
                        .fg(theme.base.bg)
                        .add_modifier(Modifier::BOLD),
                )
                .highlight_symbol("> ");
            let mut ls = ListState::default();
            ls.select(Some((*selected_row).min(11)));
            frame.render_stateful_widget(list, inner, &mut ls);
        }
        ActiveModal::ManageFolders {
            section,
            selected_idx,
            status_msg,
            ..
        } => {
            let block = block.title(" Working Directories Manager (Tab / Left / Right: Section) ");
            let inner = block.inner(popup);
            frame.render_widget(block, popup);

            let chunks = Layout::default()
                .direction(Direction::Vertical)
                .constraints([
                    Constraint::Length(2),
                    Constraint::Min(5),
                    Constraint::Length(2),
                ])
                .split(inner);

            let section_style = |active: bool| {
                if active {
                    Style::default()
                        .bg(theme.base.primary)
                        .fg(theme.base.bg)
                        .add_modifier(Modifier::BOLD)
                } else {
                    Style::default().fg(theme.base.secondary)
                }
            };
            let tab_line = Line::from(vec![
                Span::styled(
                    format!(" Parent Folders ({}) ", config.parent_folders.len()),
                    section_style(*section == 0),
                ),
                Span::raw("  "),
                Span::styled(
                    format!(" Pinned WDs ({}) ", config.pinned_paths.len()),
                    section_style(*section == 1),
                ),
                Span::raw("  "),
                Span::styled(
                    format!(" Recent WDs ({}) ", config.recent_projects.len()),
                    section_style(*section == 2),
                ),
            ]);
            frame.render_widget(Paragraph::new(tab_line), chunks[0]);

            let paths = match *section {
                0 => &config.parent_folders,
                1 => &config.pinned_paths,
                _ => &config.recent_projects,
            };
            let items: Vec<ListItem<'_>> = if paths.is_empty() {
                let empty_msg = if *section == 2 {
                    "(no recent working directories - launch any project to record history)"
                } else {
                    "(empty - press A to browse, V/Ctrl+V to paste path, or . to add current dir)"
                };
                vec![ListItem::new(empty_msg)]
            } else {
                paths
                    .iter()
                    .map(|p| {
                        if p.is_dir() {
                            ListItem::new(Line::from(vec![
                                Span::styled(
                                    "[OK]      ",
                                    Style::default().fg(theme.mux.status_running),
                                ),
                                Span::raw(p.to_string_lossy().to_string()),
                            ]))
                        } else {
                            ListItem::new(Line::from(vec![
                                Span::styled(
                                    "[MISSING] ",
                                    Style::default()
                                        .fg(theme.mux.status_waiting)
                                        .add_modifier(Modifier::BOLD),
                                ),
                                Span::styled(
                                    p.to_string_lossy().to_string(),
                                    Style::default().fg(theme.base.secondary),
                                ),
                            ]))
                        }
                    })
                    .collect()
            };
            let list = List::new(items)
                .highlight_style(
                    Style::default()
                        .bg(theme.base.primary)
                        .fg(theme.base.bg)
                        .add_modifier(Modifier::BOLD),
                )
                .highlight_symbol("> ");
            let mut ls = ListState::default();
            if !paths.is_empty() {
                ls.select(Some((*selected_idx).min(paths.len() - 1)));
            }
            frame.render_stateful_widget(list, chunks[1], &mut ls);

            let default_hint = match *section {
                0 => "A: Browse | V: Paste | .: Add CWD | E: Relink | C: Recreate | D/Del: Remove | X: Prune Missing | Esc: Close",
                1 => "Enter: Open | A: Browse | V: Paste | .: Add CWD | E: Relink | C: Recreate | D/Del: Remove | X: Prune | Esc: Close",
                _ => "Enter: Open | P: Pin | D/Del: Remove | Ctrl+X: Clear All | X: Prune Missing | Esc: Close",
            };
            let hint = status_msg.as_deref().unwrap_or(default_hint);
            frame.render_widget(
                Paragraph::new(hint)
                    .wrap(Wrap { trim: true })
                    .style(Style::default().fg(theme.base.secondary)),
                chunks[2],
            );
        }
        ActiveModal::SwapHarness { selected_idx } => {
            let block = block.title(" Swap Active Pane Harness ");
            let inner = block.inner(popup);
            frame.render_widget(block, popup);

            let items: Vec<ListItem<'_>> = installed
                .iter()
                .map(|h| ListItem::new(h.def.display_name.clone()))
                .collect();
            let list = List::new(items)
                .highlight_style(
                    Style::default()
                        .bg(theme.base.primary)
                        .fg(theme.base.bg)
                        .add_modifier(Modifier::BOLD),
                )
                .highlight_symbol("> ");
            let mut ls = ListState::default();
            if !installed.is_empty() {
                ls.select(Some((*selected_idx).min(installed.len() - 1)));
            }
            frame.render_stateful_widget(list, inner, &mut ls);
        }
        ActiveModal::SelfUpdate { phase } => {
            let block = block.title(" In-Place Self-Update ");
            let inner = block.inner(popup);
            frame.render_widget(block, popup);

            let current_ver = option_env!("GIT_VERSION").unwrap_or(env!("CARGO_PKG_VERSION"));
            let lines = match phase {
                UpdateModalPhase::Checking => vec![
                    Line::from(Span::styled(
                        "Checking GitHub Releases (upioneer/code-spog)...",
                        Style::default()
                            .fg(theme.base.primary)
                            .add_modifier(Modifier::BOLD),
                    )),
                    Line::from(""),
                    Line::from(format!("Current version: v{}", current_ver)),
                    Line::from(""),
                    Line::from(Span::styled(
                        "Esc: Close",
                        Style::default().fg(theme.base.secondary),
                    )),
                ],
                UpdateModalPhase::Available { latest } => vec![
                    Line::from(Span::styled(
                        "A new release of Code SPOG is available.",
                        Style::default()
                            .fg(theme.mux.status_running)
                            .add_modifier(Modifier::BOLD),
                    )),
                    Line::from(""),
                    Line::from(format!("Current version: v{}", current_ver)),
                    Line::from(format!("Latest version:  v{}", latest)),
                    Line::from(""),
                    Line::from(
                        "Updating in place will also sync the sibling code-spog / spog binary if present.",
                    ),
                    Line::from(""),
                    Line::from(Span::styled(
                        "Press [Enter] or [U] to download and install in place, or [Esc] to cancel.",
                        Style::default().fg(theme.base.accent),
                    )),
                ],
                UpdateModalPhase::UpToDate => vec![
                    Line::from(Span::styled(
                        format!("Code SPOG v{} is already up to date.", current_ver),
                        Style::default()
                            .fg(theme.mux.status_running)
                            .add_modifier(Modifier::BOLD),
                    )),
                    Line::from(""),
                    Line::from(Span::styled(
                        "Press [Enter] or [Esc] to close.",
                        Style::default().fg(theme.base.secondary),
                    )),
                ],
                UpdateModalPhase::Downloading { target_version } => {
                    let target_line = match target_version {
                        Some(v) => format!("Target release: v{}", v),
                        None => "Target release: latest".to_string(),
                    };
                    vec![
                        Line::from(Span::styled(
                            "Downloading and installing in-place update payload...",
                            Style::default()
                                .fg(theme.base.primary)
                                .add_modifier(Modifier::BOLD),
                        )),
                        Line::from(""),
                        Line::from(target_line),
                        Line::from("Syncing sibling binary if present. Please wait..."),
                    ]
                }
                UpdateModalPhase::Complete {
                    from_version,
                    to_version,
                    sibling_note,
                } => {
                    let mut out = vec![
                        Line::from(Span::styled(
                            format!(
                                "Code SPOG has successfully been updated (v{} -> v{})!",
                                from_version, to_version
                            ),
                            Style::default()
                                .fg(theme.mux.status_running)
                                .add_modifier(Modifier::BOLD),
                        )),
                        Line::from(""),
                    ];
                    if let Some(note) = sibling_note {
                        out.push(Line::from(Span::styled(
                            note.as_str(),
                            Style::default().fg(if note.starts_with("Warning:") {
                                theme.mux.status_waiting
                            } else {
                                theme.base.accent
                            }),
                        )));
                        out.push(Line::from(""));
                    }
                    out.push(Line::from(
                        "Please exit and restart code-spog / spog for the new version to take effect.",
                    ));
                    out.push(Line::from(""));
                    out.push(Line::from(Span::styled(
                        "Press [Enter] to exit now, or [Esc] to return to session.",
                        Style::default().fg(theme.base.secondary),
                    )));
                    out
                }
                UpdateModalPhase::Failed { error } => vec![
                    Line::from(Span::styled(
                        format!("Update failed: {}", error),
                        Style::default()
                            .fg(theme.mux.status_waiting)
                            .add_modifier(Modifier::BOLD),
                    )),
                    Line::from(""),
                    Line::from(Span::styled(
                        "Press [R] to retry, or [Esc] / [Enter] to close.",
                        Style::default().fg(theme.base.secondary),
                    )),
                ],
            };
            frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: true }), inner);
        }
        ActiveModal::DirectoryPicker(_)
        | ActiveModal::ArgumentBuilder(_)
        | ActiveModal::SplitWithProject(_)
        | ActiveModal::WorkspacesLauncher(_)
        | ActiveModal::WorkspaceWizard(_)
        | ActiveModal::QuickGuide { .. } => {}
    }
}
