use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::widgets::Widget;

/// Custom `ratatui` widget rendering a `vt100::Screen` directly into the cell buffer.
pub struct PtyView<'a> {
    pub screen: &'a vt100::Screen,
    pub focused: bool,
    pub fallback_bg: Color,
    pub fallback_fg: Color,
}

impl<'a> Widget for PtyView<'a> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        if area.width == 0 || area.height == 0 {
            return;
        }

        let (screen_rows, screen_cols) = self.screen.size();
        let max_rows = area.height.min(screen_rows);
        let max_cols = area.width.min(screen_cols);
        let cursor = self.screen.cursor_position();
        let show_cursor =
            self.focused && !self.screen.hide_cursor() && self.screen.scrollback() == 0;

        // Fill pane background first so unfilled margins stay clean.
        for y in area.y..area.y + area.height {
            for x in area.x..area.x + area.width {
                let target = buf.get_mut(x, y);
                target.set_symbol(" ");
                target.set_style(Style::default().fg(self.fallback_fg).bg(self.fallback_bg));
            }
        }

        for row in 0..max_rows {
            for col in 0..max_cols {
                let Some(cell) = self.screen.cell(row, col) else {
                    continue;
                };
                if cell.is_wide_continuation() {
                    continue;
                }
                let x = area.x + col;
                let y = area.y + row;
                let target = buf.get_mut(x, y);

                let fg = map_vt_color(cell.fgcolor(), self.fallback_fg);
                let bg = map_vt_color(cell.bgcolor(), self.fallback_bg);
                let mut style = Style::default().fg(fg).bg(bg);

                if cell.bold() {
                    style = style.add_modifier(Modifier::BOLD);
                }
                if cell.italic() {
                    style = style.add_modifier(Modifier::ITALIC);
                }
                if cell.underline() {
                    style = style.add_modifier(Modifier::UNDERLINED);
                }
                if cell.inverse() {
                    style = style.add_modifier(Modifier::REVERSED);
                }
                if show_cursor && cursor == (row, col) {
                    style = style.add_modifier(Modifier::REVERSED);
                }

                let sym = cell.contents();
                target.set_symbol(if sym.is_empty() { " " } else { sym });
                target.set_style(style);
            }
        }
    }
}

fn map_vt_color(color: vt100::Color, fallback: Color) -> Color {
    match color {
        vt100::Color::Default => fallback,
        vt100::Color::Idx(idx) => Color::Indexed(idx),
        vt100::Color::Rgb(r, g, b) => Color::Rgb(r, g, b),
    }
}

/// Converts a Crossterm `KeyEvent` into raw terminal input bytes for a PTY.
pub fn key_event_to_pty_bytes(key: KeyEvent, app_cursor: bool) -> Vec<u8> {
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    let alt = key.modifiers.contains(KeyModifiers::ALT);

    if ctrl {
        if let KeyCode::Char(c) = key.code {
            let lower = c.to_ascii_lowercase();
            if lower == ' ' {
                return vec![0x00];
            }
            if lower.is_ascii_lowercase() {
                let byte = (lower as u8) - b'a' + 1;
                return if alt { vec![0x1b, byte] } else { vec![byte] };
            }
        }
    }

    let mut out = Vec::new();
    match key.code {
        KeyCode::Enter => out.push(b'\r'),
        KeyCode::Backspace => out.push(0x7f),
        KeyCode::Tab => out.push(b'\t'),
        KeyCode::BackTab => out.extend_from_slice(b"\x1b[Z"),
        KeyCode::Esc => out.push(0x1b),
        KeyCode::Up => out.extend_from_slice(if app_cursor { b"\x1bOA" } else { b"\x1b[A" }),
        KeyCode::Down => out.extend_from_slice(if app_cursor { b"\x1bOB" } else { b"\x1b[B" }),
        KeyCode::Right => out.extend_from_slice(if app_cursor { b"\x1bOC" } else { b"\x1b[C" }),
        KeyCode::Left => out.extend_from_slice(if app_cursor { b"\x1bOD" } else { b"\x1b[D" }),
        KeyCode::Home => out.extend_from_slice(if app_cursor { b"\x1bOH" } else { b"\x1b[H" }),
        KeyCode::End => out.extend_from_slice(if app_cursor { b"\x1bOF" } else { b"\x1b[F" }),
        KeyCode::Insert => out.extend_from_slice(b"\x1b[2~"),
        KeyCode::Delete => out.extend_from_slice(b"\x1b[3~"),
        KeyCode::PageUp => out.extend_from_slice(b"\x1b[5~"),
        KeyCode::PageDown => out.extend_from_slice(b"\x1b[6~"),
        KeyCode::F(n) => {
            let seq: &[u8] = match n {
                1 => b"\x1bOP",
                2 => b"\x1bOQ",
                3 => b"\x1bOR",
                4 => b"\x1bOS",
                5 => b"\x1b[15~",
                6 => b"\x1b[17~",
                7 => b"\x1b[18~",
                8 => b"\x1b[19~",
                9 => b"\x1b[20~",
                10 => b"\x1b[21~",
                11 => b"\x1b[23~",
                12 => b"\x1b[24~",
                _ => b"",
            };
            out.extend_from_slice(seq);
        }
        KeyCode::Char(c) => {
            if alt {
                out.push(0x1b);
            }
            let mut buf = [0u8; 4];
            out.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());
        }
        _ => {}
    }
    out
}

