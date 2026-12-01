# ✻ twig — Official Binary Distribution

**A high-discipline, gateway-neutral coding-agent harness in pure Rust — combining a borderless TUI (`twig chat`), modular zero-build Web Cockpit (`twig web`), native ACP editor server (`twig acp`), isolated Git worktree subagent DAGs, BLAKE3 hash-chained session ledgers, and clean-room differential verification (`twig verify`).**

> This repository hosts **official prebuilt binaries, SHA-256 checksums, and zero-login one-line installers** for `twig` across Linux, macOS, and Windows.

---

## One-Line Install (No Login Required)

### Linux & macOS

```bash
curl -fsSL https://raw.githubusercontent.com/SEMANTICx/twig-dist/main/install.sh | sh
```

Pin a specific version or custom install directory:

```bash
curl -fsSL https://raw.githubusercontent.com/SEMANTICx/twig-dist/main/install.sh | TWIG_VERSION=v0.4.6 sh
```

### Self-Updating

Once installed, update in-place at any time with SHA-256 verification:

```bash
twig update --check            # Check for newer releases
twig update                    # Download, verify SHA-256, and atomically update binary
twig update --version v0.4.6   # Pin or roll back to a specific tag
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

## Highlights (`v0.4.6`)

- **Single Static Binary (`<15ms` startup, `~10 MB` RAM)** — Zero Node.js or Python runtime dependencies.
- **Gateway-Neutral + Multi-CLI, `thought_signature`, Live Peer Blackboard & Subagent DAGs** — Connect any OpenAI-compatible gateway (`TWIG_BASE_URL` / `TWIG_API_KEY`) with verbatim `thought_signature` / `extra_content` / `reasoning_details` pass-through across multi-step tool calls, route heterogeneous models & fast/deep `tier` presets (`fast` / `balanced` / `deep` / `auto`) per role, bridge local `cli:codex`, `cli:agy`, `cli:claude`, and `cli:gemini` engines with per-engine `ProviderThread` bookmarks & cross-CLI delta handoff, coordinate concurrent subagents over a live peer swarm blackboard (active slice claims + `path:line` facts), define repo specialists in `.twig/agents/<name>.md`, and chain isolated worktrees with fail-closed `depends_on` patch propagation.
- **Native ACP Editor Server (`twig acp`)** — Connect Zed, JetBrains IDEs, and Neovim directly over Agent Client Protocol (JSON-RPC 2.0 NDJSON stdio) with strict protocol version negotiation, explicit `cwd` validation, concurrent `session/cancel` interrupting active streams/tools immediately, full chronological `session/load` replay (thoughts, tool calls, persisted `plan` mode), `/pin` commands, and structured `_meta.verification` receipts.
- **Modular Zero-Build Web & Mobile Cockpit (`twig web`)** — Live SSE streaming (`TwigLive`), 4 orthogonal editorial themes (`Twig Studio` Sapphire, `Pure Obsidian` OLED, `Claude Organic` Parchment, `Codex Mineral` Cypress) x Dark/Light/System with instant `Ctrl+K` live preview, Style Swatch Gallery for visual Cold-Vault skills, unfoldable fabric dot-matrix swarm topology card, live rolling-window `tok/s` speedometer & accurate context-window ring, active `/pin` focus file pills, single-line monospace Verification Evidence Strips, Diff reviewed progress & risk stripes, flush borderless Generative UI diagrams, and 10-mode 128-particle 3D ProgressOrb.
- **Borderless TUI (`twig chat`)** — Native mouse drag-to-copy (CJK safe), live subagent thread switcher (`/agent`, `v`, `Tab`, direct child chat), result-focused tool folding (`Ctrl+O`), unfolded `Update(file) +N -M` cards with intra-line word diffs, `/pin` focus perimeter, `Alt+Enter` queued follow-ups (`↑` to edit), `Ctrl+B` background detach, `/btw` floating side-cards, GFM box tables, LaTeX math, and Mermaid/SVG rendering.
- **Evidence, Isolation Transparency & Model-Driven Context Folding** — Explicit `SANDBOX` / `WORKTREE` / `HOST` isolation badges + `$HOME` non-project Repo Map guard, two-stage lossless context compaction (`artifact:tool-*.txt`) plus proactive model-driven context `spans` / `collapse` (`start_turn..=end_turn`) / `expand` (`artifact:fold-<tag>.json` preserving KV-cache prefixes), long-context-safe stall guard (`stall_turns = 18`), BLAKE3 tamper-evident session ledger (`twig record`), RCI Equal-Budget Ladder (`twig ladder` / `twig rci`), and 64-bit-exact clean-room differential verification (`twig verify`).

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

# 5. Print complete version-matched CLI, ACP, subagent & hook reference guide
twig guide

# 6. Run non-interactive single-shot execution with an IDE line slice and acceptance check
twig exec --context-file src/parser.rs:120-165 --check "cargo test" --json "Fix failing edge case and verify"
```

### Essential `twig chat` Shortcuts

| Key / Prefix | Action |
|---|---|
| `/` / `@file#L10-50` / `$skill` / `!cmd` / `#note` | Slash commands, file/line-slice context, zero-token vault skill invoke, local Bash mode, quick memory save |
| `/pin <files...>` / `/unpin` / `/pins` | Pin 1..6 focus files into session context without mutating the frozen `system[0]` prompt-cache prefix |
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
