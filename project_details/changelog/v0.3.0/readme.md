# Code SPOG v0.3.0

Minor feature release introducing the `1. Setup > 2. Launcher > 3. Workspace` navigation model, express three step onboarding with auto detected project folder checkboxes, a clickable Launcher with column local keybinding bars, a two row Workspace header with an interactive sidebar workspace switcher, and Muse `--yolo` presets for Code SPOG (`code-spog` and `spog`).

![Code SPOG v0.3.0 Walkthrough](./demo.gif)

## Highlights

* **Three Stage Navigation Breadcrumb**: Added a persistent clickable `1. Setup > 2. Launcher > 3. Workspace` navigation pill across Setup, Launcher (displaying live running session count), and the Workspace top bar (`[Launcher] > [Workspace]`), letting users jump directly between configuration and running terminal panes.
* **Express Three Step Setup & Zero Config Discovery**: Consolidated first run onboarding from six screens to three (`Folders` to `Default Agent` to `Ready`) with auto detected common project folder checkboxes (`suggest_common_project_folders`) and a persistent reminder that folders can always be configured via `[Folders (F)]`. Added `ProjectGroup::CurrentDir` zero config fallback in `discover_projects` and positional `spog <DIR>` or `spog .` startup directly into Launcher.
* **Clickable Launcher & Column Local Keybind Bars**: Converted Row 1 update alerts (`[Update v...]`), Row 2 toolbar items (`[Resume (R)]`, `[+ New Project]`, `[Folders (F)]`, `[Workspaces (W)]`, `[Settings (O)]`, `[? Guide]`, `[Quit (Q)]`), scrolled project rows, Pane 1/2 inspector cards, and Next Steps buttons (`[Launch (Enter)]`, `[+ Split (L)]`, `[New WS (Ctrl+W)]`) into clickable controls, while organizing shortcuts into one line bars directly beneath the Projects and Config columns.
* **Two Row Workspace Header & Interactive Sidebar Switcher**: Separated top bar action controls (`[=Sidebar]`, `[Split]`, `[Save WS]`, `[Launcher] > [Workspace]`, `[?]`, `[Update]`) on Row 0 from the open tabs strip (`Tabs:`, `[x]`, `[+]`) on Row 1, replaced cryptic mode badges (`Menu: Ctrl+Space`, `Direct Chords`), added a first entry Workspace tip toast, and made sidebar Active Sessions and Workspaces clickable with explicit `[Save]`, `[Swap]`, and `[Add]` controls.
* **Workspace `A:Add` Rename & Active Guard Rail**: Renamed Workspace `Merge` to `Add` (`A:Add`) across the sidebar, Workspaces modal, and Quick Guide, and disabled adding unless a different saved workspace is highlighted (preventing accidental self adds or self swaps on the active workspace).
* **Muse `--yolo` Presets & Curated Backfill**: Added `YOLO` (`muse --yolo`), `Resume Last (YOLO)` (`muse resume --last --yolo`), and `--yolo` flag schema support for Muse, and updated `HarnessRegistry::merge_curated_schemas` so existing `harnesses.toml` files automatically pick up new curated presets without touching custom presets.
* **Quick Guide Clarification**: Expanded the `Multi-Project Workspaces` guide topic to explain full window captures vs single tab modular saves from Launcher and `[Enter]` Swap vs `[A]` Add behavior.

## Captured Screens

### Express Three Step Setup & Stage Breadcrumb

![Code SPOG v0.3.0 Setup](./demo_splash.png)

### Clickable Launcher & Column Local Keybinds

![Code SPOG v0.3.0 Launcher](./demo_main.png)

### Two Row Workspace Header & Actionable Sidebar

![Code SPOG v0.3.0 Workspace](./demo_final.png)

## Media Note

Captures in this folder were re-rendered on 2026-12-02 from tag `v0.3.0` with a sanitized shell environment (no operator username/hostname); UI content is otherwise unmodified from the original release.
