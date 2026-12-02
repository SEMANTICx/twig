---
name: twig
description: >
  Complete version-matched reference for the twig coding-agent harness: CLI
  subcommands, ACP editor protocol, headless exec, session orchestration,
  repo-defined subagents & DAG patch propagation, external CLI bridges
  (codex/agy/claude/gemini), verify oracle replay, RCI, hooks, and Web Cockpit.
---

# twig Reference Guide

`twig` is a single-binary Rust coding-agent harness with tamper-evident BLAKE3
session ledgers, explicit OS isolation visibility (`SANDBOX` / `WORKTREE` / `HOST`),
isolated Git worktree subagents, ACP editor integration, clean-room differential
verification, Recursive Collective Intelligence (RCI), Ratatui TUI, and Web Cockpit.

## 0. When to Use Which Capability (Decision Guide)

- **Interactive terminal coding**: `twig chat [repo]` (slash commands, `@file#L10-50`, `/pin`, `$skill`, `!shell`).
- **Browser & mobile visual cockpit**: `twig web --port 3426` (diff review, inline HTML/SVG/Mermaid visuals, checkpoints, schedules, `?selection=` IDE deep-link).
- **IDE native agent integration (Zed / JetBrains / Neovim)**: `twig acp [--repo DIR]` (JSON-RPC 2.0 NDJSON stdio, live `session/cancel`, full `session/load` replay, persisted `plan` mode, `_meta.verification`).
- **One-shot scripted / CI task**: `twig exec --repo DIR [--context-file FILE[:L1-L2]] [--check "CMD"] --json "<prompt>"`.
- **Multi-turn headless delegation**: `twig session spawn` -> `twig session send <SID>` -> `twig session diff <SID>` -> `twig session apply <SID>`.
- **Parallel isolated exploration / coding**: `subagent(...)` inside a session (or `twig subagent`), using `slice` for disjoint read-only scopes, `agent="<name>"` for `.twig/agents/<name>.md` specialists, and `depends_on` for DAG upstream patch propagation.
- **High-stakes ports / legacy rewrites**: `twig verify record` + `twig verify` (64-bit-exact black-box differential oracle gate).
- **Keeping focus files pinned across long turns**: `/pin <path...>` (1..6 repo-confined files) without mutating the frozen `system[0]` prompt-cache prefix.

## 1. CLI Subcommands

```text
twig chat [repo] [sid] [--plain]               # Interactive borderless TUI
twig web [--port 3426] [--bind 127.0.0.1]      # Browser & mobile cockpit (--repo DIR --token TOK)
twig acp [--repo DIR]                          # Agent Client Protocol (ACP) stdio server for Zed/JetBrains/Neovim
twig exec [flags] "<prompt>"                   # Headless single-shot turn (exit 0=final, 2=approval, 1=err)
  --repo/-C DIR   --role <code|plan|advisor|reviewer|scout>
  --model/-m ID   --effort <off|low|medium|high|xhigh>
  --context-file <PATH[:L1-L2]>                # Attach bounded repo file / IDE selection slice (repeatable)
  --resume/-r SID --read-only / --plan   --check "CMD"
  --json          # Emit final JSON summary ({sid, done, reason, text, verified, verification, diff_stat, usage})
  --events        # Stream live JSONL events + final exec.completed event

twig session <subcommand>                      # Multi-session lifecycle & orchestration
  list [--all] [--repo DIR] [--json]           # List sessions ([wait] [run] [diff] [ok])
  search <QUERY> [--all] [--json]              # Keyword search across session & subagent transcripts
  show <SID>                                   # Print formatted transcript (also read(path="session:<sid>"))
  spawn [exec_flags...] "<prompt>"             # Start a new headless session (--json)
  send <SID> "<prompt>"                        # Send follow-up turn to an existing session
  diff <SID>                                   # Print saved subagent patch or uncommitted worktree diff
  apply <SID> [--repo DIR]                     # Confined git apply of a subagent/session patch
  archive <SID>                                # Move <SID>.jsonl into sessions/archive/
  gc                                           # Prune 0-byte sessions & clean subagent worktrees

twig verify [record] ...                       # Clean-room 64-bit-exact black-box differential gate
  twig verify record <journal.jsonl> <oracle_bin> [args...] [--raw] [--inputs seeds.jsonl] [--stdin TXT] [--arg-case "FLAGS"]
  twig verify <journal.jsonl> <candidate_bin> [args...] [--raw] [--ignore k1,k2] [--min-cases N] [--min-branch 0..1 --branch-coverage 0..1] [--json]

twig subagent [repo] <role> "<task>"           # Run an isolated role subagent (scout/advisor/reviewer/code/test)
twig review [repo] <diff_file> [evidence]      # Fresh read-only two-tier diff review ({approved, blockers, suggestions})
twig skill <list|enable|disable|add|doctor>    # 3-tier skills (.twig/skills > global > zero-token cold vault)
twig update [--check] [--force]                # Self-update binary from SEMANTICx/twig-dist with SHA-256 verification
twig doctor [--selfcheck | --record <f.jsonl>] # Environment diagnostics, offline checks, or BLAKE3 ledger verification
twig eval [run|ladder|rci|classify] ...        # Isolated worktree benchmark suite & RCI collective grading
twig improve [dir] [rounds]                    # Deletion-ablation gated HarnessConfig optimizer
twig automate [cfg.json] [--once]              # Durable GitHub Issue/PR worktree automation loop
twig guide                                     # Print this version-matched reference guide
```

