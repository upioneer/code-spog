# Code SPOG v0.5.0

Minor feature release introducing a unified rounded navigation header across Setup, Launcher, and Workspace, dirty state highlighting for unsaved sessions, actionable Active Sessions controls directly inside the sidebar, and working directory scoped resume resolution with split preset isolation.

![Code SPOG v0.5.0 Walkthrough](./demo.gif)

## Highlights

* **Unified Rounded Header & Consistent Keybinding Format**: Standardized the top navigation bar across Setup, Launcher, and Workspace via `src/ui/header.rs`. Stage navigation stays anchored in a predictable top location across every view, and Workspace toolbar labels now follow the unified `Label (Key)` format, including renaming `Side` to `Sidebar (S)`.
* **Dirty State Highlighting for Unsaved Sessions**: Added dirty tracking across `src/workspace.rs` and `src/ui/workspace_view.rs`. Row 0 of the Workspaces sidebar renders `Current Unsaved Session [*]` in amber bold only when the active session has unsaved mutations, and dims to `Last Session (saved)` once saved or matched to a named workspace.
* **Actionable Active Sessions Management**: Upgraded the Active Sessions sidebar with status badges (`[*]`, `[OPEN]`, `[BG:<ws>]`, `[PARK]`, `[EXIT]`) alongside clickable and keyboard controls (`[Park(P)]`, `[Open]`, `[Kill(X)]`, `[Rst(R)]`, `[Clean(C)]`, and `V` to dock a session into a vertical split) wired in `src/app.rs`.
* **Working Directory Scoped Resume & Split Preset Isolation**: Scoped `agy` (`--continue`) and `gemini` (`--resume latest`) presets in `src/harness.rs` and `src/config.rs` so new working directories start clean instead of resuming conversations from another folder. Also isolated `TwinAgents` Pane 2 presets so distinct directories do not inherit Pane 1 resume presets.

## Verification

* Verified 54 unit tests and 29 integration tests passing on Windows (debug and release) and WSL Linux.
* Verified zero Clippy warnings under `--all-targets --all-features -- -D warnings` and clean `cargo fmt --check`.
* Verified dual binary parity across `code-spog` and `spog` in both debug and release builds at version `0.5.0`.

## Captured Screens

### Express Setup With Unified Header

![Code SPOG v0.5.0 Setup](./demo_splash.png)

### Launcher With Split Recipe

![Code SPOG v0.5.0 Launcher](./demo_main.png)

### Workspace With Active Sessions & Unsaved Tracking

![Code SPOG v0.5.0 Workspace](./demo_final.png)
