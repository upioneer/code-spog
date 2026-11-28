use crate::config::{AppConfig, KeymapPreset};
use crate::harness::InstalledHarness;
use crate::theme::{ResolvedTheme, Theme};
use crate::ui::CODE_SPOG_LOGO;
use ratatui::layout::{Alignment, Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, List, ListItem, ListState, Paragraph};
use ratatui::Frame;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OnboardingStep {
    ParentFolders,
    PinnedPaths,
    DefaultHarness,
    KeymapAndTheme,
}

impl OnboardingStep {
    pub fn index(self) -> usize {
        match self {
            Self::ParentFolders => 0,
            Self::PinnedPaths => 1,
            Self::DefaultHarness => 2,
            Self::KeymapAndTheme => 3,
        }
    }

    pub fn next(self) -> Option<Self> {
        match self {
            Self::ParentFolders => Some(Self::PinnedPaths),
            Self::PinnedPaths => Some(Self::DefaultHarness),
            Self::DefaultHarness => Some(Self::KeymapAndTheme),
            Self::KeymapAndTheme => None,
        }
    }

    pub fn prev(self) -> Option<Self> {
        match self {
            Self::ParentFolders => None,
            Self::PinnedPaths => Some(Self::ParentFolders),
            Self::DefaultHarness => Some(Self::PinnedPaths),
            Self::KeymapAndTheme => Some(Self::DefaultHarness),
        }
    }
}

#[derive(Debug, Clone)]
pub struct OnboardingState {
    pub step: OnboardingStep,
    pub path_input: String,
    pub editing: bool,
    pub selected_idx: usize,
    pub harness_idx: usize,
    pub theme_idx: usize,
    pub status_msg: Option<String>,
}

impl Default for OnboardingState {
    fn default() -> Self {
        Self {
            step: OnboardingStep::ParentFolders,
            path_input: String::new(),
            editing: false,
            selected_idx: 0,
            harness_idx: 0,
            theme_idx: 1,
            status_msg: None,
        }
    }
}

