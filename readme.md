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

![Code SPOG Demo](project_details/changelog/v0.2.1/demo.gif)

## Key Features (v0.2.1)

* **Per Project Launch Isolation & Five Tier Fallback**: Each project directory remembers its own split layout (`Solo`, `Twin Agents`, `Agent + Utility`), ratio, orientation, and per pane harness settings without carrying splits across unrelated folders, while unconfigured repos default to `Solo (100%)` using onboarding `default_harness`, programmatically detected most recently used CLI, or alphabetical installed fallback.

* **Six Step Onboarding & Interactive Quick Guide (`[?]`)**: Guided first run wizard with CLI PATH setup (`[P]`), theme RGB gradient hero logo, parent folders, pinned paths, default harness selection, keymap and theme preview, and a trackable `[ ]` / `[x]` Quick Guide reference reopenable anytime from Cockpit or Settings.
* **Launch Cockpit & Compartmentalized Split Inspector**: Fuzzy project discovery grouped by Pinned, capped Recent (`5` by default, configurable `0` to `20`), and full path Parent Folder sections, paired with bordered cards for Split Layout (`20/80` to `80/20` in `5` percent steps, Vertical or Horizontal via `[V]`), active pane click or `[Tab]` editing, `.skills/.lockfile.json` badges, and Next Steps guidance.
* **Four Step Create Workspace Wizard (`Ctrl+W`)**: Create and save `1` to `4` pane multi project workspaces directly from Cockpit using templates (`Solo`, `Split Vertical`, `Split Horizontal`, `Three Pane Main Left`, `Four Pane Grid`) with per pane directories, harnesses, presets, extra CLI args, and clickable pane tabs.
* **Interactive Argument Builder (`[A]`) & Custom Presets**: Toggle curated flags, key value flags, and extra arguments per harness and persist custom presets in `harnesses.toml`.
* **Low Friction Working Directories Manager (`[F]`) & `[B]` Picker**: Three tab manager (`Parent Folders`, `Pinned WDs`, `Recent WDs`), free form paste bar (`Ctrl+V`), `spog <DIR>` positional launch, inline creation, `[MISSING]` repair or relink, `[D]` / `Delete` removal, and `Ctrl+X` clear all recents.
* **Embedded ConPTY / PTY Multiplexer & Scrollback**: Live terminal sessions backed by `portable-pty` and `vt100` `0.16`, deterministic split geometry, live pane resizing (`]` / `[`), mouse wheel and `Shift+PageUp` / `Shift+PageDown` / `Shift+End` scrollback with `[SCROLL +N]` indicator, clickable `[x]` and middle click tab closing, `[Save WS]` top bar button, and clean exit auto close.
* **Unified Sessions & Workspaces Sidebar**: Open by default and persisted across restarts in `config.toml`, listing active or parked sessions alongside `Last Session` and named workspaces with load, merge, save (`S`), park, and kill actions.
* **In Place OTA Self Updater (`--update` / `[U]`) & Dual Binary Parity**: GitHub release checks (`--check`, `--dry-run`), interactive self update progress modal, and atomic sibling `code-spog` / `spog` synchronization.
* **Smart Clipboard, Greenfield `Ctrl+N` & Cohesive Theme Engine**: PNG bitmap extraction with `paste_template` formatting and TTL cleanup, `code-scaffold` greenfield launch handoff, and all `27` built in RGB themes plus `code-scaffold` theme sync.

![Code SPOG Onboarding](project_details/changelog/v0.2.1/demo_splash.png)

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
| Resize Focused Pane (`5%`) | `]` / `>` / `+` and `[` / `<` | `Alt+]` / `Alt+=` and `Alt+[` |  |
| Save Workspace | `w` | `Alt+W` | Click `[Save WS]` on top bar / Sidebar `S` |
| Scroll History | `Shift+PageUp` / `PageDown` / `End` | `Shift+PageUp` / `PageDown` / `End` | Mouse wheel over pane |
| New Tab | `c` or `t` | `Ctrl+Shift+T` | Click `[+]` on top bar |
| Close Pane | `x` | `Ctrl+Shift+X` | Auto closes on clean exit (`0`) |
| Close Tab | `X` |  | Click `[x]` or middle click tab |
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

* See [roadmap.md](project_details/roadmap.md) for upcoming `v0.3.0` (`code-scaffold` two way handoffs and cross harness context priming) and `v0.4.0` / `v0.5.0` (Agent Chat Room, Agent Boss orchestrator, safety guardrails, and Telegram group bridge).
* See [v0.2.1 Changelog](project_details/changelog/v0.2.1/readme.md), [v0.2.0 Changelog](project_details/changelog/v0.2.0/readme.md), and [v0.1.0 Changelog](project_details/changelog/v0.1.0/readme.md) for versioned release notes and captures.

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
