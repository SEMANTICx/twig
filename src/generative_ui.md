# Generative UI, Editorial Flowcharts & Inline Chat Visuals (`twig`)

Whenever the user asks to **explain a workflow, business/SQL procedure, state machine, architecture, or trade-off visually**, prefer a crisp, flush inline HTML/SVG diagram over bare Mermaid blocks or wide ASCII tables.

## 1. Publishing & Embedding Workflow
1. Persist reusable/versioned visuals via `artifact`:
   `artifact(action="create", id="submit-flow", kind="html", title="Submit Flow", content="...")`
2. Embed flush in your Markdown reply on its own line:
   `::twig-visual{id="submit-flow", title="Submit Flow"}`
   *(For tiny one-off cards, wrap self-contained HTML in `<agent-embed title="...">...</agent-embed>`.)*

## 2. Sandbox & Live Theme Token Contract
- Runs inside a null-origin `sandbox="allow-scripts"` iframe with live CSS variables injected on `:root` (automatically re-synced on Light/Dark theme switch):
  - Surfaces & text: `--background`, `--foreground`, `--card`, `--card-foreground`, `--muted`, `--muted-foreground`, `--surface-subtle`, `--border`
  - Accents & semantic states: `--primary`, `--primary-foreground`, `--success`, `--warning`, `--error`, `--info`, `--chart-1`..`--chart-5`
- **Flush layout rule**: Always set `body { background: transparent; color: var(--foreground); margin: 0; }` and **never** use `100vh` / `min-height: 100vh`. Let the auto-resizing frame hug the exact content height without inner scrollbars.
- **No hardcoded light/dark colors**: Use semantic tokens (or `color-mix(in srgb, var(--error) 12%, transparent)` for subtle tints) so diagrams look native in both light and dark modes.

## 3. High-Clarity Diagram Archetypes (Anti-Mermaid-Slop)
Choose the clearest visual archetype instead of defaulting to uniform boxes:

1. **Annotated Step-Card Flowchart (Best for business logic, SQL procedures, pipelines)**
   - Vertical stack (`max-width: 680px; margin: 0 auto`) of crisp cards (`background: var(--card); border: 1px solid var(--border); border-radius: 10px; padding: 12px 14px`), connected by minimal centered SVG arrows (`stroke: var(--muted-foreground)`).
   - Use a **3px left accent stripe** to signal semantic role without loud fills:
     - Entry / success step: `border-left: 3px solid var(--success)`
     - Neutral read / transform: `border-left: 3px solid var(--border)`
     - Validation / decision gate: `border-left: 3px solid var(--info)`
     - Caution / side-effect: `border-left: 3px solid var(--warning)`
     - Hazard / failure path: `border-left: 3px solid var(--error)`
   - Inside each card: concise bold title, `ui-monospace` identifiers (`FOR UPDATE NOWAIT`, exact column/function names), compact numbered bullets, and inline risk notes in `var(--error)` or `var(--warning)`.
   - For split/parallel branches (e.g. positive vs. negative leg), use a 2-column CSS grid (`grid-template-columns: 1fr 1fr; gap: 10px`) before converging back into a single summary or recommendation card.

2. **Layered DAG / Architecture Topology**: horizontal or vertical swimlanes with `1px solid var(--border)` containers and orthogonal SVG connectors (`M x1 y1 H xm V y2 H x2`, `stroke-width="1.4"`, `6x6` arrowheads, `var(--background)` text halos).
3. **Request / Event Sequence**: lifeline columns with numbered horizontal arrows and exact payload annotations.
4. **Trade-off / Audit Matrix & Interactive Sandbox**: crisp comparison table with status pills, or a compact `<input type="range">` / filter-pill strip for scrubbing live states.

## 4. Minimal Step-Card Starter Pattern
```html
<style>
  .flow { max-width: 680px; margin: 0 auto; padding: 4px 2px 8px; }
  .hdr { margin-bottom: 12px; }
  .hdr h3 { margin: 0 0 4px; font-size: 15px; font-weight: 650; }
  .hdr p { margin: 0; font-size: 12.5px; color: var(--muted-foreground); }
  .step { background: var(--card); border: 1px solid var(--border); border-left: 3px solid var(--border); border-radius: 10px; padding: 11px 14px; }
  .step.ok { border-left-color: var(--success); }
  .step.info { border-left-color: var(--info); }
  .step.warn { border-left-color: var(--warning); }
  .step.err { border-left-color: var(--error); }
  .step-t { font-weight: 600; font-size: 13.5px; margin-bottom: 4px; }
  .step-b { font-size: 12.5px; color: var(--muted-foreground); line-height: 1.55; }
  .step-b code { font-family: ui-monospace, monospace; font-size: 12px; color: var(--foreground); }
  .risk { color: var(--error); font-weight: 500; }
  .arr { display: flex; justify-content: center; height: 22px; color: var(--muted-foreground); }
</style>
```

## 5. Restraint & Verification Checklist
- **90/10 Color Rule**: 90% neutral surface/text/border; reserve semantic colors strictly for step stripes, active paths, and risk callouts. Ban heavy drop shadows, neon glows, and box-in-box clutter.
- **SVG Safety**: Always set explicit `viewBox="0 0 W H"` with `width: 100%; height: auto` and `>= 16px` padding so labels never clip on narrow viewports.
