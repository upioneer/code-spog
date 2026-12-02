use crate::theme::ResolvedTheme;
use crate::ui::centered_rect;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Block, BorderType, Borders, Clear, List, ListItem, ListState, Paragraph, Wrap,
};
use ratatui::Frame;

#[derive(Debug, Clone, Copy)]
pub struct GuideTopic {
    pub id: &'static str,
    pub title: &'static str,
    pub summary: &'static str,
    pub sections: &'static [(&'static str, &'static [&'static str])],
}

pub const GUIDE_TOPICS: &[GuideTopic] = &[
    GuideTopic {
        id: "working_dirs",
        title: "Working Directories (WDs)",
        summary: "How Code SPOG discovers, groups, and pins project folders without losing track of multi-root repos.",
        sections: &[
            (
                "How WDs Are Organized",
                &[
                    "Parent Folders: Top-level roots (e.g. C:\\dev\\Projects) scanned 1 level deep.",
                    "Full-Path Subheaders: Duplicate folder names stay distinct under their full path.",
                    "Pinned WDs [S]: Keep key apps or standalone folders pinned at the top.",
                    "Recent WDs: Top 5 shown in Cockpit (0-20 in Settings, 20 in [F] Recent WDs); [D]/[Del] removes without deleting files.",
                ],
            ),
            (
                "Fast Shortcuts",
                &[
                    "[F] in Cockpit: Open the 3-tab Working Directories Manager anytime.",
                    "[V] or Ctrl+V inside [F]: Paste a folder path directly; [.] adds CWD.",
                    "[B] in Cockpit: Browse any directory on disk without pre-configuring it.",
                    "CLI: Run 'spog .' or 'code-spog <dir>' to open a folder from your shell.",
                ],
            ),
        ],
    },
    GuideTopic {
        id: "harnesses",
        title: "Harnesses & Presets",
        summary: "Launch Antigravity, OpenCode, Muse, Claude Code, Gemini CLI, Codex, or shells with tailored flags.",
        sections: &[
            (
                "Rotating & Customizing Agents",
                &[
                    "[H] or Left/Right: Cycle installed harnesses detected on PATH.",
                    "[P]: Step through presets (Default, Resume Last, Plan/Auto, Skip Perms).",
                    "[A]: Open Interactive Argument Builder to toggle flags and save presets.",
                ],
            ),
            (
                "Per-Project Memory",
                &[
                    "Each project remembers your last harness, preset, and custom args automatically.",
                    "During an active session, Ctrl+Space h (or Palette 'Swap') switches agents.",
                ],
            ),
        ],
    },
    GuideTopic {
        id: "splits",
        title: "Split Views & Resizing",
        summary: "Run agents side-by-side or stacked top/bottom with live 5% split ratio adjustments.",
        sections: &[
            (
                "Cockpit Quick Splits",
                &[
                    "[L]: Rotate Layout Recipe (Solo -> Twin Agents -> Agent + Utility).",
                    "[- / +]: Adjust primary pane bias from 20/80 to 80/20 in 5% steps.",
                    "[V]: Toggle Vertical (Left/Right) vs Horizontal (Top/Bottom).",
                ],
            ),
            (
                "Live Workspace Splits & Resizing",
                &[
                    "Ctrl+Space | or Ctrl+Space _: Split the focused pane vertically/horizontally.",
                    "Ctrl+Space ] / [ (or Alt+] / Alt+[): Grow or shrink focused pane by 5%.",
                    "Command Palette ('Split Pane Vertically with Another WD'): Split directly into another repo.",
                ],
            ),
        ],
    },
    GuideTopic {
        id: "workspaces",
        title: "Multi-Project Workspaces",
        summary: "Pair separate repos (e.g. Native App + Companion Website) in one reusable named layout.",
        sections: &[
            (
                "What a Saved Workspace Captures",
                &[
                    "Switching workspaces never stops your agents: hidden sessions keep running and resume live on swap-back.",
                    "[Save WS] inside Workspace snapshots ALL currently open tabs, splits, and parked sessions.",
                    "For a clean single-tab workspace, save from Launcher ([W] -> [N] or [New WS (Ctrl+W)]), or close extra tabs [x] before clicking [Save WS].",
                    "In Workspaces: [Enter] replaces open tabs with the selected workspace; [A] Add appends a different saved workspace's tabs alongside current ones.",
                ],
            ),
            (
                "Create Without Launching First (Ctrl+W)",
                &[
                    "Press Ctrl+W in Launcher (or [W] -> [C]) to open the Create Workspace Wizard.",
                    "Pick 1 to 4 panes, choose exact ratios, and set each pane's WD & harness.",
                    "Review and press [Enter] to Save & Launch, or [S] to Save Only for later.",
                ],
            ),
            (
                "Launcher Quick Pair & Workspaces Modal",
                &[
                    "In Launcher, click [+ Split (L)] (or press [L]) and click/Tab to Pane 2 to set its WD & agent.",
                    "Press [W] for Workspaces: [Enter] launch, [A] add tabs (when another workspace is selected), [D] delete.",
                ],
            ),
        ],
    },
    GuideTopic {
        id: "scrolling",
        title: "Scrolling & Mouse Controls",
        summary: "Inspect earlier terminal output inside any pane—especially compact top/bottom horizontal splits.",
        sections: &[
            (
                "Scrollback History (2,000 Lines / Pane)",
                &[
                    "Mouse Wheel Up/Down over any pane scrolls its 2,000-line history buffer.",
                    "[SCROLL +N] appears in the pane border so you know you are viewing history.",
                    "Hold Shift + Wheel to force host scrollback even in mouse-aware apps.",
                    "Drag the bright block on any pane's right border to scrub history; click the border to jump.",
                    "Ctrl+Click any http(s) link inside a pane to open it in your browser.",
                    "Shift+Drag selects pane text with your terminal so you can copy it (bypasses mouse capture).",
                ],
            ),
            (
                "Keyboard Scroll & Snap Back",
                &[
                    "Shift+PageUp / Shift+PageDown scrolls the focused pane half a page at a time.",
                    "Shift+End (or simply typing any key) snaps immediately back to live output.",
                    "Left-click pane borders/bodies to focus; middle-click tabs to close.",
                ],
            ),
        ],
    },
    GuideTopic {
        id: "keymaps",
        title: "Keymaps & Smart Paste",
        summary: "MUX shortcuts stay out of your agent's way while giving instant clipboard image pasting.",
        sections: &[
            (
                "Prefix vs Direct Chords",
                &[
                    "Prefix Mode (default): Press Ctrl+Space then a key (zero collisions with agents).",
                    "Key Prefix Actions: p Palette | k Cockpit | c New Tab | o/Tab Pane | s Sidebar.",
                    "F12 toggles Pass-Through Mode (forwards every key directly until F12 again).",
                ],
            ),
            (
                "Smart Clipboard Paste (Ctrl+Space v)",
                &[
                    "Images on clipboard save as PNG to .spog_clips/ and inject as @{path} (or harness format).",
                    "Copied file paths & text paste safely with bracketed paste detection.",
                ],
            ),
        ],
    },
    GuideTopic {
        id: "updates_themes",
        title: "Updates, Themes & Settings",
        summary: "Keep binaries updated in place, sync 27 themes, and reopen this guide anytime.",
        sections: &[
            (
                "Themes & Code-Scaffold Sync",
                &[
                    "Press [O] for Settings (27 built-in themes + code-scaffold sync toggle).",
                    "Switch between Global Scratch vs Project-Local clipboard folders anytime.",
                ],
            ),
            (
                "In-Place Updates & Reopening Guide",
                &[
                    "When an update banner appears, press [U] or run 'spog --update' to self-update.",
                    "Press [?] in Launch Cockpit (or search 'guide' in Palette) to reopen this guide.",
                ],
            ),
        ],
    },
];

