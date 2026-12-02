# Code SPOG v0.4.0

Minor feature release introducing live workspace shelving (swaps no longer kill running agents), a graceful shutdown ladder for clean harness exits, a lossless input thread that ends dropped keystrokes, modified-key forwarding and Ctrl+Click links for panes, right-border scrollbars with drag scrub, an unnumbered stage navigation pill, a configurable Startup Landing screen, and a first-render size heal for resumed workspaces on wide terminals.

![Code SPOG v0.4.0 Walkthrough](./demo.gif)

## Highlights

* **Live Workspace Shelving**: Switching workspaces now shelves the outgoing view with its sessions intact instead of killing everything and respawning. Hidden agents keep running and resume live on swap back; sidebar Sessions reveals shelved agents by switching to their workspace; snapshots capture only the visible view so restores never spawn phantoms.
* **Graceful Shutdown Ladder**: Session stops (quit, close tab/pane, kills) now send Ctrl-C twice, then a pty hangup, then hard kill as a bounded fallback, so harnesses like Muse record clean shutdowns instead of warning about abnormal exits on relaunch.
* **Lossless Input Thread**: Terminal input moved to a dedicated blocking loop that no longer races the render tick, eliminating silently dropped keystrokes during fast typing; held-key auto-repeat verified through panes and modal inputs.
* **Modified-Key Forwarding & Ctrl+Click Links**: Ctrl/Shift/Alt arrows and nav keys now reach panes as standard xterm sequences (word jump, selection), Shift/Ctrl+Enter sends newline (LF), Alt+Enter sends ESC CR, and Ctrl+Click on any pane `http(s)` link opens it in the OS browser.
* **Pane Scrollbars**: Every pane renders a position thumb on its right border showing viewport position within scrollback history, with click-to-jump and press-drag scrubbing that never leaks gestures to child mouse apps.
* **Unnumbered Stage Navigation & Polish**: The top-right pill is now `Setup • Launcher • Workspace` with the current stage bracketed (live session count kept); the Ctrl+Space hint uses unified `Label (Key)` labels; the terminal tab/window title is set to Code-SPOG for the session.
* **Configurable Startup Landing**: New `Startup Landing` setting (Launcher, Workspace, Setup, Workspaces Picker, Settings) persisted in `config.toml`, cycled with Left/Right in Settings row 7 and applied on launch.
* **First-Render Size Heal**: Panes synced against the default viewport before the real terminal size is known are now re-synced the moment the first render observes it, fixing undersized content after resume on wide terminals.

## Captured Screens

### Express Setup & Stage Navigation

![Code SPOG v0.4.0 Setup](./demo_splash.png)

### Launcher With Split Recipe

![Code SPOG v0.4.0 Launcher](./demo_main.png)

### Workspace With Live Split Panes

![Code SPOG v0.4.0 Workspace](./demo_final.png)
