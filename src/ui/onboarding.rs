use crate::config::{normalize_project_key, AppConfig, KeymapPreset};
use crate::discovery::suggest_common_project_folders;
use crate::harness::InstalledHarness;
use crate::path_env::{unix_install_command, PathCheckStatus};
use crate::theme::{ResolvedTheme, Theme};
use crate::ui::CODE_SPOG_LOGO;
use ratatui::layout::{Alignment, Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, List, ListItem, ListState, Paragraph, Wrap};
use ratatui::Frame;
use std::collections::HashSet;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OnboardingStep {
    Folders,
    DefaultHarness,
    Ready,
}

impl OnboardingStep {
    pub fn index(self) -> usize {
        match self {
            Self::Folders => 0,
            Self::DefaultHarness => 1,
            Self::Ready => 2,
        }
    }

    pub fn next(self) -> Option<Self> {
        match self {
            Self::Folders => Some(Self::DefaultHarness),
            Self::DefaultHarness => Some(Self::Ready),
            Self::Ready => None,
        }
    }

    pub fn prev(self) -> Option<Self> {
        match self {
            Self::Folders => None,
            Self::DefaultHarness => Some(Self::Folders),
            Self::Ready => Some(Self::DefaultHarness),
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            Self::Folders => "Step 1 of 3: Project Folders",
            Self::DefaultHarness => "Step 2 of 3: Default Agent",
            Self::Ready => "Step 3 of 3: Ready to Launch",
        }
    }
}

#[derive(Debug, Clone)]
pub struct OnboardingState {
    pub step: OnboardingStep,
    pub suggested_folders: Vec<PathBuf>,
    pub selected_idx: usize,
    pub harness_idx: usize,
    pub theme_idx: usize,
    pub path_status: PathCheckStatus,
    pub status_msg: Option<String>,
    pub launcher_nav_rect: Option<Rect>,
    pub workspace_nav_rect: Option<Rect>,
    pub live_session_count: usize,
    pub folder_row_rects: Vec<(usize, Rect)>,
    pub harness_row_rects: Vec<(usize, Rect)>,
    pub add_folder_btn_rect: Option<Rect>,
    pub primary_btn_rect: Option<Rect>,
    pub path_btn_rect: Option<Rect>,
    pub guide_btn_rect: Option<Rect>,
}

impl Default for OnboardingState {
    fn default() -> Self {
        Self {
            step: OnboardingStep::Folders,
            suggested_folders: suggest_common_project_folders(),
            selected_idx: 0,
            harness_idx: 0,
            theme_idx: 1,
            path_status: PathCheckStatus::default(),
            status_msg: None,
            launcher_nav_rect: None,
            workspace_nav_rect: None,
            live_session_count: 0,
            folder_row_rects: Vec::new(),
            harness_row_rects: Vec::new(),
            add_folder_btn_rect: None,
            primary_btn_rect: None,
            path_btn_rect: None,
            guide_btn_rect: None,
        }
    }
}

/// Returns the combined deduplicated folder checklist `(path, is_configured)`.
pub fn combined_onboarding_folders(
    config: &AppConfig,
    suggested: &[PathBuf],
) -> Vec<(PathBuf, bool)> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for p in &config.parent_folders {
        let key = normalize_project_key(p).to_ascii_lowercase();
        if seen.insert(key) {
            out.push((p.clone(), true));
        }
    }
    for p in suggested {
        let key = normalize_project_key(p).to_ascii_lowercase();
        if seen.insert(key) {
            out.push((p.clone(), false));
        }
    }
    out
}

