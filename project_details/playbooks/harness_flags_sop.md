# Standard Operating Procedure: Harness Flag & Preset Validation

This SOP defines how Code SPOG discovers, verifies, and updates CLI flags and argument presets for supported coding harnesses (`opencode`, `agy`, `muse`, `gemini`, `claude`, `codex`, and shells).

## 1. Purpose

CLI coding agents evolve rapidly. Flag names for session resumption, approval modes, reasoning effort, and paste templates must be periodically validated against live installed binaries rather than assumed from memory.

## 2. Cadence & Triggers

Run this validation procedure whenever:
* A local CLI harness is updated via `npm`, `winget`, `cargo`, or its built in self updater.
* A new coding agent is added to `curated_harnesses()` in `src/harness.rs`.
* Preparing a minor or major Code SPOG release.

## 3. Execution Procedure

1. Run the automated probe playbook from the project root:

```powershell
pwsh -NoLogo -NoProfile -File .\project_details\playbooks\probe_harnesses.ps1
```

2. Compare the printed `--help` flags against `curated_harnesses()` in `src/harness.rs` and the user config `harnesses.toml`.
3. Verify each harness's four baseline properties:
* **Shim Resolution**: Confirm whether Windows resolves `.exe`, `.cmd`, `.bat`, or `.ps1` so `resolve_executable()` executes cleanly through ConPTY.
* **Resume Flag**: Confirm the flag or subcommand used by the `Resume Last` preset.
* **Approval / Plan Flags**: Confirm `--mode`, `--approval-mode`, `--auto`, or `--yolo` equivalents.
* **Paste Syntax**: Confirm whether the agent expects `@path` or quoted `"path"` file references in `paste_template`.

## 4. Verified Baseline Matrix (2026)

| Harness | Windows Binary Type | Resume Last | Plan / Approval Flags | Paste Template |
| :--- | :--- | :--- | :--- | :--- |
| `opencode` | `.cmd` / `.ps1` npm shim | `--continue` | `--auto`, `--mini` | `@{path}` |
| `agy` | Native `.exe` | `--continue` | `--mode plan`, `--mode auto`, `--dangerously-skip-permissions` | `@{path}` |
| `muse` | `.cmd` / `.ps1` shim | `resume --last` | `--reasoning-effort high`, `--reasoning-effort max` | `"{path}"` |
| `gemini` | `.cmd` / `.ps1` npm shim | `--resume latest` | `--approval-mode plan`, `--approval-mode auto_edit`, `--yolo` | `@{path}` |
| `claude` | Native / npm shim | `--continue` | `--permission-mode plan` | `@{path}` |
| `codex` | Native / npm shim | `resume --last` | Configurable in `harnesses.toml` | `@{path}` |

## 5. Updating Code & Tests

1. Update `curated_harnesses()` in `src/harness.rs` with any changed flags.
2. Run `cargo test --all-features` and `cargo clippy --all-targets --all-features -- -D warnings` to verify zero regressions.
3. Document any flag changes in the next version walkthrough under `project_details/changelog/`.
