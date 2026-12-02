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

/// xterm modifier parameter: 1 + shift(1) + alt(2) + ctrl(4).
fn xterm_modifier_param(key: KeyEvent) -> u8 {
    let shift = key.modifiers.contains(KeyModifiers::SHIFT) as u8;
    let alt = key.modifiers.contains(KeyModifiers::ALT) as u8;
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL) as u8;
    1 + shift + alt * 2 + ctrl * 4
}

/// Converts a Crossterm `KeyEvent` into raw terminal input bytes for a PTY.
pub fn key_event_to_pty_bytes(key: KeyEvent, app_cursor: bool) -> Vec<u8> {
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    let alt = key.modifiers.contains(KeyModifiers::ALT);
    let shift = key.modifiers.contains(KeyModifiers::SHIFT);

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

    // Modified cursor/nav keys use the CSI `1;<mod>` form, which modern
    // input stacks parse in both normal and application-cursor modes.
    let modified = shift || alt || ctrl;
    if modified {
        let param = xterm_modifier_param(key);
        let seq = match key.code {
            KeyCode::Up => Some(format!("\x1b[1;{param}A")),
            KeyCode::Down => Some(format!("\x1b[1;{param}B")),
            KeyCode::Right => Some(format!("\x1b[1;{param}C")),
            KeyCode::Left => Some(format!("\x1b[1;{param}D")),
            KeyCode::Home => Some(format!("\x1b[1;{param}H")),
            KeyCode::End => Some(format!("\x1b[1;{param}F")),
            KeyCode::Insert => Some(format!("\x1b[2;{param}~")),
            KeyCode::Delete => Some(format!("\x1b[3;{param}~")),
            KeyCode::PageUp => Some(format!("\x1b[5;{param}~")),
            KeyCode::PageDown => Some(format!("\x1b[6;{param}~")),
            _ => None,
        };
        if let Some(seq) = seq {
            return seq.into_bytes();
        }
    }

    let mut out = Vec::new();
    match key.code {
        KeyCode::Enter => {
            if alt {
                out.push(0x1b);
            }
            // Shift/Ctrl+Enter ask for "newline without submit": LF is the
            // safest encoding (children read it as Ctrl-J; others submit).
            out.push(if shift || ctrl { b'\n' } else { b'\r' });
        }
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

/// Visible thumb `(start_row, len)` for a scrollbar track.
///
/// `track_h` is the track height in cells, `viewport` the visible rows,
/// `history` the retained history lines (== max offset), and `offset` the
/// current scrollback offset (`0` = live tail). Offset `0` parks the thumb
/// at the bottom; max offset parks it at the top.
pub fn scrollbar_thumb(
    track_h: usize,
    viewport: usize,
    history: usize,
    offset: usize,
) -> (usize, usize) {
    if track_h == 0 {
        return (0, 0);
    }
    if history == 0 {
        return (0, track_h);
    }
    let total = history.saturating_add(viewport);
    let len = ((track_h * viewport) / total).max(1).min(track_h);
    let travel = track_h - len;
    if travel == 0 {
        return (0, len);
    }
    let off = offset.min(history);
    let start = (travel * (history - off) + history / 2) / history;
    (start.min(travel), len)
}

/// Absolute scrollback offset for a click/drag at `row` (0-based in track).
/// Top row maps to the oldest history, bottom row to the live tail.
pub fn scrollbar_offset_for_row(track_h: usize, history: usize, row: usize) -> usize {
    if history == 0 || track_h <= 1 {
        return 0;
    }
    let row = row.min(track_h - 1);
    (history * (track_h - 1 - row) + (track_h - 1) / 2) / (track_h - 1)
}

/// URL under a visible cell, if the click landed inside an `http(s)` link.
/// Token boundaries are whitespace, quotes, backticks, backslashes, and
/// angle/paren brackets; only the RFC 3986 character set is accepted so the
/// result is always safe to hand to an external opener as one argument.
pub fn url_at_cell(screen: &vt100::Screen, row: u16, col: u16) -> Option<String> {
    let (rows, cols) = screen.size();
    if row >= rows || col >= cols {
        return None;
    }
    let mut chars: Vec<char> = Vec::with_capacity(cols as usize);
    let mut cols_map: Vec<u16> = Vec::with_capacity(cols as usize);
    for c in 0..cols {
        let Some(cell) = screen.cell(row, c) else {
            continue;
        };
        if cell.is_wide_continuation() {
            continue;
        }
        for ch in cell.contents().chars() {
            chars.push(ch);
            cols_map.push(c);
        }
    }
    let click_idx = cols_map.iter().position(|c| *c >= col)?;
    if chars.get(click_idx)?.is_whitespace() {
        return None;
    }
    let is_boundary = |ch: char| {
        ch.is_whitespace() || matches!(ch, '"' | '\'' | '`' | '\\' | '<' | '>' | '(' | ')')
    };
    let mut start = click_idx;
    while start > 0 && !is_boundary(chars[start - 1]) {
        start -= 1;
    }
    let mut end = click_idx;
    while end < chars.len() && !is_boundary(chars[end]) {
        end += 1;
    }
    let token: String = chars[start..end].iter().collect();
    if !(token.starts_with("http://") || token.starts_with("https://")) {
        return None;
    }
    if !token.chars().all(|ch| {
        ch.is_ascii_alphanumeric()
            || matches!(
                ch,
                '-' | '_'
                    | '.'
                    | '~'
                    | ':'
                    | '/'
                    | '?'
                    | '#'
                    | '['
                    | ']'
                    | '@'
                    | '!'
                    | '$'
                    | '&'
                    | '*'
                    | '+'
                    | ','
                    | ';'
                    | '='
                    | '%'
            )
    }) {
        return None;
    }
    Some(token)
}

/// Overlays a scrollbar thumb on a pane's right-border column.
/// `inner` is the pane content rect; the track runs its full height at
/// `inner.x + inner.width`. Track cells keep the existing border glyph.
pub fn draw_pane_scrollbar(
    buf: &mut Buffer,
    inner: Rect,
    offset: usize,
    history: usize,
    thumb_style: Style,
) {
    if inner.height == 0 || inner.width == 0 {
        return;
    }
    let track_h = inner.height as usize;
    let (start, len) = scrollbar_thumb(track_h, track_h, history, offset);
    let x = inner.x.saturating_add(inner.width);
    for i in 0..len {
        let y = inner.y.saturating_add((start + i) as u16);
        let cell = buf.get_mut(x, y);
        cell.set_symbol("█");
        cell.set_style(thumb_style);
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
    fn test_modified_key_encoding() {
        use KeyModifiers as M;
        // Ctrl+Arrow word-jump sequences.
        let ctrl_left = KeyEvent::new(KeyCode::Left, M::CONTROL);
        assert_eq!(key_event_to_pty_bytes(ctrl_left, false), b"\x1b[1;5D");
        let ctrl_right = KeyEvent::new(KeyCode::Right, M::CONTROL);
        assert_eq!(key_event_to_pty_bytes(ctrl_right, false), b"\x1b[1;5C");
        // Shift+Arrow selection.
        let shift_up = KeyEvent::new(KeyCode::Up, M::SHIFT);
        assert_eq!(key_event_to_pty_bytes(shift_up, false), b"\x1b[1;2A");
        // Combined modifiers add up: shift+ctrl = 6.
        let both = KeyEvent::new(KeyCode::Down, M::SHIFT | M::CONTROL);
        assert_eq!(key_event_to_pty_bytes(both, false), b"\x1b[1;6B");
        // Alt arrows use the CSI form too.
        let alt_home = KeyEvent::new(KeyCode::Home, M::ALT);
        assert_eq!(key_event_to_pty_bytes(alt_home, false), b"\x1b[1;3H");
        // Nav keys carry the modifier in tilde form.
        let ctrl_del = KeyEvent::new(KeyCode::Delete, M::CONTROL);
        assert_eq!(key_event_to_pty_bytes(ctrl_del, false), b"\x1b[3;5~");
        let shift_pgup = KeyEvent::new(KeyCode::PageUp, M::SHIFT);
        assert_eq!(key_event_to_pty_bytes(shift_pgup, false), b"\x1b[5;2~");
        // Modified keys ignore application-cursor mode (universal CSI form).
        assert_eq!(key_event_to_pty_bytes(ctrl_left, true), b"\x1b[1;5D");
        // Plain keys are byte-identical to before.
        let plain_left = KeyEvent::new(KeyCode::Left, M::NONE);
        assert_eq!(key_event_to_pty_bytes(plain_left, false), b"\x1b[D");
        assert_eq!(key_event_to_pty_bytes(plain_left, true), b"\x1bOD");
        assert_eq!(
            key_event_to_pty_bytes(KeyEvent::new(KeyCode::Enter, M::NONE), false),
            b"\r"
        );
        // Shift/Ctrl+Enter request newline (LF); Alt+Enter is ESC CR.
        assert_eq!(
            key_event_to_pty_bytes(KeyEvent::new(KeyCode::Enter, M::SHIFT), false),
            b"\n"
        );
        assert_eq!(
            key_event_to_pty_bytes(KeyEvent::new(KeyCode::Enter, M::CONTROL), false),
            b"\n"
        );
        assert_eq!(
            key_event_to_pty_bytes(KeyEvent::new(KeyCode::Enter, M::ALT), false),
            b"\x1b\r"
        );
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

    #[test]
    fn test_scrollbar_thumb_geometry() {
        // Degenerate inputs never panic and stay in-bounds.
        assert_eq!(scrollbar_thumb(0, 5, 10, 0), (0, 0));
        assert_eq!(scrollbar_thumb(10, 10, 0, 0), (0, 10));
        assert_eq!(scrollbar_thumb(1, 5, 20, 0), (0, 1));
        // 10-row track, 10-row viewport, 30 history lines: 2-row thumb.
        assert_eq!(scrollbar_thumb(10, 10, 30, 0), (8, 2));
        assert_eq!(scrollbar_thumb(10, 10, 30, 30), (0, 2));
        assert_eq!(scrollbar_thumb(10, 10, 30, 15), (4, 2));
        // Over-long offsets clamp to the top; tiny thumbs keep 1 row.
        assert_eq!(scrollbar_thumb(10, 10, 30, 999), (0, 2));
        assert_eq!(scrollbar_thumb(10, 2, 100, 0), (9, 1));
    }

    #[test]
    fn test_scrollbar_offset_for_row() {
        assert_eq!(scrollbar_offset_for_row(10, 0, 5), 0);
        assert_eq!(scrollbar_offset_for_row(1, 30, 0), 0);
        assert_eq!(scrollbar_offset_for_row(10, 30, 0), 30);
        assert_eq!(scrollbar_offset_for_row(10, 30, 9), 0);
        assert_eq!(scrollbar_offset_for_row(10, 30, 4), 17);
        assert_eq!(scrollbar_offset_for_row(10, 30, 99), 0);
    }

    #[test]
    fn test_draw_pane_scrollbar_overlays_border_column() {
        let mut buf = Buffer::empty(Rect::new(0, 0, 20, 12));
        let inner = Rect::new(2, 1, 10, 8);
        draw_pane_scrollbar(&mut buf, inner, 0, 24, Style::default().fg(Color::Red));
        // 8-row track, thumb parks at the bottom on the live tail.
        assert_eq!(buf.get(12, 7).symbol(), "█");
        assert_eq!(buf.get(12, 8).symbol(), "█");
        assert_eq!(buf.get(12, 7).fg, Color::Red);
        // Non-thumb track cells are left untouched.
        assert_eq!(buf.get(12, 1).symbol(), " ");
        assert_eq!(buf.get(12, 6).symbol(), " ");
        // Content columns are never touched.
        assert_eq!(buf.get(11, 7).symbol(), " ");
    }

    fn screen_with_lines(lines: &[&str]) -> vt100::Parser {
        let cols = lines.iter().map(|l| l.len()).max().unwrap_or(1) as u16;
        let mut parser = vt100::Parser::new(lines.len().max(1) as u16, cols.max(1), 0);
        parser.process(lines.join("\r\n").as_bytes());
        parser
    }

    #[test]
    fn test_url_at_cell_detects_links() {
        let parser = screen_with_lines(&[
            "see https://example.com/docs?a=1&b=2 for info",
            "plain words here",
            "(https://wrapped.example/x) and 'https://quoted.example/y'",
            "ftp://nope.example/x and javascript:alert(1)",
        ]);
        let screen = parser.screen();
        // First/middle/last character of the URL all resolve it.
        assert_eq!(
            url_at_cell(screen, 0, 4).as_deref(),
            Some("https://example.com/docs?a=1&b=2")
        );
        assert_eq!(
            url_at_cell(screen, 0, 20).as_deref(),
            Some("https://example.com/docs?a=1&b=2")
        );
        assert_eq!(
            url_at_cell(screen, 0, 35).as_deref(),
            Some("https://example.com/docs?a=1&b=2")
        );
        // Whitespace, plain words, and other rows resolve nothing.
        assert_eq!(url_at_cell(screen, 0, 0), None);
        assert_eq!(url_at_cell(screen, 0, 3), None);
        assert_eq!(url_at_cell(screen, 1, 7), None);
        // Wrapping punctuation is stripped, never swallowed.
        assert_eq!(
            url_at_cell(screen, 2, 5).as_deref(),
            Some("https://wrapped.example/x")
        );
        assert_eq!(
            url_at_cell(screen, 2, 35).as_deref(),
            Some("https://quoted.example/y")
        );
        // Non-http schemes are rejected.
        assert_eq!(url_at_cell(screen, 3, 2), None);
        assert_eq!(url_at_cell(screen, 3, 30), None);
        // Out of bounds never panics.
        assert_eq!(url_at_cell(screen, 99, 0), None);
        assert_eq!(url_at_cell(screen, 0, 999), None);
    }
}
