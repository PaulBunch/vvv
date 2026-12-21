# Stage 3 — Post-0.1.0 tasks

Post-0.1.0 tasks split out of Stage 2, in priority order. Status source: [ROADMAP.md](../../ROADMAP.md). Pre-0.1.0 tasks: [stage-2.md](stage-2.md). Release gate: [milestone-0.1.0.md](milestone-0.1.0.md).

Conventions: every task must keep `cargo check`, `cargo test`, and `cargo clippy --workspace --all-targets -- -D warnings` green. Tests are part of the task.

## 3.1 `columns [path]` introspection command

- `columns [path]` prints a CSV's column count and names, honoring the profile/delimiter; unknown/missing path errors cleanly. Companions the `open` profile options so users can author `x`/`y` without loading the full dataset.
- Note: reuse the existing header/`collect_records` (and delimiter sniffing) logic from `csv.rs` rather than re-implementing.
- Tests: header and headerless files, custom delimiter, count + names output.

Acceptance: a user can list columns to author a profile's `x`/`y` without loading the full dataset.

## 3.2 Semantic X validation

Depends on: 2.3.

- Detect duplicate categorical keys and report them (decide: warn-and-dedupe vs reject); datetime/epoch already rejects non-finite — keep it, no silent coercion.
- Tests: duplicate category keys detected; non-finite epoch/datetime rejected.

Acceptance: semantically invalid X is surfaced to the user, not silently coerced.

## 3.3 Command bar and status polish

Depends on: the Stage 1 command bar and status bar.

- **Fuzzy-match character highlight in Level-1.** Extend `filter_candidates`/`rank` to return matched character ranges (prefix, alias prefix, substring) and paint only those characters in an accent while the user types, Zed/Helix(boo-berry) style. Keep the row selection plate a separate state: `Tab` navigation clears the character highlight, and the first text edit restores it. Do not rely on color alone; the command name must stay readable without the highlight.
- **Status line and `Ctrl+C` contract.** Define what belongs to the status bar (dataset identity, base statistics, transient outcome/error, what is deliberately excluded) and how it is displayed (single line, truncation, error color, compact numbers). Make copy predictable: one target, no competing label/text-selection copy; decide whether `Ctrl+C` copies the visible line or the full context and document the rule. Add a clipboard test and update `docs/command-bar-ui.md`.
- **Command/status baseline.** Verify that the `24 px` command line and the `12 px` status line share a baseline and do not visibly jump when switching modes; tune the status line box if needed without changing the command font size.
- **Argument hints after a space.** Once the command verb is complete and a space is typed, switch Level-1 from command names to command-specific argument, option and value hints. For `open`/`save`, offer filesystem paths and directory contents; for options, offer option names/values. Use the Helix completion menu as a UX reference, but keep one completion model in `vvv-core` (catalog metadata plus a path source) so CLI, GUI and MCP stay identical. Level-1 stays full width and keeps the same row metrics; the command list remains reachable by deleting back to the verb.
- **History in Level-1.** When the input is empty or nearly empty, `↑`/`↓` shows the saved command history of the current session in the Level-1 grid (newest first, with the same row metrics and columns as candidates) instead of only pasting one line into the input. Selecting an entry substitutes the command into the input line, the arrows continue browsing the history, and `Esc` cancels. History remains session-local unless persisting it in the session is separately approved.

Acceptance: fuzzy matches are visible without losing readability, the status/copy behavior is documented and tested, command history is shown in Level-1 from an empty input with selection filling the input line, and after `command ` the popup offers the command's arguments or paths instead of unrelated command names.

## 3.4 Data composition

Depends on: 2.2, 2.3.

