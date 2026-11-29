use crate::config::{AppConfig, KeymapPreset};
use crate::harness::InstalledHarness;
use crate::path_env::{unix_install_command, PathCheckStatus};
use crate::theme::{ResolvedTheme, Theme};
use crate::ui::guide::render_guide_panel;
use crate::ui::CODE_SPOG_LOGO;
use ratatui::layout::{Alignment, Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, List, ListItem, ListState, Paragraph, Wrap};
use ratatui::Frame;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OnboardingStep {
    WelcomePath,
    ParentFolders,
    PinnedPaths,
    DefaultHarness,
    KeymapAndTheme,
    QuickGuide,
}

impl OnboardingStep {
    pub fn index(self) -> usize {
        match self {
            Self::WelcomePath => 0,
            Self::ParentFolders => 1,
            Self::PinnedPaths => 2,
            Self::DefaultHarness => 3,
            Self::KeymapAndTheme => 4,
            Self::QuickGuide => 5,
        }
    }

    pub fn next(self) -> Option<Self> {
        match self {
            Self::WelcomePath => Some(Self::ParentFolders),
            Self::ParentFolders => Some(Self::PinnedPaths),
            Self::PinnedPaths => Some(Self::DefaultHarness),
            Self::DefaultHarness => Some(Self::KeymapAndTheme),
            Self::KeymapAndTheme => Some(Self::QuickGuide),
            Self::QuickGuide => None,
        }
    }

