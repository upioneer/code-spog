pub mod app;
pub mod clipboard;
pub mod config;
pub mod discovery;
pub mod harness;
pub mod keybind;
pub mod scaffold;
pub mod session;
pub mod theme;
pub mod tui;
pub mod ui;
pub mod widgets;
pub mod workspace;

use crate::app::App;
use crate::config::AppPaths;
use crate::tui::{EventHandler, TuiManager};
use anyhow::Result;
use std::time::Duration;
use tokio::sync::mpsc;

pub async fn run() -> Result<()> {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--version" || a == "-V") {
        let version = option_env!("GIT_VERSION").unwrap_or(env!("CARGO_PKG_VERSION"));
        println!("code-spog v{}", version);
        return Ok(());
    }
    if args.iter().any(|a| a == "--version-json") {
        let version = option_env!("GIT_VERSION").unwrap_or(env!("CARGO_PKG_VERSION"));
        println!("{{\"name\":\"code-spog\",\"version\":\"{}\"}}", version);
        return Ok(());
    }
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!(
            "Code SPOG - The Single Pane of Glass for CLI Coding Agents\n\
             Usage: code-spog [OPTIONS] | spog [OPTIONS]\n\n\
             Options:\n  -V, --version       Print version\n      --version-json  Print version as JSON\n  -h, --help          Print help"
        );
        return Ok(());
    }

    let paths = AppPaths::resolve()?;
    let (pty_tx, mut pty_rx) = mpsc::unbounded_channel();
    let mut app = App::load_or_init(paths, pty_tx)?;

    let mut tui = TuiManager::init()?;
    let mut events = EventHandler::new(Duration::from_millis(80));

    loop {
        tui.terminal.draw(|frame| app.render(frame))?;

        tokio::select! {
            Some(evt) = events.next() => {
                app.handle_app_event(evt);
            }
            Some(pty_evt) = pty_rx.recv() => {
                app.handle_pty_event(pty_evt);
            }
        }

        while let Ok(pty_evt) = pty_rx.try_recv() {
            app.handle_pty_event(pty_evt);
        }

        if app.should_quit {
            break;
        }
    }

    app.shutdown_cleanup();
    tui.restore()?;
    Ok(())
}
