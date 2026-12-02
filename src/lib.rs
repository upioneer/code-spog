pub mod app;
pub mod clipboard;
pub mod config;
pub mod discovery;
pub mod harness;
pub mod keybind;
pub mod path_env;
pub mod scaffold;
pub mod session;
pub mod theme;
pub mod tui;
pub mod ui;
pub mod updater;
pub mod widgets;
pub mod workspace;

use crate::app::App;
use crate::config::AppPaths;
use crate::tui::{EventHandler, TuiManager};
use anyhow::{bail, Result};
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
             Usage: code-spog [OPTIONS] [DIR] | spog [OPTIONS] [DIR]\n\n\
             Arguments:\n  [DIR]               Optional working directory to select on launch (e.g. `.`)\n\n\
             Options:\n  -V, --version       Print version\n      --version-json  Print version as JSON\n      --update        Check for and install the latest release in place\n      --dry-run       With --update, check for updates without modifying binaries\n  -h, --help          Print help"
        );
        return Ok(());
    }
    if let Some(pos) = args.iter().position(|a| a == "--update") {
        return run_cli_update(&args[pos + 1..]).await;
    }

    let initial_dir = match args.iter().skip(1).find(|a| !a.starts_with('-')) {
        Some(raw) => {
            let parsed = crate::ui::dir_picker::sanitize_user_path(raw);
            if !parsed.is_dir() {
                bail!("Working directory does not exist: {}", raw);
            }
            let resolved = parsed
                .canonicalize()
                .map(|p| std::path::PathBuf::from(crate::ui::dir_picker::clean_display_path(&p)))
                .unwrap_or(parsed);
            Some(resolved)
        }
        None => None,
    };

    let paths = AppPaths::resolve()?;
    let (pty_tx, mut pty_rx) = mpsc::unbounded_channel();
    let mut app = App::load_or_init(paths, pty_tx)?;
    if let Some(dir) = initial_dir {
        let dir_display = dir.display().to_string();
        app.modal = None;
        app.select_or_add_working_dir(dir);
        app.screen = crate::app::AppScreen::Cockpit;
        if !app.config.onboarding_complete {
            app.cockpit.status_msg = Some(format!(
                "Opened {} | Click [Setup] or [Folders (F)] anytime to add your project roots.",
                dir_display
            ));
        }
    }
    crate::updater::spawn_update_checker(app.update_sender());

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

async fn run_cli_update(tail_args: &[String]) -> Result<()> {
    let mut dry_run = false;
    for arg in tail_args {
        match arg.as_str() {
            "--dry-run" | "--check" => dry_run = true,
            "binary" | "self" => {}
            other => bail!(
                "Unknown --update option \"{}\". Usage: code-spog --update [--dry-run]",
                other
            ),
        }
    }

    let current = env!("CARGO_PKG_VERSION");
    if dry_run {
        println!("Checking for Code SPOG updates (current: v{})...", current);
        match tokio::task::spawn_blocking(crate::updater::check_latest_version).await?? {
            Some(latest) => {
                println!(
                    "Update available: v{} -> v{} (dry run; no changes made).",
                    current, latest
                );
            }
            None => {
                println!("Code SPOG is already up to date (v{}).", current);
            }
        }
        return Ok(());
    }

    println!("Checking for Code SPOG updates (current: v{})...", current);
    let report = tokio::task::spawn_blocking(crate::updater::perform_update).await??;
    if report.updated {
        println!(
            "Updated Code SPOG: v{} -> v{}.",
            report.from_version, report.to_version
        );
        if let Some(sibling) = report.sibling_synced {
            println!("Synced sibling binary: {}", sibling.display());
        }
        if let Some(warning) = report.sibling_warning {
            eprintln!("Warning: {}", warning);
        }
        println!("Please restart code-spog / spog for the new version to take effect.");
    } else {
        println!(
            "Code SPOG is already up to date (v{}).",
            report.from_version
        );
    }
    Ok(())
}
