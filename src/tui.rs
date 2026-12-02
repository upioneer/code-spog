use crossterm::cursor::Show;
use crossterm::event::{
    self, DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture,
    Event as CrosstermEvent, KeyEvent, KeyEventKind, MouseEvent,
};
use crossterm::execute;
use crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen, SetTitle,
};
use ratatui::prelude::{CrosstermBackend, Terminal};
use std::io::{self, stdout, Stdout};
use std::time::Duration;
use tokio::sync::mpsc;

/// Window/tab title applied for the whole app session.
pub const APP_WINDOW_TITLE: &str = "Code-SPOG";

pub struct TuiManager {
    pub terminal: Terminal<CrosstermBackend<Stdout>>,
    restored: bool,
}

impl TuiManager {
    pub fn init() -> io::Result<Self> {
        Self::install_panic_hook();
        enable_raw_mode()?;
        let mut out = stdout();
        execute!(
            out,
            EnterAlternateScreen,
            EnableMouseCapture,
            EnableBracketedPaste,
            SetTitle(APP_WINDOW_TITLE)
        )?;
        let backend = CrosstermBackend::new(out);
        let mut terminal = Terminal::new(backend)?;
        terminal.clear()?;
        terminal.hide_cursor()?;
        Ok(Self {
            terminal,
            restored: false,
        })
    }

    pub fn restore(&mut self) -> io::Result<()> {
        if self.restored {
            return Ok(());
        }
        self.restored = true;
        disable_raw_mode()?;
        execute!(
            self.terminal.backend_mut(),
            LeaveAlternateScreen,
            DisableMouseCapture,
            DisableBracketedPaste
        )?;
        self.terminal.show_cursor()?;
        Ok(())
    }

    fn install_panic_hook() {
        let original_hook = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |panic_info| {
            let _ = disable_raw_mode();
            let _ = execute!(
                io::stdout(),
                LeaveAlternateScreen,
                DisableMouseCapture,
                DisableBracketedPaste,
                Show
            );
            original_hook(panic_info);
        }));
    }
}

impl Drop for TuiManager {
    fn drop(&mut self) {
        let _ = self.restore();
    }
}

#[derive(Debug, Clone)]
pub enum AppEvent {
    Tick,
    Key(KeyEvent),
    Mouse(MouseEvent),
    Paste(String),
    Resize(u16, u16),
}

pub struct EventHandler {
    rx: mpsc::UnboundedReceiver<AppEvent>,
    _task: tokio::task::JoinHandle<()>,
    _input_task: tokio::task::JoinHandle<()>,
}

impl EventHandler {
    pub fn new(tick_rate: Duration) -> Self {
        let (tx, rx) = mpsc::unbounded_channel();
        // Dedicated input loop: every crossterm event is forwarded the
        // moment poll observes it. It must NEVER be raced against the
        // tick (a lost race silently discards the in-flight keystroke),
        // so input and ticks run as independent tasks.
        let input_tx = tx.clone();
        let input_task = tokio::task::spawn_blocking(move || loop {
            match event::poll(Duration::from_millis(50)) {
                Ok(true) => {
                    if let Ok(evt) = event::read() {
                        let mapped = match evt {
                            CrosstermEvent::Key(key) if key.kind != KeyEventKind::Release => {
                                Some(AppEvent::Key(key))
                            }
                            CrosstermEvent::Mouse(mouse) => Some(AppEvent::Mouse(mouse)),
                            CrosstermEvent::Paste(text) => Some(AppEvent::Paste(text)),
                            CrosstermEvent::Resize(w, h) => Some(AppEvent::Resize(w, h)),
                            _ => None,
                        };
                        if mapped.is_some_and(|app_evt| input_tx.send(app_evt).is_err()) {
                            break;
                        }
                    }
                }
                Ok(false) => {}
                Err(_) => break,
            }
        });
        let task = tokio::spawn(async move {
            let mut interval = tokio::time::interval(tick_rate);
            loop {
                interval.tick().await;
                if tx.send(AppEvent::Tick).is_err() {
                    break;
                }
            }
        });

        Self {
            rx,
            _task: task,
            _input_task: input_task,
        }
    }

    pub async fn next(&mut self) -> Option<AppEvent> {
        self.rx.recv().await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_app_window_title_sequence() {
        let mut buf = Vec::new();
        execute!(buf, SetTitle(APP_WINDOW_TITLE)).unwrap();
        assert_eq!(buf, b"\x1b]0;Code-SPOG\x07");
    }
}
