---
name: twig
description: >
  Complete version-matched reference for the twig coding-agent harness: CLI
  subcommands, ACP editor protocol, headless exec & causal cache, session tree
  orchestration, OpenRPC control plane, Specialist Bots, stdlib DAP debugger,
  repo-defined subagents & DAG patch propagation, external CLI bridges
  (codex/agy/claude/gemini), verify oracle replay, RCI, hooks, and Web Cockpit.
---

# twig Reference Guide

`twig` is a single-binary Rust coding-agent harness with tamper-evident BLAKE3
session ledgers, explicit OS isolation visibility (`SANDBOX` / `WORKTREE` / `HOST`),
isolated Git worktree subagents, native ACP editor integration, pure-stdlib DAP
debugger, Specialist Bots, OpenRPC multi-client control plane, clean-room
differential verification, Recursive Collective Intelligence (RCI), Ratatui TUI,
and zero-build 3-pane Web & Mobile Cockpit.

## 0. When to Use Which Capability (Decision Guide)

- **Interactive terminal coding**: `twig chat [repo]` (slash commands, `@file#L10-50`, `/pin`, `$skill`, `!shell`, `#memory`, atomic paste pills, coalescing `Ctrl+Z`/`Ctrl+Y` undo).
- **Browser & mobile visual cockpit**: `twig web --port 3426` (resizable adaptive sidebar, `openpty` Web PTY `/pty`, Specialist Bots `@bot`, Powertools 3-ring telemetry, diff review, inline HTML/SVG/Mermaid/KaTeX visuals, Noise_NK `--relay`, `ntfy.sh`/`Bark` push, `?selection=` IDE deep-link).
- **IDE native agent integration (Zed / JetBrains / Neovim)**: `twig acp [--repo DIR]` (JSON-RPC 2.0 NDJSON stdio, live `session/cancel`, full `session/load` replay, persisted `plan` mode, `_meta.verification`).
- **One-shot scripted / CI / eval task**: `twig exec --repo DIR [--context-file FILE[:L1-L2]] [--auto-approve|-y] [--cache] [--output-schema SCHEMA] [--check "CMD"] --json "<prompt>"`.
- **Multi-turn headless delegation**: `twig session spawn` -> `twig session send <SID>` -> `twig session wait <SID> --recursive` -> `twig session diff <SID>` -> `twig session apply <SID>`.
- **Live browser/mobile control plane & state sync**: `twig api <list|schema|describe|call>`, `twig client <ls|inspect|call>`, `twig events [--session SID] [--since SEQ]`.
- **Long-lived repository stewardship**: `twig bot <create|chat|ask|takeover|memory|item|import-orca>` (or `@bot` in `twig web`).
- **Parallel isolated exploration / coding**: `subagent(...)` inside a session (or `twig subagent`), using `slice` for disjoint read-only scopes, `role="<agent-name>"` for `.twig/agents/<name>.md` specialists, and `depends_on` for DAG upstream patch propagation.
- **High-stakes ports / legacy rewrites**: `twig verify record` + `twig verify` (64-bit-exact black-box differential oracle gate).

## 1. CLI Subcommands