## 2. Built-in Agent Tools (Inside `twig`)

- **File & Code Intelligence** (worktree-confined, exact `(mtime_ns, len)` Read-Before-Edit guard):
  - `read(path, start_line?, limit?)`: supports repo files, binary/ELF/PNG headers, `.har` distillation, `artifact:<name>`, and `session:<sid>`.
  - `edit(path, old_string, new_string, replace_all?)`: 4-level progressive matching.
  - `write(path, content)` / `apply_patch(patch)`: atomic multi-file `*** Begin Patch` (`Add`/`Update`/`Delete`), reversible via `/undo`.
  - `grep(pattern, path?, glob?, ignore_case?)` / `glob(pattern, path?)`: secret-filtered workspace search.
  - `outline(path, symbol?, mode?)`: `symbols` (default), `xrefs` (repo references), `deps` (imports).
- **Execution & Background Tasks**:
  - `bash(command, run_in_background?, task_action?, task_id?)`: 3-tier policy (`Auto` parallel read-only, `Audit` normal dev commands, `Deny` destructive/secret/control-plane human approval). Manage async tasks via `task_action="list"|"output"|"cancel"`.
- **Multi-Agent, Named Agents & DAG Orchestration**:
  - `subagent(role, task, model?, tier?, effort?, slice?, allowed_paths?, background?, step_id?, depends_on?)`: fan out parallel isolated Git-worktree subagents (`bwrap --ro-bind` on Linux for RO roles). Concurrent foreground & background peers coordinate over a **Live Peer Swarm Blackboard** (`s³`-inspired) that broadcasts active `slice`/`allowed_paths` claims and verified `path:line` facts in real time to eliminate duplicate exploration, with fast/deep routing presets (`tier="fast"|"balanced"|"deep"|"auto"`).
  - **Repo-Defined Named Subagents**: Define custom specialists in `.twig/agents/<name>.md` (or `.claude/agents/<name>.md`) with YAML frontmatter (`role`, `model`, `effort`, `disallowed_tools`) and invoke via `subagent(role="<name>", task="...")`.
  - **DAG Upstream Patch Propagation**: Across parallel calls using `step_id` + `depends_on: ["..."]`, downstream worktree steps automatically receive validated git patches from upstream `code`/`test` steps (fail-closed against symlinks, control-plane paths, and secret files).
