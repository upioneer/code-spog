# Code SPOG

[![CI & Release](https://img.shields.io/github/actions/workflow/status/upioneer/code-spog/release.yml?branch=main&style=flat-square)](https://github.com/upioneer/code-spog/actions/workflows/release.yml)
[![Release](https://img.shields.io/github/v/release/upioneer/code-spog?style=flat-square)](https://github.com/upioneer/code-spog/releases)
[![License](https://img.shields.io/github/license/upioneer/code-spog?style=flat-square)](./LICENSE.md)
[![Rust 2021](https://img.shields.io/badge/Rust-2021-orange?style=flat-square&logo=rust)](https://www.rust-lang.org/)
[![Repo Size](https://img.shields.io/github/repo-size/upioneer/code-spog?style=flat-square)](https://github.com/upioneer/code-spog)

The Single Pane of Glass for CLI Coding Agents.

## Overview

Code SPOG (`code-spog` / `spog`) is a Windows first (ConPTY), cross platform native Rust terminal multiplexer built specifically for CLI agentic coding workflows (`opencode`, `agy`, `muse`, `gemini`, `claude`, `codex`, and native shells). It eliminates multi terminal setup friction and reboot recovery pain while maintaining visual and lockfile synergy with `code-scaffold`.

## Key Features (v0.1.0)

* **First Run Onboarding**: Guided setup for parent project folders, pinned paths, installed harness detection, keymap preset, and theme carry over.
* **Launch Cockpit**: Fuzzy project discovery grouped by Pinned, Recent, and Parent Folders, paired with an inspector displaying git branch status, `.skills/.lockfile.json` badge, Layout Recipes (`Solo`, `Twin Agents`, `Agent + Utility`), Harness selection, and Argument Presets.
* **Embedded ConPTY / PTY Multiplexer**: Live terminal sessions backed by `portable-pty` and `vt100`, supporting multi tab workspaces, vertical and horizontal splits, and a detached session pool for parking and restoring sessions.
* **Unified Sessions & Workspaces Sidebar**: Toggleable control plane listing all active or parked sessions alongside `Last Session` and named workspaces with load, merge, park, and kill actions.
* **Atomic Persistence**: Crash and reboot safe atomic writes (`last_session.toml`, `config.toml`, `harnesses.toml`, and `workspaces/*.toml`).
* **Smart Clipboard & Media Extraction**: Extracts clipboard image bitmaps into timestamped PNGs (or forwards copied file paths) formatted with each harness's `paste_template`, with configurable Global Scratch vs Project Local `.spog_clips/` storage and TTL cleanup.
* **Greenfield `Ctrl+N` Handoff**: Creates new project directories and integrates directly with `code-scaffold` (including optional automatic binary download) before handing off cleanly to your chosen coding harness.
* **Standalone + Cohesive Theme Engine**: Ships all 27 `code-scaffold` RGB themes plus derived multiplexer tokens, and automatically carries over your active `code-scaffold` theme and custom palettes when installed.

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
cargo build
.\target\debug\code-spog.exe
# or launch via the short binary alias:
.\target\debug\spog.exe
```

### Verify Hygiene and Tests

```powershell
cargo fmt --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-features
```

## Installed Agent Skills

* `a2a`
* `a2ui`
* `braille-animations`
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