/// Translates outer mouse events into pane-relative SGR mouse sequences when the child requests mouse tracking.
pub fn mouse_event_to_pty_bytes(
    mouse: MouseEvent,
    pane_rect: Rect,
    mode: vt100::MouseProtocolMode,
) -> Option<Vec<u8>> {
    if matches!(mode, vt100::MouseProtocolMode::None) {
        return None;
    }
    if mouse.column < pane_rect.x
        || mouse.column >= pane_rect.x + pane_rect.width
        || mouse.row < pane_rect.y
        || mouse.row >= pane_rect.y + pane_rect.height
    {
        return None;
    }

    let cx = (mouse.column - pane_rect.x) + 1;
    let cy = (mouse.row - pane_rect.y) + 1;

    let (btn_code, suffix) = match mouse.kind {
        MouseEventKind::Down(b) => (mouse_button_code(b), 'M'),
        MouseEventKind::Up(b) => (mouse_button_code(b), 'm'),
        MouseEventKind::Drag(b) => {
            if !matches!(
                mode,
                vt100::MouseProtocolMode::ButtonMotion | vt100::MouseProtocolMode::AnyMotion
            ) {
                return None;
            }
            (mouse_button_code(b) + 32, 'M')
        }
        MouseEventKind::Moved => {
            if !matches!(mode, vt100::MouseProtocolMode::AnyMotion) {
                return None;
            }
            (35, 'M')
        }
        MouseEventKind::ScrollUp => (64, 'M'),
        MouseEventKind::ScrollDown => (65, 'M'),
        _ => return None,
    };

    Some(format!("\x1b[<{};{};{}{}", btn_code, cx, cy, suffix).into_bytes())
}

fn mouse_button_code(b: MouseButton) -> u16 {
    match b {
        MouseButton::Left => 0,
        MouseButton::Middle => 1,
        MouseButton::Right => 2,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;

    #[test]
    fn test_pty_view_renders_vt100_into_test_backend() {
        let mut parser = vt100::Parser::new(5, 20, 0);
        parser.process(b"\x1b[32mHELLO SPOG\x1b[0m");

        let backend = TestBackend::new(20, 5);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal
            .draw(|frame| {
                let area = frame.size();
                let view = PtyView {
                    screen: parser.screen(),
                    focused: true,
                    fallback_bg: Color::Rgb(10, 15, 30),
                    fallback_fg: Color::Rgb(248, 250, 252),
                };
                frame.render_widget(view, area);
            })
            .unwrap();

        let buf = terminal.backend().buffer();
        assert_eq!(buf.get(0, 0).symbol(), "H");
        assert_eq!(buf.get(6, 0).symbol(), "S");
        assert_eq!(buf.get(0, 0).fg, Color::Indexed(2));
    }

    #[test]
    fn test_key_and_mouse_encoding() {
        let ctrl_c = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL);
        assert_eq!(key_event_to_pty_bytes(ctrl_c, false), vec![3]);

        let up_app = KeyEvent::new(KeyCode::Up, KeyModifiers::NONE);
        assert_eq!(key_event_to_pty_bytes(up_app, true), b"\x1bOA");

        let pane = Rect::new(10, 5, 40, 20);
        let click = MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: 12,
            row: 6,
            modifiers: KeyModifiers::NONE,
        };
        let seq = mouse_event_to_pty_bytes(click, pane, vt100::MouseProtocolMode::Press).unwrap();
        assert_eq!(seq, b"\x1b[<0;3;2M");
    }

    #[test]
    fn test_pty_view_scrollback_renders_history_and_hides_cursor() {
        let mut parser = vt100::Parser::new(6, 20, 200);
        for i in 1..=40 {
            parser.process(format!("row-{:02}\r\n", i).as_bytes());
        }
        parser.screen_mut().set_scrollback(10);
        assert_eq!(parser.screen().scrollback(), 10);

        let backend = TestBackend::new(20, 6);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal
            .draw(|frame| {
                let area = frame.size();
                let view = PtyView {
                    screen: parser.screen(),
                    focused: true,
                    fallback_bg: Color::Rgb(10, 15, 30),
                    fallback_fg: Color::Rgb(248, 250, 252),
                };
                frame.render_widget(view, area);
            })
            .unwrap();

        let buf = terminal.backend().buffer();
        let mut rendered = String::new();
        for y in 0..6 {
            for x in 0..20 {
                rendered.push_str(buf.get(x, y).symbol());
            }
            rendered.push('\n');
        }
        assert!(rendered.contains("row-26") || rendered.contains("row-27"));
        assert!(!rendered.contains("row-40"));

        // Live cursor is hidden when viewing scrollback history
        for y in 0..6 {
            for x in 0..20 {
                assert!(!buf.get(x, y).modifier.contains(Modifier::REVERSED));
            }
        }
    }
}
