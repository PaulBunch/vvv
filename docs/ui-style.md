# vvv UI Style

Status: Stage 1 dark-theme tokens agreed on 2026-12-04; typography and density pass agreed on 2026-12-05. This file is the source of truth for both the `egui` shell and the `Plot`/`Chart` theme. The accent radius value and its comparison options are recorded once, in **Borders, rounding, shadows** below.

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

## Stage 1 theme and tokens (dark)

Stage 1 ships **dark only**. A light theme is a separate pass: it is the same role map with a second contrast matrix, not a second design. Tokens are named by role, never by appearance.

### Base surfaces and text

| Token                  | Hex       | Use                                         |
| ---------------------- | --------- | ------------------------------------------- |
| `bg.window`            | `#111216` | window, gutters, area behind panels         |
| `bg.canvas`            | `#15161A` | chart plane                                 |
| `bg.chrome`            | `#1B1C21` | status/command bar, Level-1 popup           |
| `bg.raised`            | `#23252B` | Level-2 card, hover/selected row            |
| `border.subtle`        | `#2A2C33` | separators, popup frame                     |
| `border.strong`        | `#3A3D46` | Level-2 frame, active borders               |
| `text.primary`         | `#D8DAE0` | command input, titles, values               |
| `text.secondary`       | `#A0A4AE` | descriptions, axis labels, status message   |
| `text.muted`           | `#8A8E99` | aliases, units, muted secondary text      |
| `text.disabled`        | `#737782` | unavailable commands, disabled controls   |
| `focus`                | `#6FA8FF` | caret, focus ring                         |
| `selection.fill`       | `#2A3549` | egui drag selection and pressed surfaces    |
| `grid`                 | `#23252B` | chart grid                                  |
| `axis.line`            | `#34373F` | reserved; hidden in Stage 1               |
| `crosshair`            | `#8A8F9C` | crosshair lines                             |
| `crosshair.label.bg`   | `#2A2C33` | crosshair label plate                       |
| `crosshair.label.text` | `#E6E8ED` | crosshair label text                        |
| `annotation`           | `#9AA3B2` | default annotation lines and plates         |
| `danger`               | `#E06C75` | errors, destructive actions                 |
| `warn`                 | `#D9A441` | unavailable commands, warnings              |
| `ok`                   | `#6FBF8F` | success                                     |
| `up`                   | `#3FB58A` | up candle/volume                            |
| `down`                 | `#E06C75` | down candle/volume                          |

Contrast on `bg.canvas`: primary `12.9:1`, secondary `7.2:1`, muted `5.5:1`, disabled `3.8:1`, annotation `7.1:1`, focus `7.5:1`. On `bg.raised`, muted is `4.68:1` (AA for 12 px text). Disabled commands stay readable but deliberately below body contrast; when selected, their plate uses `text.muted` instead of `text.primary`. Color is never the only carrier: candidate selection inverts the text and plate, and errors are text plus role.

### Typography

One monospace family for the whole application. Stage 1 uses the built-in `egui` monospace; task 1.8 replaces it with the vendored JetBrains Mono and adds the Cyrillic subset. Keep three sizes only:

| Token       | Size / line | Use                                                  |
| ----------- | ----------- | ---------------------------------------------------- |
| `text.ui`   | `13 / 24`   | command input, Level-1 and Level-2 text, empty state |
| `text.meta` | `12 / 18`   | status bar, chart axis/crosshair, numeric readouts   |
| `text.tag`  | `10 / 14`   | provenance ` ·dsl` / ` ·agent`                       |

The primary line ratio is `24 / 13 = 1.85`, deliberately between Helix (`20 / 15 = 1.33`) and Zed's command palette (`33 / 14 = 2.36`). The command input uses the same `24 px` line so its baseline matches the status line; Level-2 wrapped text uses `20 px` lines. All numbers are tabular and right-aligned. Decimal places are fixed per readout and change only when precision changes; hover and live updates must not change field width. Hierarchy inside the command bar comes from color and weight, not additional sizes.