- **Context, Artifacts & Extensibility**:
  - `todo(items)` / `skill(name, file?)` / `mcp(action, server?, tool?, arguments?)` / `papercut(component, attempted, expected, actual, recovery)`.
  - `artifact(action, kind, title, content, request_feedback?)`: persistent HTML/Markdown/Plan/SVG/Mermaid artifacts served at `/artifacts/<id>` with `window.twig.db` KV storage.
  - `web_fetch(url)` / `web_search(query)`: SSRF-guarded bounded web fetch (HTML-to-Markdown) and zero-key search.
  - `memory(action="search"|"save"|"list"|"forget"|"dream"|"spans"|"collapse"|"expand")`: 3-layer memory & context editing:
    - **Working Context Editing**: cache-aware suffix-first Stage 1 `microcompact` offloads newest eligible oversized `tool` outputs to `artifact:tool-<id>.txt` only when reclaiming down to the configurable hysteresis target (`microcompact_target_pct`, default `65%`; `0` disables Stage 1 to avoid prefix-cache thrashing; `microcompact_recent_tools`, `microcompact_min_bytes` configurable in `harness.json`), alongside model-driven `spans` (numbered turns + byte sizes), `collapse` (fold intermediate turns or exact contiguous `start_turn..=end_turn` ranges into `summary` + lossless `artifact:fold-<tag>.json` while preserving prefix KV-cache reuse), and `expand` (recall verbatim by `tag`).
    - **L1 / L0 Cross-Session Memory**: pure-Rust BM25 + 90-day time-decay ledger (`.twig/memories.jsonl` + global) with secret scrubbing, `supersedes`, `tombstone` forgetting, `<memory_fact trust="reference_only">` anti-injection wrapping, and anti-feedback-loop `dream` consolidation promoting verified multi-session facts into L0 `.twig/preferences.md`.
  - `ask_user(questions)`: structured single/multi-select human decision card.

## 3. External CLI Subagent & Role Routing (`codex`, `agy`, `claude`, `gemini`)

Any role (`code`, `plan`, `advisor`, `reviewer`, `scout`) or `subagent(..., model=...)` accepts OpenAI-gateway models OR local CLI engines:
- `cli:codex` / `cli:codex:<model>` -> `codex exec` (`--sandbox read-only` vs `--full-auto` in isolated worktree)
- `cli:agy` / `cli:agy:<model>` -> Antigravity `agy -p` (`--mode plan` vs isolated worktree)
- `cli:claude` / `cli:claude:<model>` -> `claude -p` (`--permission-mode plan` vs isolated worktree)
- `cli:gemini` / `cli:gemini:<model>` -> `gemini -p`
- **Per-Engine `ProviderThread` Cursor & Delta Handoff**: `twig` tracks native session bookmarks per engine (`codex` / `claude`) with BLAKE3 prefix verification. Continuing on the same CLI engine reuses `--resume <id>` with zero history bloat; switching engines mid-session (`cli:claude` <-> `cli:codex` <-> gateway API) isolates thread IDs and injects only unsynced delta turns, falling back automatically to full replay if local CLI state was pruned.
- **Thinking-Signature Pass-Through**: Gateway streaming and non-streaming turns preserve and replay `extra_content` (including Gemini `extra_content.google.thought_signature`), `thought_signature`, `reasoning_details`, and `reasoning_content` verbatim across multi-step `tool_calls`.
Configure persistently with `/roles <role> <model> [effort]` or `TWIG_ROLES='{"reviewer":"cli:codex","advisor":"cli:claude"}'`.

## 4. Repository Hooks, Focus Perimeter & Isolation (`.twig/`)

- `AGENTS.md` (else `CLAUDE.md`) + `.twig/preferences.md` (`<= 2,400` chars) + `.twig/rules/*.md` (supports `paths:` glob frontmatter for lazy path-scoped rules) + `.twig/agents/*.md` (named subagents) + `.twig/permissions.json` (`Allow & remember`)
- **Workspace & Isolation Guard**: Starting in `$HOME` or a non-project directory automatically pauses initial Repo Map generation (preventing unrelated file scans); explicit isolation tier (`SANDBOX` / `WORKTREE` / `HOST`) is surfaced in TUI, Web Inspector, and Approval cards.
- **Session Focus Files**: `/pin <path...>` pins 1..6 repo files into context; `/unpin <path|all>` removes pins; `/pins` lists active pins.
- `.twig/project.json`:
  - `"pre_tool_hook"`: `PreToolUse` gate (`TWIG_TOOL_NAME`, `TWIG_TOOL_ARGS`); exit `2` blocks execution and feeds `stderr` back to the model
  - `"session_start_hook"`: `SessionStart` context hook injected on turn 1 without mutating `system[0]`
  - `"post_edit_check"`: fast lint/typecheck run automatically after `edit`/`write`/`apply_patch`
  - `"check_on_change"`: acceptance test run at turn end when files changed (produces structured `verification` receipt)
  - `"check"`: mandatory turn-end gate
  - `"stop_hook"`: exit `2` blocks completion and feeds diagnostics back to the model
- `.twig/mcp.json`: lazy stdio MCP servers (`{"mcpServers": {...}}`)
- `.twig/worktree_setup.sh`: executed automatically when `/worktree <slug>` creates a sibling worktree