pub fn render_onboarding(
    frame: &mut Frame<'_>,
    area: Rect,
    state: &OnboardingState,
    config: &AppConfig,
    installed: &[InstalledHarness],
    themes: &[Theme],
    theme: &ResolvedTheme,
) {
    let base_bg = Block::default().style(Style::default().bg(theme.base.bg).fg(theme.base.text));
    frame.render_widget(base_bg, area);

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(8),
            Constraint::Length(3),
            Constraint::Min(10),
            Constraint::Length(2),
        ])
        .split(area);

    // Header logo
    let logo_lines: Vec<Line<'_>> = CODE_SPOG_LOGO
        .iter()
        .map(|l| {
            Line::from(Span::styled(
                *l,
                Style::default()
                    .fg(theme.base.primary)
                    .add_modifier(Modifier::BOLD),
            ))
        })
        .collect();
    let logo = Paragraph::new(logo_lines).alignment(Alignment::Center);
    frame.render_widget(logo, chunks[0]);

    // Step indicator
    let steps = [
        "1. Parent Folders",
        "2. Pinned Paths",
        "3. Default Harness",
        "4. Keymap & Theme",
    ];
    let mut step_spans = Vec::new();
    for (idx, label) in steps.iter().enumerate() {
        let active = idx == state.step.index();
        let style = if active {
            Style::default()
                .fg(theme.base.bg)
                .bg(theme.base.primary)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(theme.base.secondary)
        };
        step_spans.push(Span::styled(format!(" {} ", label), style));
        if idx + 1 < steps.len() {
            step_spans.push(Span::styled(
                "  >  ",
                Style::default().fg(theme.base.secondary),
            ));
        }
    }
    let stepper = Paragraph::new(Line::from(step_spans))
        .alignment(Alignment::Center)
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(Style::default().fg(theme.mux.pane_border_inactive)),
        );
    frame.render_widget(stepper, chunks[1]);

    // Step Body
    let body_block = Block::default()
        .title(" Onboarding Setup ")
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(theme.mux.pane_border_active))
        .style(Style::default().bg(theme.base.bg).fg(theme.base.text));

    match state.step {
        OnboardingStep::ParentFolders => {
            render_path_step(
                frame,
                chunks[2],
                body_block,
                "Add directories scanned (depth 1) for coding projects (e.g. C:\\dev\\Projects):",
                &config.parent_folders,
                state,
                theme,
            );
        }
        OnboardingStep::PinnedPaths => {
            render_path_step(
                frame,
                chunks[2],
                body_block,
                "Optional: pin standalone project directories (dotfiles, companion sites):",
                &config.pinned_paths,
                state,
                theme,
            );
        }
        OnboardingStep::DefaultHarness => {
            let inner = body_block.inner(chunks[2]);
            frame.render_widget(body_block, chunks[2]);
            let parts = Layout::default()
                .direction(Direction::Vertical)
                .constraints([Constraint::Length(2), Constraint::Min(4)])
                .split(inner);

            let prompt = Paragraph::new(format!(
                "Detected {} installed harness(es) on PATH. Select your global default:",
                installed.len()
            ))
            .style(Style::default().fg(theme.base.text));
            frame.render_widget(prompt, parts[0]);

            let items: Vec<ListItem<'_>> = installed
                .iter()
                .map(|h| {
                    ListItem::new(format!(
                        "{} ({}) [{}]",
                        h.def.display_name,
                        h.def.id,
                        h.resolved.resolved_path.display()
                    ))
                })
                .collect();
            let list = List::new(items)
                .highlight_style(
                    Style::default()
                        .bg(theme.mux.sidebar_bg)
                        .fg(theme.base.primary)
                        .add_modifier(Modifier::BOLD),
                )
                .highlight_symbol("> ");
            let mut list_state = ListState::default();
            if !installed.is_empty() {
                list_state.select(Some(state.harness_idx.min(installed.len() - 1)));
            }
            frame.render_stateful_widget(list, parts[1], &mut list_state);
        }
        OnboardingStep::KeymapAndTheme => {
            let inner = body_block.inner(chunks[2]);
            frame.render_widget(body_block, chunks[2]);
            let current_theme_name = themes
                .get(state.theme_idx % themes.len().max(1))
                .map(|t| t.name.as_str())
                .unwrap_or("default");
            let sync_label = if config.theme_sync_code_scaffold {
                "ON (carry over code-scaffold theme when unpinned)"
            } else {
                "OFF (standalone)"
            };
            let preset_label = match config.keymap_preset {
                KeymapPreset::Prefix => "Prefix Mode (Ctrl+Space leader, zero harness collisions)",
                KeymapPreset::DirectChords => "Direct Chords (Alt+1..9, Ctrl+Shift+P/V/S)",
            };
            let lines = vec![
                Line::from(vec![
                    Span::styled(
                        "Keymap Preset [K to toggle]: ",
                        Style::default().fg(theme.base.secondary),
                    ),
                    Span::styled(
                        preset_label,
                        Style::default()
                            .fg(theme.base.primary)
                            .add_modifier(Modifier::BOLD),
                    ),
                ]),
                Line::from(""),
                Line::from(vec![
                    Span::styled(
                        "Theme [T/Left/Right to cycle]: ",
                        Style::default().fg(theme.base.secondary),
                    ),
                    Span::styled(
                        current_theme_name,
                        Style::default()
                            .fg(theme.base.primary)
                            .add_modifier(Modifier::BOLD),
                    ),
                ]),
                Line::from(""),
                Line::from(vec![
                    Span::styled(
                        "Code-Scaffold Theme Carry-Over [S to toggle]: ",
                        Style::default().fg(theme.base.secondary),
                    ),
                    Span::styled(sync_label, Style::default().fg(theme.base.accent)),
                ]),
                Line::from(""),
                Line::from(Span::styled(
                    "Press Enter to save configuration and enter Launch Cockpit.",
                    Style::default().fg(theme.mux.status_running),
                )),
            ];
            let p = Paragraph::new(lines);
            frame.render_widget(p, inner);
        }
    }

    // Footer hints
    let footer_text = if state.editing {
        "Type or Ctrl+V paste path | Enter: Add path | Esc: Cancel input".to_string()
    } else if let Some(msg) = &state.status_msg {
        msg.clone()
    } else {
        match state.step {
            OnboardingStep::ParentFolders | OnboardingStep::PinnedPaths => {
                "A: Browse / Paste folder | D: Remove selected | Enter/N: Next step | Backspace: Prev | Esc: Skip to Cockpit"
                    .to_string()
            }
            OnboardingStep::DefaultHarness => {
                "Up/Down: Choose default | Enter/N: Next step | Backspace: Prev".to_string()
            }
            OnboardingStep::KeymapAndTheme => {
                "K: Toggle Keymap | Left/Right/T: Cycle Theme | S: Toggle Scaffold Sync | Enter: Finish"
                    .to_string()
            }
        }
    };
    let footer = Paragraph::new(footer_text)
        .alignment(Alignment::Center)
        .style(Style::default().fg(theme.base.secondary));
    frame.render_widget(footer, chunks[3]);
}

fn render_path_step(
    frame: &mut Frame<'_>,
    area: Rect,
    block: Block<'_>,
    description: &str,
    items_paths: &[std::path::PathBuf],
    state: &OnboardingState,
    theme: &ResolvedTheme,
) {
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let parts = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(2),
            Constraint::Length(3),
            Constraint::Min(4),
        ])
        .split(inner);

    frame.render_widget(
        Paragraph::new(description).style(Style::default().fg(theme.base.text)),
        parts[0],
    );

    let input_border = if state.editing {
        theme.base.primary
    } else {
        theme.mux.pane_border_inactive
    };
    let input_box = Paragraph::new(state.path_input.as_str()).block(
        Block::default()
            .title(" Add Directory (Press A) ")
            .borders(Borders::ALL)
            .border_style(Style::default().fg(input_border)),
    );
    frame.render_widget(input_box, parts[1]);
    if state.editing {
        frame.set_cursor(
            parts[1].x + 1 + state.path_input.len() as u16,
            parts[1].y + 1,
        );
    }

    let list_items: Vec<ListItem<'_>> = if items_paths.is_empty() {
        vec![ListItem::new(
            "(none configured yet - press A to browse or paste a path)",
        )]
    } else {
        items_paths
            .iter()
            .map(|p| {
                let prefix = if p.is_dir() { "" } else { "[MISSING] " };
                ListItem::new(format!("{}{}", prefix, p.to_string_lossy()))
            })
            .collect()
    };
    let list = List::new(list_items)
        .highlight_style(
            Style::default()
                .bg(theme.mux.sidebar_bg)
                .fg(theme.base.primary)
                .add_modifier(Modifier::BOLD),
        )
        .highlight_symbol("> ");
    let mut ls = ListState::default();
    if !items_paths.is_empty() {
        ls.select(Some(state.selected_idx.min(items_paths.len() - 1)));
    }
    frame.render_stateful_widget(list, parts[2], &mut ls);
}
