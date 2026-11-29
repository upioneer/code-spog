use crate::harness::{split_shell_args, FlagKind, FlagOption, HarnessDef};
use crate::theme::ResolvedTheme;
use crate::ui::centered_rect;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Clear, List, ListItem, ListState, Paragraph};
use ratatui::Frame;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ArgBuilderSection {
    #[default]
    Flags,
    Presets,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlagRowState {
    pub option: FlagOption,
    pub enabled: bool,
    pub value: String,
}

#[derive(Debug, Clone)]
pub struct ArgumentBuilderState {
    pub harness_id: String,
    pub harness_display: String,
    pub harness_cmd: String,
    pub project_dir: Option<PathBuf>,
    pub flags: Vec<FlagRowState>,
    pub extra_args_input: String,
    pub section: ArgBuilderSection,
    pub flag_idx: usize,
    pub preset_idx: usize,
    pub editing_value: bool,
    pub saving_preset: bool,
    pub save_preset_name: String,
    pub target_pane: usize,
    pub status_msg: Option<String>,
}

impl ArgumentBuilderState {
    pub fn from_harness(
        def: &HarnessDef,
        initial_args: &[String],
        project_dir: Option<PathBuf>,
    ) -> Self {
        let mut state = Self {
            harness_id: def.id.clone(),
            harness_display: def.display_name.clone(),
            harness_cmd: def.cmd.clone(),
            project_dir,
            flags: def
                .flag_schema
                .iter()
                .map(|opt| FlagRowState {
                    option: opt.clone(),
                    enabled: false,
                    value: opt.default_value.clone().unwrap_or_default(),
                })
                .collect(),
            extra_args_input: String::new(),
            section: ArgBuilderSection::Flags,
            flag_idx: 0,
            preset_idx: 0,
            editing_value: false,
            saving_preset: false,
            save_preset_name: String::new(),
            target_pane: 0,
            status_msg: None,
        };
        state.load_args(initial_args);
        state
    }

    pub fn load_args(&mut self, args: &[String]) {
        for f in &mut self.flags {
            f.enabled = false;
            f.value = f.option.default_value.clone().unwrap_or_default();
        }
        let mut extras: Vec<String> = Vec::new();
        let mut i = 0usize;

        while i < args.len() {
            let tok = &args[i];
            // Handle multi-word subcommand flags such as "resume --last".
            let mut matched = false;
            for f in &mut self.flags {
                let parts: Vec<&str> = f.option.flag.split_whitespace().collect();
                if parts.len() > 1
                    && i + parts.len() <= args.len()
                    && parts.iter().enumerate().all(|(k, p)| args[i + k] == *p)
                {
                    f.enabled = true;
                    i += parts.len();
                    matched = true;
                    break;
                }
            }
            if matched {
                continue;
            }

            if let Some(f) = self
                .flags
                .iter_mut()
                .find(|f| flag_matches_token(&f.option.flag, tok))
            {
                f.enabled = true;
                if f.option.kind == FlagKind::Value
                    && i + 1 < args.len()
                    && !args[i + 1].starts_with('-')
                {
                    f.value = args[i + 1].clone();
                    i += 2;
                    continue;
                }
                i += 1;
                continue;
            }

            // Support --flag=value syntax as well.
            if let Some((k, v)) = tok.split_once('=') {
                if let Some(f) = self
                    .flags
                    .iter_mut()
                    .find(|f| f.option.kind == FlagKind::Value && f.option.flag == k)
                {
                    f.enabled = true;
                    f.value = v.to_string();
                    i += 1;
                    continue;
                }
            }

            extras.push(tok.clone());
            i += 1;
        }

        self.extra_args_input = extras.join(" ");
        self.editing_value = false;
    }

    pub fn is_extra_row_selected(&self) -> bool {
        self.flag_idx == self.flags.len()
    }

    pub fn composed_args(&self) -> Vec<String> {
        let mut out = Vec::new();
        for f in &self.flags {
            if !f.enabled {
                continue;
            }
            for part in f.option.flag.split_whitespace() {
                out.push(part.to_string());
            }
            if f.option.kind == FlagKind::Value {
                let val = f.value.trim();
                if !val.is_empty() {
                    out.push(val.to_string());
                }
            }
        }
        out.extend(split_shell_args(&self.extra_args_input));
        out
    }

    pub fn command_preview(&self) -> String {
        let args = self.composed_args();
        if args.is_empty() {
            self.harness_cmd.clone()
        } else {
            format!("{} {}", self.harness_cmd, args.join(" "))
        }
    }
}

fn flag_matches_token(schema_flag: &str, token: &str) -> bool {
    if schema_flag == token {
        return true;
    }
    match schema_flag {
        "--continue" => token == "-c",
        "--yolo" => token == "-y",
        "--resume" => token == "-r",
        "--sandbox" => token == "-s",
        "--model" => token == "-m",
        _ => false,
    }
}

pub fn render_arg_builder(
    frame: &mut Frame<'_>,
    area: Rect,
    state: &ArgumentBuilderState,
    harness_def: Option<&HarnessDef>,
    theme: &ResolvedTheme,
) {
    let popup = centered_rect(80, 78, area);
    frame.render_widget(Clear, popup);

    let pane_tag = if state.target_pane == 1 {
        " (Pane 2)"
    } else {
        ""
    };
    let outer = Block::default()
        .title(format!(
            " Argument Builder{}: {} ({}) ",
            pane_tag, state.harness_display, state.harness_id
        ))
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

    let banner_h = if state.saving_preset { 3 } else { 0 };
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Length(banner_h),
            Constraint::Min(6),
            Constraint::Length(2),
        ])
        .split(inner);

    // 1. Live Command Preview
    let preview = Paragraph::new(Line::from(vec![
        Span::styled("Preview: ", Style::default().fg(theme.base.secondary)),
        Span::styled(
            state.command_preview(),
            Style::default()
                .fg(theme.mux.status_running)
                .add_modifier(Modifier::BOLD),
        ),
    ]))
    .block(
        Block::default()
            .title(" Live Command ")
            .borders(Borders::ALL)
            .border_style(Style::default().fg(theme.mux.pane_border_inactive)),
    );
    frame.render_widget(preview, chunks[0]);

    // 2. Optional Save Preset Name Banner
    if state.saving_preset {
        let save_box = Paragraph::new(Line::from(vec![
            Span::styled("Preset Name: ", Style::default().fg(theme.base.secondary)),
            Span::styled(
                state.save_preset_name.as_str(),
                Style::default()
                    .fg(theme.base.primary)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                "  (Enter: Save to harnesses.toml | Esc: Cancel)",
                Style::default().fg(theme.base.secondary),
            ),
        ]))
        .block(
            Block::default()
                .title(" Save User Preset ")
                .borders(Borders::ALL)
                .border_style(Style::default().fg(theme.base.primary)),
        );
        frame.render_widget(save_box, chunks[1]);
        frame.set_cursor(
            chunks[1].x + 14 + state.save_preset_name.chars().count() as u16,
            chunks[1].y + 1,
        );
    }

    // 3. Split Body: Left Flags & Extra Args (62%) | Right Presets (38%)
    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(62), Constraint::Percentage(38)])
        .split(chunks[2]);

    let mut flag_items: Vec<ListItem<'_>> = state
        .flags
        .iter()
        .map(|f| {
            let check = if f.enabled { "[x]" } else { "[ ]" };
            let detail = match f.option.kind {
                FlagKind::Bool => format!("{} {}  ({})", check, f.option.flag, f.option.label),
                FlagKind::Value => {
                    let val_disp = if f.value.is_empty() {
                        "<unset>".to_string()
                    } else {
                        f.value.clone()
                    };
                    format!(
                        "{} {} = {}  ({})",
                        check, f.option.flag, val_disp, f.option.label
                    )
                }
            };
            ListItem::new(detail)
        })
        .collect();
    flag_items.push(ListItem::new(format!(
        "[+] Extra Args: {}",
        if state.extra_args_input.is_empty() {
            "<none - press Enter or E to type custom flags>"
        } else {
            state.extra_args_input.as_str()
        }
    )));

    let flags_border = if state.section == ArgBuilderSection::Flags {
        theme.base.primary
    } else {
        theme.mux.pane_border_inactive
    };
    let flags_list = List::new(flag_items)
        .block(
            Block::default()
                .title(if state.editing_value {
                    " Flags & Extra Args (EDITING - Enter/Esc done) "
                } else {
                    " Flags & Extra Args (Space: Toggle, Enter: Edit) "
                })
                .borders(Borders::ALL)
                .border_style(Style::default().fg(flags_border)),
        )
        .highlight_style(
            Style::default()
                .bg(theme.base.primary)
                .fg(theme.base.bg)
                .add_modifier(Modifier::BOLD),
        )
        .highlight_symbol("> ");
    let mut flag_state = ListState::default();
    flag_state.select(Some(state.flag_idx.min(state.flags.len())));
    frame.render_stateful_widget(flags_list, cols[0], &mut flag_state);

    // Presets list
    let preset_items: Vec<ListItem<'_>> = if let Some(def) = harness_def {
        let mut items = Vec::new();
        for p in &def.recommended_presets {
            items.push(ListItem::new(format!("[BUILT-IN] {}", p.name)));
        }
        for p in &def.saved_presets {
            items.push(ListItem::new(format!("[SAVED]    {}", p.name)));
        }
        if items.is_empty() {
            items.push(ListItem::new("(no presets)"));
        }
        items
    } else {
        vec![ListItem::new("(no presets)")]
    };
    let presets_border = if state.section == ArgBuilderSection::Presets {
        theme.base.primary
    } else {
        theme.mux.pane_border_inactive
    };
    let presets_list = List::new(preset_items)
        .block(
            Block::default()
                .title(" Presets (Enter: Load, D: Delete Saved) ")
                .borders(Borders::ALL)
                .border_style(Style::default().fg(presets_border)),
        )
        .highlight_style(
            Style::default()
                .bg(theme.base.primary)
                .fg(theme.base.bg)
                .add_modifier(Modifier::BOLD),
        )
        .highlight_symbol("> ");
    let mut preset_state = ListState::default();
    if let Some(def) = harness_def {
        let total = def.all_presets().len();
        if total > 0 {
            preset_state.select(Some(state.preset_idx.min(total - 1)));
        }
    }
    frame.render_stateful_widget(presets_list, cols[1], &mut preset_state);

    // 4. Footer
    let footer = if state.editing_value {
        "Type flag value or extra args (Ctrl+V paste) | Enter / Esc: Finish editing"
    } else {
        state.status_msg.as_deref().unwrap_or(
            "Space: Toggle | Enter: Edit/Load | E: Extra Args | U: Use Once | S: Save Preset | P: Project Default | Tab: Presets | Esc: Close",
        )
    };
    frame.render_widget(
        Paragraph::new(footer).style(Style::default().fg(theme.base.secondary)),
        chunks[3],
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::harness::curated_harnesses;

    #[test]
    fn test_arg_builder_parses_short_flags_and_composes_agy_combo() {
        let harnesses = curated_harnesses();
        let agy = harnesses.iter().find(|h| h.id == "agy").unwrap();

        let initial = vec![
            "-c".to_string(),
            "--dangerously-skip-permissions".to_string(),
            "--custom-flag".to_string(),
        ];
        let mut builder = ArgumentBuilderState::from_harness(agy, &initial, None);
        assert!(builder
            .flags
            .iter()
            .any(|f| f.option.flag == "--continue" && f.enabled));
        assert!(builder
            .flags
            .iter()
            .any(|f| f.option.flag == "--dangerously-skip-permissions" && f.enabled));
        assert_eq!(builder.extra_args_input, "--custom-flag");

        // Toggle --mode to "auto" and verify preview.
        let mode_row = builder
            .flags
            .iter_mut()
            .find(|f| f.option.flag == "--mode")
            .unwrap();
        mode_row.enabled = true;
        mode_row.value = "auto".to_string();

        let composed = builder.composed_args();
        assert!(composed.contains(&"--continue".to_string()));
        assert!(composed.contains(&"--dangerously-skip-permissions".to_string()));
        assert!(composed.windows(2).any(|w| w == ["--mode", "auto"]));
        assert!(composed.contains(&"--custom-flag".to_string()));
        assert!(builder.command_preview().starts_with("agy "));
    }
}
