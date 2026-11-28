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

![Code SPOG Demo](project_details/changelog/v0.1.0/demo.gif)

## Key Features (v0.1.0)

* **First Run Onboarding**: Guided setup for parent project folders, pinned paths, installed harness detection, keymap preset, and `code-scaffold` theme carry over.
* **Launch Cockpit**: Fuzzy project discovery grouped by Pinned, Recent, and Parent Folders, paired with an inspector displaying git branch status, `.skills/.lockfile.json` badge, Layout Recipes (`Solo`, `Twin Agents`, `Agent + Utility`), Harness selection, and Argument Presets.
* **Hybrid Directory Picker & Missing Path Flagging**: Interactive folder browser paired with a free form copy/paste path bar (terminal bracketed paste and `Ctrl+V`), quote stripping, `~` expansion, nearest existing ancestor snapping, inline creation, and `[MISSING]` flagging across Cockpit, Settings, and resumed sessions.
* **Embedded ConPTY / PTY Multiplexer**: Live terminal sessions backed by `portable-pty` and `vt100`, with automatic Windows ConPTY `ESC[6n` / `ESC[c` responses, multi tab workspaces, vertical and horizontal splits, clickable `[x]` and middle click tab closing, clean exit auto close, and a detached session pool.
* **Unified Sessions & Workspaces Sidebar**: Open by default for first run discoverability and persisted across restarts in `config.toml`, listing all active or parked sessions alongside `Last Session` and named workspaces with load, merge, park, and kill actions.
* **Atomic Persistence**: Crash and reboot safe atomic writes (`last_session.toml`, `config.toml`, `harnesses.toml`, and `workspaces/*.toml`).
* **Smart Clipboard & Media Extraction**: Extracts clipboard image bitmaps into timestamped PNGs (or forwards copied file paths) formatted with each harness's `paste_template`, with configurable Global Scratch vs Project Local `.spog_clips/` storage and TTL cleanup.
* **Greenfield `Ctrl+N` Handoff**: Creates new project directories and integrates directly with `code-scaffold` (including optional automatic binary download) before handing off cleanly to your chosen coding harness.
* **Standalone + Cohesive Theme Engine**: Ships all 27 `code-scaffold` RGB themes plus derived multiplexer tokens, and automatically carries over your active `code-scaffold` theme and custom palettes when installed.

![Code SPOG Onboarding](project_details/changelog/v0.1.0/demo_splash.png)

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
| Muse | `muse` | `"{path}"` | Default, Resume Last, High Effort, Max Effort |
| Gemini CLI | `gemini` | `@{path}` | Default, Resume Last, Plan Mode, Auto Edit, YOLO |
| Claude Code | `claude` | `@{path}` | Default, Resume Last, Plan Mode |
| OpenAI Codex | `codex` | `@{path}` | Default, Resume Last |
| Native Shells | `pwsh`, `cmd`, `bash` | `"{path}"` | Default |

## Quick Keybindings & Mouse Controls

| Action | Prefix Mode (`Ctrl+Space` then key) | Direct Chords Mode | Mouse / UI Trigger |
| :--- | :--- | :--- | :--- |
| Split Vertical | `\|` or `\` | `Alt+\` |  |
| Split Horizontal | `_` or `-` | `Alt+-` |  |
| New Tab | `c` or `t` | `Ctrl+Shift+T` | Click `[+]` on top bar |
| Close Pane | `x` | `Ctrl+Shift+X` | Auto closes on clean exit (`0`) |
| Close Tab | `X` | `Alt+W` | Click `[x]` or middle click tab |
| Jump Tab `1..9` | `1..9` | `Alt+1..9` | Click tab label |
| Toggle Sidebar | `s` | `Ctrl+Shift+S` | Click `[Sidebar]` / `[=Sidebar]` |
| Smart Paste | `v` | `Ctrl+Shift+V` | Terminal bracketed paste |
| Command Palette | `p` | `Ctrl+Shift+P` |  |
| Launch Cockpit | `k` | `Ctrl+Shift+K` | Click `[Cockpit]` on top bar |
| Swap Harness | `h` | `Ctrl+Shift+H` |  |
| Pass Through Mode | `P` (`F12` exits) | `F12` |  |

## Tech Stack

| Layer | Technology |
| :--- | :--- |
| Language | Rust (Edition 2021) |
| Async Runtime | Tokio + Futures |
| Terminal UI | Ratatui 0.26 + Crossterm 0.27 |
| Embedded PTY | `portable-pty` 0.9 + `vt100` 0.15 |
| Clipboard & PNG | `arboard` + `image` |
| Serialization | `serde` + `toml` + `serde_json` |
| HTTP / TLS | `reqwest` (rustls) |

## Getting Started

### Prerequisites

* Rust toolchain (`rustc` and `cargo`)

### Build and Run

```powershell
cargo build --release
.\target\release\code-spog.exe
# or launch via the short binary alias:
.\target\release\spog.exe
```

### Verify Hygiene, Tests, and Dual Binary Parity

```powershell
cargo fmt --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-features
.\project_details\playbooks\verify_binaries.ps1 -Profile release
```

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