## 5. Interactive TUI (`twig chat`) & Key Workflows

- **Prefixes**: `/` commands, `@file#L10-50` / `@diff` / `@staged` / `@last` / `@img.png`, `$skill`, `!shell` (0 tokens), `#memory`
- **Autonomous & Review Loops**:
  - `/goal <objective>`: autonomous `todo`-tracked closed-loop execution + automatic blocker-gated `/review --fix`
  - `/review [--fix]`: fresh read-only review; `--fix` repairs concrete `blockers` (max 2 rounds) and ignores non-blocking `suggestions`
  - `/plan` (`Shift+Tab` cycles `Auto` <-> `Plan` <-> `Review Edits`) -> `/go`, `/dual-plan <goal>`, `/study <target>`, `/walkthrough`, `/pin <file>`, `/evolve`
- **Session Tree, Branching & Rewind**: Append-only BLAKE3 JSONL session ledgers with `parent_sid` lineage trees; `/fork` branches a conversation, `/rewind` (`Esc×2`) or Web Cockpit Per-Turn Restore (`GIT_INDEX_FILE`) rolls back turns and file snapshots, and `/resume` remounts the full thread tree.
- **Navigation & Links**: Click or `Ctrl+Click` any URL, `[n]` link, or `path/to/file.rs:42` to open in browser or jump to exact line in `Cursor`/`VS Code`/`Zed` (`TWIG_FILE_OPENER=cursor|vscode|zed|system`), or run `/open [n|target]`. Drag to highlight & copy CJK/ASCII text.

## 6. Studio Web & Mobile Cockpit (`twig web`)

- **Modular Zero-Build 3-Pane Workspace** (`127.0.0.1:3426` by default; `HttpOnly; SameSite=Strict` session auth, `X-Twig-Csrf` + strict `Origin` checks, `frame-ancestors 'none'`, 6 zero-build `/assets/*.js` modules, verified via real Headless Chrome CDP E2E in `scripts/e2e_web.mjs`):
  - **4 Orthogonal Editorial Palettes & `Ctrl+K` Live Preview**: `Twig Studio` (Midnight Sapphire & Indigo), `Pure Obsidian` (OLED Carbon & Platinum), `Claude Organic` (Roasted Umber, Parchment & Terracotta), `Codex Mineral` (Nordic Cypress, Celadon & Jade) x `System / Dark / Light`, with instant hover/arrow live preview in `Ctrl+K`.
  - **Style Swatch Gallery (`Skills & Vault`)**: Visual skills carrying optional `swatches`, `mood`, `sample_font`, and Layer-3 `references/*.md` render as Pantone-style specimen cards with 1-click `Use Once ($)` or `Lock Project`.
  - **Live SSE, ProgressOrb, `/pin` Strip, Evidence Strip & Lineage Mini-Graph**: Powered by `twig serve` stdio JSON-RPC (`/api/events` + `/api/steer`), 10-mode 128-particle 3D ProgressOrb, active `/pin` focus capsules above the composer, single-line monospace verification receipts beside replies, SVG Lineage branch mini-graph, flush inline Generative UI diagrams, and Diff reviewed progress + risk stripes.
  - **Checkpoint Time-Travel, Intraline Diffs & Studio Settings**: Per-turn Restore (`GIT_INDEX_FILE`), word-level intraline diffs + per-file Discard, versioned `Artifacts Preview`, and searchable Settings modal.

## 10. Specialist Bots (`twig bot`)
- **Desk vs Workshop**: Each bot lives in `~/.config/twig/bots/<name>/` (`SOUL.md` identity, 120-line capped & `reference_only` fenced `MEMORY.md` + `memory/*.md`, `items.json` deliverables, and `bot.json` owned workshops + persistent Home Chat `sid`).
- **3 Workshop Modes**: (1) repo sessions stay isolated from bot memory; (2) dispatch isolated Git-worktree workers into any workshop via `subagent(repo="<path-or-label>", role="code"|"scout"|"reviewer", ...)` and land via `subagent(action="check"|"apply", repo=..., resume_sid=...)`; (3) attach ongoing repositories via `twig bot takeover <bot> <repo> [--goal "..."]`.
- **CLI**: `twig bot <list | create | show | chat | ask | new-chat | takeover | release | memory | item | import-orca>`.
