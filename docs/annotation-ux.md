# Annotation UX: near-cursor tool palette (candidate)

Status: Stage 4 candidate, not decided. This note preserves the direction for the annotation/tool panel so it is evaluated rather than lost.

## Idea

Instead of a permanent side panel, open a compact tool palette next to the pointer when the user starts an annotation or changes the active tool. The palette keeps the chart in view and removes the trip to a sidebar. Candidate contents: select, vertical line, horizontal line, zone, text, color/style, cursor settings, delete.

Reference: drawing apps use cursor-local palettes to switch brush, stroke and color. Concepts (TopHatch), as far as I know, uses a movable radial tool wheel and is touch/stylus-first; it stays on screen because the input model is a finger or pen. That is a useful interaction reference, not a desktop blueprint.

## Candidate forms

1. **Radial / pie wheel around the pointer** — fast spatial targets, good for a small fixed tool set and touch/stylus; needs careful edge handling and may conflict with the ortholinear style.
2. **Compact ortholinear grid or short linear palette near the pointer** — fits the current `0`-radius structural style, easier to scan with a mouse/trackpad, less spatial-memory benefit.
3. **Persistent movable wheel (Concepts-style)** — touch-first; likely wrong as the desktop default, but useful if vvv gains a pen/tablet mode.

Recommended evaluation: prototype (1) and (2) with 5–7 tools; keep (3) as a touch-mode reference.

## Fit with the UVP / UI principles

- **Chart-first:** strong. The palette appears where the user is working and does not consume a permanent column.
- **Precision & legibility:** requires clamping to the window, flipping near edges, and not covering the annotation anchor or the data being annotated.
- **Low-friction:** strong for mouse travel, but only if the trigger is discoverable and keyboard parity remains. A hidden right-click-only palette is an anti-pattern.
- **Calm & fast:** no decorative open/close animation, no blur, one accent radius token at most. A circular wheel is a deliberate exception to the square structural geometry or is replaced by square tiles; decide with a prototype.

## Interaction sketch

- Trigger: right-click on the chart, a keyboard shortcut (for example `a`), or a small toolbar affordance.
- Close: `Esc`, click outside, or completing the action.
- Position: offset from the pointer; flip/clamp to stay inside the window; never cover the anchor point.
- Keyboard: arrows/Tab move, `Enter` applies, number keys may select tools; the palette must not steal focus from the command bar.
- State: the palette dispatches the same `vvv-core` commands as the `:` prompt; no separate annotation/tool state in `vvv-ui`.
- Provenance: annotations created by an agent or DSL script get a visible provenance marker; the palette may filter by origin later.

## Risks / open questions

- Adaptive label collision resolution: Stage 1 puts annotation labels inside the plot (pressed to the graph side of the axis) but does not resolve overlaps. When density makes this visible, stack labels along Y (especially for vertical rules on the horizontal axis) without covering the data more than necessary. Tracked in [ROADMAP.md](../ROADMAP.md) Stage 4.
- Radial vs compact grid: which is faster with a mouse and trackpad?
- Is a radial palette worth an explicit exception to the square structural style?
- How many tools fit before submenus appear? Avoid deep nesting.
- Does the palette pause chart input, or pass through pointer movement?
- How does it behave on small windows, high DPI and touch?
- Should the panel also change the cursor settings, or only annotations/tools?
- Is a persistent Concepts-style wheel needed for a future pen/tablet mode?
