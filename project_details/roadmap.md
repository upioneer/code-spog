# Code SPOG Product Roadmap

Planned enhancements beyond `v0.2.0` aligned through architectural discussions and user feedback.

## v0.3.0: Cross Harness Context Handoffs and Two Way `code-scaffold` Integration

* **Cross Harness Session Discovery & Opt In Context Priming**: Inspect per harness local conversation and cache directories cleanly (`opencode`, `agy`, `muse`, `gemini`, `claude`, `codex`) and offer opt in, token conscious summary handoffs when swapping harnesses inside Settings or panes.
* **Versioned `handoff/v1` Contract with `code-scaffold`**:
  * Runtime capability handshake exported via `--version-json` (`handoff_protocol: 1`) so both tools detect compatibility cleanly while staying standalone.
  * Backward compatible embedded request and response envelope over environment variables (`CODE_SPOG_HANDOFF_REQ`, `CODE_SPOG_HANDOFF_RES`, `CODE_SPOG_EMBEDDED=1`) distinguishing clean completion from cancellation and returning `project_dir`, installed skills, and recommended harness or layout.
  * Reverse standalone handoff (`spog --handoff <path>`) allowing `code-scaffold` users to launch or attach newly scaffolded repositories directly into Code SPOG tabs.
  * Two way theme sync and direct Cockpit or Workspace triggers to add, update, or inspect skills and rules in existing projects.

## v0.4.0 / v0.5.0: Agent Chat Room, Agent Boss Orchestrator, and Telegram Group Bridge

* **Local Agent Chat Room & MCP Room Bus**: Shared workspace message room giving active coding agents explicit entity identity and message attribution so agents can coordinate across panes and repositories.
* **Deterministic Token, Rate & Loop Guardrails**: Per agent mute or removal controls, automatic turn and rate circuit breakers, per room token or cost ceilings, and an instant emergency stop (`E STOP`) switch.
* **Agent Boss Companion (Watchdog and On Demand Orchestrator)**: Zero token deterministic background watchdog paired with an on demand orchestrator surfacing repository vulnerabilities, goal progress, stale branches or projects, and blocked items needing human attention.
* **Direct Telegram Group Chat Bridge**: Give participating agents direct access to a shared Telegram group chat through the local safety bus and `E STOP` controller so every participant sees shared messages cleanly without maintaining fragmented per agent bots.
