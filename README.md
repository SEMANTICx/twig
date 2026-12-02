# ✻ twig

**A high-discipline, gateway-neutral coding-agent harness in pure Rust — combining a Claude Code-caliber borderless TUI, zero-build 3-pane Web & Mobile Cockpit (`openpty` PTY + 3-ring telemetry + Specialist Bots), Codex-style persistent subagent thread trees, pure-stdlib DAP debugging, tamper-evident BLAKE3 session ledgers, clean-room differential verification, and Recursive Collective Intelligence (RCI).**

[![Platform](https://img.shields.io/badge/platform-Linux%20%7C%20macOS%20%7C%20Windows-D77757)](#platform-support)
[![Rust](https://img.shields.io/badge/rust-static%20single%20binary-DEA584)](#architecture)
[![License: MIT](https://img.shields.io/badge/license-MIT-80C08A)](LICENSE)

> **Bring any model or CLI agent, keep ironclad engineering discipline.** Point `twig` at any OpenAI-compatible gateway (default: `magpie`, OpenRouter, LiteLLM, vLLM, Ollama), route heterogeneous models per role (`code`, `plan`, `advisor`, `reviewer`, `scout`), or bridge local `cli:codex`, `cli:agy` (Antigravity CLI), `cli:claude`, and `cli:gemini` engines directly inside isolated Git worktrees.

---

## Contents

1. [Why `twig`?](#why-twig)
2. [How `twig` Compares](#how-twig-compares)
3. [Installation & Self-Update](#installation--self-update)
4. [Quick Start](#quick-start)
5. [Interactive TUI (`twig chat`)](#interactive-tui-twig-chat)
6. [Web & Mobile Cockpit (`twig web`), OpenRPC Control Plane & ACP (`twig acp`)](#web--mobile-cockpit-twig-web-openrpc-control-plane--acp-twig-acp)
7. [Subagent Thread Tree, Specialist Bots (`twig bot`) & External CLI Bridges](#subagent-thread-tree-specialist-bots-twig-bot--external-cli-bridges)
8. [Recursive Collective Intelligence (RCI) & Multi-Agent Orchestration](#recursive-collective-intelligence-rci--multi-agent-orchestration)
9. [Verification, Stdlib DAP Debugger, Lossless Compaction & Self-Improvement](#verification-stdlib-dap-debugger-lossless-compaction--self-improvement)
10. [3-Tier Skill System & MCP Integration](#3-tier-skill-system--mcp-integration)
11. [Architecture](#architecture)
12. [CLI Reference & Environment Variables](#cli-reference--environment-variables)

---

## Why `twig`?

Most coding agents suffer from three structural failure modes: **vendor lock-in**, **unverified model claims** ("tests pass!" when nothing ran), and **shared-context multi-agent token waste**. `twig` solves all three in a single zero-dependency static binary (`<15ms` cold start, `~10 MB` RSS):

- **Claude Code-Caliber Terminal UX + Clean-Room Composer Physics** — Full-width request cards, `◆` assistant replies, native **mouse click-and-drag text selection & auto-copy** (CJK wide-char safe), `Ctrl+O` result-focused tool folding, unfolded `● Update(file) +N -M` cards with **intra-line word-level diffs**, atomic `[Pasted #N - M lines]` pills with cursor boundary stepping and **two-stage `Armed` deletion**, `750ms` coalescing `Ctrl+Z`/`Ctrl+Y` Undo/Redo, multiline sticky `GoalCol`, path/CJK subword jumps, smart delimiter pairs, `Alt+Enter` queued follow-ups (`↑` pops back to edit), `Ctrl+B` background detach, `/btw` floating side-cards, **proportional GFM box tables, Unicode LaTeX math, and Mermaid/SVG diagrams**.
- **Zero-Build 3-Pane Web & Mobile Cockpit (`twig web`)** — Draggable adaptive sidebar (`176-460px` with `<132px` magnetic snap to `56px` rail), real **`libc::openpty` interactive Web PTY (`+ PTY` / `/pty`)**, **Powertools 3-Ring Telemetry** (expandable Context category drill-downs, log-scale `tok/s` Speedometer + `TTFT`/`Out`/`Retry` sparkline, rolling `5h`/`7d` Dual Quota ring, 16 currencies), **Specialist Bots (`@bot`) & Delta-Only Scheduled Routines**, versioned interactive `artifact` apps (`window.twig.db`), Clean-room `lastGood` streaming visual cache & non-fighting scroll, Noise_NK E2EE `--relay`, authenticated `/api/preview/<port>`, standalone PWA `/manifest.webmanifest`, and native `ntfy.sh` / `Bark` / `Slack` / `Discord` mobile push notifications.
- **Codex-Style First-Class Subagent Thread Tree & Specialist Bots (`twig bot`)** — Every subagent streams live reasoning, tool cards, and output out-of-band (`subagent.stream`) at `0` parent LLM context tokens. Switch into any child thread via `/agent` (`v` in `Ctrl+T`/`↓`, `Tab` to cycle), chat directly inside it, or maintain long-lived **Specialist Bots** (`SOUL.md` + `MEMORY.md` + multi-repo Workshop takeover) across CLI and Web.
- **Gateway-Neutral + Native CLI Bridges & Causal Exec Cache** — Mix OpenAI-compatible endpoints with local CLI subscriptions (`cli:codex`, `cli:agy`, `cli:claude`, `cli:gemini`, plus `:submodel` overrides) per role, backed by per-engine `ProviderThread` delta handoff, verbatim `thought_signature` / `reasoning_details` pass-through, empty-stream & `90s` stall retry, and BLAKE3 causal task caching (`twig exec --cache`).
- **Pure-Stdlib DAP Debugger (`dap`), Compiler LSP (`outline`) & Clean-Room Oracle (`twig verify`)** — Agents can set breakpoints, step frames, and inspect live locals via `dap` (`lldb-dap`, `gdb --interpreter=dap`, `dlv dap`, `debugpy`), query `outline` symbols/xrefs/deps/diagnostics, log every turn to a **BLAKE3 hash-chained JSONL ledger** (`twig record`), and enforce 64-bit-exact black-box differential oracle equivalence (`twig verify`).
- **Self-Describing OpenRPC Control Plane (`twig api`, `twig client`, `twig events`) & Native `twig acp`** — Drive sessions, connected desktop/mobile browsers (guarded by opt-in Remote Control and **Foreign Draft Guard** `draft_guard`), and optimistic-concurrency CAS documents (`doc.get`/`doc.set`/`doc.list`) from scripts or peer agents, or connect Zed, JetBrains IDEs, and Neovim directly over ACP JSON-RPC 2.0 stdio.

---

## How `twig` Compares

| Capability | `twig` | `Claude Code CLI` | `Codex CLI` |
|---|---|---|---|
| **Runtime Footprint** | **Single static Rust binary** (`musl`, `<15ms` boot, `~10 MB` RAM) | Node.js + Ink React TUI (~100+ MB RAM) | Rust TUI (Apache-2.0) |
| **Model & Vendor Freedom** | **Any OpenAI gateway + per-role routing + `cli:codex`/`cli:agy`/`cli:claude`/`cli:gemini` bridges** | Coupled to Anthropic Messages protocol | Coupled to OpenAI Responses API |
| **Cockpit, Control & IDE Surfaces** | **TUI + zero-build `twig web` (`openpty` `/pty`, 3-ring telemetry, Bots, PWA, Noise_NK relay) + OpenRPC `twig api`/`client` + native `twig acp`** | VS Code / JetBrains extensions + Ink TUI | Desktop app + VS Code + Rust TUI |
| **Subagent UX, Bots & Isolation** | **Persistent `parent_sid` thread tree + `twig session wait --recursive` + `twig bot` (`SOUL.md`/`MEMORY.md`) + DAG `depends_on` patches + `SANDBOX/WORKTREE/HOST`** | Subagent counters & summary cards | First-class session thread switcher (`/agent`) |
| **Debugging & Context Discipline** | **Stdlib `dap` debugger + 2-stage lossless compaction (`artifact:tool-*.txt`) + model `spans`/`collapse`/`expand` + `/pin` focus files** | LLM `/compact` summary + prompt cache | Responses API state chaining + truncation |
| **Audit, Cache & Verification** | **BLAKE3 tamper-evident ledger + `twig exec --cache` & `--output-schema` + black-box `twig verify` + RCI Ladder + ablation-gated `twig improve`** | Permissions + Hooks | Kernel Landlock / Seatbelt sandbox |

---

## Installation & Self-Update

### 1. One-Line Prebuilt Installer (No Login Required)

**Linux & macOS:**
```bash
curl -fsSL https://raw.githubusercontent.com/SEMANTICx/twig-dist/main/install.sh | sh
```

**Windows (PowerShell):**
```powershell
irm https://raw.githubusercontent.com/SEMANTICx/twig-dist/main/install.ps1 | iex
```

> Verifies SHA-256 checksums (`sha256sum`, `shasum`, or `openssl`) against release digests on [`SEMANTICx/twig-dist`](https://github.com/SEMANTICx/twig-dist) and installs to `~/.local/bin/twig` (or `%LOCALAPPDATA%\twig\bin`). Pin a release via `TWIG_VERSION=v0.4.7`.

### Updating `twig`

```bash
twig update --check            # Check whether a newer prebuilt release is available
twig update                    # Download, verify SHA-256, and atomically replace twig in-place
twig update --version v0.4.7   # Pin or roll back to a specific release tag
```

### 2. Build from Source

```bash
git clone https://github.com/SEMANTICx/twig.git
cd twig
cargo build --release --locked
install -Dm755 target/release/twig ~/.local/bin/twig
```

### Platform Support

| Platform | TUI & Core Loop | Shell, Web PTY & Process Cleanup | Clipboard (Text / Image) | Worktree & OS Sandbox |
|---|---|---|---|---|
| **Linux** (`x86_64` static `musl`, `aarch64`) | Full | `sh -c`, `openpty` `/pty`, `waitid` pgid reaper | Native drag-copy + OSC 52 + `wl-copy` / `wl-paste` | Subagents auto-use Git worktree + `bwrap` (`--ro-bind` for RO roles); main `bwrap` opt-in (`isolation: true`) |
| **macOS** (`arm64`, `x86_64`) | Full | `sh -c`, `openpty` `/pty`, process-group cleanup | Native drag-copy + OSC 52 + `pbcopy` / `pngpaste` | Git worktree + read-only tool guard |
| **Windows** (`x86_64-msvc`) | Full (Windows Terminal) | `cmd /C`, `taskkill /T /F` | Native drag-copy + OSC 52 + `clip` / PowerShell | Git worktree + read-only tool guard |
| **Mobile SSH / Termux / PWA** | Responsive down to `32 cols` + `twig web` PWA | Host shell + remote Web PTY | OSC 52 + Web clipboard | Host / server isolation |

---

## Quick Start

```bash
# 1. Check gateway connectivity, sandbox, active role routing, and skill health
twig doctor

# 2. Run deterministic offline harness self-checks (zero network/LLM calls)
twig selfcheck

# 3. Start the interactive TUI inside any project
cd /path/to/your/repo
twig chat

# 4. Launch the 3-pane browser & mobile cockpit (with optional ntfy/Bark push & E2EE relay)
twig web --port 3426

# 5. Connect Zed, JetBrains, or Neovim via Agent Client Protocol (ACP)
twig acp --repo /path/to/your/repo

# 6. Run headless in CI/evals with IDE selection slice, causal cache, and acceptance gate
twig exec --context-file src/parser.rs:120-165 --cache --check "cargo test --quiet" --json "Fix off-by-one bounds bug in parser"
```

---

## Interactive TUI (`twig chat`)

```text
  ✻ twig 0.4.7  ~/Dev/twig
    skills 11 (+39 vault)  |  docs AGENTS.md  |  mcp 2  |  sandbox off

    ▎
    ▎  ❯ Audit context compaction and fix budget overflow on 200-tool runs
    ▎

    ▸ 14 tools (9 read, 3 search, 2 bash)  3s | ^O expand

    ● Update(src/runtime/context.rs)  +42 -11  0s
      ⎿  @@ -291,6 +291,8 @@
          294   let t = s.trim_start();
          295 - t.starts_with("<system-reminder>")
          295 + t.starts_with("<system-reminder>") || t.starts_with("Compacted history")

    ◆ Folded prior summaries into a single rolling summary and capped artifact refs.

    ◈ Plan progress  3/4
      ✓ Map compaction entrypoints and budget accounting
      ✓ Fix rolling summary fold in src/runtime/context.rs
      ✓ Add 200-tool regression test
      ● Run parallel reviewer & scout verification

    ↳ Queued  Run full test suite next   (↑ edit | /unqueue)
    ✻ Running 2 subagents  (12s | queued:1 | esc interrupt | ^B bg | enter steer | alt+enter queue)
    ─────────────────────────────────────────────────────────────────────────────────────────
    ❯ Type steering guidance and press Enter (or Esc to interrupt)...
    ─────────────────────────────────────────────────────────────────────────────────────────
    ◈ Subagents  |  2 running, 1 done  (↓ / ^T inspect)
      ✦  reviewer*   verify budget synthesis turn | Read(runtime/turn.rs) | 4 tools | t2  8s
      ✦  scout*      check drawer keybindings | Grep(OverlayPicker) | 3 tools | t1        5s
    ✻ twig (main) +42 -11 | gpt-5.4 high | ctx 38% | 48.2k tok | cache 81%   ^O tools | Shift+Tab | ^T | ?
```

### Composer Modes, Clean-Room Editing & Inline Prefixes

| Prefix / Mechanic | Visual Mode & Behavior |
|---|---|
| *(plain text)* | **Chat / Steer / Subagent Thread Mode (`❯`)** — Sends a new turn when idle, injects mid-turn **steering guidance** while running, or **messages the viewed subagent directly** when inside `/agent` view |
| `/` | **Slash Palette** — Fuzzy-filtered command menu (`Enter` executes zero-arg commands immediately; `Tab` autocompletes) |
| `@` | **Context & Line-Slice Mention** — `@src/lib.rs`, **exact line slices `@src/lib.rs#L10-50` (`:10-50`)**, inline images `@shot.png`, or live git/shell state (`@diff`, `@staged`, `@last`) |
| `$` | **Zero-RTT Skill Invocation** — Autocompletes active & cold-vault skills (`$ui-sdk`), injecting the skill body on send |
| `!` | **Cyan Local Bash Mode (`$`)** — Morphs composer to cyan `! bash mode`; executes locally in `0` tokens and exposes output to `@last` |
| `#` | **Lavender Memory Mode (`♯`)** — Appends durable rules to `.twig/preferences.md` (repo) or `~/.config/twig/preferences.md` (global) |
| **Atomic Pills & Undo** | Multiline pastes collapse into atomic `[Pasted #N - M lines]` pills: `Left`/`Right` step cleanly across boundaries, first `Backspace`/`Delete` **arms** the pill (`Armed` state clears on any other key), second press deletes; typing bursts coalesce (`750ms`) for `Ctrl+Z` / `Ctrl+Y` Undo/Redo with sticky multiline `GoalCol`, path/CJK subword jumps (`Ctrl/Alt+Left/Right`, `Alt+Backspace`), and smart delimiter pairs |

### Keyboard Workflow & Slash Commands

| Shortcut / Command | Action |
|---|---|
| **Mouse Single-Click / `/open`** | **Click-to-Jump Links & `path:line`**: click any URL, `[n]` link footnote, `file://#L12`, or `src/foo.rs:42` (or `/open [n\|url\|path:line]`) to open in browser or `cursor://` / `vscode://` / `zed://` (`TWIG_FILE_OPENER`) |
| **Mouse Left-Drag** | **Native Highlight & Auto-Copy**: drag directly across CJK/ASCII text to copy via OSC 52 + system clipboard (`Ctrl+C` copies & clears without interrupting; `Alt+M` toggles mouse capture) |
| `/agent` (`v` in `^T`/`↓`, `Tab`, `Esc`) | **Live Subagent Thread Switcher**: enter any running/completed subagent's stream (`v`/`→`), `Tab` cycle parallel agents, `Enter` chat directly with that child session, `Esc` return to main |
| `Shift+Tab` | **3-Mode Permission Cycle**: `Auto-Accept Edits` (default) ⇄ `◈ Plan Mode` (read-only) ⇄ `🔒 Review Edits` (diff approval before every edit) |
| `Ctrl+O` / `/expand` | Toggle **Result-Focused Folding** (collapses finished exploration bursts & intermediate thoughts; keeps Requests, `Update` diffs & Replies) |
| `Alt+Enter` / `↑` | **Queue Follow-Up Prompt** while busy (`↳ Queued` pill above composer); press **`↑` in an empty composer** to pop it back for editing |
| `Ctrl+B` / `Ctrl+T` (`↓`) | Detach a slow foreground `bash` command to background / open Subagents & Background Tasks drawer (`v` view, `x` kill) |
| `/btw <question>` | **Floating Ephemeral Side-Card**: answers above the composer reusing KV cache with zero transcript pollution (`Esc`/`Space` dismisses) |
| `Esc×2` / `/rewind` / `/fork` / `/undo` | Rewind turns (`r` restores Git worktree tree snapshot; `f` forks session) / fork branch session / revert last file edit |
| `/pin <files...>` / `/unpin` / `/pins` | **Session Focus Perimeter**: pin 1..6 repo-confined files into context across turns without invalidating the frozen `system[0]` prompt-cache prefix |
| `/goal <objective>` | **Autonomous Closed-Loop Goal**: grounds in code, tracks `todo` waves without mid-run pauses, and finishes with a blocker-gated `/review --fix` pass |
| `/plan` → `/go` / `/dual-plan <goal>` | Explore read-only on `plan` model then `/go` to execute on `code` / blind `plan` × `advisor` synthesis |
| `/roles` / `/operator` / `/study` | Configure per-role models / toggle multi-agent Operator coordinator mode / toggle REA epistemic provenance (`[Observed]`/`[Inferred]`) |
| `/diff` / `/review [--fix]` / `/walkthrough` / `/apply <sid>` | Line-numbered diff / independent read-only review (`--fix` auto-repairs concrete `blockers` up to 2 rounds) / architecture walkthrough / apply subagent patch |
| `/commit [hint]` / `/pr` / `/worktree` | Repo-style smart commit (zero AI trailers) / push & open PR / live mid-session handoff to an isolated Git worktree |
| `/mcp` / `/skills` / `/blackboard` / `/verify` / `/evolve` | Manage MCP servers / 3-tier skills / inspect RCI fact blackboard / verify BLAKE3 hash chain / propose session learnings |

---

## Web & Mobile Cockpit (`twig web`), OpenRPC Control Plane & ACP (`twig acp`)

- **`twig web`** (`src/web/js/{state,markdown,timeline,orb,settings,bots,composer}.js`, zero build step, `HttpOnly; SameSite=Strict` cookie auth, `X-Twig-Csrf` + strict `Origin` checks, `frame-ancestors 'none'`):
  - **Resizable Adaptive Sidebar & 4 Editorial Palettes**: Drag the left sidebar seamlessly across `176-460px` (`@container` adaptive typography) or magnetically snap `<132px` into a `56px` icon rail. Choose `Twig Studio`, `Pure Obsidian`, `Claude Organic`, or `Codex Mineral` across Dark/Light/System modes with `Ctrl+K` live preview and `custom.css` Studio overrides.
  - **Interactive Streaming Web PTY (`+ PTY` / `/pty`)**: Spawn real `libc::openpty` pseudo-terminals inside the workspace (`vim`, `htop`, `cargo watch`, interactive REPLs) with ANSI 16/256/truecolor + `\r` progress-bar overwrite, `TIOCSWINSZ` auto-resize, direct keystroke forwarding, log search, never-yank scroll, and reconnect survival.
  - **Powertools 3-Ring Telemetry & Usage Analytics**: Live composer status rings for **Context Window** (expandable category drill-downs, `<0.1%` precision, `100%` red overflow ring, subagent `tok/s`), **Throughput Speedometer** (log-scale gauge, resident `Out`/`TTFT`/`Retry`/`Stream` sparkline, indented `Thinking tokens`, expandable `By model`), and **Rolling Quota** (`Auto` / `5h` / `Weekly` / `5h+7d Dual` concentric ring), plus 16 currencies and cross-card Usage Project/Model filtering.
  - **Clean-Room Streaming & Composer Mechanics**: `lastGoodVisualCache` eliminates KaTeX/Mermaid/SVG collapse during live SSE streaming; `650ms` manual wheel/touch scroll hold and above-viewport fold `scrollTop` anchoring prevent scroll fighting; composer supports selection delimiter wrapping and two-stage `Armed` attachment chip deletion.
  - **Artifacts, Loopback Preview, E2EE Relay & Mobile Push**: Persistent versioned `artifact` apps (`/artifacts/<id>` with `window.twig.db`), authenticated loopback dev-server proxy (`/api/preview/<port>/...`), Noise_NK (`X25519` + `ChaCha20-Poly1305`) zero-knowledge `--relay`, standalone mobile PWA (`/manifest.webmanifest`), and native `ntfy.sh`, `Bark` (`api.day.app`), `Slack`, and `Discord` lock-screen push alerts.
- **OpenRPC Multi-Client Control Plane (`twig api`, `twig client`, `twig events`)**:
  - Auto-discovers the active `twig web` instance via `0600` `web-server.json` (`GET /api/control/schema`, `POST /api/control/call`).
  - Drive `sessions.*`, `session.send` (protected by **Foreign Draft Guard** `draft_guard` so remote callers never clobber a human's active unsent draft), `session.wait` (`recursive: true`), opt-in Remote Control `twig client call active <toast|focus_session|open_diff|open_artifact|open_preview>`, optimistic-concurrency CAS `doc.get`/`doc.set`/`doc.list`, and `Last-Event-ID` ring-buffered `twig events`.
- **`twig acp [--repo DIR]`**: Full Agent Client Protocol (ACP) JSON-RPC 2.0 NDJSON stdio server for Zed, JetBrains IDEs, and Neovim with strict protocol negotiation, explicit `cwd` validation, concurrent `session/cancel`, full `session/load` replay, persisted `plan` mode, and `_meta.verification`.

---

## Subagent Thread Tree, Specialist Bots (`twig bot`) & External CLI Bridges

`twig` dispatches subagents through your OpenAI-compatible gateway **or** local **Codex CLI (`codex`)**, **Antigravity CLI (`agy`)**, **Claude Code CLI (`claude`)**, and **Gemini CLI (`gemini`)** binaries inside isolated Git worktrees:

| Runner Spec | Underlying Binary & Flags | Read-Only Roles (`scout`/`advisor`/`reviewer`) | Writable Roles (`code`/`test` in isolated Git worktree) |
|---|---|---|---|
| `cli:codex` or `cli:codex:<model>` | `codex exec --skip-git-repo-check -C <wt>` | `--sandbox read-only` | `--full-auto` (+ automatic `subagent-<sid>.patch` capture) |
| `cli:agy` or `cli:agy:<model>` | `agy -p <task> --disable-slash-commands` | `--mode plan` | `--dangerously-skip-permissions` (inside detached `<sid>-wt`) |
| `cli:claude` or `cli:claude:<model>` | `claude -p <task>` | `--permission-mode plan` | `--dangerously-skip-permissions` (inside detached `<sid>-wt`) |
| `cli:gemini` or `cli:gemini:<model>` | `gemini -p <task>` | prompt-enforced read-only | `--yolo` (inside detached `<sid>-wt`) |

- **Per-Role Routing & Per-Call Override**: Configure `/roles reviewer cli:codex` (`TWIG_ROLES`), or pass `model="cli:claude:opus"` / `tier="fast"|"deep"` per `subagent(...)` call.
- **Repo-Defined Named Subagents & DAG Patch Propagation (`.twig/agents/<name>.md`)**: Define specialists with YAML frontmatter (`role`, `model`, `effort`, `disallowed_tools`); chain multi-step `depends_on` DAGs with fail-closed upstream patch propagation; wait on entire parent-child session trees via `twig session wait <SID> --recursive`.
- **Long-Lived Specialist Bots (`twig bot` & `@bot`)**: Each bot owns a Home Desk in `~/.config/twig/bots/<name>/` (`SOUL.md` identity, secret-scrubbed & `reference_only`-fenced `MEMORY.md`, `items.json` deliverables, and `bot.json` attached Workshop repos). Mention `@release-steward` in `twig web`, import Orca bots via `twig bot import-orca`, or delegate across repos via `twig bot ask` / `twig bot takeover`.

---

## Recursive Collective Intelligence (RCI) & Multi-Agent Orchestration

Inspired by **Recursive Collective Intelligence** (*He et al., arXiv:2611.32606*) and emergent peer swarm coordination (`s³`):

- **Disjoint `slice` + Live Peer Swarm Blackboard (`subagent` & `/operator`)**: Parallel subagents claim disjoint `slice` / `allowed_paths` scopes in isolated Git worktrees (`--ro-bind` in `bwrap` for read-only roles on Linux) and broadcast verified `path:line` & `[Observed]` facts onto `/blackboard` to eliminate duplicate exploration.
- **Role Protocol Cards (`.twig/notes/<role>.md`)**: Compact (`<= 1,200` chars) per-role protocol cards injected automatically at zero cost when absent.
- **Equal-Budget Ladder (`twig ladder`) & Gated Recursion (`twig rci`)**: Grades collective runs against solo runs at matched completion-token budget $n_B = B_{\text{team}} / B_{\text{solo}}$ across Levels 0..3 ($P_{\text{team}} > \text{pass@}n_B$), harvests BLAKE3-verified trajectories (`twig rci harvest`), distills role cards (`twig rci distill --online`), and gates generation promotion (`twig rci gate`).

---

## Verification, Stdlib DAP Debugger, Lossless Compaction & Self-Improvement

- **Pure-Stdlib DAP Debugger (`dap` tool)**: Drives `lldb-dap` / `rust-lldb`, `gdb --interpreter=dap`, `dlv dap`, or `python3 -m debugpy.adapter` over stdio Content-Length framing with zero external crates — setting line/conditional breakpoints, stepping (`continue`, `next`, `step_in`, `step_out`), evaluating expressions (`eval`), and auto-capturing threads + stack + locals on every stop.
- **Clean-Room Differential Replay (`twig verify`)**: Record I/O behavior from a reference binary (`twig verify record journal.jsonl ./legacy_bin --raw`), then gate completion (`--min-cases >= 1`, exact 64-bit integer comparison) until the candidate matches every case.
- **3-Layer Memory & Lossless Context Folding (`memory` tool)**: Suffix-first Stage 1 `microcompact` (`artifact:tool-<id>.txt`), model-driven `spans` / `collapse` (`artifact:fold-<tag>.json` keeping KV-cache prefixes hot) / `expand`, and BM25 + 90-day time-decay L1/L0 memory with `dream` consolidation.
- **POSIX Heredoc-Aware 3-Tier Shell Policy & `twig improve`**: Quote-, heredoc-, and subshell-aware classifier (`Auto` / `Audit` / `Deny`), smart test/build output folding in `bash`, plus contrastive deletion-ablation `HarnessConfig` optimization (`twig improve`).

---

## 3-Tier Skill System & MCP Integration

```bash
twig skill list                         # Show Project (.twig/skills), Global Active, and Cold Vault skills
twig skill enable sharp-edges           # Activate a vault skill globally
twig skill enable my-skill --project    # Scope a skill to the current repository
twig skill add ./path/to/skill --enable # Atomically stage & import a SKILL.md bundle into the vault
twig skill doctor                       # Enforce frontmatter, <=500-line cap, Unicode safety, and shadow checks
```

- **Cold Vault = Zero Token Tax**: Keep 50+ specialized skills in `~/.local/share/twig-skills-vault` at `0` system-prompt tokens; invoke any vault skill on demand with `$skill-name` or `skill(name="...")`.
- **Lazy Stdio MCP & GUI/Browser Presets**: Configure servers in `.twig/mcp.json` or `~/.config/twig/mcp.json`, toggle live via `/mcp`, or add 1-click Browser/DevTools/Orca GUI presets in `twig web` Settings.

---

## Architecture

`twig` enforces a strict **acyclic 7-layer DAG** verified on every CI run by `tests/architecture.rs` (zero circular dependencies, `<= 1,650` lines per `.rs` file, decoupled leaf tool modules, bounded `AGENTS.md` budget, zero external bloat crates):

```text
  ┌──────────────────────────────────────────────────────────────────────┐
  │ Interfaces : tui (Ratatui) / web (cockpit+PTY+OpenRPC) / acp / cli   │
  ├──────────────────────────────────────────────────────────────────────┤
  │ Evaluation : eval (runner, improve, ablation, rci) / automation      │
  ├──────────────────────────────────────────────────────────────────────┤
  │ Runtime    : daemon / turn / tools (dap,lsp,artifact,..) / bot / ..  │
  ├──────────────────────────────────────────────────────────────────────┤
  │ Verify     : differential oracle replay & branch-coverage gates      │
  ├──────────────────────────────────────────────────────────────────────┤
  │ Model      : llm (OpenAI SSE, role router, cli:codex/agy/claude/..)  │
  ├──────────────────────────────────────────────────────────────────────┤
  │ Execution  : exec (process-group reaper, PTY/pipes, Linux bwrap)     │
  ├──────────────────────────────────────────────────────────────────────┤
  │ Foundation : config / record (BLAKE3 hash chain + flock) / control   │
  └──────────────────────────────────────────────────────────────────────┘
```

---

## CLI Reference & Environment Variables

### Commands

```text
twig chat [repo] [sid] [--plain]                 Interactive borderless TUI
twig web [--port 3426] [--bind H] [--relay URL] [--notify-webhook URL]
                                                 3-pane browser & mobile cockpit (openpty /pty, 3-ring telemetry, Bots, PWA)
twig api <list|schema|describe|call>             Self-describing OpenRPC control plane (sessions.*, clients.*, doc.*)
twig client <ls|inspect|call>                    Inspect or drive connected desktop/mobile clients (opt-in Remote Control)
twig events [--session SID] [--since SEQ]        Stream live NDJSON SSE events with Last-Event-ID replay
twig acp [--repo DIR]                            Agent Client Protocol (ACP) stdio server for Zed/JetBrains/Neovim
twig exec [flags] "<prompt>"                     Headless single-shot turn (--role/--model/--context-file/--auto-approve/-y/--cache/--output-schema/--check/--json/--events)
twig session <list|search|show|spawn|send|wait|diff|apply|archive|gc>
twig bot <list|create|show|chat|ask|new-chat|takeover|release|memory|item|import-orca>
twig verify [record] <journal.jsonl> <program>   Black-box 64-bit differential oracle recording & gating
twig eval [dir] [reps] [only]                    Isolated worktree benchmark runner
twig ladder <solo.jsonl> <team.jsonl> [--json]   RCI Equal-Budget Ladder grader (Levels 0..3)
twig rci <status|harvest|distill|gate>           Label-free role-card recursion & release gating
twig improve [dir] [rounds]                      Ablation-controlled harness.json optimizer
twig skill <list|enable|disable|add|doctor>      3-tier skill manager & security auditor
twig review [repo] <diff_file>                   Independent two-tier read-only diff reviewer
twig subagent [repo] [role] "<task>"             Run an isolated role subagent
twig automate [automation.json] [--once]         Unattended GitHub issue/PR maintenance loop
twig update [--check] [--force] [--version TAG]  SHA-256-verified in-place binary self-updater
twig guide                                       Print complete version-matched CLI, ACP, tool, bot & RCI guide
twig record <session.jsonl>                      Verify BLAKE3 session hash-chain integrity
twig doctor / twig selfcheck / twig config [init]
```

### Environment Variables

| Variable | Default | Purpose |
|---|---|---|
| `TWIG_BASE_URL` | `http://127.0.0.1:3425/v1` | OpenAI-compatible gateway endpoint (`magpie`, OpenRouter, LiteLLM, vLLM, Ollama) |
| `TWIG_API_KEY` | `magpie` | Gateway Bearer API key |
| `TWIG_MODEL` | *(saved `/model`)* | Override active model (`cli:codex`, `cli:agy`, `cli:claude`, `cli:gemini`, or gateway model ID) |
| `TWIG_ROLES` | *(saved `/roles`)* | JSON per-role map (`code`, `plan`, `advisor`, `reviewer`, `scout`) |
| `TWIG_EFFORT` | *(saved `/effort`)* | Reasoning effort (`off`, `low`, `medium`, `high`, `xhigh`) |
| `TWIG_WEB_URL` / `TWIG_WEB_TOKEN` | *(auto `web-server.json`)* | Override target `twig web` server for `twig api`, `twig client`, and `twig events` |
| `TWIG_NOTIFY_WEBHOOK` | *(saved `webhook.json`)* | Push notification URL (`ntfy.sh`, `Bark` `api.day.app`, `Slack`, `Discord`) |
| `TWIG_FILE_OPENER` | *(auto-detected)* | Editor URI scheme for clicked `file://` & `path:line` targets (`cursor`, `vscode`, `windsurf`, `zed`, `system`) |
| `TWIG_CONFIG` | `~/.config/twig/harness.json` | Custom `HarnessConfig` JSON path (`isolation`, `network`, `max_turns`, etc.) |
| `TWIG_SKILLS_DIR` / `TWIG_SKILLS_VAULT` | XDG / AppData defaults | Active global skills dir / zero-cost cold vault dir |
| `TWIG_WORKERS` / `TWIG_WALL_SECS` | `4` / `300` | Parallelism & wall-clock timeout for `twig eval` |
| `TWIG_REDUCED_MOTION` | `0` | Set `1` to disable smooth scroll & breathing animations |

---

## Quality Gates

```bash
cargo clippy --locked --all-targets -- -D warnings  # Zero compiler or clippy warnings
cargo test --locked --lib --test architecture       # Unit tests + 7-layer DAG & 1,650-line architecture gates
cargo run --quiet -- selfcheck                      # Deterministic offline invariant checks
for f in src/web/js/*.js; do node --check "$f"; done # Modular Web Cockpit JS syntax verification
node scripts/e2e_web.mjs                            # Real Headless Chrome CDP E2E regression test
```

## License

[MIT](LICENSE)
