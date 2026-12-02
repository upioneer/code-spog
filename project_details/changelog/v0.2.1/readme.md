# Code SPOG v0.2.1

Patch release fixing per project Cockpit configuration isolation, default fallback resolution, and Node 24 native GitHub release publishing for Code SPOG (`code-spog` and `spog`).

![Code SPOG v0.2.1 Walkthrough](./demo.gif)

## Highlights

* **Per Project Cockpit Configuration Isolation**: Extended per project persistence in `config.toml` to store full Cockpit launch parameters (`recipe`, `split_ratio`, `split_direction`, Pane 1 harness, preset, and arguments, plus Pane 2 working directory, harness, preset, and arguments) so split layouts configured on one repository never bleed across unrelated project directories while scrolling.
* **Clean Single Pane Default & Five Tier Harness Fallback**: Unconfigured project directories now reset cleanly to `Solo (100%)` single pane and resolve harnesses through a five tier waterfall: installed binary gate, per project saved memory, onboarding `default_harness`, programmatically detected most recently used CLI (`last_used_harness` or local CLI timestamp metadata), and alphabetical sorting across installed harnesses.
* **Node 24 Native Release Workflow**: Upgraded `softprops/action-gh-release` from `@v2` to `@v3` in `.github/workflows/release.yml` to eliminate the remaining Node.js 20 deprecation warning on release creation.
* **Regression Coverage**: Added `test_mru_detection_and_alphabetical_fallback` and `integration_per_project_cockpit_config_isolation_and_fallback_waterfall`.

## Captured Screens

### Onboarding Wizard & Gradient Hero

![Code SPOG v0.2.1 Onboarding](./demo_splash.png)

### Launch Cockpit & Compartmentalized Split Inspector

![Code SPOG v0.2.1 Launch Cockpit](./demo_main.png)

### Active Split Workspace, Save WS Trigger & Sidebar

![Code SPOG v0.2.1 Active Workspace](./demo_final.png)

## Media Note

Captures in this folder were re-rendered on 2026-12-02 from tag `v0.2.1` with a sanitized shell environment (no operator username/hostname); UI content is otherwise unmodified from the original release.