- Concatenate series from several files (for example adjacent market-data days) with explicit source provenance and ordering.
- Research note: binjr's closest analog is multi-file source binding (`TextFilesBinding`/`LogFilesBinding`, plus RRD/JRDS adapters reading directories) — not `ParsingFailureMode.CONCAT`, which is line-level log folding. Study that when scoping this task.
- Keep the duplicate-X policy (keep first/last/reject) as a recorded follow-up decision; it must not block basic concatenation.
- Keep the original files unchanged; the composed series is a view/session artifact.
- Tests: adjacent files, unsorted input, missing rows; overlap handling can be a follow-up test once the duplicate policy is chosen.
- See also task 3.11 (series from multiple datasets in one view): composition merges files into one logical series, while 3.11 keeps independent datasets behind one view.

Acceptance: several files can be plotted as one logical series with a documented duplicate policy.

## 3.5 Columnar working cache

Depends on: 2.2.

- Choose the format (Parquet, Arrow IPC, or a compact SoA) for large series, based on measured load/parse time and memory.
- Cache parsed columns and metadata (axis kind, time range, row count); invalidate on source mtime/size change.
- Read only needed columns where the format allows it; keep the initial implementation "series in RAM + LOD".
- Tests: cache round trip, invalidation, corrupted cache fallback, parity with CSV parsing.

Acceptance: reopening a large CSV uses the cache and produces the same series/axis metadata as a direct parse.

## 3.6 FerroChart core/plot convergence study

Depends on: 0.1.0.

- Compare the then-current upstream `ferrochart-core` and `ferrochart-plot` with our snapshot (`0.6.0`, commit in `VENDOR.md`) **before** our patches: how far upstream has moved, which of our patches still apply, and which are now upstream.
- Inventory duplicated concepts (axes/scales, input/gestures, rules/labels, theme/frame, hit-testing, layout/padding, annotation rendering) and OHLC-unique concepts (time-indexed X, panes, candles/volume, drawings/indicators).
- Estimate (a) a unified fork with shared primitives and thin `Plot`/`Chart` frontends, (b) keeping the split slice plus the `vvv-chart` adapter, (c) the upstream contribution path. Record the migration/port effort for our patch set.
- Output: an English decision note under `docs/`, with `VENDOR.md` and the ROADMAP updated. No code changes until the decision is accepted.

Acceptance: the document compares the raw upstream `core`/`plot` with our pre-patch slice, quantifies duplication and patch-port cost, and recommends one path with a rationale.

## 3.7 Per-series X columns

Depends on: 2.3.