```text
twig chat [repo] [sid] [--plain]               # Interactive borderless TUI
twig web [--port 3426] [--bind 127.0.0.1]      # 3-pane browser & mobile cockpit
  [--repo DIR] [--token TOK] [--relay ws://URL] [--notify-webhook URL] [--notify-include-body]
twig api <list|schema|describe|call>           # Self-describing OpenRPC control plane (sessions.*, clients.*, doc.*)
twig client <ls|inspect|call>                  # Inspect or drive connected web/mobile clients (opt-in Remote Control)
twig events [--session SID] [--since SEQ]      # Stream live NDJSON SSE events with Last-Event-ID ring replay
twig acp [--repo DIR]                          # Agent Client Protocol (ACP) stdio server for Zed/JetBrains/Neovim
twig exec [flags] "<prompt>"                   # Headless single-shot turn (exit 0=final, 2=approval, 1=err)
  --repo/-C DIR   --role <code|plan|advisor|reviewer|scout|custom-agent>
  --model/-m ID   --fallback-model M1,M2   --effort <off|low|medium|high|xhigh>
  --max-budget-usd USD   --context-file/-f <PATH[:L1-L2]> (repeatable)
  --resume/-r SID --read-only / --plan / --no-tools   --auto-approve / --yes / -y
  --cache         # BLAKE3 causal cache over (git tree OID, role, model, effort, mode, schema, prompt)
  --output-schema <JSON_OR_PATH>   --check "CMD"
  --json          # Final JSON: {sid, done, reason, cached, text, verified, verification, diff_stat, usage, schema_valid, schema_errors}
  --events        # Stream live JSONL events + final exec.completed event

twig session <subcommand>                      # Multi-session lifecycle & orchestration
  list [--all] [--repo DIR] [--json]           # List sessions ([wait] [run] [diff] [ok])
  search <QUERY> [--all] [--json]              # Keyword search across session & subagent transcripts
  show <SID>                                   # Print formatted transcript (also read(path="session:<sid>"))
  spawn [exec_flags...] "<prompt>"             # Start a new headless session (--json)
  send <SID> "<prompt>"                        # Send follow-up turn to an existing session
  wait <SID> [--recursive|-r] [--timeout S] [--json] # Wait until session (+ child tree) settles (0=ok, 2=approval, 1=timeout)
  diff <SID>                                   # Print saved subagent patch or uncommitted worktree diff
  apply <SID> [--repo DIR]                     # Confined git apply of a subagent/session patch
  archive <SID>                                # Move <SID>.jsonl into sessions/archive/
  gc                                           # Prune 0-byte sessions & clean subagent worktrees

twig bot <subcommand>                          # Long-lived Specialist Bots (~/.config/twig/bots/<name>/)
  list [--json] | create <name> [--purpose "..."] [--template steward|pr-review|release|research] [--model M] [--repo DIR]...
  show <name> [--json] | chat <name> [--new] [--plain] | ask <name> "<prompt>" [--json|--events] | new-chat <name>
  takeover <bot> <repo> [--goal "..."] | release <bot> <label_or_path>
  memory <bot> <list|add|forget> [text] | item <bot> <list|add|done> ... | import-orca <name_or_dir> [--name N]

twig verify [record] ...                       # Clean-room 64-bit-exact black-box differential gate
  twig verify record <journal.jsonl> <oracle_bin> [args...] [--raw] [--inputs seeds.jsonl] [--stdin TXT] [--arg-case "FLAGS"]
  twig verify <journal.jsonl> <candidate_bin> [args...] [--raw] [--ignore k1,k2] [--min-cases N] [--min-branch 0..1 --branch-coverage 0..1] [--json]

twig subagent [repo] <role> "<task>"           # Run an isolated role subagent (scout/advisor/reviewer/code/test)
twig review [repo] <diff_file> [evidence]      # Fresh read-only two-tier diff review ({approved, blockers, suggestions})
twig skill <list|enable|disable|add|doctor>    # 3-tier skills (.twig/skills > global > zero-token cold vault)
twig update [--check] [--force] [--version V]  # Self-update binary from SEMANTICx/twig-dist with SHA-256 verification
twig doctor [--selfcheck | --record <f.jsonl>] # Environment diagnostics, offline checks, or BLAKE3 ledger verification
twig eval [run|ladder|rci|classify] ...        # Isolated worktree benchmark suite & RCI collective grading
twig improve [dir] [rounds]                    # Deletion-ablation gated HarnessConfig optimizer
twig automate [cfg.json] [--once]              # Durable GitHub Issue/PR worktree automation loop
twig guide                                     # Print this version-matched reference guide
```

## 2. Built-in Agent Tools (Inside `twig`)