### Spacing and density

Base unit is `4 px`; the chrome inset is `12 px`, the same token as the Level-1 text inset (Zed reaches 12 px as its 4 px outer plus 8 px list inset).

| Token                | Value  | Use                                                    |
| -------------------- | ------ | ------------------------------------------------------ |
| `space.1`            | `4`    | inner gaps, label offset                               |
| `space.2`            | `8`    | card/panel padding, item gap                           |
| `space.chrome.x`     | `12`   | status/command bar inset, synced with `cell.candidate.x` |
| `space.3`            | `12`   | group spacing                                          |
| `space.4`            | `16`   | group gutter (Level-1 columns have no separate gutter) |
| `space.5`            | `20`   | Level-2 line height                                    |
| `space.6`            | `24`   | section spacing                                        |
| `row.chrome`         | `30`   | status and command bar; stable between modes           |
| `row.candidate`      | `24`   | Level-1 row                                            |
| `cell.candidate.x`   | `12`   | Level-1 text inset; shared with `space.chrome.x`       |
| `cell.candidate.min` | `240`  | comfortable minimum equal column width                 |
| `cell.candidate.max` | `320`  | hard maximum equal column width                        |
| `rows.candidate.max` | `10`   | visible Level-1 rows (`240 px` popup; scrolling is 1.9) |
| `level2.padding`     | `12`   | Level-2 card inset on all sides                        |
| `level2.max`         | `54em` | maximum Level-2 width (`702 px` at 13 px)              |
| `chart.inset`        | `8`    | breathing room between the chart and panel edges       |
| `border.width`       | `1`    | every border and separator                             |

Stage 1 is compact-only. A comfortable density mode is not planned.

### Command bar geometry

Measured from Helix and Zed, then adapted to the stable 30 px bar:

- status bar: dataset basename on the left, a `24 px` gap, a short outcome message, and compact stats (`N pts`, `N ann`) right-aligned; `text.meta`, vertically centered; full path and ranges stay in the `Ctrl+C` clipboard text;
- command line: `text.ui` (13 px) on a 24 px line, vertically centered in a 30 px bar; no extra row; horizontal inset `space.chrome.x`;
- Level-1: full window width, no vertical padding, up to 10 rows of 24 px; equal-width columns computed as `columns = max(1, ceil(width / 320))`, `col_width = width / columns`; this fills the window without a partial column and keeps columns at or below 320 px (`240 px` is the comfortable minimum; it is relaxed only in the narrow band just above a column boundary). Text starts `12 px` into the cell, with no separate column gap;
- Level-1 selection: none until list navigation; an inverted filled plate around the command text with the accent radius, no border and no left bar. `Tab` activates it and substitutes the name; the plate uses `text.primary` as the fill and `bg.chrome` as the text color. Unavailable commands use `text.disabled`; when selected, their plate uses `text.muted`;
- Level-2: left-aligned, width `min(54em, window width)`, `12 px` padding, 20 px line height, 1 px border; same 13 px font as Level-1;
- command line, Level-1 and Level-2 touch with **zero gaps**; Level-1 is full width, Level-2 is the only width-limited layer.

Detailed states and visibility rules: [command-bar-ui.md](command-bar-ui.md).

### Borders, rounding, shadows

- `1 px` borders and separators; `0` radius on panels, tabs, chart area, command bar and popup shells.
- `egui` rounding and shadows are disabled globally in the style, not per-widget.
- Zed does not use one radius token: its scale is `2/4/6/8/12/16/24/full`; buttons use `4 px` (`rounded_sm`), some controls use `2 px` or `6 px`, and the client-side window decoration uses `10 px`. vvv uses **`2 px`** as the single accent radius, so widget rounding and the Level-1 selection plate share one value; `0`, `4` and `6` remain comparison options only.
- Structural elements remain `0`. Using more than one accent radius for different elements would be a revision of the fixed one-token invariant, not an implementation detail.

