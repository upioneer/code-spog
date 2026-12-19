use crate::theme::ResolvedTheme;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Paragraph};
use ratatui::Frame;
use std::borrow::Cow;

pub const HEADER_HEIGHT: u16 = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeaderStage {
    Setup,
    Launcher,
    Workspace,
}

pub struct HeaderTopRow<'a> {
    pub active_stage: HeaderStage,
    pub live_session_count: usize,
    pub update_available: Option<&'a str>,
    pub extra_status: Option<(&'a str, Style)>,
}

#[derive(Debug, Clone, Default)]
pub struct HeaderNavRects {
    pub setup: Option<Rect>,
    pub launcher: Option<Rect>,
    pub workspace: Option<Rect>,
    pub update: Option<Rect>,
}

pub struct HeaderToolbar<'a> {
    spans: Vec<Span<'a>>,
    cursor_x: u16,
    y: u16,
    max_x: u16,
    sep_style: Style,
    has_buttons: bool,
}

impl<'a> HeaderToolbar<'a> {
    fn new(x: u16, y: u16, max_x: u16, sep_style: Style) -> Self {
        Self {
            spans: Vec::new(),
            cursor_x: x,
            y,
            max_x,
            sep_style,
            has_buttons: false,
        }
    }

    pub fn push_button(&mut self, label: impl Into<Cow<'a, str>>, style: Style) -> Option<Rect> {
        if self.cursor_x >= self.max_x {
            return None;
        }
        if self.has_buttons {
            if self.cursor_x.saturating_add(1) >= self.max_x {
                return None;
            }
            self.spans.push(Span::styled("|", self.sep_style));
            self.cursor_x = self.cursor_x.saturating_add(1);
        }
        let label = label.into();
        let full_w = label.chars().count() as u16;
        let avail = self.max_x.saturating_sub(self.cursor_x);
        let rect_w = full_w.min(avail);
        let rect = if rect_w > 0 {
            Some(Rect::new(self.cursor_x, self.y, rect_w, 1))
        } else {
            None
        };
        self.cursor_x = self.cursor_x.saturating_add(rect_w);
        self.spans.push(Span::styled(label, style));
        self.has_buttons = true;
        rect
    }

    pub fn into_line(self) -> Line<'a> {
        Line::from(self.spans)
    }
}

