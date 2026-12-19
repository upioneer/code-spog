# Code SPOG

[![GitHub release](https://img.shields.io/github/v/release/upioneer/code-spog?style=flat-square)](https://github.com/upioneer/code-spog/releases)
[![Platforms](https://img.shields.io/badge/Platforms-Win_x64%2FARM64_%7C_macOS_ARM64_%7C_Linux_x86%2FARM64-0C2DF3?style=flat-square)](https://github.com/upioneer/code-spog/actions)
[![License](https://img.shields.io/github/license/upioneer/code-spog?style=flat-square)](./LICENSE.md)
[![GitHub last commit](https://img.shields.io/github/last-commit/upioneer/code-spog?style=flat-square)](https://github.com/upioneer/code-spog/commits/main)
[![GitHub issues](https://img.shields.io/github/issues/upioneer/code-spog?style=flat-square)](https://github.com/upioneer/code-spog/issues)
[![GitHub stars](https://img.shields.io/github/stars/upioneer/code-spog?style=social)](https://github.com/upioneer/code-spog/stargazers)

**The Single Pane of Glass for CLI Coding Agents.**

Stop juggling terminals. SPOG runs all your coding agents side by side in one fast terminal workspace — and your agents survive everything: workspace swaps, reboots, Monday mornings.

![Code SPOG Demo](project_details/changelog/v0.5.0/demo.gif)

## Why SPOG?

* **Your agents never die on a tab switch.** Swap workspaces and every harness keeps running in the background; swap back to the exact live session with scrollback intact. No reloads, no murdered agent runs.
* **One screen for the whole fleet.** Split panes, tabs, and named multi-project workspaces pair repos together (app + API, native + web) with per-project layouts the app remembers.
* **Zero to coding in a minute.** A three-step setup auto-detects your project folders, and `spog .` jumps straight into any directory with zero config.
* **Click anything, or don't touch the mouse.** Every button, row, tab, and pane control is clickable — and every action also has keys, with Ctrl+Space as the one menu to remember.
* **Built for agents, down to the keystrokes.** Word-jump and newline shortcuts reach your agent untouched, links are Ctrl+Clickable, pasted images arrive in each harness's own format, and updates install in place.

## Features

* **Unified navigation header**: consistent rounded header across Setup, Launcher, and Workspace with standardized `Label (Key)` buttons (including `Sidebar (S)`).
* **Live workspaces & unsaved tracking**: named layouts capture tabs, splits, and parked sessions; switching never kills anything, and Row 0 highlights `Current Unsaved Session [*]` only when unsaved mutations exist.
* **Actionable Active Sessions**: sidebar status badges (`[*]`, `[OPEN]`, `[BG:<ws>]`, `[PARK]`, `[EXIT]`) with clickable and keyboard controls (`Park`, `Open`, `Restart`, `Kill`, `Clean`, and `V` to dock into a vertical split).
* **Working directory scoped resume**: `agy` (`--continue`) and `gemini` (`--resume latest`) presets resolve strictly to the active folder or start clean in new directories, with isolated Pane 2 presets across distinct folders.
* **Split panes & tabs** — vertical/horizontal splits from 20/80 to 80/20, per-project split memory, scrollbars with click-drag history scrub.
* **Workspace wizard (`Ctrl+W`)** — declare 1–4 panes with exact ratios, working directory, and harness each, then save, launch, or both.
* **Clickable Launcher** — fuzzy project search, harness/preset cards per pane, layout recipes, resume-last-session, and one-click splits.
* **Argument builder & curated presets** — point-and-click flags per harness with your own saved presets (Muse `--yolo` included).
* **Working-directory manager** — parent folders, pinned WDs, and recents with missing-folder repair, all without re-running setup.
* **Self-updating dual binaries** — `code-spog` and `spog` stay byte-identical and update in place from GitHub releases.
* **27 themes + code-scaffold sync** — one theme across both apps when you run them together.

![Code SPOG Onboarding](project_details/changelog/v0.5.0/demo_splash.png)

## Supported Agents

Muse · Antigravity · Claude Code · Gemini CLI · OpenAI Codex · OpenCode · `pwsh` / `cmd` / `bash` — each with curated presets. Full table: [docs/harnesses.md](docs/harnesses.md).

## Install

1. Download the zip/tarball for your platform from [GitHub Releases](https://github.com/upioneer/code-spog/releases) and unzip it anywhere.
2. Add that folder to your `PATH` (or let the app do it from Settings).
3. Run `spog` — or `spog .` inside any project to start there.

Updates install themselves: `spog --update`. Prefer building? See [docs/development.md](docs/development.md).

## Quickstart

1. **Setup** — pick project folders, a default agent, done.
2. **Launcher** — choose a project, a layout recipe, and press `Enter`.
3. **Workspace** — `Ctrl+Space` shows every action; `?` opens the in-app guide.

Full key map: [docs/keybindings.md](docs/keybindings.md).

## Roadmap & Changelog

* See [roadmap.md](project_details/roadmap.md) for upcoming `code-scaffold` two way handoffs, cross harness context priming, Agent Chat Room, Boss agent orchestrator, and Telegram headless bridge plans.
* See [v0.5.0 Changelog](project_details/changelog/v0.5.0/readme.md), [v0.4.0 Changelog](project_details/changelog/v0.4.0/readme.md), [v0.3.0 Changelog](project_details/changelog/v0.3.0/readme.md), [v0.2.1 Changelog](project_details/changelog/v0.2.1/readme.md), [v0.2.0 Changelog](project_details/changelog/v0.2.0/readme.md), and [v0.1.0 Changelog](project_details/changelog/v0.1.0/readme.md) for versioned release notes and captures.

## License

See [LICENSE.md](./LICENSE.md) for full license terms.