pub fn render_guide_panel(
    frame: &mut Frame<'_>,
    area: Rect,
    selected_idx: usize,
    reviewed: &[String],
    theme: &ResolvedTheme,
    is_onboarding: bool,
) {
    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(38), Constraint::Percentage(62)])
        .split(area);

    let clamped = selected_idx.min(GUIDE_TOPICS.len().saturating_sub(1));
    let reviewed_count = GUIDE_TOPICS
        .iter()
        .filter(|t| reviewed.iter().any(|r| r.eq_ignore_ascii_case(t.id)))
        .count();

    let list_items: Vec<ListItem<'_>> = GUIDE_TOPICS
        .iter()
        .enumerate()
        .map(|(idx, topic)| {
            let is_done = reviewed.iter().any(|r| r.eq_ignore_ascii_case(topic.id));
            let mark = if is_done { "[x]" } else { "[ ]" };
            let mark_style = Style::default()
                .fg(if is_done {
                    theme.mux.status_running
                } else {
                    theme.base.secondary
                })
                .add_modifier(Modifier::BOLD);
            ListItem::new(Line::from(vec![
                Span::styled(format!("{} {}. ", mark, idx + 1), mark_style),
                Span::styled(topic.title, Style::default().fg(theme.base.text)),
            ]))
        })
        .collect();

    let topics_list = List::new(list_items)
        .block(
            Block::default()
                .title(format!(
                    " Topics ({}/{} Reviewed) ",
                    reviewed_count,
                    GUIDE_TOPICS.len()
                ))
                .borders(Borders::ALL)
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
    ls.select(Some(clamped));
    frame.render_stateful_widget(topics_list, cols[0], &mut ls);

    let topic = &GUIDE_TOPICS[clamped];
    let is_reviewed = reviewed.iter().any(|r| r.eq_ignore_ascii_case(topic.id));
    let mut detail_lines = Vec::new();
    detail_lines.push(Line::from(vec![
        Span::styled(
            topic.title,
            Style::default()
                .fg(theme.base.primary)
                .add_modifier(Modifier::BOLD),
        ),
        Span::raw("  "),
        Span::styled(
            if is_reviewed {
                "[REVIEWED]"
            } else {
                "[UNREVIEWED]"
            },
            Style::default()
                .fg(if is_reviewed {
                    theme.mux.status_running
                } else {
                    theme.base.secondary
                })
                .add_modifier(Modifier::BOLD),
        ),
    ]));
    detail_lines.push(Line::from(Span::styled(
        topic.summary,
        Style::default().fg(theme.base.accent),
    )));

    for (heading, bullets) in topic.sections {
        detail_lines.push(Line::from(""));
        detail_lines.push(Line::from(Span::styled(
            *heading,
            Style::default()
                .fg(theme.base.primary)
                .add_modifier(Modifier::BOLD),
        )));
        for bullet in *bullets {
            detail_lines.push(Line::from(Span::styled(
                format!("  * {}", bullet),
                Style::default().fg(theme.base.text),
            )));
        }
    }

    detail_lines.push(Line::from(""));
    let action_line = if is_onboarding {
        "[Space] Toggle [x]  |  [Enter] Mark & Next  |  [L] Launch Cockpit Now"
    } else {
        "[Space] Toggle [x]  |  [Enter] Mark & Next  |  [A] Mark All  |  [Esc] Close"
    };
    detail_lines.push(Line::from(Span::styled(
        action_line,
        Style::default().fg(theme.mux.status_running),
    )));

    let detail = Paragraph::new(detail_lines)
        .wrap(Wrap { trim: false })
        .block(
            Block::default()
                .title(format!(
                    " Field Guide ({} of {}) ",
                    clamped + 1,
                    GUIDE_TOPICS.len()
                ))
                .borders(Borders::ALL)
                .border_style(Style::default().fg(theme.base.accent)),
        );
    frame.render_widget(detail, cols[1]);
}

