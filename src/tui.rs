use crossterm::cursor::Show;
use crossterm::event::{
    self, DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture,
    Event as CrosstermEvent, KeyEvent, KeyEventKind, MouseEvent,
};
use crossterm::execute;
use crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
};
use ratatui::prelude::{CrosstermBackend, Terminal};
use std::io::{self, stdout, Stdout};
use std::time::Duration;
use tokio::sync::mpsc;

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
            EnableBracketedPaste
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
}

impl EventHandler {
    pub fn new(tick_rate: Duration) -> Self {
        let (tx, rx) = mpsc::unbounded_channel();
        let task = tokio::spawn(async move {
            let mut interval = tokio::time::interval(tick_rate);
            loop {
                let tick_fut = interval.tick();
                let poll_fut = tokio::task::spawn_blocking(|| {
                    if event::poll(Duration::from_millis(40)).unwrap_or(false) {
                        event::read().ok()
                    } else {
                        None
                    }
                });

                tokio::select! {
                    _ = tick_fut => {
                        if tx.send(AppEvent::Tick).is_err() {
                            break;
                        }
                    }
                    Ok(Some(evt)) = poll_fut => {
                        match evt {
                            CrosstermEvent::Key(key) => {
                                // Windows emits Press/Repeat/Release; drop Release to prevent double triggers.
                                if key.kind != KeyEventKind::Release
                                    && tx.send(AppEvent::Key(key)).is_err()
                                {
                                    break;
                                }
                            }
                            CrosstermEvent::Mouse(mouse) => {
                                if tx.send(AppEvent::Mouse(mouse)).is_err() {
                                    break;
                                }
                            }
                            CrosstermEvent::Paste(text) => {
                                if tx.send(AppEvent::Paste(text)).is_err() {
                                    break;
                                }
                            }
                            CrosstermEvent::Resize(w, h) => {
                                if tx.send(AppEvent::Resize(w, h)).is_err() {
                                    break;
                                }
                            }
                            _ => {}
                        }
                    }
                }
            }
        });

        Self { rx, _task: task }
    }

    pub async fn next(&mut self) -> Option<AppEvent> {
        self.rx.recv().await
    }
}
