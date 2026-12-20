# vvv UI Style

Status: Stage 1 uses the **Gruvbox Dark** palette (based on Zed's MIT theme; only colour values are reused). Typography and density pass agreed on 2026-12-05. This file is the source of truth for both the `egui` shell and the `Plot`/`Chart` theme. The accent radius value and its comparison options are recorded once, in **Borders, rounding, shadows** below.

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
- Tables use one column grid shared by header and body: header names and body cells are left-aligned, row numbers are right-aligned, and columns scroll together under a frozen number gutter.
- Table selection is a fill in `selection`; keyboard focus adds a `1px` `focus` ring around the selected row (no glow, no shadow).
- `border_subtle` is also the weak-hover surface: header cells, rows under the pointer and icon-button hovers use it.
- The table search row and the column-header row share the `row.chrome` height; the search row is filled with the `window` surface (no inner field border) and their separators span the full panel width.

The ortholinear grid is the default; a small radius marks a local affordance, not the layout style.

## Stage 1 theme: Gruvbox Dark

Stage 1 ships the **Gruvbox Dark** palette from Zed. A light theme is a separate pass: it is the same role map with a second contrast matrix, not a second design. Tokens are named by role, never by appearance.

### Theme storage

Themes are Rust `Palette` consts in `crates/vvv-chart/src/theme.rs`. There is no runtime JSON/CSS parser: roles are type-checked at compile time, the chart and shell share one map, and no extra dependency is needed. A second theme is another `Palette` const; if user-editable themes arrive later, add a JSON loader behind that feature instead of making JSON the only source. CSS is not used because `egui` is not a web UI and a parser would add weight without a benefit.

### Base surfaces and text

| Token                  | Hex       | Use                                         |
| ---------------------- | --------- | ------------------------------------------- |
| `bg.window`            | `#282828` | window, gutters, area behind panels         |
| `bg.canvas`            | `#282828` | chart plane                                 |
| `bg.chrome`            | `#4C4642` | idle status bar ("concrete wall")           |
| `bg.raised`            | `#3A3735` | Level-1 popup and panels                    |
| `bg.card`              | `#EBDBB2` | Level-2 light card (calmer cream)           |
| `separator`            | `#5B534D` | structural line between adjacent surfaces   |
| `border.subtle`        | `#494340` | internal hover and inactive borders         |
| `text.primary`         | `#FBF1C7` | command input, status, command names        |
| `text.secondary`       | `#EBDBB2` | descriptions and weaker body text           |
| `text.muted`           | `#C5B597` | aliases, stats, annotation and axis labels  |
| `text.disabled`        | `#998B78` | unavailable commands and disabled controls  |
| `card.text`            | `#3A3735` | text on the light Level-2 card              |
| `card.muted`           | `#5B534D` | reserved secondary text on the light card   |
| `card.danger`          | `#A81F18` | error text on the light card                |
| `status.danger`        | `#FF8A7A` | error text on the dark status bar           |
| `focus`                | `#83A598` | caret, focus ring and links                 |
| `selection.fill`       | `#5B524C` | selected unavailable command and pressed UI |
| `grid`                 | `#3F3F3D` | chart grid                                  |
| `axis.line`            | `#3F3F3D` | reserved; hidden in Stage 1                 |
| `crosshair`            | `#C5B597` | crosshair lines                             |
| `crosshair.label.bg`   | `#3A3735` | crosshair label plate                       |
| `crosshair.label.text` | `#FBF1C7` | crosshair label text                        |
| `annotation`           | `#C5B597` | default annotation lines and plates         |
| `danger`               | `#FB4934` | errors and destructive actions on dark      |
| `warn`                 | `#F9BD2F` | warnings                                    |
| `ok`                   | `#B8BB26` | success                                     |
| `up`                   | `#B8BB26` | up candle/volume                            |
| `down`                 | `#FB4934` | down candle/volume                          |

Contrast on `bg.canvas`: primary `13.0:1`, secondary `10.8:1`, muted `7.3:1`, disabled `4.4:1`, annotation `7.3:1`, focus `5.5:1`. On `bg.chrome`: primary `8.2:1`, muted `4.6:1`, status error `4.1:1`. On `bg.raised`, disabled is `3.6:1` (deliberately dim). On `bg.card`: card text `8.6:1`, card muted `5.5:1`, card error `5.3:1`. Axis labels use `text.muted` (`7.3:1`) so they read as data annotation, not chrome; `#998B78` (`4.4:1`) is the dimmer fallback if live use asks for it. Color is never the only carrier: candidate selection inverts the text and plate, and errors are text plus role.

### Typography

One monospace family for the whole application: **Lilex Regular 2.630** (SIL OFL 1.1, `crates/vvv-chart/assets/fonts`). The same bytes drive the `egui` shell and the chart `TextEngine`; Lilex is the engine's default font (it answers `FontId(0)`), while the bundled ASCII subset stays as the fallback for glyphs Lilex lacks (`□ ▲ ▼`). Lilex covers U+04xx. Keep three sizes only:

| Token       | Size / line | Use                                                  |
| ----------- | ----------- | ---------------------------------------------------- |
| `text.ui`   | `13 / 24`   | command input, Level-1 and Level-2 text, empty state |
| `text.meta` | `12 / 18`   | status bar, chart axis/crosshair, numeric readouts   |
| `text.tag`  | `10 / 14`   | provenance ` ·dsl` / ` ·agent`                       |

The primary line ratio is `24 / 13 = 1.85`, deliberately between Helix (`20 / 15 = 1.33`) and Zed's command palette (`33 / 14 = 2.36`). The command input uses the same `24 px` line so its baseline matches the status line; Level-2 wrapped text uses `20 px` lines. All numbers are tabular and right-aligned. Decimal places are fixed per readout and change only when precision changes; hover and live updates must not change field width. Hierarchy inside the command bar comes from color and weight, not additional sizes.

### Icons

Small functional icons are drawn with `egui::Painter` from the Lucide 16x16 stroke geometry (`crates/vvv-ui/src/icons.rs`), so the binary carries no SVG rasteriser. Reference SVGs live in `trash/ui/icons/`; upstream attribution is in `NOTICE` (Lucide, ISC).

- Draw at `14px` (Zed's `IconSize::Small`) with the reference `1.2 / 16` stroke width scaled to the icon box.
- Reproduce each reference SVG 1:1; the set's size hierarchy is deliberate (the eye is widest, search next, close/check smaller), so icons are not normalised to one bounding box.
- Hover plates follow Zed's icon buttons: `22 px` wide around the eye/search and an `18 px` square around the search clear icon.
- Colour comes from the role map (`text_muted` for idle icons), never a literal.
- Optional translucent fills use the same colour at `10%` alpha (the magnifier lens), matching the Lucide reference.

### Spacing and density

Base unit is `4 px`; the chrome inset is `12 px`, the same token as the Level-1 text inset (Zed reaches 12 px as its 4 px outer plus 8 px list inset).

| Token                | Value  | Use                                                                     |
| -------------------- | ------ | ----------------------------------------------------------------------- |
| `space.1`            | `4`    | inner gaps, label offset                                                |
| `space.2`            | `8`    | card/panel padding, item gap                                            |
| `space.chrome.x`     | `12`   | status/command bar inset, synced with `cell.candidate.x`                |
| `space.3`            | `12`   | group spacing                                                           |
| `space.4`            | `16`   | group gutter (Level-1 columns have no separate gutter)                  |
| `space.5`            | `20`   | Level-2 line height                                                     |
| `space.6`            | `24`   | section spacing                                                         |
| `row.chrome`         | `30`   | status/command content row; panel is `31` with the `1 px` top separator |
| `row.candidate`      | `24`   | Level-1 row                                                             |
| `cell.candidate.x`   | `12`   | Level-1 text inset; shared with `space.chrome.x`                        |
| `cell.candidate.y`   | `4`    | Level-1 vertical padding above and below the rows                       |
| `cell.candidate.min` | `240`  | comfortable minimum equal column width                                  |
| `cell.candidate.max` | `320`  | hard maximum equal column width                                         |
| `rows.candidate.max` | `10`   | visible Level-1 rows (`248 px` popup; extra columns scroll)             |
| `level2.padding`     | `12`   | Level-2 card inset on all sides                                         |
| `level2.max`         | `54em` | maximum Level-2 width (`702 px` at 13 px)                               |
| `level2.max.height`  | `164`  | seven `20 px` lines plus padding; scroll beyond                         |
| `chart.inset`        | `8`    | breathing room between the chart and panel edges                        |
| `border.width`       | `1`    | every border and separator                                              |

Stage 1 is compact-only. A comfortable density mode is not planned.

Table data uses one extra inner-padding rule, mirroring the column menu: `6 px` top and bottom inside the scrolling row body, and two monospace character cells (`glyph_width('0')`) on the left and right inside the horizontal scroll content. The padding travels with the content, the clip rect stays the panel's data area, and the last visible column omits its inter-column gap so the right inset is the padding alone. Keyboard navigation to the first or last row reveals the corresponding inner padding.

### Status bar

The status line reads left to right as dataset name → outcome, while the right cluster holds numbers and the focus coordinates. Order that cluster from the most to the least stable value, so live updates never shift the labels at the right edge. Focus coordinates are the most stable context and own the section nearest the right edge:

`191/1000 rows · 1 ann · 1000 pts · v:1` — `v:1` sits at the right edge.

- Focus coordinates use compact `key:value` tokens with one- or two-letter keys (`pl`, `g`, `v`, `p`), colon instead of `=`, and numeric ids only; show only the levels necessary for addressing (`v:1` in 0.1.0, `p:2` only for a non-primary pane, `pl:`/`g:` only when the path needs them).
- Counts are compact: no spaces around `/`; abbreviate only with tokens already used by the chart readouts (`pts`, `ann`).
- A value that does not apply (no annotations, table closed) drops its label and its gap; the remaining labels keep their order.

### Command bar geometry

Measured from Helix and Zed, then adapted to the stable `30 px` content row (`31 px` panel including the `1 px` top separator):

- status bar: dataset basename on the left, a `24 px` gap, a short outcome message, and compact stats (`N pts`, `N ann`) right-aligned; `text.meta`, vertically centered; full path and ranges stay in the `Ctrl+C` clipboard text;
- command line: `text.ui` (13 px) on a 24 px line, vertically centered in the 30 px fill; no extra row; horizontal inset `space.chrome.x`; command mode paints the bar with `bg.canvas` and `text.primary` (active editing happens on the canvas), while idle keeps the `bg.chrome` wall; the bar content is the 30 px fill under a `1 px` top separator;
- Level-1: full window width, `4 px` vertical padding above and below the rows, up to 10 rows of 24 px (`248 px` max); equal-width columns computed as `columns = max(1, ceil(width / 320))`, `col_width = width / columns`; this fills the window without a partial column and keeps columns at or below 320 px (`240 px` is the comfortable minimum; it is relaxed only in the narrow band just above a column boundary). Text starts `12 px` into the cell, with no separate column gap;
- Level-1 selection: none until list navigation; an inverted filled plate around the command text with the accent radius, no border and no left bar. `Tab` activates it and substitutes the name. An available command uses `bg.card` as the fill and `card.text` as the text; an unavailable command uses `selection.fill` and `text.muted`. Other commands use `text.primary`; unavailable ones use `text.disabled`;
- Level-2: left-aligned, width `min(54em, window width)`, `12 px` padding, 20 px line height; the calmer light `bg.card` with one `card.text` color and `card.danger` only for the unavailable reason. It draws one top separator and, only when the window is wider than the card, one right separator; no full frame, no bottom or left line; same 13 px font as Level-1. Wrapped text scrolls only after seven lines; normal catalog entries never reach the cap.
- command line, Level-1 and Level-2 touch with **zero gaps**; Level-1 is full width, Level-2 is the only width-limited layer.

Detailed states and visibility rules: [command-bar-ui.md](command-bar-ui.md).

### Borders, rounding, shadows

- `1 px` borders and separators; `0` radius on panels, tabs, chart area, command bar and popup shells.
- Structural separators follow the Zed convention: each surface draws only the single edge that faces its neighbour. Stacked chrome draws a top `separator`; Level-1 draws a top `separator`; Level-2 draws a top `separator` and a right `separator` only when the window is wider than the card. There is no full `Frame` outline, no line on the window's outer edges, and no doubled line at a shared boundary.
- `separator` is the one structural line colour. `border.subtle` is only for internal hovers and inactive controls.
- `egui` rounding and shadows are disabled globally in the style, not per-widget.
- Exception: the table column-visibility popup (`crates/vvv-ui/src/table.rs`) is a floating Zed-style surface with a `1 px` `border.subtle` outline, an `8 px` radius, and one `egui` shadow layer approximating Zed's four-layer `ModalSurface` shadow. The square, shadowless rule still applies to every other widget. Metrics and sources: [column-menu-reference.ru.md](column-menu-reference.ru.md).
- Zed does not use one radius token: its scale is `2/4/6/8/12/16/24/full`; buttons use `4 px` (`rounded_sm`), some controls use `2 px` or `6 px`, and the client-side window decoration uses `10 px`. vvv uses **`2 px`** as the single accent radius, so widget rounding and the Level-1 selection plate share one value. This is final for Stage 1.
- Structural elements remain `0`. Using more than one accent radius for different elements would be a revision of the fixed one-token invariant, not an implementation detail.

### Annotations

- Lines are **solid** `1 px` in `annotation`, never dashed by default.
- Line labels use a plate in the annotation line color with contrast text (`label_bg = true`); zone labels are plain text in the annotation color, so they read on the tinted band without a plate.
- Rule labels live **inside the plot**, pressed to the graph side of their axis: a vertical rule labels at the bottom edge, centered on the line; a horizontal rule labels at the right edge, right-aligned at the value. This removes the axis-gutter width shift and the overlap with tick labels. A label is shown only while its rule is in view and sticks to the visible edge, then disappears with the rule; a zone label follows the same rule for the whole band.
- Placement is part of the chart frame: the vendored `ferrochart-plot` adds `RuleLabelPlace` and sets it to `Inside` through `RuleOptions::label_place`, so labels participate in frames, screenshots and exports. An `egui` overlay is rejected: it would duplicate text layout and bypass exports. Inside labels reserve no axis gutter and no longer hide tick labels.
- A zone label sits inside the zone at the top-left, text only; a band too narrow to hold it centres the label over the band at the same top row. It disappears once the band leaves the view.
- A text annotation keeps the anchor and offsets the label by `(6, 0)`; flip at the plot edges.
- Overlapping labels are **not resolved in Stage 1**; adaptive stacking (especially along X) is a Stage 4 task recorded in [ROADMAP.md](../ROADMAP.md).

### Series palette

Eight explicit colors, assigned in order and never silently recycled past eight:

| #   | Hex       | Role                                  |
| --- | --------- | ------------------------------------- |
| 1   | `#FABD2E` | primary series / chart `line`, yellow |
| 2   | `#8EC07C` | green                                 |
| 3   | `#D3869B` | purple                                |
| 4   | `#B8BB26` | lime                                  |
| 5   | `#83A598` | blue (kept, not first)                |
| 6   | `#FE8019` | orange                                |
| 7   | `#FB4934` | red                                   |
| 8   | `#EBDBB2` | light cream                           |

Bright hues lead so the first series carries the eye; the muted blue stays available but is not ranked first. The first four are the primary set. Beyond four series a legend is required; beyond eight the palette must not repeat silently. Up/down, danger/warn and annotation colors are separate roles and are not reused for series.

### Provenance

Manual annotations have no tag (absence means human). DSL- and agent-created annotations append a `text.tag` suffix in `text.muted`: ` ·dsl` or ` ·agent`. If such an annotation has no user label, the UI generates one so provenance stays visible. Actions show `script ›` or `agent ›` at the start of the status message. Line style stays a user-facing property and does not encode provenance.

### Chart field

- `Theme.background = bg.canvas`, `grid = grid`, `text = text.muted`, `line = series 1`, `font_size = 12`.
- Axis lines are hidden in Stage 1: the chart theme passes `axis_line = bg.canvas`, so only the grid carries the scale. `axis.line` stays reserved in the palette for a later axis-emphasis decision.
- The chart texture is inset `8 px` from the panel edges (`chart.inset`) so axis labels do not touch the window or neighbouring panels.
- The fitted viewport gets breathing room on all four sides: **`3%`** of the data span per side, applied when a dataset opens or `fit` runs, so pan/zoom never re-applies it. The core pads X; the value axes use the same `3%` in their automatic range. The value can be tuned after the first render.
- Crosshair and axis readouts use the same tabular mono and fixed decimals as the status bar.

## Visual iteration (non-blocking)

- Accent radius: `2 px` is confirmed for Stage 1 (see **Borders, rounding, shadows**). Structural elements stay `0`.
- Command-bar type: `13 px` on a `24 px` row is confirmed for Stage 1.
- Chart axes: hidden in Stage 1; keep the grid-only reading unless live use shows that the plot bounds need a stronger edge.
- Status content: basename + short outcome + `N pts`/`N ann`; the fuller path/ranges stay in the clipboard until live use shows a missing readout.
- Zone label: top-left-inside is confirmed for Stage 1.
- Chart breathing room: `3%` per side is confirmed; tune later if it reads wrong on dense data.
- Light theme: deferred to Stage 3 (theme system); not part of the Stage 1 visual pass.
