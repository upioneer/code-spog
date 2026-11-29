# Code SPOG v0.2.0

Workspace creation wizard, in place OTA self updater, interactive CLI argument builder, scrollback history, and polished Launch Cockpit and Onboarding experience for Code SPOG (`code-spog` and `spog`).

![Code SPOG v0.2.0 Walkthrough](./demo.gif)

## Highlights

* **Four Step Create Workspace Wizard (`Ctrl+W`)**: Build single or multi project workspaces directly from Cockpit across five templates (`Solo`, `Split Vertical`, `Split Horizontal`, `Three Pane Main Left`, `Four Pane Grid`) with per pane working directory selection, harness and preset customization, extra CLI arguments, clickable pane tabs, and one click Save or Save & Launch.
* **Compartmentalized Split Cockpit & Click Selection**: Reorganized Cockpit Inspector into clear bordered cards (`Split Layout`, `Pane 1`, `Pane 2`, `Next Steps`) with unified active pane border highlighting, direct mouse click pane switching, `5` percent split ratio stepping (`20/80` to `80/20`), `V` vertical and horizontal orientation switching, and preserved Pane 1 and Pane 2 harness selections across pane switches.
* **Interactive CLI Argument Builder (`[A]`) & Custom Presets**: Per harness flag schema editor enabling toggleable flags, key value flags, repeatable args, and saved custom presets stored in `harnesses.toml`, alongside cleaner harness labels (`Antigravity` instead of redundant ID suffixes).
* **In Place OTA Self Updater (`--update` / `[U]`)**: Built on `self_update` with five target release payload resolution (`ota-payload-*`), `--check` and `--dry-run` CLI modes, Cockpit and Workspace update indicators, a dedicated progress modal, and atomic sibling parity syncing for `code-spog` and `spog`.
* **Low Friction Working Directories & Recent Controls**: Added three tab `[F]` Working Directories Manager (`Parent Folders`, `Pinned WDs`, `Recent WDs`), `[B]` direct Directory Picker launch, `spog <DIR>` positional CLI launch, full path WD subheaders, clickable `[Save WS]` top bar button plus `w Save` and sidebar `S: Save` triggers, a default `5` entry Cockpit Recent cap configurable from `0` to `20` in Settings, `[D]` or `Delete` removal, and `Ctrl+X` bulk recent clear.
* **Embedded PTY Scrollback (`vt100` `0.16`) & Live Pane Resizing**: Mouse wheel scrollback, `Shift+PageUp` / `Shift+PageDown` / `Shift+End` history navigation, `[SCROLL +N]` pane title indicators, live pane resize actions (`Ctrl+Space` `]` / `[` and `Alt+]` / `Alt+[`), and exact deterministic integer split geometry.
* **Six Step Onboarding & Interactive Quick Guide (`[?]`)**: Added Step 1 CLI and PATH setup (`[P]` Windows User PATH configuration or Unix symlink copy), top padded theme RGB gradient hero logo, and Step 6 interactive Quick Guide checklist (`[ ]` / `[x]` persisted in `config.toml`) covering Working Dirs, Harnesses, Splits, Workspaces, Scrolling, Keymaps, and Updates.
* **CI & Windows Hot Swap Build Parity**: Added `build_binaries.ps1` in memory Windows executable staging into `.stale` for simultaneous debug and release parity builds, plus Node 24 native GitHub Actions workflow upgrades.

## Captured Screens

### Onboarding Wizard & Gradient Hero

![Code SPOG v0.2.0 Onboarding](./demo_splash.png)

### Launch Cockpit & Compartmentalized Split Inspector

![Code SPOG v0.2.0 Launch Cockpit](./demo_main.png)

### Active Split Workspace, Save WS Trigger & Sidebar

![Code SPOG v0.2.0 Active Workspace](./demo_final.png)
