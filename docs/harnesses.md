# Supported Coding Harnesses

Each harness ships curated presets plus an argument builder (`[A]`) for flags, key-value options, and extra args. Custom presets persist in `harnesses.toml`, and new curated presets backfill automatically without touching yours.

| Harness | ID | Paste Template | Curated Presets |
| :--- | :--- | :--- | :--- |
| OpenCode | `opencode` | `@{path}` | Default, Resume Last, Auto Approve, Mini Mode |
| Antigravity | `agy` | `@{path}` | Default, Resume Last, Plan Mode, Auto Mode, Skip Permissions |
| Muse | `muse` | `"{path}"` | Default, YOLO, Resume Last, Resume Last (YOLO), High Effort, Max Effort |
| Gemini CLI | `gemini` | `@{path}` | Default, Resume Last, Plan Mode, Auto Edit, YOLO |
| Claude Code | `claude` | `@{path}` | Default, Resume Last, Plan Mode |
| OpenAI Codex | `codex` | `@{path}` | Default, Resume Last |
| Native Shells | `pwsh`, `cmd`, `bash` | `"{path}"` | Default |

## Harness Resolution

When a project has no saved preference, SPOG resolves its harness through a five-tier waterfall: installed-binary gate, per-project saved memory, onboarding default, most-recently-used detection, then alphabetical across installed harnesses. Per-project choices (recipe, split ratio/direction, per-pane harness/preset/args) persist in `config.toml` and never bleed across directories.