### Annotations

- Lines are **solid** `1 px` in `annotation`, never dashed by default.
- Every label uses a plate in the annotation line color with contrast text (`label_bg = true`).
- Rule labels live **inside the plot**, pressed to the graph side of their axis: a vertical rule labels at the bottom edge, centered on the line; a horizontal rule labels at the right edge, right-aligned at the value. This removes the axis-gutter width shift and the overlap with tick labels.
- This placement is part of the chart frame, so it needs a narrow attributed `ferrochart-plot` patch (`RuleOptions` label placement). An `egui` overlay is rejected: it would not participate in chart frames, screenshots or exports and would duplicate text layout.
- A zone label sits inside the zone at the top-left, inset `space.1` from the left edge; if the label does not fit, it moves above the zone.
- A text annotation keeps the anchor and offsets the label by `(6, 0)`; flip at the plot edges.
- Overlapping labels are **not resolved in Stage 1**; adaptive stacking (especially along X) is a Stage 3 task recorded in [ROADMAP.md](../ROADMAP.md).

### Series palette

Eight explicit colors, assigned in order and never silently recycled past eight:

| #   | Hex       | Role                          |
| --- | --------- | ----------------------------- |
| 1   | `#5B9DFF` | primary series / chart `line` |
| 2   | `#E3A857` | amber                         |
| 3   | `#49BFA3` | teal                          |
| 4   | `#B48CF2` | violet                        |
| 5   | `#E27A93` | rose                          |
| 6   | `#56C1DC` | cyan                          |
| 7   | `#B4C46B` | lime                          |
| 8   | `#C9A27E` | sand                          |

The first four are the primary set. Beyond four series a legend is required; beyond eight the palette must not repeat silently. Up/down, danger/warn and annotation colors are separate roles and are not reused for series.

### Provenance

Manual annotations have no tag (absence means human). DSL- and agent-created annotations append a `text.tag` suffix in `text.muted`: ` ·dsl` or ` ·agent`. If such an annotation has no user label, the UI generates one so provenance stays visible. Actions show `script ›` or `agent ›` at the start of the status message. Line style stays a user-facing property and does not encode provenance.

### Chart field

- `Theme.background = bg.canvas`, `grid = grid`, `text = text.secondary`, `line = series 1`, `font_size = 12`.
- Axis lines are hidden in Stage 1: the chart theme passes `axis_line = bg.canvas`, so only the grid carries the scale. `axis.line` stays reserved in the palette for a later axis-emphasis decision.
- The chart texture is inset `8 px` from the panel edges (`chart.inset`) so axis labels do not touch the window or neighbouring panels.
- The fitted viewport gets breathing room on all four sides: **`3%`** of the data span per side, applied by the core when a dataset opens or `reset` runs, so pan/zoom never re-applies it. The value can be tuned after the first render.
- Crosshair and axis readouts use the same tabular mono and fixed decimals as the status bar.

## Visual iteration (non-blocking)

- Accent radius: the current value is in **Borders, rounding, shadows**; compare `0`, `4` and `6` live. Structural elements stay `0`.
- Command-bar type: `13 px` on a `24 px` row is the first approximation; Helix and Zed remain the bounds if it still reads too large or too tight live.
- Chart axes: hidden in Stage 1; keep the grid-only reading unless live use shows that the plot bounds need a stronger edge.
- Status content: basename + short outcome + `N pts`/`N ann`; the fuller path/ranges stay in the clipboard until live use shows a missing readout.
- Zone label: top-left-inside is confirmed for the first render; keep the centered-between-edges variant for comparison.
- Chart breathing room: `3%` per side is confirmed; tune later if it reads wrong on dense data.
- Light theme: deferred to a later stage; not part of the Stage 1 visual pass.