pub fn render_quick_guide_modal(
    frame: &mut Frame<'_>,
    area: Rect,
    selected_idx: usize,
    reviewed: &[String],
    theme: &ResolvedTheme,
) {
    let popup = centered_rect(88, 84, area);
    frame.render_widget(Clear, popup);

    let outer = Block::default()
        .title(" Code SPOG Quick Guide & Field Reference ")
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
        .constraints([Constraint::Min(8), Constraint::Length(2)])
        .split(inner);

    render_guide_panel(frame, chunks[0], selected_idx, reviewed, theme, false);

    let footer = Paragraph::new(
        "Up/Down/1-7: Browse Topics | Space: Toggle [x] | Enter: Mark & Next | A: Toggle All | Esc: Close",
    )
    .wrap(Wrap { trim: true })
    .style(Style::default().fg(theme.base.secondary));
    frame.render_widget(footer, chunks[1]);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{MuxTokenOverrides, ThemeEngine};
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;
    use std::collections::HashSet;

    #[test]
    fn test_guide_topics_non_empty_unique_and_render_cleanly() {
        let mut ids = HashSet::new();
        assert_eq!(GUIDE_TOPICS.len(), 7);
        for t in GUIDE_TOPICS {
            assert!(!t.id.is_empty());
            assert!(!t.title.is_empty());
            assert!(!t.summary.is_empty());
            assert!(!t.sections.is_empty());
            assert!(ids.insert(t.id));
        }

        let theme = ThemeEngine::resolve(
            Some("default"),
            false,
            &[],
            &MuxTokenOverrides::default(),
            None,
        );
        let reviewed = vec!["working_dirs".to_string(), "splits".to_string()];
        let mut terminal = Terminal::new(TestBackend::new(120, 34)).unwrap();
        terminal
            .draw(|f| render_quick_guide_modal(f, f.size(), 0, &reviewed, &theme))
            .unwrap();

        let buf = terminal.backend().buffer();
        let mut rendered = String::new();
        for y in 0..34 {
            for x in 0..120 {
                rendered.push_str(buf.get(x, y).symbol());
            }
            rendered.push('\n');
        }
        assert!(rendered.contains("Topics (2/7 Reviewed)"));
        assert!(rendered.contains("[x] 1. Working Directories (WDs)"));
        assert!(rendered.contains("[ ] 2. Harnesses & Presets"));
        assert!(rendered.contains("[REVIEWED]"));
    }
}
