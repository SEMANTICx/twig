# ✻ twig

**A high-discipline, gateway-neutral coding-agent harness in pure Rust — combining a Claude Code-caliber borderless TUI, Codex-style persistent subagent session thread trees, tamper-evident BLAKE3 session ledgers, clean-room differential verification, and Recursive Collective Intelligence (RCI).**

[![Platform](https://img.shields.io/badge/platform-Linux%20%7C%20macOS%20%7C%20Windows-D77757)](#platform-support)
[![Rust](https://img.shields.io/badge/rust-static%20single%20binary-DEA584)](#architecture)
[![License: MIT](https://img.shields.io/badge/license-MIT-80C08A)](LICENSE)

> **Bring any model or CLI agent, keep ironclad engineering discipline.** Point `twig` at any OpenAI-compatible gateway (default: `magpie`), route heterogeneous models per role (`code`, `plan`, `advisor`, `reviewer`, `scout`), or bridge local `cli:codex`, `cli:agy` (Antigravity CLI), `cli:claude`, and `cli:gemini` engines directly inside isolated Git worktrees.

---

## Contents

1. [Why `twig`?](#why-twig)
2. [How `twig` Compares (`twig` vs `Claude Code` vs `Codex CLI`)](#how-twig-compares)
3. [Installation](#installation)
4. [Quick Start](#quick-start)
5. [Interactive TUI (`twig chat`), Web Cockpit (`twig web`) & ACP (`twig acp`)](#interactive-tui-twig-chat)
6. [Subagent Thread Tree, Named Agents & External CLI Bridges (`codex`, `agy`, `claude`, `gemini`)](#subagent-thread-tree--external-cli-subagents)
7. [Recursive Collective Intelligence (RCI) & Multi-Agent Orchestration](#recursive-collective-intelligence-rci--multi-agent-orchestration)
8. [Verification, Isolation Transparency, Lossless Compaction & Self-Improvement](#verification-lossless-compaction--self-improvement)
9. [3-Tier Skill System & MCP Integration](#3-tier-skill-system--mcp-integration)
10. [Architecture](#architecture)
11. [CLI Reference & Environment Variables](#cli-reference--environment-variables)

---

## Why `twig`?

Most coding agents suffer from three structural failure modes: **vendor lock-in**, **unverified model claims** ("tests pass!" when nothing ran), and **shared-context multi-agent token waste**. `twig` solves all three in a single zero-dependency static binary (`<15ms` cold start, `~10 MB` RSS):

- **Claude Code-Caliber Terminal UX + Scientific Rendering** — Full-width request cards, `◆` assistant replies, native **mouse click-and-drag text selection & auto-copy** (CJK wide-char safe, no `Shift` needed), `Ctrl+O` result-focused tool folding, unfolded `● Update(file) +N -M` cards with **intra-line word-level diffs**, rich approval diff previews with inline rejection feedback (`Tab`), `Alt+Enter` queued follow-up pills (`↑` pops back to edit), `Ctrl+B` live backgrounding, `/btw` floating side-cards, **plus proportional multi-line GFM box tables (narrow-terminal card fallback), numbered `[n]` link footnotes, Unicode LaTeX math (`$...$` / `$$...$$`), and Mermaid/SVG diagrams**.
- **Codex-Style First-Class Subagent Session Thread Tree (0-Token Parent Isolation)** — Every subagent streams live reasoning, tool cards, and output out-of-band (`subagent.stream`) without spending a single token in the parent LLM context. Switch into any live or completed subagent thread via `/agent` (`v` in `Ctrl+T`/`↓`, `Tab` to cycle), **chat directly inside that subagent thread (`Enter`)**, and `/resume` automatically remounts the full parent-child thread tree.
- **Gateway-Neutral + Native CLI Bridges & Delta Handoff** — Mix and match OpenAI-compatible endpoints (`magpie`, OpenRouter, LiteLLM, vLLM) with local CLI subscriptions (`cli:codex`, `cli:agy`, `cli:claude`, `cli:gemini`, plus `:submodel` overrides like `cli:claude:opus` or `cli:codex:o3`) per role (`code`, `plan`, `advisor`, `reviewer`, `scout`), backed by per-engine `ProviderThread` bookmarks (same CLI engine reuses `--resume` state; switching models mid-thread syncs only unsynced delta turns with BLAKE3 prefix checks).
- **Two-Stage Lossless Compaction + Model-Driven Context Folding** — Stage 1 deterministically offloads large older tool outputs to `artifact:tool-<id>.txt` with zero LLM calls; Stage 2 folds rolling history into a bounded summary (`context-<blake3>.json`). Additionally, the model itself can proactively fold completed intermediate exploration turns via `memory(action="collapse", tag=..., summary=...)` (archiving raw turns to `artifact:fold-<tag>.json` for `memory(action="expand")` recall while keeping unchanged prefix KV caches 100% hot).
- **Evidence Over Claims & Isolation Transparency (`twig verify`, `Record`, `SANDBOX/WORKTREE/HOST`)** — Every session is written to a **BLAKE3 hash-chained JSONL ledger** (`twig record`), gated by project `check` / `check_on_change` hooks emitting structured `verification` receipts (workspace, command, exit code, diff stat), Stop Hooks (`exit 2` blocks completion and feeds diagnostics back), exact nanosecond Read-Before-Edit staleness stamps, explicit OS isolation badges (`SANDBOX` / `WORKTREE` / `HOST`) + `$HOME` Repo Map safety guard, and clean-room 64-bit-exact black-box differential oracle replay (`twig verify`).
- **Native Editor Protocol (`twig acp`) & Modular Web Cockpit (`twig web`)** — Connect Zed, JetBrains IDEs, or Neovim directly over ACP JSON-RPC 2.0 NDJSON stdio (concurrent `session/cancel`, full chronological `session/load` replay with reasoning & tool calls, strict `cwd` validation, persisted `plan` mode, and `_meta.verification`), or drive the zero-build 3-pane Web Cockpit (4 orthogonal editorial themes × Dark/Light/System, Style Swatch Gallery, unfoldable fabric dot-matrix swarm topology card, flush inline Generative UI diagrams, live 10-mode 128-particle 3D ProgressOrb, `/pin` focus files, and `?selection=` / `--context-file` IDE selection bridging).
- **Recursive Collective Intelligence (RCI), Live Peer Swarm Blackboard & Subagent DAGs** — Implements RCI (`arXiv:2611.32606`) + emergent peer swarm coordination (`s³`): concurrent foreground & background Git-worktree subagents broadcast active `slice` / `allowed_paths` claims and `path:line` facts over a **Live Peer Swarm Blackboard** to prevent duplicate work, with fast/deep `tier` presets (`fast` / `balanced` / `deep` / `auto`), custom `.twig/agents/<name>.md` specialists, automatic fail-closed DAG `depends_on` upstream patch propagation, `.twig/notes/<role>.md` protocol cards, **Equal-Budget Ladder** grading (`twig ladder`), and **label-free gated recursion** (`twig rci`).

---

## How `twig` Compares

| Capability | `twig` | `Claude Code CLI` | `Codex CLI` |
|---|---|---|---|
| **Runtime Footprint** | **Single static Rust binary** (`musl`, `<15ms` boot, `~10 MB` RAM) | Node.js + Ink React TUI (~100+ MB RAM) | Rust TUI (Apache-2.0) |
| **Model & Vendor Freedom** | **Any OpenAI gateway + per-role routing + `cli:codex`/`cli:agy`/`cli:claude`/`cli:gemini` bridges** | Coupled to Anthropic Messages protocol | Coupled to OpenAI Responses API |
| **Editor & Cockpit Surfaces** | **TUI + modular zero-build `twig web` (4 themes, inline visuals, Chrome E2E) + native `twig acp` (Zed/JetBrains/Neovim) + `--context-file` / `?selection=`** | VS Code / JetBrains extensions + Ink TUI | VS Code extension + Rust TUI |
| **Subagent UX & Isolation** | **Persistent `parent_sid` thread tree (`/agent`, `v`, `Tab`, direct child chat) + `.twig/agents/*.md` + DAG `depends_on` patch propagation + explicit `SANDBOX/WORKTREE/HOST` badges** | Subagent tool counters & summary cards | First-class session thread switcher (`/agent`) |
| **Context Compaction** | **2-stage lossless** (`artifact:tool-*.txt` addressable line-by-line + folded summary + `/pin` focus files) | LLM `/compact` summary + prompt cache | Responses API state chaining + truncation |
| **Audit & Verification** | **BLAKE3 tamper-evident chain + structured `verification` receipts + black-box `twig verify` + RCI Ladder + ablation-gated `twig improve`** | Permissions + Hooks | Kernel Landlock / Seatbelt sandbox |

---

## Installation

### 1. One-Line Prebuilt Installer (No Login Required)

**Linux & macOS:**
```bash
curl -fsSL https://raw.githubusercontent.com/SEMANTICx/twig-dist/main/install.sh | sh
```

**Windows (PowerShell):**
```powershell
irm https://raw.githubusercontent.com/SEMANTICx/twig-dist/main/install.ps1 | iex
```

> Verifies SHA-256 checksums (`sha256sum`, `shasum`, or `openssl`) against release digests on [`SEMANTICx/twig-dist`](https://github.com/SEMANTICx/twig-dist) and installs to `~/.local/bin/twig` (or `%LOCALAPPDATA%\twig\bin`). Pin a release via `TWIG_VERSION=v0.2.1`.

### Updating `twig`

```bash
twig update --check            # Check whether a newer prebuilt release is available
twig update                    # Download, verify SHA-256, and atomically replace twig in-place
twig update --version v0.2.1   # Pin or roll back to a specific release tag
```

### 2. Build from Source

```bash
git clone https://github.com/SEMANTICx/twig.git
cd twig
cargo build --release --locked
install -Dm755 target/release/twig ~/.local/bin/twig
```

### Platform Support

| Platform | TUI & Core Loop | Shell & Process Cleanup | Clipboard (Text / Image) | Worktree & OS Sandbox |
|---|---|---|---|---|
| **Linux** (`x86_64` static `musl`, `aarch64`) | Full | `sh -c`, `waitid` pgid tree reaper | Native drag-copy + OSC 52 + `wl-copy` / `wl-paste` | Subagents auto-use Git worktree + `bwrap` (`--ro-bind` for RO roles); main `bwrap` opt-in (`isolation: true`) |
| **macOS** (`arm64`, `x86_64`) | Full | `sh -c`, process-group cleanup | Native drag-copy + OSC 52 + `pbcopy` / `pngpaste` | Git worktree + read-only tool guard |
| **Windows** (`x86_64-msvc`) | Full (Windows Terminal) | `cmd /C`, `taskkill /T /F` | Native drag-copy + OSC 52 + `clip` / PowerShell | Git worktree + read-only tool guard |
| **Mobile SSH / Termux** | Responsive down to `32 cols` + `twig web` | Host shell | OSC 52 | Host isolation |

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

# 4. Launch the modular 3-pane browser & mobile cockpit (SSE streaming, 4 editorial palettes, inline visuals, isolation badge)
twig web --port 3426

# 5. Connect Zed, JetBrains, or Neovim via Agent Client Protocol (ACP)
twig acp --repo /path/to/your/repo

# 6. Run headless in CI or scripts with an IDE selection slice and an external acceptance gate
twig exec --context-file src/parser.rs:120-165 --check "cargo test --quiet" --json "Fix off-by-one bounds bug in parser"
```

---

## Interactive TUI (`twig chat`)

```text
  ✻ twig 0.2.0  ~/Dev/twig
    skills 11 (+27 vault)  ·  docs AGENTS.md  ·  mcp 0  ·  sandbox off

    ▎
    ▎  ❯ Audit context compaction and fix budget overflow on 200-tool runs
    ▎

    ▸ 14 tools (9 read · 3 search · 2 bash)  3s · ^O expand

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

    ↳ Queued  Run full test suite next   (↑ edit · /unqueue)
    ✻ Running 2 subagents  (12s · queued:1 · esc interrupt · ^B bg · enter steer · alt+enter queue)
    ─────────────────────────────────────────────────────────────────────────────────────────
    ❯ Type steering guidance and press Enter (or Esc to interrupt)…
    ─────────────────────────────────────────────────────────────────────────────────────────
    ◈ Subagents  ·  2 running · 1 done  (↓ / ^T inspect)
      ✦  reviewer*   verify budget synthesis turn · Read(runtime/turn.rs) · 4 tools · t2  8s
      ✦  scout*      check drawer keybindings · Grep(OverlayPicker) · 3 tools · t1        5s
    ✻ twig (main) +42 -11 · gpt-5.4 high · ctx 38% · 48.2k tok · cache 81%   ^O tools · Shift+Tab · ^T · ?
```

### Composer Modes & Inline Prefixes

| Prefix | Visual Mode & Behavior |
|---|---|
| *(plain text)* | **Chat / Steer / Subagent Thread Mode (`❯`)** — Sends a new turn when idle, injects mid-turn **steering guidance** while running, or **messages the viewed subagent directly** when inside `/agent` view |
| `/` | **Slash Palette** — Fuzzy-filtered command menu (`Enter` executes zero-arg commands immediately; `Tab` autocompletes) |
| `@` | **Context & Line-Slice Mention** — `@src/lib.rs`, **exact line slices `@src/lib.rs#L10-50` (`:10-50`)**, inline images `@shot.png`, or live git/shell state (`@diff`, `@staged`, `@last`) |
| `$` | **Zero-RTT Skill Invocation** — Autocompletes active & cold-vault skills (`$ui-sdk`), injecting the skill body on send |
| `!` | **Cyan Local Bash Mode (`$`)** — Morphs composer to cyan `! bash mode`; executes locally in `0` tokens and exposes output to `@last` |
| `#` | **Lavender Memory Mode (`♯`)** — Morphs composer to `# memory mode`; `Enter` opens a 1-key picker to append the rule to `.twig/preferences.md` (repo) or `~/.config/twig/preferences.md` (global) |

### Keyboard Workflow & Slash Commands

| Shortcut / Command | Action |
|---|---|
| **Mouse Single-Click / `/open`** | **Click-to-Jump Links & `path:line`**: click any URL, `[n]` link footnote, `file://#L12`, or `src/foo.rs:42` in the TUI (or run `/open [n\|url\|path:line]`) to open in browser or `cursor://` / `vscode://` / `zed://` (`TWIG_FILE_OPENER`) |
| **Mouse Left-Drag** | **Native Highlight & Auto-Copy**: drag directly across any CJK/ASCII text to highlight and copy via OSC 52 + system clipboard (`Ctrl+C` copies & clears without interrupting; `Alt+M` toggles mouse capture) |
| `/agent` (`v` in `^T`/`↓`, `Tab`, `Esc`) | **Live Subagent Thread Switcher**: enter any running/completed subagent's live stream (`v`/`→`), `Tab` cycle parallel agents, `Enter` chat directly with that child session, `Esc` return to main |
| `Shift+Tab` | **3-Mode Permission Cycle**: `Auto-Accept Edits` (default) ⇄ `◈ Plan Mode` (read-only) ⇄ `🔒 Review Edits` (diff approval before every edit) |
| `Ctrl+O` / `/expand` | Toggle **Result-Focused Folding** (collapses finished exploration bursts & intermediate thoughts; keeps Requests, `Update` diffs & Replies) |
| `Alt+Enter` / `↑` | **Queue Follow-Up Prompt** while busy (`↳ Queued` pill above composer); press **`↑` in an empty composer** to pop it back for editing |
| `Ctrl+B` | **Detach to Background**: detaches a slow foreground `bash` command into an async session background process without killing it |
| `Ctrl+T` / `↓` | **Subagents & Background Tasks Drawer**: inspect tool counts/traces (`Enter`), press **`v`/`→`** to open live subagent view, or **`x`** to kill a background task |
| `Tab` / `3` *(in Approval)* | **Inline Rejection Feedback**: type instructions directly on Option 3 (`Tell twig instead: ...`) so the model pivots immediately |
| `/btw <question>` | **Floating Ephemeral Side-Card**: answers above the composer reusing KV cache with zero history/transcript pollution (`Esc`/`Space` dismisses) |
| `Esc×2` / `/rewind` / `/fork` / `/undo` | Rewind turns (`r` restores Git worktree tree snapshot; `f` forks session) / fork branch session / revert last file edit |
| `/pin <files...>` / `/unpin` / `/pins` | **Session Focus Perimeter**: pin 1..6 repo-confined files into context across turns without invalidating the frozen `system[0]` prompt-cache prefix |
| `/goal <objective>` | **Autonomous Closed-Loop Goal**: grounds in code, tracks `todo` waves without mid-run pauses, and finishes with an automatic blocker-gated `/review --fix` pass |
| `/plan` → `/go` / `/dual-plan <goal>` | Explore read-only on `plan` model then `/go` to execute on `code` / blind `plan` × `advisor` synthesis |
| `/roles` / `/operator` / `/study` | Configure per-role models / toggle multi-agent Operator coordinator mode / toggle REA epistemic provenance (`[Observed]`/`[Inferred]`) |
| `/diff` / `/review [--fix]` / `/walkthrough` / `/apply <sid>` | Line-numbered diff / independent read-only review (`--fix` auto-repairs concrete `blockers` up to 2 rounds; ignores `suggestions`) / architecture walkthrough / apply a `code` subagent patch |
| `/commit [hint]` / `/pr` / `/worktree` | Repo-style smart commit (zero AI trailers) / push & open PR / live mid-session handoff to an isolated Git worktree |
| `/mcp` / `/skills` / `/blackboard` / `/verify` / `/evolve` | Manage MCP servers / 3-tier skills / inspect RCI fact blackboard / verify BLAKE3 hash chain / propose session learnings |
| `Ctrl+F` / `Ctrl+R` / `Ctrl+G` / `Alt+Y` / `Alt+V` | CJK-safe transcript search / fuzzy prompt history / `$EDITOR` draft / copy code (`Alt+Shift+Y` full reply) / paste clipboard image |

### Modular Web Cockpit (`twig web`) & ACP Editor Bridge (`twig acp`)

- **`twig web`**: Zero-build modular frontend (`src/web/js/{state,markdown,timeline,orb,settings,composer}.js`) served with `HttpOnly; SameSite=Strict` cookie auth, `X-Twig-Csrf` + strict `Origin` checks, and `frame-ancestors 'none'`:
  - **4 Orthogonal Editorial Palettes & `Ctrl+K` Live Preview**: `Twig Studio` (Midnight Sapphire & Indigo), `Pure Obsidian` (OLED Carbon & Platinum), `Claude Organic` (Roasted Umber, Cotton Parchment & Terracotta), and `Codex Mineral` (Nordic Cypress, Celadon & Jade) across Dark, Light, and System modes, with instant `Ctrl+K` live preview (Esc restores).
  - **Style Swatch Gallery, Evidence Strip, `/pin` Bar & Lineage Mini-Graph**: Visual skills with `swatches`/`mood`/`sample_font` frontmatter and Layer-3 `references/*.md` render as Pantone specimen cards (`Use Once ($)` / `Lock Project`); active `/pin` files appear as interactive capsules above the composer; verified turns show expandable single-line monospace receipts; Inspector renders an SVG Lineage branch mini-graph + isolation tier pill (`SANDBOX` / `WORKTREE` / `HOST`); Diff Dock tracks reviewed file progress + risk stripes.
- **`twig acp [--repo DIR]`**: Full Agent Client Protocol (ACP) JSON-RPC 2.0 NDJSON stdio server:
  - Strict protocol version negotiation (`SUPPORTED_ACP_PROTOCOL_VERSION = 1`) and explicit `cwd` validation (never silently falls back to another repo when an invalid `cwd` is passed).
  - Concurrent dual-thread stdio loop so IDE Stop (`session/cancel`) interrupts active LLM streams and tools immediately and returns `stopReason: "cancelled"`.
  - Complete chronological `session/load` replay (all messages, thoughts, `tool_call` / `tool_call_update`, `plan` todos, persisted `plan`/`code` mode, and explicit error on unknown session IDs).

---

## Subagent Thread Tree & External CLI Subagents

`twig` can dispatch subagents either through your configured OpenAI-compatible gateway **or** by driving local **Codex CLI (`codex`)**, **Antigravity CLI (`agy`)**, **Claude Code CLI (`claude`)**, and **Gemini CLI (`gemini`)** binaries inside isolated Git worktrees:

| Runner Spec | Underlying Binary & Flags | Read-Only Roles (`scout`/`advisor`/`reviewer`) | Writable Roles (`code`/`test` in isolated Git worktree) |
|---|---|---|---|
| `cli:codex` or `cli:codex:<model>` | `codex exec --skip-git-repo-check -C <wt>` | `--sandbox read-only` | `--full-auto` (+ automatic `subagent-<sid>.patch` capture) |
| `cli:agy` or `cli:agy:<model>` | `agy -p <task> --disable-slash-commands` | `--mode plan` | `--dangerously-skip-permissions` (inside detached `<sid>-wt`) |
| `cli:claude` or `cli:claude:<model>` | `claude -p <task>` | `--permission-mode plan` | `--dangerously-skip-permissions` (inside detached `<sid>-wt`) |
| `cli:gemini` or `cli:gemini:<model>` | `gemini -p <task>` | prompt-enforced read-only | `--yolo` (inside detached `<sid>-wt`) |

### Three Ways to Invoke External CLIs as Subagents

1. **Per-Role Persistent Routing (`/roles` in TUI or `TWIG_ROLES` env)**:
   ```text
   # Inside twig chat:
   /roles reviewer cli:codex
   /roles scout cli:agy
   /roles advisor cli:claude:opus
   ```
   Or via environment variable:
   ```bash
   export TWIG_ROLES='{"code":"gpt-5.4","reviewer":"cli:codex","advisor":"cli:claude","scout":"cli:agy"}'
   ```
2. **Per-Call Override by the Parent Agent (`subagent` tool `model` parameter)**:
   Ask in chat: *"派三个并行 scout 子代理分别用 `cli:codex`、`cli:agy`、`cli:claude` 交叉审阅这个仓库"* — the parent agent passes `model="cli:codex"`, `model="cli:agy"`, `model="cli:claude"` to `subagent(...)`, streaming their output live into `/agent` threads at `0` parent context tokens.
3. **Direct CLI Subcommand**:
   ```bash
   TWIG_MODEL=cli:codex twig subagent . reviewer "Audit uncommitted diff for security regressions"
   TWIG_MODEL=cli:agy   twig subagent . scout    "Trace how session recovery validates file stamps"
   ```

4. **Repo-Defined Named Subagents & DAG Patch Propagation (`.twig/agents/<name>.md`)**:
   Define project specialists in `.twig/agents/<name>.md` (or `.claude/agents/<name>.md`) with YAML frontmatter (`role`, `model`, `effort`, `disallowed_tools`) and invoke them via `subagent(agent="security-auditor", task="...")`. In multi-step `tasks: [{id, role, task, depends_on: ["..."]}]`, downstream isolated worktrees automatically receive validated patches from upstream `code`/`test` subagents (fail-closed against symlinks, control-plane paths, and secret files).

---

## Recursive Collective Intelligence (RCI) & Multi-Agent Orchestration

Inspired by **Recursive Collective Intelligence** (*He et al., Stanford / UC Berkeley / NVIDIA, arXiv:2611.32606*), `twig` treats multi-agent collaboration as a rigorous budget-accounted engineering discipline rather than unstructured roleplay:

### 1. Why Shared-Context Debate Wastes Tokens — and How `twig` Fixes It
When 4 agents read the same context and debate conclusions, accuracy stays at or below equal-budget majority vote ($V(n_B)$) while burning $3\text{–}6\times$ the tokens. Genuine **Level 3 Collective Emergence** ($P_{\text{team}} > \text{pass@}n_B$) happens when agents inspect **disjoint slices** and forward **verbatim `path:line` facts** onto a shared blackboard:

- **Disjoint `slice` + `Blackboard` (`subagent` tool & `/operator`)**:
  Parallel `subagent` calls take an explicit `slice` (e.g. `"src/runtime/*"` vs `"src/tui/*"`) in isolated Git worktrees (`--ro-bind` in `bwrap` for `scout`/`advisor`/`reviewer` on Linux). Decisive `path:line` & `[Observed]` facts are automatically harvested onto the session's **RCI Split-Fact Blackboard** (`/blackboard`) and forwarded to downstream waves.
- **Role Protocol Cards (`.twig/notes/<role>.md`)**:
  Compact (`<= 1,200` chars) per-role protocol cards (`scout`, `code`, `test`, `advisor`, `reviewer`) are injected automatically into subagents — zero prompt cost when absent, cutting coordination overhead by >40% when active.

### 2. Equal-Budget Ladder (`twig ladder`) & Label-Free Gated Recursion (`twig rci`)

```bash
# 1. Run solo baseline (4 reps) and collective team on the same eval suite
twig eval evals 4 > solo_log.txt
twig ladder solo_results.jsonl team_results.jsonl
```

`twig ladder` grades collective runs against solo runs at matched completion-token budget $n_B = B_{\text{team}} / B_{\text{solo}}$:
- **Level 0**: $P_{\text{team}} \le P_1$ *(net coordination tax)*
- **Level 1**: $P_1 < P_{\text{team}} \le V(n_B)$ *(beats 1 agent, within majority vote)*
- **Level 2**: $V(n_B) < P_{\text{team}} \le \text{pass@}n_B$ *(beats vote, within independent oracle selection)*
- **Level 3**: $P_{\text{team}} > \text{pass@}n_B$ *(genuine collective emergence + equivalent solo budget savings $n_{\text{eq}}$ & exact sign-test $p$-value)*

```bash
# 2. Harvest ONLY BLAKE3-valid, auto-verified collective sessions (zero human labels)
twig rci harvest

# 3. Distill anti-overfit-checked role cards into .twig/notes/{scout,code,test,advisor,reviewer}.md
twig rci distill --online

# 4. Gate generation promotion (requires 0 regressions on solved tasks + accuracy or >=15% budget win)
twig rci gate solo_results.jsonl gen0_team.jsonl gen1_team.jsonl
```

---

## Verification, Lossless Compaction & Self-Improvement

- **Clean-Room Differential Replay (`twig verify`)**:
  Record I/O behavior from a reference binary or legacy script (`twig verify record journal.jsonl ./legacy_bin --raw`), then wire `--journal journal.jsonl` into `twig` (`--min-cases >= 1`, exact 64-bit integer comparison) so the agent cannot finish until the candidate binary matches every recorded case.
- **Protected `HarnessConfig` Optimizer (`twig improve`)**:
  Splits tasks into `train` and unreachable `heldout`, diagnoses failure modes via contrastive variance, runs **deletion ablations** so dead prompt prose is never added, blocks task-token leakage (`lint`), and promotes changes only when heldout gates pass without regressions.
- **Three-Tier Shell Policy (`src/runtime/policy.rs`)**:
  Quote- and subshell-aware token classifier (recursively inspecting `$(...)`, backticks, `<(...)`, and subshells, failing closed on unbalanced syntax): `Auto` (shape-cached read-only commands fan out in parallel), `Audit` (ordinary build/test commands run immediately and log to ledger), and `Deny` (destructive commands like `rm -rf /`, `git push --force`, `git reset --hard`, sensitive secrets like `.env`/`~/.ssh/id_rsa`, or `.twig` control-plane writes pause for explicit human approval).

---

## 3-Tier Skill System & MCP Integration

```bash
twig skill list                         # Show Project (.twig/skills), Global Active, and Cold Vault skills
twig skill enable sharp-edges           # Activate a vault skill globally
twig skill enable my-skill --project    # Scope a skill to the current repository
twig skill add ./path/to/skill --enable # Atomically stage & import a SKILL.md bundle into the vault
twig skill doctor                       # Enforce frontmatter, <=500-line cap, and shadow checks
```

- **Cold Vault = Zero Token Tax**: Keep 50+ specialized skills in `~/.local/share/twig-skills-vault` at `0` system-prompt tokens; invoke any vault skill on the fly with `$skill-name` in `twig chat` or `skill(name="...")`.
- **Lazy Stdio MCP (`mcp` tool & `/mcp`)**: Configure servers in `.twig/mcp.json` or `~/.config/twig/mcp.json`; toggle live with `/mcp enable <name>` / `/mcp disable <name>`.

---

## Architecture

`twig` enforces a strict **acyclic 7-layer DAG** verified on every CI run by `tests/architecture.rs` (zero circular dependencies, `<= 1,650` lines per `.rs` file, narrow module interfaces, zero external bloat crates):

```text
  ┌──────────────────────────────────────────────────────────────────────┐
  │ Interfaces : tui (Ratatui) / web (cockpit) / acp (stdio) / automate  │
  ├──────────────────────────────────────────────────────────────────────┤
  │ Evaluation : eval (runner, improve, ablation, trajectory, rci)       │
  ├──────────────────────────────────────────────────────────────────────┤
  │ Runtime    : daemon / turn / tools / subagent / context / policy     │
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
twig web [--port 3426] [--bind 127.0.0.1]        3-pane modular browser & mobile cockpit (4 themes, SSE, inline visuals)
twig acp [--repo DIR]                            Agent Client Protocol (ACP) stdio server for Zed/JetBrains/Neovim
twig update [--check] [--force] [--version TAG]  SHA-256-verified in-place binary self-updater
twig guide                                       Print complete version-matched CLI, ACP, subagent, hook & RCI reference guide
twig exec [flags] "<prompt>"                     Headless single-shot execution (--role/--model/--context-file/--check/--json/--events)
twig session <list|search|show|spawn|send|diff|apply|archive|gc>
twig verify [record] <journal.jsonl> <program>   Black-box differential oracle recording & gating (--min-cases >= 1)
twig eval [dir] [reps] [only]                    Isolated worktree benchmark runner
twig ladder <solo.jsonl> <team.jsonl> [--json]   RCI Equal-Budget Ladder grader (Levels 0..3)
twig rci <status|harvest|distill|gate>           Label-free role-card recursion & release gating
twig improve [dir] [rounds]                      Ablation-controlled harness.json optimizer
twig skill <list|enable|disable|add|doctor>      3-tier skill manager
twig review [repo] <diff_file>                   Independent two-tier read-only diff reviewer
twig subagent [repo] [role] "<task>"             Run an isolated role subagent
twig automate [automation.json] [--once]         Unattended GitHub issue/PR maintenance loop
twig record <session.jsonl>                      Verify BLAKE3 session hash-chain integrity
twig doctor / twig selfcheck / twig config [init]
```

### Environment Variables

| Variable | Default | Purpose |
|---|---|---|
| `TWIG_BASE_URL` | `http://127.0.0.1:3425/v1` | OpenAI-compatible gateway endpoint (`magpie`, OpenRouter, LiteLLM, etc.) |
| `TWIG_API_KEY` | `magpie` | Gateway Bearer API key |
| `TWIG_MODEL` | *(saved `/model`)* | Override active model (`cli:codex`, `cli:agy`, `cli:claude`, `cli:gemini`, or gateway model ID) |
| `TWIG_ROLES` | *(saved `/roles`)* | JSON per-role map (`code`, `plan`, `advisor`, `reviewer`, `scout`) |
| `TWIG_EFFORT` | *(saved `/effort`)* | Reasoning effort (`off`, `low`, `medium`, `high`, `xhigh`) |
| `TWIG_FILE_OPENER` | *(auto-detected)* | Editor URI scheme for clicked `file://` & `path:line` targets (`cursor`, `vscode`, `windsurf`, `zed`, `system`) |
| `TWIG_CONFIG` | `~/.config/twig/harness.json` | Custom `HarnessConfig` JSON path (`isolation`, `network`, `max_turns`, etc.) |
| `TWIG_SKILLS_DIR` / `TWIG_SKILLS_VAULT` | XDG / AppData defaults | Active global skills dir / zero-cost cold vault dir |
| `TWIG_WORKERS` / `TWIG_WALL_SECS` | `4` / `300` | Parallelism & wall-clock timeout for `twig eval` |
| `TWIG_REDUCED_MOTION` | `0` | Set `1` to disable smooth scroll & breathing animations |

---

## Quality Gates

```bash
cargo clippy --all-targets -- -D warnings       # Zero compiler or clippy warnings
cargo test --lib --test architecture            # Unit tests + 7-layer DAG & 1,650-line architecture checks
cargo run --quiet -- selfcheck                  # Deterministic offline invariant checks
node scripts/e2e_web.mjs                        # Real Headless Chrome CDP E2E regression test
```

## License

[MIT](LICENSE)