pub fn render_unified_header<'a, F>(
    frame: &mut Frame<'_>,
    area: Rect,
    top: &HeaderTopRow<'a>,
    theme: &ResolvedTheme,
    build_toolbar: F,
) -> HeaderNavRects
where
    F: FnOnce(&mut HeaderToolbar<'a>),
{
    let banner_block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(theme.mux.pane_border_active));
    let inner = banner_block.inner(area);
    frame.render_widget(banner_block, area);

    if inner.width == 0 || inner.height == 0 {
        return HeaderNavRects::default();
    }

    let mut nav_rects = HeaderNavRects::default();
    let version = option_env!("GIT_VERSION").unwrap_or(env!("CARGO_PKG_VERSION"));
    let mut row1_spans: Vec<Span<'_>> = Vec::new();
    let mut x1 = inner.x;
    let y1 = inner.y;
    let right_end = inner.x.saturating_add(inner.width);

    let brand = format!(" CODE SPOG v{} ", version);
    let brand_w = brand.chars().count() as u16;
    x1 = x1.saturating_add(brand_w).min(right_end);
    row1_spans.push(Span::styled(
        brand,
        Style::default()
            .bg(theme.base.primary)
            .fg(theme.base.bg)
            .add_modifier(Modifier::BOLD),
    ));

    // Pre-compute 3-stage right-aligned nav pill strings and styles
    let active_pill_style = Style::default()
        .bg(theme.base.primary)
        .fg(theme.base.bg)
        .add_modifier(Modifier::BOLD);
    let sep_lbl = " • ";
    let sep_style = Style::default().fg(theme.base.secondary);

    let (stage1_lbl, stage1_style) = if top.active_stage == HeaderStage::Setup {
        (" [Setup] ", active_pill_style)
    } else {
        (" Setup ", Style::default().fg(theme.base.secondary))
    };

    let (stage2_lbl, stage2_style) = if top.active_stage == HeaderStage::Launcher {
        (" [Launcher] ", active_pill_style)
    } else {
        (
            " Launcher ",
            Style::default()
                .fg(theme.base.accent)
                .add_modifier(Modifier::BOLD),
        )
    };

    let (stage3_lbl, stage3_style): (Cow<'_, str>, Style) =
        if top.active_stage == HeaderStage::Workspace {
            (Cow::Borrowed(" [Workspace] "), active_pill_style)
        } else if top.live_session_count > 0 {
            (
                Cow::Owned(format!(" Workspace ({} live) ", top.live_session_count)),
                Style::default()
                    .fg(theme.mux.status_running)
                    .add_modifier(Modifier::BOLD),
            )
        } else {
            (
                Cow::Borrowed(" Workspace "),
                Style::default().fg(theme.base.secondary),
            )
        };

    let s1_w = stage1_lbl.chars().count() as u16;
    let sep_w = sep_lbl.chars().count() as u16;
    let s2_w = stage2_lbl.chars().count() as u16;
    let s3_w = stage3_lbl.chars().count() as u16;
    let full_nav_w = s1_w + sep_w + s2_w + sep_w + s3_w;

    // Left status context next to brand pill
    if let Some(ver) = top.update_available {
        let pipe = " | ";
        let pipe_w = pipe.chars().count() as u16;
        if x1.saturating_add(pipe_w) < right_end {
            x1 = x1.saturating_add(pipe_w);
            row1_spans.push(Span::styled(pipe, sep_style));
            let upd_lbl = format!(" [Update v{} (U)] ", ver);
            let upd_w = (upd_lbl.chars().count() as u16).min(right_end.saturating_sub(x1));
            if upd_w > 0 {
                nav_rects.update = Some(Rect::new(x1, y1, upd_w, 1));
                x1 = x1.saturating_add(upd_w);
                row1_spans.push(Span::styled(
                    upd_lbl,
                    Style::default()
                        .bg(theme.mux.status_running)
                        .fg(theme.base.bg)
                        .add_modifier(Modifier::BOLD),
                ));
            }
        }
        if let Some((extra_str, extra_style)) = top.extra_status {
            let extra_w = extra_str.chars().count() as u16;
            if x1.saturating_add(extra_w + 2 + full_nav_w) <= right_end {
                x1 = x1.saturating_add(extra_w);
                row1_spans.push(Span::styled(extra_str, extra_style));
            }
        }
    } else {
        let theme_info = format!("  |  Theme: {}", theme.base.name);
        let theme_w = theme_info.chars().count() as u16;
        match top.extra_status {
            Some((extra_str, extra_style)) => {
                let extra_w = extra_str.chars().count() as u16;
                if x1.saturating_add(theme_w + extra_w + 2 + full_nav_w) <= right_end {
                    x1 = x1.saturating_add(theme_w);
                    row1_spans.push(Span::styled(theme_info, sep_style));
                    x1 = x1.saturating_add(extra_w);
                    row1_spans.push(Span::styled(extra_str, extra_style));
                } else if x1.saturating_add(extra_w + 2 + full_nav_w) <= right_end {
                    x1 = x1.saturating_add(extra_w);
                    row1_spans.push(Span::styled(extra_str, extra_style));
                } else if x1.saturating_add(theme_w + 2 + full_nav_w) <= right_end {
                    x1 = x1.saturating_add(theme_w);
                    row1_spans.push(Span::styled(theme_info, sep_style));
                }
            }
            None => {
                if x1.saturating_add(theme_w + 2 + full_nav_w) <= right_end {
                    x1 = x1.saturating_add(theme_w);
                    row1_spans.push(Span::styled(theme_info, sep_style));
                }
            }
        }
    }

    // Right-aligned 3-stage navigation pill with compact narrow-viewport fallbacks
    if x1.saturating_add(2 + full_nav_w) <= right_end {
        let nav_x = right_end.saturating_sub(full_nav_w);
        let filler = nav_x.saturating_sub(x1) as usize;
        if filler > 0 {
            row1_spans.push(Span::raw(" ".repeat(filler)));
            x1 = nav_x;
        }

        if top.active_stage != HeaderStage::Setup {
            nav_rects.setup = Some(Rect::new(x1, y1, s1_w, 1));
        }
        x1 = x1.saturating_add(s1_w);
        row1_spans.push(Span::styled(stage1_lbl, stage1_style));

        x1 = x1.saturating_add(sep_w);
        row1_spans.push(Span::styled(sep_lbl, sep_style));

        if top.active_stage != HeaderStage::Launcher {
            nav_rects.launcher = Some(Rect::new(x1, y1, s2_w, 1));
        }
        x1 = x1.saturating_add(s2_w);
        row1_spans.push(Span::styled(stage2_lbl, stage2_style));

        x1 = x1.saturating_add(sep_w);
        row1_spans.push(Span::styled(sep_lbl, sep_style));

        if top.active_stage != HeaderStage::Workspace {
            nav_rects.workspace = Some(Rect::new(x1, y1, s3_w, 1));
        }
        row1_spans.push(Span::styled(stage3_lbl, stage3_style));
    } else {
        match top.active_stage {
            HeaderStage::Setup => {
                let compact_w = s1_w + sep_w + s2_w;
                if x1.saturating_add(1 + compact_w) <= right_end {
                    let nav_x = right_end.saturating_sub(compact_w);
                    let filler = nav_x.saturating_sub(x1) as usize;
                    if filler > 0 {
                        row1_spans.push(Span::raw(" ".repeat(filler)));
                        x1 = nav_x;
                    }
                    x1 = x1.saturating_add(s1_w);
                    row1_spans.push(Span::styled(stage1_lbl, stage1_style));
                    x1 = x1.saturating_add(sep_w);
                    row1_spans.push(Span::styled(sep_lbl, sep_style));
                    nav_rects.launcher = Some(Rect::new(x1, y1, s2_w, 1));
                    row1_spans.push(Span::styled(stage2_lbl, stage2_style));
                }
            }
            HeaderStage::Launcher | HeaderStage::Workspace => {
                let compact_w = s2_w + sep_w + s3_w;
                if x1.saturating_add(1 + compact_w) <= right_end {
                    let nav_x = right_end.saturating_sub(compact_w);
                    let filler = nav_x.saturating_sub(x1) as usize;
                    if filler > 0 {
                        row1_spans.push(Span::raw(" ".repeat(filler)));
                        x1 = nav_x;
                    }
                    if top.active_stage != HeaderStage::Launcher {
                        nav_rects.launcher = Some(Rect::new(x1, y1, s2_w, 1));
                    }
                    x1 = x1.saturating_add(s2_w);
                    row1_spans.push(Span::styled(stage2_lbl, stage2_style));
                    x1 = x1.saturating_add(sep_w);
                    row1_spans.push(Span::styled(sep_lbl, sep_style));
                    if top.active_stage != HeaderStage::Workspace {
                        nav_rects.workspace = Some(Rect::new(x1, y1, s3_w, 1));
                    }
                    row1_spans.push(Span::styled(stage3_lbl, stage3_style));
                } else if top.active_stage == HeaderStage::Workspace {
                    let launcher_lbl = " [Launcher (K)] ";
                    let launcher_w = launcher_lbl.chars().count() as u16;
                    if x1.saturating_add(1 + launcher_w) <= right_end {
                        let nav_x = right_end.saturating_sub(launcher_w);
                        let filler = nav_x.saturating_sub(x1) as usize;
                        if filler > 0 {
                            row1_spans.push(Span::raw(" ".repeat(filler)));
                            x1 = nav_x;
                        }
                        nav_rects.launcher = Some(Rect::new(x1, y1, launcher_w, 1));
                        row1_spans.push(Span::styled(
                            launcher_lbl,
                            Style::default()
                                .fg(theme.base.accent)
                                .add_modifier(Modifier::BOLD),
                        ));
                    }
                }
            }
        }
    }

    let mut lines = vec![Line::from(row1_spans)];
    if inner.height >= 2 {
        let mut toolbar =
            HeaderToolbar::new(inner.x, inner.y.saturating_add(1), right_end, sep_style);
        build_toolbar(&mut toolbar);
        lines.push(toolbar.into_line());
    }

    frame.render_widget(Paragraph::new(lines), inner);
    nav_rects
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{MuxTokenOverrides, ThemeEngine};
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;

    #[test]
    fn test_unified_header_renders_rounded_borders_and_nav_rects() {
        let theme = ThemeEngine::resolve(None, false, &[], &MuxTokenOverrides::default(), None);
        let mut terminal = Terminal::new(TestBackend::new(110, 6)).unwrap();
        let mut btn1 = None;
        let mut btn2 = None;
        let mut nav = HeaderNavRects::default();

        terminal
            .draw(|f| {
                let area = Rect::new(0, 0, 110, HEADER_HEIGHT);
                let top = HeaderTopRow {
                    active_stage: HeaderStage::Setup,
                    live_session_count: 2,
                    update_available: None,
                    extra_status: Some((
                        "  |  Step 1 of 3",
                        Style::default().fg(theme.base.accent),
                    )),
                };
                nav = render_unified_header(f, area, &top, &theme, |tb| {
                    btn1 = tb.push_button(" [One] ", Style::default().fg(theme.base.primary));
                    btn2 = tb.push_button(" [Two] ", Style::default().fg(theme.base.text));
                });
            })
            .unwrap();

        let buf = terminal.backend().buffer();
        assert_eq!(buf.get(0, 0).symbol(), "╭");
        assert_eq!(buf.get(109, 0).symbol(), "╮");
        assert_eq!(buf.get(0, 3).symbol(), "╰");
        assert_eq!(buf.get(109, 3).symbol(), "╯");

        assert!(nav.setup.is_none());
        assert_eq!(nav.launcher.unwrap().y, 1);
        assert_eq!(nav.workspace.unwrap().y, 1);
        assert_eq!(btn1.unwrap().y, 2);
        assert_eq!(btn2.unwrap().y, 2);
        assert_eq!(btn2.unwrap().x, btn1.unwrap().x + btn1.unwrap().width + 1);
        assert_eq!(
            buf.get(btn1.unwrap().x + btn1.unwrap().width, 2).symbol(),
            "|"
        );
    }

    #[test]
    fn test_unified_header_narrow_width_fallback_no_panic_or_overflow() {
        let theme = ThemeEngine::resolve(None, false, &[], &MuxTokenOverrides::default(), None);
        for width in [30_u16, 48, 60] {
            let mut terminal = Terminal::new(TestBackend::new(width, 6)).unwrap();
            let mut nav = HeaderNavRects::default();
            let mut b1 = None;
            let mut b2 = None;
            let mut b3 = None;
            terminal
                .draw(|f| {
                    let area = Rect::new(0, 0, width, HEADER_HEIGHT);
                    let top = HeaderTopRow {
                        active_stage: HeaderStage::Workspace,
                        live_session_count: 1,
                        update_available: Some("9.9.9"),
                        extra_status: Some((
                            "  |  WS: alpha",
                            Style::default().fg(theme.base.accent),
                        )),
                    };
                    nav = render_unified_header(f, area, &top, &theme, |tb| {
                        b1 = tb.push_button(" [Sidebar (S)] ", Style::default());
                        b2 = tb.push_button(" [Palette (P)] ", Style::default());
                        b3 = tb.push_button(" [Quit (Q)] ", Style::default());
                    });
                })
                .unwrap();

            let inner_right = width - 1;
            for r in [
                nav.setup,
                nav.launcher,
                nav.workspace,
                nav.update,
                b1,
                b2,
                b3,
            ]
            .into_iter()
            .flatten()
            {
                assert!(r.x + r.width <= inner_right);
                assert!(r.y == 1 || r.y == 2);
            }
        }
    }
}
