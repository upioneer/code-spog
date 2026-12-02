# Code SPOG

[![Rust](https://img.shields.io/badge/Rust-Edition_2021-orange?style=flat-square&logo=rust)](https://www.rust-lang.org/)
[![Platforms](https://img.shields.io/badge/Platforms-Win_x64%2FARM64_%7C_macOS_ARM64_%7C_Linux_x64%2FARM64-0C2DF3?style=flat-square)](https://github.com/upioneer/code-spog/actions)
[![License](https://img.shields.io/github/license/upioneer/code-spog?style=flat-square)](./LICENSE.md)
[![GitHub last commit](https://img.shields.io/github/last-commit/upioneer/code-spog?style=flat-square)](https://github.com/upioneer/code-spog/commits/main)
[![GitHub issues](https://img.shields.io/github/issues/upioneer/code-spog?style=flat-square)](https://github.com/upioneer/code-spog/issues)
[![GitHub stars](https://img.shields.io/github/stars/upioneer/code-spog?style=social)](https://github.com/upioneer/code-spog/stargazers)

The Single Pane of Glass for CLI Coding Agents.

## Overview

Code SPOG (`code-spog` and `spog`) is a Windows first (ConPTY), cross platform native Rust terminal multiplexer built specifically for CLI agentic coding workflows. It eliminates multi terminal setup friction and reboot recovery pain while maintaining visual, theme, and lockfile synergy with `code-scaffold`.

![Code SPOG Demo](project_details/changelog/v0.4.0/demo.gif)

## Key Features (v0.3.0)

* **Three Stage Flow (`Setup • Launcher • Workspace`)**: Persistent clickable stage navigation across Setup, Launcher (with live running session count), and the Workspace header so users always know where they are and can move cleanly between configuration and active terminals.
* **Express Three Step Setup & Zero Config Fallback**: Guided onboarding distilled to `Folders`, `Default Agent`, and `Ready` with auto detected project folder checkboxes, plus automatic current working directory discovery and `spog .` fast launch when no folders are configured yet.
* **Clickable Launcher & Per Project Config Isolation**: Mouse friendly toolbar (`[Resume]`, `[+ New Project]`, `[Folders]`, `[Workspaces]`, `[Settings]`, `[? Guide]`, `[Quit]`), clickable project rows, clickable Pane 1/2 inspector cards, column local keybind bars, per directory saved split layouts (`Solo`, `Twin Agents`, `Agent + Utility`, `20/80` to `80/20`), `.skills/.lockfile.json` badges, and a five tier harness resolution waterfall.
* **Four Step Create Workspace Wizard (`Ctrl+W`) & Quick Guide (`[?]`)**: Build and save `1` to `4` pane multi project workspaces directly from Launcher using templates (`Solo`, `Split Vertical`, `Split Horizontal`, `Three Pane Main Left`, `Four Pane Grid`), alongside an interactive `[ ]` / `[x]` Quick Guide explaining working directories, harnesses, and workspace capture scope.
* **Interactive Argument Builder (`[A]`) & Curated Harness Backfill**: Toggle curated flags, key value flags, and extra arguments per harness, persist custom presets in `harnesses.toml`, and automatically receive new curated presets (including Muse `--yolo` and `muse resume --last --yolo`).
* **Low Friction Working Directories Manager (`[F]`) & `[B]` Picker**: Three tab manager (`Parent Folders`, `Pinned WDs`, `Recent WDs`), free form paste bar (`Ctrl+V`), inline folder creation, `[MISSING]` repair or relink, `[D]` / `Delete` removal, and `Ctrl+X` clear all recents.
* **Two Row Workspace Header & Embedded ConPTY / PTY Multiplexer**: Row 0 groups clickable controls (`[=Sidebar]`, `[Split]`, `[Save WS]`, `[Launcher] > [Workspace]`, `[?]`) while Row 1 gives tabs and `[+]` their own unobstructed strip above live `portable-pty` + `vt100` `0.16` panes with scrollback (`Shift+PageUp` / wheel) and `[SCROLL +N]` indicator.
* **Actionable Sessions & Workspaces Sidebar**: Clickable active/parked sessions and saved workspaces with `[Save]`, `[Swap]`, and `[Add]` (`A:Add`) actions plus active workspace guard rails that block accidental self swaps or self adds.
* **In Place OTA Self Updater (`--update` / `[U]`) & Dual Binary Parity**: GitHub release checks (`--check`, `--dry-run`), interactive self update progress modal, and atomic sibling `code-spog` / `spog` synchronization.
* **Smart Clipboard, Greenfield `Ctrl+N` & Cohesive Theme Engine**: PNG bitmap extraction with `paste_template` formatting and TTL cleanup, `code-scaffold` greenfield launch handoff, and all `27` built in RGB themes plus `code-scaffold` theme sync.

![Code SPOG Onboarding](project_details/changelog/v0.4.0/demo_splash.png)

## Supported Release Targets (5 Target Matrix)

Aligned with `code-scaffold`, GitHub Actions compiles both `code-spog` and `spog` binaries plus an OTA update payload across all five target platforms:

| Platform | Target Triple | Archive Asset | OTA Payload |
| :--- | :--- | :--- | :--- |
| Windows x64 | `x86_64-pc-windows-msvc` | `code-spog-windows-x64.zip` | `ota-payload-windows-x64.zip` |
| Windows ARM64 | `aarch64-pc-windows-msvc` | `code-spog-windows-arm64.zip` | `ota-payload-windows-arm64.zip` |
| macOS Apple Silicon | `aarch64-apple-darwin` | `code-spog-macos-arm64.tar.gz` | `ota-payload-macos-arm64.tar.gz` |
| Linux x64 | `x86_64-unknown-linux-gnu` | `code-spog-linux-x64.tar.gz` | `ota-payload-linux-x64.tar.gz` |
| Linux ARM64 | `aarch64-unknown-linux-gnu` | `code-spog-linux-arm64.tar.gz` | `ota-payload-linux-arm64.tar.gz` |

## Supported Coding Harnesses

| Harness | ID | Paste Template | Curated Presets |
| :--- | :--- | :--- | :--- |
| OpenCode | `opencode` | `@{path}` | Default, Resume Last, Auto Approve, Mini Mode |
| Antigravity | `agy` | `@{path}` | Default, Resume Last, Plan Mode, Auto Mode, Skip Permissions |
| Muse | `muse` | `"{path}"` | Default, YOLO, Resume Last, Resume Last (YOLO), High Effort, Max Effort |
| Gemini CLI | `gemini` | `@{path}` | Default, Resume Last, Plan Mode, Auto Edit, YOLO |
| Claude Code | `claude` | `@{path}` | Default, Resume Last, Plan Mode |
| OpenAI Codex | `codex` | `@{path}` | Default, Resume Last |
| Native Shells | `pwsh`, `cmd`, `bash` | `"{path}"` | Default |

## Quick Keybindings & Mouse Controls

| Action | Prefix Mode (`Ctrl+Space` then key) | Direct Chords Mode | Mouse / UI Trigger |
| :--- | :--- | :--- | :--- |
| Split Vertical | `\|` or `\` | `Alt+\` | Click `[Split]` on controls row |
| Split Horizontal | `_` or `-` | `Alt+-` |  |
| Resize Focused Pane (`5%`) | `]` / `>` / `+` and `[` / `<` | `Alt+]` / `Alt+=` and `Alt+[` |  |
| Save Workspace | `w` | `Alt+W` | Click `[Save WS]` on controls row / Sidebar `[Save]` |
| Scroll History | `Shift+PageUp` / `PageDown` / `End` | `Shift+PageUp` / `PageDown` / `End` | Mouse wheel over pane |
| New Tab | `c` or `t` | `Ctrl+Shift+T` | Click `[+]` on tabs row |
| Close Pane | `x` | `Ctrl+Shift+X` | Auto closes on clean exit (`0`) |
| Close Tab | `X` |  | Click `[x]` or middle click tab |
| Jump Tab `1..9` | `1..9` | `Alt+1..9` | Click tab label on tabs row |
| Toggle Sidebar | `s` | `Ctrl+Shift+S` | Click `[Sidebar]` / `[=Sidebar]` |
| Smart Paste | `v` | `Ctrl+Shift+V` | Terminal bracketed paste |
| Command Palette | `p` | `Ctrl+Shift+P` |  |
| Return to Launcher | `k` | `Ctrl+Shift+K` | Click `[Launcher]` on controls row |
| Quick Guide | Command Palette `guide` |  | Click `[?]` on controls row |
| Swap Harness | `h` | `Ctrl+Shift+H` |  |
| Pass Through Mode | `P` (`F12` exits) | `F12` |  |

## Tech Stack

| Layer | Technology |
| :--- | :--- |
| Language | Rust (Edition 2021) |
| Async Runtime | Tokio + Futures |
| Terminal UI | Ratatui 0.26 + Crossterm 0.27 |
| Embedded PTY | `portable-pty` 0.9 + `vt100` 0.16 |
| Self Updater | `self_update` 0.39 (rustls) |
| Clipboard & PNG | `arboard` + `image` |
| Serialization | `serde` + `toml` + `serde_json` |
| HTTP / TLS | `reqwest` (rustls) |

## Getting Started

### Prerequisites

* Rust toolchain (`rustc` and `cargo`)

### Build and Run

```powershell
.\project_details\playbooks\build_binaries.ps1 -Profile all
.\target\release\code-spog.exe
# or launch via the short binary alias:
.\target\release\spog.exe
# or open any directory directly:
spog .
```

### Verify Hygiene, Tests, and Dual Binary Parity

```powershell
cargo fmt --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-features
.\project_details\playbooks\verify_binaries.ps1 -Profile all
```

## Roadmap & Changelog

* See [roadmap.md](project_details/roadmap.md) for upcoming `code-scaffold` two way handoffs, cross harness context priming, Agent Chat Room, Boss agent orchestrator, and Telegram headless bridge plans.
* See [v0.4.0 Changelog](project_details/changelog/v0.4.0/readme.md), [v0.3.0 Changelog](project_details/changelog/v0.3.0/readme.md), [v0.2.1 Changelog](project_details/changelog/v0.2.1/readme.md), [v0.2.0 Changelog](project_details/changelog/v0.2.0/readme.md), and [v0.1.0 Changelog](project_details/changelog/v0.1.0/readme.md) for versioned release notes and captures.

## Installed Agent Skills

* `a2a`
* `a2ui`
* `braille-animations`
* `changelog-plus`
* `github`
* `mcp-generator`
* `open-design`
* `playwright`
* `privacy-policy`
* `ratatui`
* `seo-geo-aeo-auditor`
* `skeleton`
* `tasty`
* `telegram`
* `trackio`
* `tui-tools`
* `website-deploy-linux`

## License

See [LICENSE.md](./LICENSE.md) for full license terms.
