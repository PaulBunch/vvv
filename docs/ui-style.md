# vvv UI Style

Status: draft. The principles below are the agreed design filter; concrete palette, typography and component tokens are fixed during the Stage 1 visual pass. This file is the source of truth for both the `egui` shell and the `Plot`/`Chart` theme.

## Product UVP

`vvv` is a chart-first, local, precise, and fast research instrument for large 2D numerical datasets. Its value is not decoration or a dashboard: it is a stable, low-friction view of the data, usable for long research sessions and by both humans and agents.

## Design principles: the filter

Every UI/UX decision and theme variant is checked against four principles. Each principle has the form **value → rule → anti-pattern**.

### 1. Chart-first / data over chrome

- **Value:** the plot is the primary object; the shell exists to expose and control it.
- **Rule:** maximize the chart area; controls appear on demand and collapse when unused; overlays (command bar, candidates, tooltips, status) never resize or cover the data more than necessary; panels are progressive.
- **Anti-pattern:** dashboard cards around the chart, decorative gradients/shadows, permanent multi-row chrome, popups that shift the plot, controls competing with the data.

### 2. Precision & legibility (stable geometry)

- **Value:** the user reads exact values and trusts the display under motion.
- **Rule:** tabular/monospace figures for axes, crosshair, status and numeric readouts; fixed-width numeric fields and reserved label gutters so values do not jitter; a clear hierarchy between primary data and muted secondary labels; sufficient contrast; no clipping of critical values; explicit rounding/units.
- **Anti-pattern:** proportional digits that shift on update, layout jumps on hover or live data, low-contrast data labels, clipped axis/crosshair labels, ambiguous precision, color-only encoding of meaning.

### 3. Low-friction control

- **Value:** the shortest path from intent to a changed view, without a mouse maze.
- **Rule:** keyboard/command-first operation with a discoverable `:` surface and completion/help; predictable focus; mouse and keyboard parity for primary actions; destructive actions confirm or are undoable; one clear action per intent; validation errors say what to do next.
- **Anti-pattern:** hidden or inconsistent commands, modal mazes, focus loss, mouse-only primary actions, completion that steals text input, irreversible actions without confirmation.

### 4. Calm & fast (semantic color)

- **Value:** long research sessions stay readable; data and signals stand out because the base does not.
- **Rule:** flat, low-saturation base surfaces in every theme (cool slate, warm charcoal, plum monochrome, light paper); high chroma and inversion are reserved for data, annotations, signals and active focus; color is semantic and never the only carrier of meaning; feedback is immediate; motion is used only to explain a state change.
- **Anti-pattern:** multi-colored UI chrome ("Christmas tree"), rainbow series without a semantic mapping, red/green as the only up/down distinction, spinners for pan/zoom, backdrop blur, decorative animation.

## Review checklist

For every UI change, ask:

1. Does it increase the data area or the clarity of the data?
2. Does it keep numeric geometry stable under hover and live updates?
3. Does it reduce the steps or ambiguity of the primary workflow?
4. Are vivid colors and motion semantic, limited, and explained without color alone?
5. If rounding is used, is it the single accent-radius token on a non-structural element, rather than a structural container?

## Fixed style invariants

These are already decided and are not part of the visual-pass negotiation:

- `1px` borders and separators.
- Square structural geometry: panels, tab strips, chart area, command bar and popup shells use zero radius.
- Rounding is an accent, not a container language: accent rounding is allowed only on non-structural interactive affordances and inset/content surfaces. The exact roles and the single accent-radius value are decided in the visual pass; do not keep a fixed whitelist of elements yet.
- Radius values are expressed in logical points (`egui` points / CSS-px equivalent), scaled by `pixels_per_point`; never in physical pixels or subpixels.
- Use one accent-radius token; no pills, no large radii, and never use rounding as the only signal of grouping or interactivity.
- No shadows or 3D bevels.
- No decorative gradients or glossy surfaces.
- Flat, low-chroma base surfaces; vivid color stays semantic.

The ortholinear grid is the default; a small radius marks a local affordance, not the layout style.

## Tokens (to be fixed in the visual pass)

- Base surfaces: low-chroma, theme-agnostic family; exact values TBD.
- Text hierarchy: primary/secondary/muted; contrast requirements TBD.
- Data/annotation/focus/danger colors: separate roles; no decorative accent color.
- Typography: monospace for numeric readouts and axis ticks; UI family and sizes TBD.
- Spacing and density scale: TBD.

## Open decisions

- Exact dark and light palettes.
- Font family/sizes and the Cyrillic fallback asset.
- Annotation label placement and default style.
- Series palette size and ordering.
- Spacing/density scale: compact versus comfortable row heights, panel padding and control spacing.
- Accent-radius value in logical points and the exact non-structural roles that use it (button frames, hover/focus highlights, inset/content surfaces; top-only rounding for nested cards is a candidate, not a decision).
- Near-cursor tool palette form: radial wheel vs compact ortholinear grid, and whether a transient palette is an explicit rounding exception.
- Visual status for agent/DSL-created annotations and actions versus manual ones (for example a provenance tag, line style or icon; never color alone).
- Whether a light theme is required in Stage 1.
