# AGENTS.md — twig

`twig` is a thin, high-discipline coding-agent harness written in Rust.
**magpie provides the models; twig provides the loop, tools, policy, verifier, TUI, Web Cockpit, and tamper-evident record.**

## 7-Layer Downward Architecture (Enforced by `tests/architecture.rs`)

1. **L1 - Foundation** (`src/config.rs`, `src/record.rs`, `src/control.rs`) — `HarnessConfig` (`harness.json` tunable surface + XDG paths + `IGNORED_DIRS`), lazy BLAKE3 hash-chained `.jsonl` `Record` (`verify_chain` / `verify_rows`) + kernel `flock` `Lease`, and `Control` cancellation/approval gate.
2. **L2 - Execution & Sandbox** (`src/exec/`) — Bounded Unix-socket shell runner with process-group reaping (`run_process_cancellable`) and Linux `bwrap` namespace isolation (`bwrap_userns_usable`).
3. **L3 - Model & CLI Bridges** (`src/llm/`) — OpenAI-compatible SSE client (`Provider`), typed `ConfigOp`, role routing (`roles.json`), and canonical external CLI runner bridge (`llm::cli` for `cli:codex`/`claude`/`agy`/`gemini`).
4. **L4 - Differential Verifier** (`src/verify.rs`) — Oracle journal equivalence verifier (`gate`).
5. **L5 - Session & Agent Runtime** (`src/runtime/`):
   - `mod.rs` & `rpc.rs` — `Daemon` JSON-RPC dispatcher + stdio framing (`serve_stdio_loop`), frozen system prompt + tail `<system-reminder>` injection.
   - `session.rs`, `git_ops.rs`, `schema.rs` — Canonical `SessionSnapshot` ledger recovery/scanner/search/archive, `paused` vs crash-interrupted approval distinction, `GIT_INDEX_FILE` snapshots, confined Git patch application, causal exec cache, JSON Schema validator, and recursive `session wait`.
   - `turn.rs`, `policy.rs`, `guard.rs`, `context.rs` — Multi-tool turn loop + parallel `Tier::Auto` and `subagent` batching, POSIX heredoc-aware 3-tier shell policy, progress/stall guard, and 2-stage context compaction.
   - `tools/` (`mod.rs`, `fs.rs`, `code_intel.rs`, `inspect.rs`, `lsp.rs`, `dap.rs`, `artifact.rs`, `memory.rs`, `orchestrate.rs`, `web_io.rs`) — Worktree-confined tools (`outline` symbols/xrefs/deps/LSP, `dap` stdlib debugger, `read`, Read-Before-Edit `edit`/`write`/`apply_patch`, `grep`, `glob`, `bash`, `task`, `subagent`, `bot`, `artifact`, `memory`, `web_fetch`/`web_search`, `ask_user`, `skill`, `mcp`, `todo`, `papercut`).
   - `guidance.rs`, `blackboard.rs`, `subagent.rs`, `bot.rs`, `workflows.rs`, `tasks.rs`, `mcp.rs` — Playbooks & 3-tier `SkillStore`, RCI role-card & peer swarm blackboard, `SubagentConfig::for_repo` & `SubagentPool`, Specialist Bots (`SOUL.md` + `MEMORY.md`), `/review` + `/walkthrough` + `/dual-plan` workflows, async tasks, and MCP stdio registry.
6. **L6 - Evaluation & Automation** (`src/eval/`, `src/automation/`) — Eval suite, ablation checks, RCI session harvest/distillation, and unattended GitHub issue/PR automation.
7. **L7 - Interfaces** (`src/tui/`, `src/web/`, `src/acp.rs`, `src/cli.rs`, `src/main.rs`) — Borderless warm-terracotta Ratatui TUI (`theme.rs` leaf SSOT, Clean-room `composer/` engine with atomic pills & coalescing undo), zero-build 3-pane Web Cockpit (`control.rs` OpenRPC/CAS/SSE, `pty.rs` `openpty`, `notify.rs` push, `relay.rs` Noise_NK E2EE, `bots.rs`, `hub.rs`, `workspace.rs`), ACP stdio server, headless CLI handlers, and thin `main.rs` dispatcher.

## TUI & Engineering Invariants

- **Single Source of Truth**: Every `Color::Rgb` token, `horizontal_pad`, and cell-width-safe `clip_width` lives exclusively in leaf `src/tui/theme.rs` (zero `super::*` imports, zero 4-sided box borders).
- **Deep Modules**: Every `src/**/*.rs` file stays `<= 1,650` lines (`tests/architecture.rs`) and hides more complexity than it exports.

## Quality Gates (Run Before Every Commit)

1. `cargo clippy --locked --all-targets -- -D warnings` (0 warnings).
2. `cargo run --quiet -- selfcheck` (`all checks passed`).
3. `cargo test --locked --no-fail-fast` (includes `tests/architecture.rs` and Linux `bwrap` isolation suites).
4. `for f in src/web/js/*.js; do node --check "$f"; done` (modular Web Cockpit syntax gate).
5. Release install: `cargo build --release --locked && install -Dm755 target/release/twig ~/.local/bin/twig`.
