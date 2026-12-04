# ✻ twig — Official Binary Distribution

**A high-discipline, gateway-neutral coding-agent harness in pure Rust — combining a borderless TUI (`twig chat`), zero-build 3-pane Web & Mobile Cockpit (`twig web` with `openpty` `/pty`, 3-ring telemetry, Specialist Bots & PWA), OpenRPC control plane (`twig api` / `twig client` / `twig events`), native ACP editor server (`twig acp`), pure-stdlib DAP debugger, isolated Git worktree subagent DAGs, BLAKE3 hash-chained session ledgers, and clean-room differential verification (`twig verify`).**

> This repository hosts **official prebuilt binaries, SHA-256 checksums, and zero-login one-line installers** for `twig` across Linux, macOS, and Windows.

---

## One-Line Install (No Login Required)

### Linux & macOS

```bash
curl -fsSL https://raw.githubusercontent.com/SEMANTICx/twig-dist/main/install.sh | sh
```

Pin a specific version or custom install directory:

```bash
curl -fsSL https://raw.githubusercontent.com/SEMANTICx/twig-dist/main/install.sh | TWIG_VERSION=v0.4.8 sh
```

### Self-Updating

Once installed, update in-place at any time with SHA-256 verification:

```bash
twig update --check            # Check for newer releases
twig update                    # Download, verify SHA-256, and atomically update binary
twig update --version v0.4.8   # Pin or roll back to a specific tag
```

### Windows (PowerShell)

```powershell
irm https://raw.githubusercontent.com/SEMANTICx/twig-dist/main/install.ps1 | iex
```

### Supported Targets

| OS | Architecture | Release Artifact |
|---|---|---|
| **Linux** (static `musl`, zero `glibc` dependency) | `x86_64` | `twig-v*-x86_64-unknown-linux-musl.tar.gz` |
| **Linux** | `aarch64` / `arm64` | `twig-v*-aarch64-unknown-linux-gnu.tar.gz` |
| **macOS** (Apple Silicon) | `arm64` | `twig-v*-aarch64-apple-darwin.tar.gz` |
| **macOS** (Intel) | `x86_64` | `twig-v*-x86_64-apple-darwin.tar.gz` |
| **Windows** | `x86_64` | `twig-v*-x86_64-pc-windows-msvc.zip` |

Every release includes per-archive `.sha256` digests and `SHA256SUMS.txt` verified automatically during installation (`sha256sum`, `shasum`, or `openssl`).

---

## Highlights (`v0.4.8`)

- **2D Unicode Math Engine (TUI) & Native MathML (Web)** — Full baseline-aligned 2D terminal math layout (`cases` tall `⎧ ⎨ ⎩` braces, multi-column `aligned`/`align` `=` alignment, tall matrix brackets, stacked `\frac` vinculums, 2D radicals, Typst dual-syntax, and streaming auto-balancing) paired with zero-dependency TeX+Typst MathML in Web.
- **FreeHand Architecture Parity (`--minimal`, `Adaptive`, Editable `transcript.json`)** — Pure ~200-word `--minimal` frontier mode, adaptive DiD tier routing, directly editable `transcript.json` with automatic 400 rollback, async `tools_gate` snapshot, `.twig/commands/*.md`, `twig mcp` / `twig stats` / `twig check`, `/context`, hash-anchored edits, and per-hunk `Revert Hunk`.
- **Antigravity 4.x CLI Discovery, Editorial Side Chat & C1 GPU Motion** — Dynamic `agy models` discovery (`Neon`, `Carbon`, `Hydrogen`, `Argon`, `Orchestrator`, `Opus 5.5`, `Sonnet 4.6`), per-session Side Chat (`/btw`) with quick prompts & insert-to-main, elastic segmented filter bar, live waveform Voice Input, Turn Cache Waterfall, and C1 GPU spring transitions.