- **File, Code Intelligence & Compiler/LSP** (worktree-confined, exact `(mtime_ns, len)` Read-Before-Edit guard, git-churn-weighted initial Repo Map):
  - `read(path, start_line?, limit?)`: repo files, binary/ELF/PNG/Wasm headers, `.har` distillation, `artifact:<name>`, and `session:<sid>`.
  - `edit(path, old_string, new_string, replace_all?)`: 4-level progressive matching.
  - `write(path, content)` / `apply_patch(patch)`: atomic multi-file `*** Begin Patch` (`Add`/`Update`/`Delete`), reversible via `/undo`.
  - `grep(pattern, path?, glob?, ignore_case?)` / `glob(pattern, path?)`: secret-filtered workspace search.
  - `outline(path, symbol?, mode?)`: `symbols` (default), `xrefs` (repo references), `deps` (imports), plus on-demand compiler/LSP `diagnostics`, `definition`, and `hover`.
- **Execution, Background Tasks & Pure-Stdlib DAP Debugger**:
  - `bash(command, run_in_background?, task_action?, task_id?)`: POSIX heredoc- and comment-aware 3-tier policy (`Auto` parallel read-only, `Audit` normal dev commands, `Deny` destructive/secret/control-plane human approval; overridden in headless CI only when `--auto-approve` is explicitly passed), automatic passing test/build log folding, and async task management (`task_action="list"|"output"|"cancel"`).
  - `dap(action, adapter?, program?, args?, cwd?, breakpoints?, expression?, thread_id?, frame_id?)`: zero-dependency Debug Adapter Protocol client (`launch`, `continue`, `next`, `step_in`, `step_out`, `stack`, `scopes`, `locals`, `eval`, `threads`, `disconnect`) driving `lldb-dap` / `rust-lldb`, `gdb --interpreter=dap`, `dlv dap`, or `python3 -m debugpy.adapter` inside the confined worktree, automatically snapshotting threads, top frames, and local variables on stop.
- **Multi-Agent, Named Agents & DAG Orchestration**:
  - `subagent(role, task, repo?, action?, resume_sid?, model?, tier?, effort?, slice?, allowed_paths?, background?, step_id?, depends_on?)`: fan out parallel isolated Git-worktree subagents (`bwrap --ro-bind` on Linux for RO roles). Concurrent peers coordinate over a **Live Peer Swarm Blackboard** (`s³`-inspired) broadcasting active `slice`/`allowed_paths` claims and verified `path:line` facts, with `tier="fast"|"balanced"|"deep"|"auto"`.
  - **Repo-Defined Named Subagents**: `.twig/agents/<name>.md` (or `.claude/agents/<name>.md`) with YAML frontmatter (`role`, `model`, `effort`, `disallowed_tools`).
  - **DAG Upstream Patch Propagation**: `step_id` + `depends_on: ["..."]` automatically propagates validated git patches from upstream `code`/`test` steps (fail-closed against symlinks, control-plane paths, and secrets).
- **Context, Artifacts, Memory & Extensibility**:
  - `todo(items)` / `skill(name, file?)` / `mcp(action, server?, tool?, arguments?)` / `papercut(component, attempted, expected, actual, recovery)` / `bot(action, ...)`.
  - `artifact(action, kind, title, content, request_feedback?)`: persistent versioned HTML/Markdown/Plan/SVG/Mermaid artifacts served at `/artifacts/<id>` with `window.twig.db` KV storage.
  - `web_fetch(url)` / `web_search(query)`: SSRF-guarded bounded web fetch (HTML-to-Markdown) and zero-key search.
  - `memory(action="search"|"save"|"list"|"forget"|"dream"|"spans"|"collapse"|"expand")`: cache-aware suffix-first Stage 1 `microcompact` (`artifact:tool-<id>.txt`), model-driven `spans` / `collapse` (`artifact:fold-<tag>.json` preserving KV-cache prefixes) / `expand`, plus BM25 + 90-day time-decay L1/L0 cross-session memory with `<memory_fact trust="reference_only">` wrapping and `dream` consolidation.
  - `ask_user(questions)`: structured single/multi-select human decision card.