    pub fn prev(self) -> Option<Self> {
        match self {
            Self::WelcomePath => None,
            Self::ParentFolders => Some(Self::WelcomePath),
            Self::PinnedPaths => Some(Self::ParentFolders),
            Self::DefaultHarness => Some(Self::PinnedPaths),
            Self::KeymapAndTheme => Some(Self::DefaultHarness),
            Self::QuickGuide => Some(Self::KeymapAndTheme),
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
    pub guide_idx: usize,
    pub path_status: PathCheckStatus,
    pub status_msg: Option<String>,
}

impl Default for OnboardingState {
    fn default() -> Self {
        Self {
            step: OnboardingStep::WelcomePath,
            path_input: String::new(),
            editing: false,
            selected_idx: 0,
            harness_idx: 0,
            theme_idx: 1,
            guide_idx: 0,
            path_status: PathCheckStatus::default(),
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

    // Header logo (1 blank top row, 6 gradient + shadow logo lines, 1 blank bottom row)
    let logo = Paragraph::new(build_hero_logo_lines(theme)).alignment(Alignment::Center);
    frame.render_widget(logo, chunks[0]);

    // Step indicator
    let steps = [
        "1. CLI & PATH",
        "2. Folders",
        "3. Pinned",
        "4. Harness",
        "5. Theme",
        "6. Guide",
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
                " > ",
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
        OnboardingStep::WelcomePath => {
            let inner = body_block.inner(chunks[2]);
            frame.render_widget(body_block, chunks[2]);
            let exe_dir_display = state
                .path_status
                .exe_dir
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| "(unknown)".to_string());
            let mut lines = vec![
                Line::from(Span::styled(
                    "Code SPOG lets you run CLI coding agents in split panes across any project directory.",
                    Style::default().fg(theme.base.text),
                )),
                Line::from(vec![
                    Span::styled(
                        "Executable Directory: ",
                        Style::default().fg(theme.base.secondary),
                    ),
                    Span::styled(exe_dir_display, Style::default().fg(theme.base.accent)),
                ]),
                Line::from(""),
            ];
            if state.path_status.in_path {
                lines.push(Line::from(Span::styled(
                    "[OK] Code SPOG is detected in your system PATH.",
                    Style::default()
                        .fg(theme.mux.status_running)
                        .add_modifier(Modifier::BOLD),
                )));
                lines.push(Line::from(
                    "You can launch 'code-spog' or 'spog' natively from any directory in your terminal (e.g. 'spog .').",
                ));
                if state.path_status.added_in_session {
                    lines.push(Line::from(""));
                    lines.push(Line::from(Span::styled(
                        "Windows User PATH updated! Open a new terminal window for global commands to take effect.",
                        Style::default().fg(theme.base.primary),
                    )));
                }
            } else {
                lines.push(Line::from(Span::styled(
                    "[!] Code SPOG is NOT currently detected in your system PATH.",
                    Style::default()
                        .fg(theme.mux.status_waiting)
                        .add_modifier(Modifier::BOLD),
                )));
                lines.push(Line::from(
                    "Adding it lets you type 'code-spog' or 'spog' from any directory in your terminal.",
                ));
                lines.push(Line::from(""));
                if cfg!(windows) {
                    lines.push(Line::from(Span::styled(
                        "Press [P] to automatically add this directory to your Windows User PATH.",
                        Style::default()
                            .fg(theme.base.primary)
                            .add_modifier(Modifier::BOLD),
                    )));
                } else {
                    let cmd = state
                        .path_status
                        .exe_dir
                        .as_deref()
                        .map(unix_install_command)
                        .unwrap_or_else(|| {
                            "sudo ln -sf \"$(pwd)/code-spog\" \"$(pwd)/spog\" /usr/local/bin/"
                                .to_string()
                        });
                    lines.push(Line::from(format!("On Linux/macOS, run: {}", cmd)));
                    lines.push(Line::from(Span::styled(
                        "Press [P] to copy this command to your clipboard.",
                        Style::default()
                            .fg(theme.base.primary)
                            .add_modifier(Modifier::BOLD),
                    )));
                }
            }
            lines.push(Line::from(""));
            lines.push(Line::from(Span::styled(
                "Press [Enter], [Tab], or [N] to continue setup, or [Esc] to skip to Launch Cockpit.",
                Style::default().fg(theme.mux.status_running),
            )));
            frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), inner);
        }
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
                .constraints([Constraint::Length(3), Constraint::Min(4)])
                .split(inner);

            let prompt = Paragraph::new(vec![
                Line::from(format!(
                    "Detected {} installed harness(es) on PATH. Pick your default coding agent or shell:",
                    installed.len()
                )),
                Line::from(Span::styled(
                    "Note: You can rotate harnesses anytime in Cockpit [H] or per-pane in Multi-Project Workspaces.",
                    Style::default().fg(theme.base.secondary),
                )),
            ])
            .wrap(Wrap { trim: false })
            .style(Style::default().fg(theme.base.text));
            frame.render_widget(prompt, parts[0]);

            let items: Vec<ListItem<'_>> = installed
                .iter()
                .map(|h| {
                    ListItem::new(format!(
                        "{} [{}]",
                        h.def.display_name,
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
                    "Tip: Prefix Mode (Ctrl+Space leader) avoids overriding CLI agent shortcuts.",
                    Style::default().fg(theme.base.secondary),
                )),
                Line::from(""),
                Line::from(Span::styled(
                    "Press [Enter] for the optional Quick Guide (or [L] / [Esc] to jump straight to Cockpit).",
                    Style::default().fg(theme.mux.status_running),
                )),
            ];
            let p = Paragraph::new(lines).wrap(Wrap { trim: false });
            frame.render_widget(p, inner);
        }
        OnboardingStep::QuickGuide => {
            let guide_block =
                body_block.title(" Quick Guide (Optional Deep Dive - Press L to Launch Cockpit) ");
            let inner = guide_block.inner(chunks[2]);
            frame.render_widget(guide_block, chunks[2]);
            render_guide_panel(
                frame,
                inner,
                state.guide_idx,
                &config.reviewed_guide_topics,
                theme,
                true,
            );
        }
    }

    // Footer hints
    let footer_text = if state.editing {
        "Type or Ctrl+V paste path | Enter: Add path | Esc: Cancel input".to_string()
    } else if let Some(msg) = &state.status_msg {
        msg.clone()
    } else {
        match state.step {
            OnboardingStep::WelcomePath => {
                if state.path_status.in_path {
                    "Enter/Tab/N: Continue | Esc: Skip to Cockpit".to_string()
                } else if cfg!(windows) {
                    "P: Add to User PATH | Enter/Tab/N: Continue | Esc: Skip to Cockpit".to_string()
                } else {
                    "P: Copy Install Command | Enter/Tab/N: Continue | Esc: Skip to Cockpit"
                        .to_string()
                }
            }
            OnboardingStep::ParentFolders | OnboardingStep::PinnedPaths => {
                "A: Browse / Paste folder | D: Remove selected | Enter/N: Next step | Backspace: Prev | Esc: Skip to Cockpit"
                    .to_string()
            }
            OnboardingStep::DefaultHarness => {
                "Up/Down: Choose default | Enter/N: Next step | Backspace: Prev | Esc: Skip to Cockpit"
                    .to_string()
            }
            OnboardingStep::KeymapAndTheme => {
                "K: Keymap | Left/Right/T: Theme | S: Scaffold Sync | Enter: Quick Guide | L/Esc: Launch Cockpit"
                    .to_string()
            }
            OnboardingStep::QuickGuide => {
                "Up/Down/1-7: Topic | Space: Toggle [x] | Enter: Mark & Next | A: Toggle All | L/Esc: Launch Cockpit | Backspace: Prev"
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

fn lerp_color(a: Color, b: Color, t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    match (a, b) {
        (Color::Rgb(r1, g1, b1), Color::Rgb(r2, g2, b2)) => Color::Rgb(
            (r1 as f32 + (r2 as f32 - r1 as f32) * t).round() as u8,
            (g1 as f32 + (g2 as f32 - g1 as f32) * t).round() as u8,
            (b1 as f32 + (b2 as f32 - b1 as f32) * t).round() as u8,
        ),
        _ => {
            if t < 0.5 {
                a
            } else {
                b
            }
        }
    }
}

fn build_hero_logo_lines(theme: &ResolvedTheme) -> Vec<Line<'static>> {
    let start = theme.base.primary;
    let end = if theme.base.primary == theme.base.accent {
        lerp_color(theme.base.primary, theme.base.text, 0.40)
    } else {
        lerp_color(theme.base.accent, theme.base.text, 0.25)
    };
    let shadow = lerp_color(theme.base.secondary, theme.base.accent, 0.35);
    let shadow_style = Style::default().fg(shadow);
    let row_denom = CODE_SPOG_LOGO.len().saturating_sub(1).max(1) as f32;

    let mut lines = Vec::with_capacity(CODE_SPOG_LOGO.len() + 1);
    lines.push(Line::from(""));

    for (row_idx, row_str) in CODE_SPOG_LOGO.iter().enumerate() {
        let chars: Vec<char> = row_str.chars().collect();
        let col_denom = chars.len().saturating_sub(1).max(1) as f32;
        let y_t = row_idx as f32 / row_denom;

        let mut spans: Vec<Span<'static>> = Vec::new();
        let mut space_run = String::new();
        let mut shadow_run = String::new();

        for (col_idx, ch) in chars.into_iter().enumerate() {
            match ch {
                ' ' => {
                    if !shadow_run.is_empty() {
                        spans.push(Span::styled(std::mem::take(&mut shadow_run), shadow_style));
                    }
                    space_run.push(' ');
                }
                '█' => {
                    if !space_run.is_empty() {
                        spans.push(Span::raw(std::mem::take(&mut space_run)));
                    }
                    if !shadow_run.is_empty() {
                        spans.push(Span::styled(std::mem::take(&mut shadow_run), shadow_style));
                    }
                    let x_t = col_idx as f32 / col_denom;
                    let mix = (0.78 * x_t + 0.22 * y_t).clamp(0.0, 1.0);
                    let fg = lerp_color(start, end, mix);
                    spans.push(Span::styled(
                        "█",
                        Style::default().fg(fg).add_modifier(Modifier::BOLD),
                    ));
                }
                '╔' | '╗' | '╚' | '╝' | '═' | '║' => {
                    if !space_run.is_empty() {
                        spans.push(Span::raw(std::mem::take(&mut space_run)));
                    }
                    shadow_run.push(ch);
                }
                other => {
                    if !space_run.is_empty() {
                        spans.push(Span::raw(std::mem::take(&mut space_run)));
                    }
                    if !shadow_run.is_empty() {
                        spans.push(Span::styled(std::mem::take(&mut shadow_run), shadow_style));
                    }
                    spans.push(Span::styled(other.to_string(), shadow_style));
                }
            }
        }
        if !shadow_run.is_empty() {
            spans.push(Span::styled(shadow_run, shadow_style));
        }
        if !space_run.is_empty() {
            spans.push(Span::raw(space_run));
        }

        lines.push(Line::from(spans));
    }

    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{MuxTokenOverrides, ThemeEngine};

    #[test]
    fn test_hero_logo_applies_theme_gradient_and_distinct_shadow() {
        for name in ["default", "knicksin5"] {
            let resolved =
                ThemeEngine::resolve(Some(name), false, &[], &MuxTokenOverrides::default(), None);
            let lines = build_hero_logo_lines(&resolved);
            assert_eq!(lines.len(), 7);
            assert_eq!(lines[0].width(), 0);

            let row1_spans = &lines[1].spans;
            let face_colors: Vec<Color> = row1_spans
                .iter()
                .filter(|s| s.content == "█")
                .map(|s| {
                    assert!(s.style.add_modifier.contains(Modifier::BOLD));
                    s.style.fg.unwrap()
                })
                .collect();
            assert!(face_colors.len() > 2);
            assert_ne!(face_colors.first(), face_colors.last());

            let shadow_span = row1_spans
                .iter()
                .find(|s| s.content.contains('╗') || s.content.contains('═'))
                .expect("expected shadow glyph span");
            assert!(!shadow_span.style.add_modifier.contains(Modifier::BOLD));
            let shadow_fg = shadow_span.style.fg.unwrap();
            assert!(!face_colors.contains(&shadow_fg));
        }
    }
}
