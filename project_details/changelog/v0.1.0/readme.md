# Code SPOG v0.1.0

Initial Phase 1 Daily Driver MVP release baseline for Code SPOG (`code-spog` and `spog`).

![Code SPOG v0.1.0 Walkthrough](./demo.gif)

## Highlights

* **Embedded ConPTY / PTY Multiplexer**: Live terminal sessions backed by `portable-pty` and `vt100`, with automatic Windows ConPTY DSR (`ESC[6n`) and DA1 (`ESC[c`) replies, multi tab workspaces, vertical and horizontal splits, and a detached session pool.
* **Launch Cockpit & Onboarding**: Fuzzy project discovery across Pinned, Recent, and depth 1 Parent Folders, git branch and dirty state inspection, `.skills/.lockfile.json` badge detection, Layout Recipes (`Solo`, `Twin Agents`, `Agent + Utility`), and a four tier harness resolution waterfall.
* **Hybrid Directory Picker & Missing Path Awareness**: Interactive folder navigation paired with a free form copy/paste path bar (terminal bracketed paste and `Ctrl+V`), quote stripping, `~` expansion, nearest existing ancestor snapping, inline creation, and `[MISSING]` flagging across Cockpit, Settings, and resumed sessions.
* **Unified Sessions & Workspaces Sidebar**: Open by default for first run discoverability and persisted across restarts in `config.toml`, with session focus, park, kill, and named workspace load/merge support.
* **Effortless Tab & Pane Closing**: Clickable `[x]` buttons and middle click on top bar tabs, automatic close on clean process exit, keyboard close chords, and Command Palette actions.
* **Smart Clipboard & Greenfield Handoff**: Bitmap PNG extraction and harness `paste_template` formatting with TTL cleanup, plus `Ctrl+N` greenfield creation with `code-scaffold` integration.
* **Standalone + Cohesive Theme Engine**: Ships all 27 `code-scaffold` RGB palettes plus derived multiplexer tokens, carrying over active `code-scaffold` themes when present.
* **Dual Binary Parity Enforcement**: Cross platform `verify_binaries.ps1` playbook and GitHub Actions CI gates ensuring `code-spog` and `spog` never drift.

## Captured Screens

### Onboarding Wizard

![Code SPOG Onboarding](./demo_splash.png)

### Launch Cockpit & Lockfile Inspector

![Code SPOG Launch Cockpit](./demo_main.png)

### Active Split Workspace & Unified Sidebar

![Code SPOG Active Workspace](./demo_final.png)
