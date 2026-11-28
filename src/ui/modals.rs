use crate::config::AppConfig;
use crate::discovery::missing_parent_folders;
use crate::harness::InstalledHarness;
use crate::theme::ResolvedTheme;
use crate::ui::centered_rect;
use crate::ui::dir_picker::{render_directory_picker, DirectoryPickerState};
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Block, BorderType, Borders, Clear, List, ListItem, ListState, Paragraph, Wrap,
};
use ratatui::Frame;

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
        status_msg: Option<String>,
    },
    DirectoryPicker(Box<DirectoryPickerState>),
}

pub const PALETTE_COMMANDS: [(&str, &str); 12] = [
    ("cockpit", "Return to Launch Cockpit"),
    ("new_tab", "New Tab (Default Shell / Harness)"),
    ("close_pane", "Close Focused Pane"),
    ("close_tab", "Close Active Tab"),
    ("split_v", "Split Pane Vertically (50/50)"),
    ("split_h", "Split Pane Horizontally (50/50)"),
    ("smart_paste", "Smart Clipboard Paste (Image/Path/Text)"),
    ("save_ws", "Save Current Layout as Named Workspace"),
    ("swap_harness", "Swap Focused Pane Harness"),
    ("toggle_sidebar", "Toggle Sessions & Workspaces Sidebar"),
    ("settings", "Open Settings & Theme Controls"),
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

pub fn render_modal(
    frame: &mut Frame<'_>,
    area: Rect,
    modal: &mut ActiveModal,
    config: &AppConfig,
    installed: &[InstalledHarness],
    theme: &ResolvedTheme,
) {
    if let ActiveModal::DirectoryPicker(picker) = modal {
        render_directory_picker(frame, area, picker, theme);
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
            let folders_label = if missing_cnt > 0 {
                format!(
                    "Manage Parent Folders & Pinned Paths [{} MISSING]",
                    missing_cnt
                )
            } else {
                "Manage Parent Folders & Pinned Paths".to_string()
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
                folders_label,
                "Run Onboarding Wizard Again".to_string(),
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
            ls.select(Some((*selected_row).min(6)));
            frame.render_stateful_widget(list, inner, &mut ls);
        }
        ActiveModal::ManageFolders {
            section,
            selected_idx,
            status_msg,
        } => {
            let block = block.title(" Manage Parent Folders & Pinned Paths ");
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

            let tab_line = Line::from(vec![
                Span::styled(
                    format!(" Parent Folders ({}) ", config.parent_folders.len()),
                    if *section == 0 {
                        Style::default()
                            .bg(theme.base.primary)
                            .fg(theme.base.bg)
                            .add_modifier(Modifier::BOLD)
                    } else {
                        Style::default().fg(theme.base.secondary)
                    },
                ),
                Span::raw("   "),
                Span::styled(
                    format!(" Pinned Paths ({}) ", config.pinned_paths.len()),
                    if *section == 1 {
                        Style::default()
                            .bg(theme.base.primary)
                            .fg(theme.base.bg)
                            .add_modifier(Modifier::BOLD)
                    } else {
                        Style::default().fg(theme.base.secondary)
                    },
                ),
            ]);
            frame.render_widget(Paragraph::new(tab_line), chunks[0]);

            let paths = if *section == 0 {
                &config.parent_folders
            } else {
                &config.pinned_paths
            };
            let items: Vec<ListItem<'_>> = if paths.is_empty() {
                vec![ListItem::new(
                    "(empty - press A to add via Directory Picker)",
                )]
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

            let hint = status_msg.as_deref().unwrap_or(
                "Tab: Switch Section | A: Add | E: Relink | C: Recreate Missing | D: Remove | Esc: Back",
            );
            frame.render_widget(
                Paragraph::new(hint).style(Style::default().fg(theme.base.secondary)),
                chunks[2],
            );
        }
        ActiveModal::SwapHarness { selected_idx } => {
            let block = block.title(" Swap Active Pane Harness ");
            let inner = block.inner(popup);
            frame.render_widget(block, popup);

            let items: Vec<ListItem<'_>> = installed
                .iter()
                .map(|h| ListItem::new(format!("{} ({})", h.def.display_name, h.def.id)))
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
        ActiveModal::DirectoryPicker(_) => {}
    }
}