## 3. External CLI Subagent & Role Routing (`codex`, `agy`, `claude`, `gemini`)

Any role (`code`, `plan`, `advisor`, `reviewer`, `scout`) or `subagent(..., model=...)` accepts OpenAI-gateway models OR local CLI engines:
- `cli:codex` / `cli:codex:<model>` -> `codex exec` (`--sandbox read-only` vs `--full-auto` in isolated worktree)
- `cli:agy` / `cli:agy:<model>` -> Antigravity `agy -p` (`--mode plan` vs isolated worktree)
- `cli:claude` / `cli:claude:<model>` -> `claude -p` (`--permission-mode plan` vs isolated worktree)
- `cli:gemini` / `cli:gemini:<model>` -> `gemini -p`
- **Per-Engine `ProviderThread` Cursor & Delta Handoff**: native session bookmarks per engine with BLAKE3 prefix verification; switching engines mid-session injects only unsynced delta turns.
- **Resilient Gateway Streaming**: preserves `extra_content` (`thought_signature`), `reasoning_details`, and `reasoning_content` across tool calls, with automatic empty-stream and `90s` stall retry.
Configure persistently with `/roles <role> <model> [effort]` or `TWIG_ROLES='{"reviewer":"cli:codex","advisor":"cli:claude"}'`.

## 4. Repository Hooks, Focus Perimeter & Isolation (`.twig/`)

- `AGENTS.md` (else `CLAUDE.md`) + `.twig/preferences.md` (`<= 2,400` chars) + `.twig/rules/*.md` (`paths:` glob frontmatter) + `.twig/agents/*.md` + `.twig/permissions.json` (`Allow & remember`)
- **Workspace & Isolation Guard**: `$HOME` or non-project startup pauses initial Repo Map generation; explicit isolation tier (`SANDBOX` / `WORKTREE` / `HOST`) is surfaced in TUI, Web Inspector, and Approval cards.
- **Session Focus Files**: `/pin <path...>` pins 1..6 repo files into context without mutating `system[0]`; `/unpin <path|all>`; `/pins`.
- `.twig/project.json`: `pre_tool_hook` (exit `2` blocks and feeds `stderr` back), `session_start_hook`, `post_edit_check`, `check_on_change`, `check`, and `stop_hook` (exit `2` blocks completion).
- `.twig/mcp.json`: lazy stdio MCP servers (`{"mcpServers": {...}}`); `.twig/worktree_setup.sh`: sibling worktree bootstrap hook.

## 5. Interactive TUI (`twig chat`) & Clean-Room Composer Ergonomics

- **Prefixes**: `/` commands, `@file#L10-50` / `@diff` / `@staged` / `@last` / `@img.png`, `$skill`, `!shell` (0 tokens), `#memory`
- **Clean-Room Composer Engine**: atomic `[Pasted #N - M lines]` pills with cursor boundary stepping and two-stage `Armed` Backspace/Delete guard, `750ms` contiguous-offset typing coalescer (`Ctrl+Z` / `Ctrl+Y` Undo/Redo), multiline sticky `GoalCol` across `Up`/`Down`, path/identifier/CJK subword motion (`Ctrl/Alt+Left/Right`, `Alt+Backspace`), smart delimiter pairing + cross-width `）` overtype, and OSC 7501 terminal notifications.
- **Autonomous & Review Loops**: `/goal <objective>`, `/review [--fix]`, `/plan` (`Shift+Tab` cycles `Auto` <-> `Plan` <-> `Review Edits`) -> `/go`, `/dual-plan <goal>`, `/study <target>`, `/walkthrough`, `/fork`, `/rewind` (`Esc`x2), `/btw <q>`, and click-to-jump `path:line` links (`TWIG_FILE_OPENER`).