pub fn render_onboarding(
    frame: &mut Frame<'_>,
    area: Rect,
    state: &mut OnboardingState,
    config: &AppConfig,
    installed: &[InstalledHarness],
    themes: &[Theme],
    theme: &ResolvedTheme,
) {
    state.launcher_nav_rect = None;
    state.workspace_nav_rect = None;
    state.folder_row_rects.clear();
    state.harness_row_rects.clear();
    state.add_folder_btn_rect = None;
    state.primary_btn_rect = None;
    state.path_btn_rect = None;
    state.guide_btn_rect = None;

    let base_bg = Block::default().style(Style::default().bg(theme.base.bg).fg(theme.base.text));
    frame.render_widget(base_bg, area);

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1),
            Constraint::Length(8),
            Constraint::Min(10),
            Constraint::Length(1),
        ])
        .split(area);

    // Top row: Brand/step on left + normalized 3-stage navigation pill in top-right corner
    let top_area = chunks[0];
    let version = option_env!("GIT_VERSION").unwrap_or(env!("CARGO_PKG_VERSION"));
    let left_brand = format!(" CODE SPOG v{} ", version);
    let left_sub = format!("  |  {}", state.step.subtitle());
    let stage1 = " [Setup] ";
    let sep = " • ";
    let stage2 = " Launcher ";
    let stage3 = if state.live_session_count > 0 {
        format!(" Workspace ({} live) ", state.live_session_count)
    } else {
        " Workspace ".to_string()
    };

    let nav_w = (stage1.chars().count()
        + sep.chars().count()
        + stage2.chars().count()
        + sep.chars().count()
        + stage3.chars().count()) as u16;
    let right_end = top_area.x.saturating_add(top_area.width);
    let min_left_end = top_area
        .x
        .saturating_add((left_brand.len() + left_sub.len()) as u16);
    let nav_x = right_end.saturating_sub(nav_w).max(min_left_end + 1);
    let filler_len = nav_x.saturating_sub(min_left_end) as usize;

    let stage2_x = nav_x.saturating_add((stage1.chars().count() + sep.chars().count()) as u16);
    let stage3_x = stage2_x.saturating_add((stage2.chars().count() + sep.chars().count()) as u16);
    if top_area.height > 0 {
        state.launcher_nav_rect = Some(Rect::new(
            stage2_x,
            top_area.y,
            stage2.chars().count() as u16,
            1,
        ));
        state.workspace_nav_rect = Some(Rect::new(
            stage3_x,
            top_area.y,
            stage3.chars().count() as u16,
            1,
        ));
    }

    let ws_stage_style = if state.live_session_count > 0 {
        Style::default()
            .fg(theme.mux.status_running)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(theme.base.secondary)
    };
    let top_line = Line::from(vec![
        Span::styled(
            left_brand,
            Style::default()
                .bg(theme.base.primary)
                .fg(theme.base.bg)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(left_sub, Style::default().fg(theme.base.secondary)),
        Span::raw(" ".repeat(filler_len)),
        Span::styled(
            stage1,
            Style::default()
                .fg(theme.base.bg)
                .bg(theme.base.primary)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(sep, Style::default().fg(theme.base.secondary)),
        Span::styled(
            stage2,
            Style::default()
                .fg(theme.base.accent)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(sep, Style::default().fg(theme.base.secondary)),
        Span::styled(stage3, ws_stage_style),
    ]);
    frame.render_widget(Paragraph::new(top_line), top_area);

    // Header logo (1 blank top row, 6 gradient + shadow logo lines)
    let logo = Paragraph::new(build_hero_logo_lines(theme)).alignment(Alignment::Center);
    frame.render_widget(logo, chunks[1]);

    // Step Body
    let body_block = Block::default()
        .title(format!(" Setup - {} ", state.step.subtitle()))
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(theme.mux.pane_border_active))
        .style(Style::default().bg(theme.base.bg).fg(theme.base.text));

    match state.step {
        OnboardingStep::Folders => {
            let inner = body_block.inner(chunks[2]);
            frame.render_widget(body_block, chunks[2]);
            let parts = Layout::default()
                .direction(Direction::Vertical)
                .constraints([
                    Constraint::Length(3),
                    Constraint::Min(4),
                    Constraint::Length(1),
                ])
                .split(inner);

            let intro = Paragraph::new(vec![
                Line::from(
                    "Select folders containing your projects so Launcher lists them automatically for 1-click access.",
                ),
                Line::from(Span::styled(
                    "Click any row (or press Space) to toggle [x]. You can always add or edit folders later from [Folders (F)].",
                    Style::default().fg(theme.base.secondary),
                )),
            ])
            .wrap(Wrap { trim: true });
            frame.render_widget(intro, parts[0]);

            let rows = combined_onboarding_folders(config, &state.suggested_folders);
            let list_items: Vec<ListItem<'_>> = if rows.is_empty() {
                vec![ListItem::new(
                    "No common folders auto-detected. Click [+ Browse / Paste Folder (A)] below or continue to use current folder.",
                )]
            } else {
                rows.iter()
                    .map(|(p, checked)| {
                        let mark = if *checked { "[x]" } else { "[ ]" };
                        let missing = if *checked && !p.is_dir() {
                            " [MISSING]"
                        } else {
                            ""
                        };
                        let style = if *checked {
                            Style::default()
                                .fg(theme.mux.status_running)
                                .add_modifier(Modifier::BOLD)
                        } else {
                            Style::default().fg(theme.base.text)
                        };
                        ListItem::new(Line::from(vec![
                            Span::styled(format!("{} ", mark), style),
                            Span::raw(format!("{}{}", p.to_string_lossy(), missing)),
                        ]))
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
            if !rows.is_empty() {
                ls.select(Some(state.selected_idx.min(rows.len() - 1)));
            }
            frame.render_stateful_widget(list, parts[1], &mut ls);
            if !rows.is_empty() {
                let vis = parts[1].height as usize;
                let off = ls.offset();
                for (row_offset, idx) in (off..rows.len().min(off + vis)).enumerate() {
                    state.folder_row_rects.push((
                        idx,
                        Rect::new(
                            parts[1].x,
                            parts[1].y + row_offset as u16,
                            parts[1].width,
                            1,
                        ),
                    ));
                }
            }

            let add_label = " [+ Browse / Paste Folder (A)] ";
            let next_label = " [Next -> (Enter)] ";
            let btn_y = parts[2].y;
            let mut bx = parts[2].x;
            state.add_folder_btn_rect = Some(Rect::new(bx, btn_y, add_label.len() as u16, 1));
            bx = bx.saturating_add(add_label.len() as u16 + 2);
            state.primary_btn_rect = Some(Rect::new(bx, btn_y, next_label.len() as u16, 1));
            frame.render_widget(
                Paragraph::new(Line::from(vec![
                    Span::styled(
                        add_label,
                        Style::default()
                            .fg(theme.base.accent)
                            .add_modifier(Modifier::BOLD),
                    ),
                    Span::raw("  "),
                    Span::styled(
                        next_label,
                        Style::default()
                            .bg(theme.mux.status_running)
                            .fg(theme.base.bg)
                            .add_modifier(Modifier::BOLD),
                    ),
                ])),
                parts[2],
            );
        }
        OnboardingStep::DefaultHarness => {
            let inner = body_block.inner(chunks[2]);
            frame.render_widget(body_block, chunks[2]);
            let parts = Layout::default()
                .direction(Direction::Vertical)
                .constraints([
                    Constraint::Length(3),
                    Constraint::Min(4),
                    Constraint::Length(1),
                ])
                .split(inner);

            let prompt = Paragraph::new(vec![
                Line::from(format!(
                    "Detected {} installed CLI harness(es) on PATH. Pick your default coding agent:",
                    installed.len()
                )),
                Line::from(Span::styled(
                    "Note: Every project remembers its own agent and split layout once launched.",
                    Style::default().fg(theme.base.secondary),
                )),
            ])
            .wrap(Wrap { trim: true })
            .style(Style::default().fg(theme.base.text));
            frame.render_widget(prompt, parts[0]);

            let items: Vec<ListItem<'_>> = installed
                .iter()
                .map(|h| {
                    ListItem::new(format!(
                        "{}  ({})",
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
            if !installed.is_empty() {
                let vis = parts[1].height as usize;
                let off = list_state.offset();
                for (row_offset, idx) in (off..installed.len().min(off + vis)).enumerate() {
                    state.harness_row_rects.push((
                        idx,
                        Rect::new(
                            parts[1].x,
                            parts[1].y + row_offset as u16,
                            parts[1].width,
                            1,
                        ),
                    ));
                }
            }

            let next_label = " [Next -> (Enter)] ";
            state.primary_btn_rect = Some(Rect::new(
                parts[2].x,
                parts[2].y,
                next_label.len() as u16,
                1,
            ));
            frame.render_widget(
                Paragraph::new(Line::from(Span::styled(
                    next_label,
                    Style::default()
                        .bg(theme.mux.status_running)
                        .fg(theme.base.bg)
                        .add_modifier(Modifier::BOLD),
                ))),
                parts[2],
            );
        }
        OnboardingStep::Ready => {
            let inner = body_block.inner(chunks[2]);
            frame.render_widget(body_block, chunks[2]);
            let parts = Layout::default()
                .direction(Direction::Vertical)
                .constraints([Constraint::Min(6), Constraint::Length(1)])
                .split(inner);

            let current_theme_name = themes
                .get(state.theme_idx % themes.len().max(1))
                .map(|t| t.name.as_str())
                .unwrap_or("default");
            let selected_agent = installed
                .get(state.harness_idx.min(installed.len().saturating_sub(1)))
                .map(|h| h.def.display_name.as_str())
                .unwrap_or("Auto");
            let folders_summary = if config.parent_folders.is_empty() {
                "None configured yet (Launcher opens current folder; click [Folders] anytime)"
                    .to_string()
            } else {
                format!("{} project root(s) configured", config.parent_folders.len())
            };
            let keymap_label = match config.keymap_preset {
                KeymapPreset::Prefix => "Prefix (Ctrl+Space menu)",
                KeymapPreset::DirectChords => "Direct Chords (Alt+keys)",
            };

            let mut lines = vec![
                Line::from(vec![
                    Span::styled(
                        "Project Folders: ",
                        Style::default().fg(theme.base.secondary),
                    ),
                    Span::styled(folders_summary, Style::default().fg(theme.base.accent)),
                ]),
                Line::from(vec![
                    Span::styled(
                        "Default Agent:   ",
                        Style::default().fg(theme.base.secondary),
                    ),
                    Span::styled(
                        selected_agent,
                        Style::default()
                            .fg(theme.base.primary)
                            .add_modifier(Modifier::BOLD),
                    ),
                ]),
                Line::from(vec![
                    Span::styled(
                        "Theme [T]:       ",
                        Style::default().fg(theme.base.secondary),
                    ),
                    Span::styled(current_theme_name, Style::default().fg(theme.base.accent)),
                    Span::raw("   |   "),
                    Span::styled("Keymap [K]: ", Style::default().fg(theme.base.secondary)),
                    Span::styled(keymap_label, Style::default().fg(theme.base.text)),
                ]),
                Line::from(""),
            ];

            if state.path_status.in_path {
                lines.push(Line::from(Span::styled(
                    "[OK] System PATH detected: run 'spog .' or 'code-spog <dir>' from any terminal.",
                    Style::default()
                        .fg(theme.mux.status_running)
                        .add_modifier(Modifier::BOLD),
                )));
                if state.path_status.added_in_session {
                    lines.push(Line::from(Span::styled(
                        "Windows User PATH updated! Open a new terminal window for global 'spog' access.",
                        Style::default().fg(theme.base.primary),
                    )));
                }
            } else {
                lines.push(Line::from(Span::styled(
                    "[!] Code SPOG is not yet in your system PATH (press [P] or click [Add to PATH] below).",
                    Style::default()
                        .fg(theme.mux.status_waiting)
                        .add_modifier(Modifier::BOLD),
                )));
                if !cfg!(windows) {
                    let cmd = state
                        .path_status
                        .exe_dir
                        .as_deref()
                        .map(unix_install_command)
                        .unwrap_or_else(|| {
                            "sudo ln -sf \"$(pwd)/code-spog\" \"$(pwd)/spog\" /usr/local/bin/"
                                .to_string()
                        });
                    lines.push(Line::from(Span::styled(
                        format!("Unix install: {}", cmd),
                        Style::default().fg(theme.base.secondary),
                    )));
                }
            }

            frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: true }), parts[0]);

            let open_label = " [Open Launcher (Enter)] ";
            let guide_label = " [Quick Guide (?)] ";
            let path_label = if state.path_status.in_path {
                None
            } else if cfg!(windows) {
                Some(" [Add to PATH (P)] ")
            } else {
                Some(" [Copy PATH Cmd (P)] ")
            };

            let mut bx = parts[1].x;
            let by = parts[1].y;
            state.primary_btn_rect = Some(Rect::new(bx, by, open_label.len() as u16, 1));
            bx = bx.saturating_add(open_label.len() as u16 + 2);
            let mut btn_spans = vec![
                Span::styled(
                    open_label,
                    Style::default()
                        .bg(theme.mux.status_running)
                        .fg(theme.base.bg)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::raw("  "),
                Span::styled(
                    guide_label,
                    Style::default()
                        .fg(theme.base.accent)
                        .add_modifier(Modifier::BOLD),
                ),
            ];
            state.guide_btn_rect = Some(Rect::new(bx, by, guide_label.len() as u16, 1));
            bx = bx.saturating_add(guide_label.len() as u16 + 2);
            if let Some(p_lbl) = path_label {
                state.path_btn_rect = Some(Rect::new(bx, by, p_lbl.len() as u16, 1));
                btn_spans.push(Span::raw("  "));
                btn_spans.push(Span::styled(
                    p_lbl,
                    Style::default()
                        .fg(theme.base.primary)
                        .add_modifier(Modifier::BOLD),
                ));
            }
            frame.render_widget(Paragraph::new(Line::from(btn_spans)), parts[1]);
        }
    }

    // Footer hints
    let footer_text = if let Some(msg) = &state.status_msg {
        msg.clone()
    } else {
        match state.step {
            OnboardingStep::Folders => {
                "Toggle (Space/Click) | Browse/Paste (A) | Next (Enter) | Launcher (Esc)"
                    .to_string()
            }
            OnboardingStep::DefaultHarness => {
                "Choose (Up/Down/Click) | Next (Enter) | Back (Backspace) | Launcher (Esc)"
                    .to_string()
            }
            OnboardingStep::Ready => {
                "Open Launcher (Enter/L) | Quick Guide (?) | PATH (P) | Theme (T) | Keymap (K) | Back (Backspace)"
                    .to_string()
            }
        }
    };
    let footer = Paragraph::new(footer_text)
        .alignment(Alignment::Center)
        .style(Style::default().fg(theme.base.secondary));
    frame.render_widget(footer, chunks[3]);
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