- **Single Static Binary (`<15ms` startup, `~10 MB` RAM)** — Zero Node.js or Python runtime dependencies.
- **Pure-Stdlib DAP Debugger (`dap`), Compiler LSP (`outline`) & Causal Exec Cache** — Step through `lldb-dap`, `gdb --interpreter=dap`, `dlv dap`, and `debugpy` breakpoints/stacks/locals with zero external crates, query `outline` symbols/xrefs/deps/diagnostics, fold noisy passing test output in `bash`, and cache deterministic headless runs with `twig exec --cache`, `--auto-approve` (`-y`), and `--output-schema`.
- **Zero-Build Web & Mobile Cockpit (`twig web`)** — Draggable adaptive sidebar (`176-460px` + `<132px` magnetic snap to `56px` rail), real **`libc::openpty` streaming Web PTY (`+ PTY` / `/pty`)**, **Powertools 3-Ring Telemetry** (Context category drill-downs, log-scale Speedometer + `TTFT`/`Out`/`Retry` sparkline, rolling `5h`/`7d` Dual Quota ring, 16 currencies), **Specialist Bots (`@bot` & `twig bot`)**, Clean-room `lastGood` streaming visual cache & non-fighting scroll, Noise_NK E2EE `--relay`, `/api/preview/<port>`, standalone PWA `/manifest.webmanifest`, and native `ntfy.sh` / `Bark` / `Slack` / `Discord` mobile push notifications.
- **Self-Describing OpenRPC Control Plane & Recursive Session Trees** — Drive `twig api <list|schema|describe|call>`, `twig client <ls|inspect|call>` (with opt-in Remote Control and **Foreign Draft Guard** `draft_guard`), optimistic-concurrency CAS `doc.get`/`doc.set`/`doc.list`, `twig events` (`Last-Event-ID` ring replay), and `twig session wait <SID> --recursive`.
- **Gateway-Neutral + Multi-CLI, Live Peer Blackboard & Subagent DAGs** — Connect any OpenAI-compatible gateway (`TWIG_BASE_URL` / `TWIG_API_KEY`) with verbatim `thought_signature` / `reasoning_details` pass-through and empty-stream/`90s` stall retry, bridge local `cli:codex`, `cli:agy`, `cli:claude`, and `cli:gemini` engines with per-engine `ProviderThread` delta handoff, coordinate subagents over a live peer swarm blackboard, and chain isolated worktrees with `depends_on` patch propagation.
- **Borderless TUI (`twig chat`) & Native ACP (`twig acp`)** — Clean-room composer ergonomics (atomic `[Pasted #N - M lines]` pills with cursor stepping & two-stage `Armed` deletion, `750ms` coalescing `Ctrl+Z`/`Ctrl+Y` Undo/Redo, multiline sticky `GoalCol`, path/CJK subword motion, smart pairs), native mouse drag-to-copy, `/agent` child thread switcher, `/pin` focus files, and full Agent Client Protocol stdio support for Zed, JetBrains IDEs, and Neovim.
- **Evidence, Isolation Transparency & Model-Driven Context Folding** — Explicit `SANDBOX` / `WORKTREE` / `HOST` badges, 2-stage lossless compaction (`artifact:tool-*.txt`) + model `spans`/`collapse`/`expand`, BLAKE3 tamper-evident session ledger (`twig record`), RCI Equal-Budget Ladder (`twig ladder` / `twig rci`), and 64-bit-exact clean-room differential verification (`twig verify`).

---

## Quick Start

```bash
# 1. Verify environment, isolation tier, skills, and gateway configuration
twig doctor
twig selfcheck

# 2. Launch interactive TUI inside any Git repository
twig chat

# 3. Launch 3-pane browser & mobile cockpit
twig web --port 3426

# 4. Connect Zed, JetBrains, or Neovim via Agent Client Protocol (ACP)
twig acp --repo /path/to/your/repo

# 5. Print complete version-matched CLI, ACP, tool, bot & hook reference guide
twig guide

# 6. Run non-interactive single-shot execution with IDE slice, causal cache, and acceptance check
twig exec --context-file src/parser.rs:120-165 --cache --check "cargo test" --json "Fix failing edge case and verify"
```

### Essential `twig chat` Shortcuts

| Key / Prefix | Action |
|---|---|
| `/` / `@file#L10-50` / `$skill` / `!cmd` / `#note` | Slash commands, file/line-slice context, zero-token vault skill invoke, local Bash mode, quick memory save |
| `/pin <files...>` / `/unpin` / `/pins` | Pin 1..6 focus files into session context without mutating the frozen `system[0]` prompt-cache prefix |
| `Ctrl+Z` / `Ctrl+Y` / Pill `Backspace`x2 | `750ms`-coalesced composer Undo/Redo and two-stage `Armed` deletion on `[Pasted #N]` pills |
| **Mouse Left-Drag** | Highlight & auto-copy text directly (CJK wide-char safe; `Alt+M` toggles mouse capture) |
| `/agent` (`v` in `^T`/`↓`, `Tab`, `Esc`) | Switch into live/completed subagent thread, `Tab` cycle, `Enter` chat directly, `Esc` return to main |
| `Shift+Tab` | Cycle `Auto-Accept Edits` <-> `Plan (read-only)` <-> `Review Edits (diff approval)` |
| `Ctrl+O` | Expand / fold intermediate tool outputs |
| `Ctrl+B` / `Ctrl+T` (`↓`) | Detach running Bash command to background / open Subagents & Tasks drawer |
| `Alt+Enter` / `↑` | Queue follow-up prompt while busy / pop queued prompt back into input to edit |
| `Esc×2` / `/btw <q>` | Rewind chat & Git worktree snapshot / ask ephemeral floating side question |

### Gateway & Role Configuration

Set environment variables or use `/model` and `/roles` inside `twig chat`:

```bash
export TWIG_BASE_URL="http://127.0.0.1:3425/v1"   # Any OpenAI-compatible /v1 endpoint
export TWIG_API_KEY="your-api-key"
export TWIG_MODEL="gpt-5.4"                       # Or cli:codex / cli:agy / cli:claude / cli:gemini
export TWIG_ROLES='{"reviewer":"cli:codex","scout":"cli:agy","advisor":"cli:claude"}'
```