## 6. Studio Web & Mobile Cockpit (`twig web`)

- **Zero-Build 3-Pane Workspace & Standalone PWA** (`127.0.0.1:3426` default; `HttpOnly; SameSite=Strict` cookie auth, `X-Twig-Csrf` + strict `Origin`, `frame-ancestors 'none'`, 7 `/assets/*.js` modules, `/manifest.webmanifest` PWA):
  - **Resizable Adaptive Sidebar & 4 Editorial Palettes**: draggable `176-460px` sidebar with `<132px` magnetic snap to `56px` icon rail; `Twig Studio`, `Pure Obsidian`, `Claude Organic`, and `Codex Mineral` x `System / Dark / Light` + `custom.css` live studio override.
  - **Interactive Streaming Web PTY (`+ PTY` / `/pty`)**: real `libc::openpty` pseudo-terminals (`GET/POST /api/pty`) with ANSI 16/256/truecolor + `\r` progress overwrite, `TIOCSWINSZ` auto-resize, direct keystroke forwarding, never-yank scroll, and reconnect survival.
  - **Powertools 3-Ring Telemetry**: expandable Context category drill-downs (`<0.1%` precision, `100%` red overflow ring, subagent `tok/s`), log-scale circular Speedometer + resident `Out`/`TTFT`/`Retry`/`Stream` throughput sparkline & `By model` breakdown, rolling `5h`/`7d` Dual Quota ring, 16 currencies, and Usage cross-card Project/Model filtering.
  - **Clean-Room Streaming & Composer Polish**: `lastGoodVisualCache` prevents KaTeX/Mermaid/SVG flash during SSE re-renders; `650ms` manual wheel/touch scroll hold + above-viewport fold `scrollTop` delta compensation; two-stage `Armed` attachment chip deletion & selection delimiter wrapping.
  - **Remote Reach, Preview & Mobile Push**: Noise_NK E2EE zero-knowledge `--relay`, authenticated loopback dev preview `/api/preview/<port>/...`, native `ntfy.sh`, `Bark` (`api.day.app`), `Slack`, and `Discord` lock-screen push alerts (`~/.config/twig/webhook.json`), Cloud Gateway Probe (`/models`), and 1-click Browser/GUI MCP presets.

## 7. Control Plane & Multi-Client Automation (`twig api` / `twig client` / `twig events`)

- `GET /api/control/schema` & `POST /api/control/call` expose a self-describing OpenRPC surface automatically discovered via `0600` `web-server.json`:
  - `sessions.list`, `session.send` (protected by **Foreign Draft Guard** `draft_guard`, refusing remote prompt injection while a focused user has an unsent draft unless `force: true`), `session.wait` (`recursive: true`), `session.approve`.
  - `clients.list`, `clients.inspect`, and opt-in Remote Control `twig client call <id|active|all> <toast|focus_session|open_diff|open_artifact|open_preview> [json]`.
  - `doc.get`, `doc.set` (`expected_version` optimistic-concurrency CAS), and `doc.list` shared JSON document store.

## 8. Specialist Bots (`twig bot` & `@bot`)

- **Desk vs Workshop**: Each bot lives in `~/.config/twig/bots/<name>/` (`SOUL.md` identity, 120-line capped & `reference_only` fenced `MEMORY.md` + `memory/*.md`, `items.json` deliverables, and `bot.json` owned workshops + persistent Home Chat `sid`).
- **3 Workshop Modes**: (1) repo sessions stay isolated from bot memory; (2) dispatch isolated Git-worktree workers into any workshop via `subagent(repo="<path-or-label>", role="code"|"scout"|"reviewer", ...)` and land via `subagent(action="check"|"apply", repo=..., resume_sid=...)`; (3) attach repositories via `twig bot takeover <bot> <repo> [--goal "..."]` or mention `@bot` directly in `twig web`.