- Assign different X columns to different Y series within one table (continuous-numeric / continuous-datetime / `xy`); keep the shared-X fast path for the common case.
- Follow-up (post-0.1.0): a derived `counts` overlay may target a non-default X column once this lands; several counts layers on one plot are allowed only when their `AxisKind` is compatible. See [Derived counts and distribution view](#derived-counts-and-distribution-view) and task 3.14; depends on counts v1 (3.13) and this task.
- Vendor prerequisite for per-axis X selectors: `ferrochart_plot::AxisId` currently exposes only `X`, `Left` and `Right`, with one horizontal axis. If distinct X columns need visible top/bottom axes, first extend the vendored `Plot` with a second horizontal axis (new `AxisId`, layout, hit-testing, grid/axis options); then extend `chart axes=` with `top`/`bottom` (decide what is meant by `x`: whether it remains the primary horizontal axis, or if it refers to both the bottom and top axes—by analogy with `y`) and map each series' X to its axis. Do not emulate extra X axes on a time axis.
- Tests: two Y series reading X from different columns; mixed numeric/datetime X.

Acceptance: within one CSV, series can use distinct X columns on continuous/`xy` axes.

## 3.8 Multiple price series on one OHLC view

Depends on: 0.1.0 (2.12), 2.3, 2.6; benefits from 3.12.

- Core: allow one table to produce several OHLC-backed `NamedSeries` (each with its own `bars` and optional volume) instead of exactly one. Keep the single dataset/session model; view-type selection is independent of this mapping (2.9/3.15). Per-series presentation and `series=` targeting already exist. `y-scale` is not a substitute for multiple price series.
- Chart: add one candlestick/OHLC-bar series per price group to the primary market pane on the shared time axis and the single right price scale. The vendor merges per-series timestamps into one union axis and reports `TimeAxisMerged` when a series inserts slots between existing bars, so define the supported gap/misalignment policy and surface the warning rather than hiding it.
- Presentation: per-series `color`/`down_color`/`visible` through the existing `chart series=` surface; the volume source is explicit (one volume column per price series or one chosen series) and follows the 2.12 pane placement. Price series must not become chart panes: panes stay for volume/indicators; series from a different dataset are handled by 3.11, not as chart panes.
- Command grammar: `ohlc=` currently takes exactly one group. Decide and document the declaration before coding (a documented group list inside one value, or a companion `series-add` command); never use `;` inside a value, and validate every group before mutating state.
- Tests: two OHLC series render in the primary pane with one time axis and one right scale; independent colors/visibility; volume source selection; differing timestamps follow the documented union/gap policy and warning; invalid groups reject before mutation; `status` lists both series.

Acceptance: one OHLC view displays at least two independent price series on one shared time axis and one right price scale, with a documented volume-source and timestamp policy.

## 3.9 Percentage and indexed price scale on OHLC

Depends on: 0.1.0 (2.7); 3.8 for the multi-series comparison use case.

- The vendored `PriceScaleMode` already has `Percentage` and `IndexedTo100`: every series on the scale normalizes to its own first visible value, so series at different price levels compare directly; switching into or out of a relative mode re-enables auto-scale.
- Core: add a pane-level mode for the market chart (for example `chart price-scale=normal|percent|indexed`), stored with the chart view state and read back by `status`. Define the interaction with the existing per-series `log` key on OHLC: one pane scale cannot be linear, log and relative at once, so either reject conflicting keys or let `price-scale` own the mode and keep `log` as its OHLC synonym.
- Chart: apply the vendor scale mode on the right price scale without rebuilding the OHLC columns; manual `range`/`zoom`/`pan` read back in the relative units; annotations keep raw price coordinates while the axis labels show percent/index, with the rule documented.
- Tests: percent and indexed modes repaint without a data reload; two series at different price levels normalize independently from their first visible values; switching modes re-enables auto-scale; `range`/`zoom`/`pan`/`status` agree in relative units; conflicting `log`/`price-scale` keys reject before mutation.
- Vendor-native: no patch expected; confirm against the vendored `price_scale.rs` before implementing.

Acceptance: the OHLC right price axis switches between absolute, percent and indexed modes through one command, compares series from different price levels, and the state is visible in `status`.

## 3.10 Percentage/indexed value scale in Generic (Plot)

Depends on: 3.9 (shared semantics for percent/indexed normalization).

- Add percentage and indexed-to-100 value-scale modes to the generic `Plot` view, comparable to the OHLC `PriceScaleMode::{Percentage, IndexedTo100}` but for left/right value axes.
- The vendored `Plot` currently has no such scale mode (only `AxisKind::{Linear, Log, Category}` and `AxisFormat::{Auto, Fixed, Percent, Compact, Date}`; `Percent` formats labels but does not normalize series to a common base). Evaluate a narrow `ferrochart-plot` patch versus first-party normalization of each series to its first visible value before `MarkData`; record the decision before coding.
- Expose one view-level command key consistent with the OHLC task 3.9 (for example `chart price-scale=normal|percent|indexed` or `value-scale=`), define per-side behavior (`left`/`right`), interaction with `log`, and read-back in `status`. Annotations stay in raw data units while axis labels show relative units.
- Tests: two series at different magnitudes normalize independently from their first visible value; switching modes repaints without reloading the dataset; manual `range`/`zoom`/`pan` and `status` agree in relative units; conflicting `log`/relative keys reject before mutation; generic and OHLC command behavior is consistent.

Acceptance: a generic view's value axis switches between absolute, percent and indexed modes through the unified command surface, compares series from different magnitudes, and reports the state in `status`.

## 3.11 Series from different datasets in one graphical view

Depends on: 2.3, 2.12, 3.7, 3.8; coordinates with 3.4 (data composition) instead of depending on it.

Goal: one graphical view can display series that come from different datasets, preserving `file → dataset → series` provenance.

- Keep `Dataset` as the parsed source; a view holds resolved series where each series remembers its owning dataset (path, parsing profile/provenance), not only a column index in one table.
- Support series from several datasets in one view for both view types: generic (`Plot`) and market/OHLC (`Chart`), subject to axis compatibility (shared X domain and compatible `AxisKind`; reject incompatible mixes clearly).
- Do not overload data composition (3.4): composition concatenates files into one logical series with provenance; this task composes independently loaded datasets/series in one view. Coordinate with per-series X (3.7) so each series keeps its own X column when configured; shared X stays the fast path.
- For OHLC views, build on multiple price series from one table (3.8) and the documented union/time-axis policy; series from another dataset in a separate view remain allowed.
- Define view/dataset identity before the Stage 4 session model: 0.1.0 graphical views share one dataset; this task introduces graphical views whose series come from multiple datasets and records how status/session/save and file rebind refer to each dataset.
- Reference binjr source binding/multi-file provenance in [docs/binjr-research.ru.md](../binjr-research.ru.md); record what is reused and what is rejected.
- Tests: series from two datasets in one generic view; OHLC series from two datasets in one OHLC view (or a documented limitation if the vendor time-axis policy blocks it); provenance preserved in `status`; incompatible axes rejected before changing state; hiding/removing a series leaves its dataset usable.

Acceptance: one view displays series from at least two loaded datasets, each series retains its source dataset provenance for status/session/save, and incompatible axis combinations fail with a clear error.

## 3.12 Chart legend and series visibility (GUI)

Depends on: 2.12 (multi-series) and 2.5.4 (command surface); benefits from 3.19 (theme).

- Add a chart-native legend (series name plus color sample) and per-series visibility controls; both read `Presentation` from core and write through the same command/core path as 2.5.4, with no parallel state.
- The legend is chart chrome (rendered near the plot), not an egui settings panel; keep it optional and collapsible. This restores the `docs/ui-style.md` rule that a legend is required beyond four series; 0.1.0 ships command-driven visibility without it.
- Tests: the legend lists visible series with resolved colors; toggling visibility updates the chart and is reproducible through the command; hidden series disappear from both legend and plot.

Acceptance: series can be identified and toggled from the chart, and every legend/visibility action has a command equivalent.

## 3.13 Derived counts overlay

Depends on: 0.1.0, 2.5.4, 2.7 and 2.12.

- Add `counts [series=<ref[,ref...]>] [x=<col>] [bins=<n>] [band=<0..=1>] [y-axis=<left|right>] [color=] [visible=<bool>]`: derived bars over one X source without changing any series `mark`. Derived layers live outside `Dataset.series` (not in the data table and not targeted by `chart series=`).
- `series=` bins the X of the selected sources; layers are deduplicated by `(source_x, bins[, band])` (same bins reuse one layer, different bins stay distinct). `x=<col>` targets an explicit X column once 3.7 lands. Without a selector it is allowed only when exactly one X source is visible; otherwise it errors and lists the sources.
- `bins` is the equal-interval count (default 20), `band` defaults to 1.0 so bins touch. `counts visible=false` removes all layers; `counts series=… visible=false` hides one.
- Counts may share a value axis with series: default to the left axis when it is free (so the main right axis does not rescale), otherwise the source series' axis; `y-axis=` overrides. `fit`/auto-range include the counts on their axis.
- Tests: one layer per distinct X source; dedupe by `(source_x, bins[, band])` (different `bins` stay distinct); per-layer visibility; the left-if-free Y default and `y-axis=` override; `fit` includes the counts; derived layers are absent from the data table and from `chart series=`; invalid selectors/values reject before mutation.

Acceptance: the `counts` command draws derived histogram bars over a chosen X source without modifying series marks or dataset series; visibility, binning and Y-axis placement are controllable and read back consistently.

## 3.14 Counts per X source

Depends on: 3.13 and 3.7.

- Allow several `counts` layers for different X columns on one plot only when their `AxisKind` is compatible and the columns are deliberately overlaid on one domain; mixing timestamp and numeric X stays rejected.
- Tests: several layers over two compatible X columns; incompatible axis kinds rejected before mutation; left-if-free axis selection and per-layer visibility still hold.

Acceptance: several count layers for different compatible X columns can coexist on one plot without mixing incompatible domains.

## 3.15 Distribution view

Depends on: 3.13/3.14 binning and the separate-view layout from 2.12; coordinates with 4.7 for automatic binning strategies.

Goal: `histogram <column> [bins=<n>]` opens a separate **generic/Plot view** where X is the column's values and Y is the counts, leaving the source XY/OHLC view untouched.

- The view type is a property of the view, not of the dataset: opening a histogram over an OHLC dataset (for example by price or a series' values) must use a generic/`Plot` view, not require the `Chart` engine merely because the source dataset has bars.
- The source view and its series are untouched; the distribution view opens as a separate view (using the 0.1.0 separate-view layout until the Stage 4 panels/tabs model exists).
- Column/series selection and `bins=<n>` (v1 explicit bins; automatic binning strategy is tracked in 4.7); axis labels/units reflect the distribution domain.
- Tests: histogram from a numeric column and from an OHLC price series opens a generic/Plot view; source view state unchanged; empty/constant data handled explicitly; `bins=<n>` respected; view type stays generic even when the dataset has bars.

Acceptance: a distribution view opens as a generic/Plot view over any loaded dataset, including OHLC, shows counts of the chosen column's values (or price/series), and does not alter the source view.

## 3.16 Viewport/axis range clamp

Depends on: 2.5.

- Optional per-axis limits (default: data min/max ± padding) that keep pan/zoom inside the range; independent X and Y.
- The vendor has `AxisRange::{Auto,Fixed}` and `locked`, but no interactive clamp — implement first-party (clamp the view after input).
- When touching the view model, make the auto-range air configurable too (default `3%` horizontal / `10%` vertical; manual ranges stay exact).
- Tests: pan/zoom cannot leave the range; padding respected; per-axis independence.

Acceptance: the viewport stays within configured bounds while pan/zoom stays free inside them.

## 3.17 Image export

Depends on: 2.3.

- Add `screenshot <path> [view=<id>[,<id>...]] [window=true] [format=...]` to the unified command surface; no `target=` key.
- `view=` selects one or more views by the flat view selector (multi-target); each listed view produces one image file, not a combined image. With no `view=` and no `window=true`, capture the focused view. Document the multi-view output naming rule (for example a `-view-<id>` suffix before the extension; a single view uses the given path).
- `window=true` captures the whole application window in its current state (composed egui viewport); it cannot be combined with `view=`. Screenshot capture is primarily for MCP and automation, and can also serve user-facing view export to image formats (png first; jpg/svg via the documented `format=` option later).
- Core produces capture requests; `vvv-app`/`vvv-ui` execute them. CLI, GUI and MCP share the request, no separate business logic.
- Use a real PNG encoder; do not copy the uncompressed writer from the upstream example.
- Tests: single-view PNG dimensions/content, list `view=2,4` produces one file per view, headless CLI export, window-capture request path, `view=` + `window=true` rejected, unknown view id rejected before capture, missing path errors.

Acceptance: one or more views, or the whole application window, can be captured from the CLI, GUI and future MCP with the same command.

## 3.18 Screenshot overlay (annotation)

Depends on: 2.3, 2.5.

- Classification: a **view-level logical annotation/overlay**, not a series property and not owned by a series; it belongs to the view's annotation model and z-order, is anchored in logical coordinates, and persists in the session like other annotations.
- Add an image underlay with calibration: place two reference points on the image and map them to two logical axis points; scale/rotate as needed (rotation optional if calibration is axis-aligned).
- Anchor in logical coordinates; survive pan/zoom/resize. The engine has no image draw command, so implement the layer in `vvv-chart` or compose it in `egui`; use `Plot::value_to_px`/`px_to_value`.
- Keep opacity and visibility controls; persist the image reference and calibration in the session.
- Tests: calibration math, anchor stability across viewport changes, missing image file handling.

Acceptance: an external chart screenshot can be aligned to a numerical series and restored with the session.

## 3.19 Theme system

- Add a light theme from the same role map as the current dark theme.
- Support font selection (Lilex default, JetBrains Mono option) and user-editable themes.
- Keep one palette/typography source shared by the shell and the chart.

Acceptance: switching theme updates the shell and chart from one source; no hard-coded colours live outside the theme definitions.

## 3.20 Chart settings panel (GUI)

Depends on: 2.5.4 command surface; benefits from 2.12 (multi-view) and optionally 3.19 (theme).

- Goal: an `egui` panel that **only** drives the existing commands/core API (toggles and fields map to the same `key=value` operations), for axis/grid and per-series presentation.
- Prerequisite on the same track: per-series border width/style for bars and dot marks. Add a narrow `ferrochart-plot` patch (`MarkOptions` border fields → `IconInst` for points, a drawn outline for bars). Fill opacity stays a single `fill-alpha` across area/bars/scatter, and the border color derives from the series color (an independent border color is optional and deferred). Surface the new keys through 2.5.4 and the panel.
- Do not add parallel business logic in the widget: it reads state from core and writes through the command/core path used by 2.5.4.
- Tests: every control has a command equivalent; the panel can be absent while headless/scripts still configure the chart.

Acceptance: every panel control has a command equivalent, and the chart is fully configurable without the panel.

## 3.21 N-ary view layout branches

Plan only: the current layout tree is intentionally **binary**; this task is deferred until after 0.1.0 and should be coordinated with session/panel work in 4.15. Do not start it as part of Stage 2 fixes.

### Current state (binary model)

- `LayoutNode::Split` has exactly two children (`first` = left/top, `second` = right/bottom), one `ratio` (share of the first child, the second gets `1 - ratio`), and a stable non-reused `BranchId` (`b1`, `b2`, ...). A single-view root is a leaf with no branch; collapse promotes the surviving child, including at root.
- `layout view=<id> move=<side> [relative-to=<anchor>]` treats a branch anchor (`b<id>` or `root`) as a target to **wrap** in a new split: the old branch stays intact as one child and receives a new parent branch id (for example `relative-to=root move=right` can introduce a new root branch above the old root). It cannot append a third child to an existing branch.
- This is a direct consequence of the binary shape, not a bug in anchor validation. A requested result such as `b:1 horizontal` with children `[v:1, b:2, v:5]` is not representable with two-child split nodes.

### Goal

Replace the binary split node with an n-ary layout branch so that moving/inserting relative to a branch can add a sibling child inside that branch instead of always wrapping it.

- `Branch { branch_id, orientation, children: Vec<Child>, ... }` with at least two children; no unary branches. A leaf is still a view; branch ids remain stable, monotonic and non-reused, and collapse promotes a surviving child (or drops an empty branch).
- `relative-to=<leaf>` keeps the current behavior: split that view's cell into a new two-child branch (new branch id).
- `relative-to=<branch>` / `relative-to=root`: tentative rule — when the `move=` axis matches the target branch orientation (`left`/`right` ↔ horizontal, `top`/`bottom` ↔ vertical), insert the moved view as the first/last child of that branch and preserve the branch id; when the orientation differs, wrap the target branch in a new branch with the requested orientation (new branch id). Moving relative to a branch that contains the moved view removes it first with normal collapse rules, then resolves the remaining target as in the binary rule.
- Do not automatically flatten nested same-orientation branches: existing branch ids are user-addressable and must survive ordering/nesting changes. Decide explicitly whether any optional normalization is allowed.
- The desired UX example is: given `b1 H(v1, b2 H(b3 V(v4, v2), v3))`, `layout view=5 move=right relative-to=root` removes `v5` from its old branch and produces root `b1` with children `[v1, b2, v5]` (same `b1`/`b2` ids), rather than a new root branch wrapping `b1`.

### Open questions

1. **Share/ratio model for 3+ children.** Choose one: per-child shares summing to 1, child weights, or n−1 separator/boundary shares. Define what `layout [view=<id>] ratio=` means with 3+ children (set the target child's share and proportionally rescale siblings? adjust an adjacent boundary?), and how separator drag redistributes space between adjacent children while keeping `MIN_VIEW_WIDTH_CSS = 96` / `MIN_VIEW_HEIGHT_CSS = 24` for every cell (including nested subtrees).
2. **Default share of an inserted child.** Equal split with all siblings? `1/(n+1)`? Preserve existing children proportions and give the new child a fixed share (or split the adjacent edge)? The choice must be observable in `view-list`, `layout ratio=`, separator drag and snapshot output.
3. **`view-list` and structured payload format.** The binary tree header prints `b:<id> <orientation> ratio=<ratio>`. With 3+ children one branch ratio is ambiguous: decide whether to print per-child shares, separator ratios, or a branch header without a single ratio, and extend `ViewListReport.layout`/`ViewListEntry` consistently (branch ids, child order, shares).
4. **Orientation-mismatch and root behavior.** Confirm: matching orientation inserts into the branch; differing orientation wraps the branch (new branch id, old id preserved). Confirm what happens on a leaf root (`root` anchor rejected) and when a branch contains the moved view and collapses.
5. **Snapshot/migration.** Convert legacy binary trees into two-child branches preserving branch ids and `ratio` as shares `[ratio, 1-ratio]`; define linear-fallback construction (equal shares?) and schema/default compatibility for old snapshots. Preserve never-reuse of branch ids across restore.
6. **UI/geometry scope.** Update leaf rectangle/separator geometry and drag hit-testing for n children; confirm view badges still show the immediate parent branch (`b:<id> v:<id>`), and check whether `view-remove`/`open place=new`/`split=` placement rules need changes for multi-child branches.
7. **Dependencies.** Coordinate with 4.15 (panels/tabs UI) so the n-ary model does not conflict with the future tab-group split layout; the task remains post-0.1.0 and should not block 0.1.0.

### Expected tests when implemented

- Insertion into a matching-orientation branch preserves branch ids and appends/prepends as requested; orthogonal orientation wraps with a new id; nested same-orientation branches keep their ids unless explicitly removed.
- Collapse/pruning: branches never have one child; empty views/branches disappear; branch ids are never reused.
- Ratios/shares: `layout ratio=`, separator drag clamp, minimum pixel sizes, and consistent `view-list` tree/list/structured output for 2 and 3+ children.
- Snapshot round-trip and legacy binary conversion; the example above asserts exact tree output and ids.

Acceptance: a user can insert a view into an existing branch at its edge without creating an outer wrapper level, while the binary snapshot format and all current branch-id/focus/sync guarantees remain valid.

## 3.22 Status output scopes

Depends on: 2.12 (multi-view) and 2.13 (cursor settings).

- **Split global and per-view reports.** Bare `status` becomes session-level information (focus path, datasets, view summary, sync groups); view-specific details (view type, dataset, series, axis, data bounds, points, viewport, per-axis modes, annotations, table state, and cursor settings from 2.13) move to a read-only `status [view=<id>]` that never moves focus. Unknown ids are errors without fallback; the selector follows the flat `view=` rules.
- **Keep `view-list` a list.** Do not add per-view detail or cursor state to `view-list` output; keep the tree format clean and do not overload `format=list` with detail fields. `status [view=<id>]` is the canonical per-view read-back for CLI, GUI and MCP.
- **Model and structured output.** Update the command model (§5, §11.4 open question 3), `docs/commands.md` §3.6, `StatusReport` and its per-view/global payload split for agents and MCP, `docs/cursor.ru.md` read-back notes, and CLI/GUI tests.
- **Tests:** global status contains no view-specific ranges/viewport/cursor fields; `status view=<id>` reports one view, leaves focus and state unchanged, and rejects unknown view ids; `view-list` tree/list output is unchanged by the new status fields.

Acceptance: `status` reports session-wide state, `status [view=<id>]` reports one view read-only without moving focus, and `view-list` remains a simple view list.

## Derived counts and distribution view

Plan only: no counts or histogram view is implemented now. `mark=histogram` was removed on 2026-12-12 and is not promised for 0.1.0. This plan replaces the old 2.5.5 series mark; the actionable tasks are 3.13 (derived counts overlay), 3.14 (counts per X source) and 3.15 (distribution view).

**Contract**

- **A. Overlay counts (3.13, 3.14):** `counts [series=<ref[,ref...]>] [x=<col>] [bins=<n>] [band=<0..=1>] [y-axis=<left|right>] [color=] [visible=<bool>]` draws derived bars over one X source without changing any series `mark`. Derived layers live outside `Dataset.series` (not in the data table and not targeted by `chart series=`).
  - `series=` bins the X of the selected sources; layers are deduplicated by `(source_x, bins[, band])` (same bins reuse one layer, different bins stay distinct). `x=<col>` targets an explicit X column once 3.7 lands. Without a selector it is allowed only when exactly one X source is visible; otherwise it errors and lists the sources.
  - `bins` is the equal-interval count (default 20), `band` defaults to 1.0 so bins touch. `counts visible=false` removes all layers; `counts series=… visible=false` hides one.
  - Counts may share a value axis with series: default to the left axis when it is free (so the main right axis does not rescale), otherwise the source series' axis; `y-axis=` overrides. `fit`/auto-range include the counts on their axis.
- **B. Distribution view (3.15):** `histogram <column> [bins=<n>]` opens a separate generic/`Plot` view where X is the column's values and Y is the counts; the source XY/OHLC view and its series are untouched. The view type is independent of the dataset type: a generic/Plot view can open over an OHLC dataset (price/series histogram) and must not force the `Chart` engine just because the dataset has bars.

**Sequencing**

1. **Now (done 2026-12-12):** `mark=histogram`, the `bins=` key, `Presentation.bins` and `vvv-chart::derived` are removed; no histogram feature is promised in 0.1.0.
2. **After 0.1.0 — counts v1 on shared X (3.13).** Add the `counts` command, a derived bars layer over the shared X source, per-layer visibility, and the `(source_x, bins[, band])` dedupe. Depends on: the 0.1.0 release, 2.5.4 (command surface), 2.7 (Chart/Plot parity) and 2.12 (multi-series axes/views). Resolved sequencing: the 0.1.0 gate stays at 2.1–2.14, so counts starts after the release.
3. **With/after per-series X (3.7) — counts per X source (3.14).** Allow several counts layers for different X columns on one plot only when their `AxisKind` is compatible and the columns are deliberately overlaid on one domain; mixing timestamp and numeric X stays rejected. Depends on: counts v1 (3.13) and 3.7.
4. **After 0.1.0 — distribution view (3.15).** `histogram <column> [bins=<n>]` as a separate generic/`Plot` view (X = values, Y = counts) without touching the source XY/OHLC view; it can open over an OHLC dataset as a generic/Plot view. Depends on: the binning from 3.13/3.14 and separate views from 2.12; automatic binning strategy follows in Stage 4 task 4.7.

The Stage 4 "Histogram binning strategies" task (4.7) applies to these derived layers, not to a series mark.

**Tests (when implemented):** one layer per distinct X source; dedupe by `(source_x, bins[, band])` (different `bins` stay distinct); per-layer visibility; the left-if-free Y default and `y-axis=` override; `fit` includes the counts; derived layers are absent from the data table and from `chart series=`; a distribution view opens as a generic/Plot view over an OHLC dataset; invalid selectors/values reject before mutation.
