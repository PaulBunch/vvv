# ROADMAP

Task details are refined as code is introduced.

## Stage 0. Repository and Documentation Skeleton

- [x] Specification and landscape review
- [x] Technical direction (chart layer, data layer)
- [x] ROADMAP refinement
- [x] High-level application architecture (chart engine, Domain Core, UI shell, CLI surface)
- [x] Apache-2.0 license (LICENSE + base NOTICE)
- [x] Authoring AGENTS.md
- [x] Translate core documents to English and link secondary Russian docs
- [x] Align README / AGENTS with actual repository structure
- [x] Initial commit, public repository, optional basic CI

## Stage 1. Minimal Visualization Prototype

Goal — one working minimal scenario: full-window chart from a CSV with no unnecessary shell.

- [x] Initialize Cargo workspace (`vvv-core`, `vvv-chart`, `vvv-ui`, `vvv-app`) with a single binary target and headless CLI support
- [x] Audit and vendor a narrow slice of FerroChart (`vendor/ferrochart`, core + render only, excluding docs/site/examples) with SPDX headers and upstream attributions in `NOTICE`
- [x] Verify `eframe` (`wgpu` + `tiny-skia` CPU fallback) integration in `vvv-chart` with a minimal render smoke test before building full UI panels
- [x] Unified command surface in `vvv-core`: terminal CLI (args/stdin) + in-GUI command prompt (`:` Helix-style) from the first prototype
- [x] Application window (`egui` shell, progressive disclosure around the central chart)
- [x] Load a local series (CSV; later Parquet/cache as needed)
- [x] Render line series on a shared axis model

## Stage 1.a. FerroChart Audit & Architecture Re-alignment

Goal — verify the vendored crate slice and UI host choice against upstream FerroChart before building interaction, LOD, and annotations.

- [x] Audit full upstream `ferrochart` repository against `vvv` requirements and document crate responsibilities in `docs/`
- [x] Compare `egui` (`vvv-ui`) shell vs. native `winit` (`ferrochart-winit`) host for input handling, cursors, command prompt `:`, and progressive UI panels
- [x] Vendor required upstream crates into `vendor/ferrochart` (excluding examples, benchmarks, binaries, and test artifacts per `AGENTS.md` rules)
- [x] Re-evaluate workspace crate boundaries (`vvv-core`, `vvv-chart`, `vvv-ui`, `vvv-app`) and `docs/architecture.md` to eliminate redundant adapter layers
- [x] Refine remaining Stage 1 and Stage 2 tasks in `ROADMAP.md` based on audit findings

Criterion: architecture and vendored crate set are aligned in `docs/architecture.md`, `AGENTS.md`, and `vendor/ferrochart/VENDOR.md`. Audit and host decision: [docs/ferrochart-audit.ru.md](docs/ferrochart-audit.ru.md) (RU).

## Stage 1 (Continued). Minimal Visualization Prototype

Atomic breakdown: [docs/tasks/stage-1-continued.md](docs/tasks/stage-1-continued.md). Tasks marked (user review) need the user's taste/iteration; (agent-only) tasks can proceed in a clean agent session without blocking on them.

- [x] Bind the core axis model (`vvv-core` `AxisKind`, typed domain keys) to `ferrochart-plot` axes (`Linear`/`Log`/`Category`/`Date` + `AxisFormat`) and render real numeric X values instead of `0..N-1` time slots (removes the `00:00:00` labels)
- [x] Chart pointer interaction: convert `egui` pointer, wheel, pinch and leave events to `InputEvent`, forward to `Plot`/`Chart::handle_input`, apply `InputResult::cursor`; rely on built-in drag-to-pan, cursor-anchored wheel zoom, axis scaling, crosshair, hit-testing and kinetic pan instead of manual zoom/pan math
- [x] Save and restore simple annotations with typed logical anchors (continuous `x`, timestamp, or category key; never pixels or raw row indices): `Plot` rules/labels for lines, zones and text; `Chart` drawings for `(time, price)` on the discrete market axis
- [x] Pan / zoom at hundreds of thousands of points: set `MarkData`/`SeriesData` once per dataset change, navigate via `Plot::set_view`/`handle_input`, rely on `Plot` per-pixel-column decimation and `Chart` LOD/GPU chunks; remove per-redraw `Vec` rebuilding from `vvv-chart`
- [x] Zero-copy GPU rendering: share eframe's `wgpu` device with the vendored renderer and draw through `egui_wgpu::CallbackTrait` (as in upstream `examples/egui`), keeping RGBA texture upload as the CPU fallback
- [x] UI visual design (user review): start from the product UVP and derive 3–4 UI/UX principles in the form `value → visual rule → anti-pattern`; then iterate on the flat Helix/Zed-style palette, typography, spacing, borders and chart theme; decide annotation label placement/default appearance; record the principles and tokens in `docs/ui-style.md`
- [x] Mechanical UI and annotation text (agent-only): apply the agreed tokens, choose one mono family with Cyrillic coverage (Lilex 2.630 vendored in `crates/vvv-chart/assets/fonts`; the JetBrains Mono subset stays text-engine font 0 as the symbol fallback), keep overlays unclipped and the chart rect stable, and keep the README credits current
- [x] Command-bar UX (agent-only): fix `Shift+Tab`, navigate candidates in Helix column order (top-to-bottom within a column, then the next visible/hidden column set), keep Level-2 closed on activation/partial prefixes and open it only on `Tab`/exact match, define the Level-2 text contract (summary/syntax/aliases/options, wrapping and height), add ghost autocomplete (accept with `Right`), and support `;`-separated command sequences (`&&`/`||` deferred; `&`/`|` require a job/stream model)
- [x] CLI semantics clarity (agent-only): bare `vvv` opens the GUI; every other CLI invocation is headless; state this explicitly in `--help`, README/CLI docs and examples, with a hint when a positional looks like a file path; do not add `--session` or `vvv <file>` GUI shortcuts until the Session entry point exists
- [x] Command grammar usability (user review): keep `label=...` as the only annotation-label form (no positional/space-separated labels or `-l` alias on Stage 1); option entry is accelerated by Stage 2 argument/option hints instead of alternative grammar; decision recorded in `docs/commands.md`
- [x] Vendor `Plot` keyboard navigation (agent-only): patch `ferrochart-plot` to handle arrow keys and Home/End, with SPDX attribution, `VENDOR.md` update and tests; keep the fallback of a thin `vvv-chart` adapter only if the vendor patch is rejected
- [x] Stage 1 tests (agent-only): `vvv-core` unit/integration tests (CSV parsing, axis mapping, annotation anchoring across prepend/pan/zoom, command parser) and `vvv-chart` tests (plot input/hit-test/decimation + render smoke, stable viewport after data set once)

Criterion: [minimal acceptance scenario](docs/spec.md#minimal-acceptance-scenario-stage-1-prototype) passes.

Status (2026-12-06): Stage 1 is complete. `cargo test --workspace` is green, the minimal acceptance scenario is covered by `crates/vvv-core/tests/acceptance.rs` and the `vvv-chart` render tests.

## Stage 2. Data and Verification

Atomic breakdown and 0.1.0 release checklist: [docs/tasks/stage-2.md](docs/tasks/stage-2.md) and [docs/tasks/milestone-0.1.0.md](docs/tasks/milestone-0.1.0.md). Post-0.1.0 tasks: [docs/tasks/stage-3.md](docs/tasks/stage-3.md).

### 0.1.0 scope (tasks 2.1–2.14)

- [x] Research spike (2.1): study binjr (Java) CSV/datetime parsing, reusable parsing profiles, workspace/session UX, and record reusable patterns plus rejected ideas in `docs/binjr-research.ru.md` (RU)
- [x] Parsing profiles for "raw" CSVs (2.2): date/time, delimiters, header detection, column mapping, numeric locale and skip/comment rows; save, load and reapply named profiles without changing the source file
- [x] Series mapping and selection (2.3): choose which column is X and which columns are Y; support indexed, timestamp and categorical X and one or more Y series from one table; persist the mapping in the profile/session
- [x] Data table (2.4): show loaded rows with search and column filtering, virtualized for large datasets, without leaving the chart window
- [x] Chart type and presentation (2.5): line, area, scatter, bars; colors, log axes, stacking and overlay as **series properties** (not separate chart modes); axis visibility including vendor `AxisOptions::line_visible` (or `axis_line: Option<Rgba>`) so labels/grid can remain when the axis line is hidden; expose presentation and axis/grid through the unified command surface (`key=value`). **No chart settings GUI panel in 0.1.0.** The histogram mark is removed; derived counts and distribution views are post-0.1.0 tasks in Stage 3 (3.13–3.15).
- [x] Candlestick (OHLC) (2.6): series rendering on the shared axis model using `ferrochart-core::Chart` (`SeriesKind::Candlestick`/`Volume`, time-indexed discrete X, optional panes) rather than a first-party candlestick glyph
- [x] Chart/Plot parity (2.7): annotations, presentation and value-axis read-back on OHLC; no accepted-but-ignored command, and any deferred Chart capability (left value axis, independent `axis-line`) is an explicit documented limitation. Cursor modes stay with the separate pre-release crosshair task (2.13)
- [x] Helix research (2.8): study the Helix repository for commands, `:`-commands, palette, aliases, arguments, completion, buffers, windows/splits, focus, pickers and multiple views of one buffer; write a Russian report (e.g. `docs/helix-research.ru.md`), compare it with our addressing rules, and list findings and open questions. No code changes
- [x] Terminology and hierarchy approval (2.9): after 2.8 approve the vocabulary and `Session → Session panel → Tab group → Tab → View → Chart pane` hierarchy, keep tab groups and split layout, confirm one tab = one View, view type independent of dataset (a Plot view may open over an OHLC dataset), record view kinds and their sync behavior (chart, dataset table, series table) and defer binjr-style multi-view tabs, clarify the series definition, and update `docs/terminology.md`, `docs/terminology.ru.md`, `docs/session-model.ru.md` with an ASCII diagram and open questions. No code changes
- [x] Focus model and interaction targets approval (2.10): after 2.9 define focus placement and scope in the hierarchy (a single session-level focus path with remembered active child per container), focus transitions and fallback, implicit focus versus explicit flat selectors, stable numeric view ids shown in the GUI and addressed by `view=`, and visual focus indication in the status bar/command bar; research Zed and revisit the Helix focus/window open questions; complete and approve the Russian focus model draft in `docs/focus-model.ru.md` and sync terminology/session-model if the vocabulary changes. No production code
- [ ] Command model, focus basics and command alignment (2.11):
  - [x] 2.11.1 Russian draft (`docs/commands-model.ru.md`) covering focus + flat selectors (`view=` only view-level key with stable numeric view id, `pane=`, `axis=`/`axes=`, `series=`, `dataset=`, later `group=`, `panel=`; no alternate/generic target key), Multi-target, `file → dataset → series` resolution across datasets, global vs targeted commands, `range`/`fit`/`pin` and the fate of `range-mode`, `open`/replace rules, headless/MCP rules, scalable `CommandSpec` metadata and no path syntax; no code in 2.11.1 (2026-12-15; migration table only as a service note)
  - [ ] 2.11.2 implement focus core (single focus path, numeric view ids, `view=` resolution, transitions/fallback, persistence, focus coordinates)
  - [ ] 2.11.3 align current commands/catalog/parser/UI/CLI/docs/tests with the model (breaking changes allowed pre-0.1.0; migration table only as a service aid)
  Depends on 2.8–2.10
- [ ] Multiple series / panels / axes / sync (2.12): multiple marks with left/right axes on one `Plot`; chart-internal panes (volume/indicators, one shared time scale, no `SyncGroup` inside one `Chart`); separate views synchronized via `SyncGroup` or `PlotEvent::ViewChanged`; view layout via the `layout` command using explicit sides (`split=left|right|top|bottom`, default `right`; named `layout` from the start so it survives tabs); `y-axis=left|right` covers the current multi-axis need, while `y-scale=k*y+b` is a later follow-up (Stage 4, task 4.10)
- [ ] Cursor/crosshair mode (2.13, pre-release): the snapping crosshair becomes opt-in (off by default); add a per-chart cursor mode — off / follow-pointer / snap-to-nearest — set through the unified command surface (no dedicated GUI widget), reusing the vendor crosshair toggle/style where it suffices, else a narrow `ferrochart-plot` patch
- [ ] Simple picker for interactive target selection (2.14): a reusable chooser for files, datasets, series and views (not a persistent dataset tree) with fuzzy filter, columns, preview, keyboard navigation, Enter for the default action and Esc to cancel; each action maps to an existing command/core operation with explicit selectors and cancel changes nothing; builds on focus/addressing from 2.10/2.11 and benefits from 2.12

- [ ] **Milestone 0.1.0 — first public release (after tasks 2.1–2.14):** cut the release once all Stage 2 tasks are accepted and the release checklist in [docs/tasks/milestone-0.1.0.md](docs/tasks/milestone-0.1.0.md) is green. No OHLC command may be accepted but ignored; any deferred Chart capability is an explicit documented limitation. Task 2.5 is accepted when presentation, axis and grid can be controlled **via commands** (a GUI settings panel is not required). CI, version/tag, changelog, docs and binary packaging are part of this gate; target platforms, signing and crates.io publishing remain open questions.

## Stage 3. Post-0.1.0 Data, Views and Polish

Atomic breakdown, detailed tasks and the derived-counts plan: [docs/tasks/stage-3.md](docs/tasks/stage-3.md).

- [ ] `columns [path]` introspection (3.1): print a CSV's column count and names, honoring the profile/delimiter; companions the `open` profile options
- [ ] Semantic X validation (3.2): detect duplicate categorical keys and report them; keep datetime/epoch finite-only (already enforced) — no silent coercion
- [ ] Command bar and status polish (3.3): fuzzy-matched character highlight in Level-1, command-specific argument/option/path hints after a space, a single `Ctrl+C`/status contract (what the status line owns, how it is displayed, and what copy does), and a dedicated GUI widget for the `help` result (the grouped catalog does not fit the status line)
- [ ] Data composition (3.4): concatenate series from several files (e.g. adjacent market-data days) with explicit ordering and source provenance; record the duplicate-X policy as a separate follow-up decision. When scoping, study binjr multi-file source binding (`TextFilesBinding`/`LogFilesBinding`, RRD/JRDS adapters) as the closest analog — see `docs/binjr-research.ru.md`
- [ ] Columnar working cache (3.5): columnar binary (Parquet / Arrow / custom) for large series
- [ ] FerroChart core/plot convergence study (3.6): compare the then-current upstream `ferrochart-core`/`ferrochart-plot` with our pre-patch `0.6.0` snapshot, inventory duplicated vs OHLC-unique concepts, estimate a unified fork vs the split slice + adapter vs upstreaming, and record the decision; see [docs/tasks/stage-3.md](docs/tasks/stage-3.md) §3.6
- [ ] Per-series X columns (3.7): assign different X columns to different Y series within one table (continuous-numeric / continuous-datetime / `xy`); keep the shared-X fast path for the common case
- [ ] Multiple price series on one OHLC view (3.8): map several OHLC groups (open/high/low/close, optional volume) from one table into several OHLC-backed series in the main market pane on one shared time axis and one right price scale; per-series color, down color and visibility through the 2.5.4 command surface; define which series feeds the volume pane when 2.12 panes are enabled. Decide the declaration grammar before coding (a group list inside one `ohlc=` value or a companion `series-add` command; never `;` inside a value) and the timestamp/gap policy (the vendor merges per-series times into a union axis and warns on inserted slots). Price series stay in the main pane; panes remain for volume/indicators. Depends on 0.1.0 (2.12) and 2.6; benefits from 3.12 (chart legend) for identification; `y-scale` is not a substitute. See [docs/tasks/stage-3.md](docs/tasks/stage-3.md) §3.8
- [ ] Percentage and indexed price scale on OHLC (3.9): expose the vendor `PriceScaleMode::{Percentage, IndexedTo100}` on the market chart's right scale so series with different price levels compare from a common base (percent change or index 100 at each series' first visible value). Add one pane-level command key (e.g. `chart price-scale=normal|percent|indexed`), define its interaction with the per-series `log` key on OHLC, read it back in `status`, and keep annotations anchored to raw prices while the axis labels show relative units. Depends on 0.1.0 (2.7) and 3.8 for the multi-series use case; vendor-native, no patch expected. See [docs/tasks/stage-3.md](docs/tasks/stage-3.md) §3.9
- [ ] Percentage/indexed value scale in Generic (Plot) (3.10): add percentage and indexed-to-100 value-scale modes to generic `Plot` views, comparable to the OHLC task 3.9. The vendored `Plot` currently has no such scale (only label formatting); evaluate a narrow `ferrochart-plot` patch versus first-party normalization, expose one command key, define interaction with `log`, and read it back in `status`. Depends on 3.9. See [docs/tasks/stage-3.md](docs/tasks/stage-3.md) §3.10
- [ ] Series from different datasets in one graphical view (3.11): `file → dataset → series`; a graphical view displays series and each series remembers its source dataset; series from different datasets in one graphical view for both generic (`Plot`) and OHLC (`Chart`) views; coordinate with data composition (3.4), per-series X (3.7) and OHLC multiple price series (3.8); preserve provenance for status/session/save and reference `docs/binjr-research.ru.md`. See [docs/tasks/stage-3.md](docs/tasks/stage-3.md) §3.11
- [ ] Chart legend and series visibility (3.12): a chart-native legend overlay plus per-series visibility controls that **only drive** the presentation/command API from 2.5.4; depends on 2.12 (multi-series); benefits from 3.19 (theme, later). Deferred from 0.1.0 so the release stays command-driven.
- [ ] Derived counts overlay (3.13): `counts [series=<ref[,ref...]>] [x=<col>] [bins=<n>] [band=<0..=1>] [y-axis=<left|right>] [color=] [visible=<bool>]` draws derived bars over one X source without changing any series `mark`. Derived layers live outside `Dataset.series` (not in the table or `chart series=`). Deduplicate by `(source_x, bins[, band])`; `bins` defaults to 20 and `band` to 1.0 so bins touch. Counts may share a value axis with series: default to the left axis when it is free (so the main right axis does not rescale), otherwise the source series' axis; `y-axis=` overrides, and `fit` includes the counts. `counts visible=false` removes all layers; `counts series=… visible=false` hides one. Depends on the 0.1.0 release, 2.5.4, 2.7 and 2.12. See the plan in [docs/tasks/stage-3.md](docs/tasks/stage-3.md#derived-counts-and-distribution-view)
- [ ] Counts per X source (3.14): allow several `counts` layers for different X columns on one plot when their `AxisKind` is compatible; the X columns are deliberately overlaid on the same domain (mixing timestamp and numeric X stays rejected). Depends on the derived counts overlay (3.13) and 3.7
- [ ] Distribution view (3.15): `histogram <column> [bins=<n>]` opens a separate generic/Plot view where X is the column's values and Y is the counts, leaving the source view untouched. The view type is independent of the dataset: it can open over an OHLC dataset (price/series histogram) and must not require the `Chart` engine just because the dataset has bars. Depends on the binning from 3.13/3.14 and separate views from 2.12; automatic binning strategy is 4.7. See [docs/tasks/stage-3.md](docs/tasks/stage-3.md) §3.15
- [ ] Viewport/axis range clamp (3.16): optional per-axis limits (default: data min/max ± padding) that keep pan/zoom inside the range; the vendor has `AxisRange::{Auto,Fixed}` and `locked` but no interactive clamp, so implement first-party (clamp the view after input). When touching the view model, make the auto-range air configurable too (default 3% horizontal / 10% vertical; manual ranges stay exact).
- [ ] Image export (3.17): `screenshot <path> [view=<id>[,<id>...]] [window=true] [format=...]` through the unified command surface (no `target=`): capture one or more views via `view=` (one image per view; focused view by default) or the whole application window in its current state via `window=true`; primarily for MCP and also usable as user-facing view export to png/jpg/svg with PNG first; CLI, GUI and MCP share one capture request
- [ ] Screenshot-overlay (3.18): image underlay anchored to axis values, classified as a view-level logical annotation/overlay (not per-series and not in Dataset/Series); the engine has no image draw command, so implement it as a first-party `vvv-chart` layer or `egui` composition using `Plot::value_to_px`/`px_to_value` for scaling and anchoring
- [ ] Theme system (3.19): a light theme from the same role map, font selection (Lilex default, JetBrains Mono option) and user-editable themes; keep one palette/typography source shared by the shell and the chart
- [ ] Chart settings panel (3.20): egui panel for axis/grid and per-series presentation that **only drives** the command/core API from 2.5.4; depends on the 2.5 command surface and benefits from 2.12 and 3.19 (theme). Per-series border width/style for bars and dot marks is a prerequisite on the same track: add it as a narrow `ferrochart-plot` patch (`MarkOptions` border fields → `IconInst` for points, an outline for bars) while fill opacity stays a single `fill-alpha` across area/bars/scatter; an independent border color is optional and deferred. Expose the new keys through 2.5.4.

## Stage 4. Research and Systems

Session/panel/tab/view hierarchy draft: [docs/session-model.ru.md](docs/session-model.ru.md) (RU).

- [ ] Annotation UX (4.1): evaluate a transient near-cursor tool palette for creating/editing annotations (radial wheel vs compact ortholinear grid; Concepts-style movable wheel as a touch reference — see [docs/annotation-ux.md](docs/annotation-ux.md)), user-defined annotation styles (the default style is defined in Stage 1), a storage-format review (including open standards where applicable), and incremental `apply_annotations` only when annotation counts justify it
- [ ] Adaptive annotation label collision resolution (4.2): keep rule/zone/text labels from overlapping inside the plot, especially labels along the horizontal axis (stack them along Y). Stage 1 places labels inside the plot but does not resolve collisions; this task starts when annotation density makes it visible
- [ ] Manual annotation of zones/setups and search for similar fragments in history (4.3); reuse typed anchors and, where applicable, `Plot` rules/labels or `Chart` drawing tools instead of new markup primitives
- [ ] Run simple rules over a series with trigger visualization (4.4); evaluate vendoring `ferrochart-indicators` when technical indicators are actually needed
- [ ] Layer ordering (z-order) for datasets and annotations (4.5): control which series/annotation draws on top; `Plot` draws marks in add order, so add a z-index (or reorder marks/rules) — first-party, possibly a small `ferrochart-plot` patch; the rich layer model (`LayerId`/`LayerPlugin`/`LayerPosition`) lives only in `ferrochart-core::Chart`, not the generic `Plot`. Note that the vendor also accumulates stacks in mark order, so a plain z-reorder changes stack floors too: decide whether one shared `order=` drives both draw and stack, or a separate `stack-order=` is needed (with a narrow patch that sorts stack members) so toggling `stack` or `visible` does not disturb the layering of many series.
- [ ] Basic statistics over selections and annotations (4.6); use `ferrochart_plot::compute` (histogram, KDE, quantiles) where it fits and first-party math for domain-specific metrics
- [ ] Histogram binning strategies (4.7): default to the Freedman–Diaconis rule (bin width `2 * IQR * n^(-1/3)`) with an explicit `bins=<n>` still overriding; define fallbacks for small `n` or zero IQR (Sturges/Scott or a fixed count) and expose `bins=auto`. The vendored `Plot` only renders bins (`Bins::Count`/`Bins::Width`) and has no automatic strategy, so the rule and its command grammar are first-party and build on the Stage 3 derived counts tasks (3.13–3.14) and the distribution view (3.15).
- [ ] Windowed value-axis auto range for Plot (`auto-window`) (4.8): make Plot's auto Y fit only the points inside the current X viewport, like the time-series `Chart` price scale, which already does this by default. Windowed is the only auto-Y mode; do not add a second whole-series auto mode (manual stays the explicit alternative). Reuse the core viewport-windowed rule; for `Plot`, compute extents over the visible X slice with a sorted/LOD lookup for large series. Depends on the per-axis auto/manual view model.
- [ ] Heatmap (2D density) mark (4.9) — deferred from 2.5: needs first-party 2D binning plus `ferrochart-plot` `Cells` color-scale/cell-size shaping; land when a real 2D-density use case appears
- [ ] Per-series value scaling `y = k*y + b` (4.10): a presentation transform for comparing series with different magnitudes or units on one axis. Add `y-scale=<k>` and `y-offset=<b>` keys and apply them first-party before `MarkData` (the vendor has no per-series linear transform); keep logical annotations in the raw domain (or document scaling them explicitly). Decide the interaction with log axes, stacking, derived counts and a shared `y_axis`.
- [ ] Cross-widget synchronization (4.11): chart viewport ↔ **series** table, not the raw-dataset table: one chart can show series from several datasets, so sync the resolved chart series; filter table rows to the X range in view; add a per-series X column to the table and range-filter it numerically (not by string). Useful for log analysis (cumulative `delta_t` histogram + message table); gated on the panel/tab sync model
- [ ] Data-table polish (4.12, deferred from the Stage 2 table panel): highlight search matches inside cells; tooltip on the search clear button; tune the table scrollbar look and position; pin the body's vertical scrollbar when the columns scroll horizontally (it currently travels with the wide content)
- [ ] Research-session lifecycle and format (4.13): define the session → panel → tab → view → dataset/annotation hierarchy in the docs; add a top-level `vvv <session-file>` GUI entry point (no dataset/session flags; extension TBD); bind a session to its dataset (path + fingerprint), allow rebinding a moved file, warn on mismatch, prompt to save unsaved annotations/viewport on exit, and make cross-dataset application an explicit compatibility-checked action; use `ChartState` (`serde` feature) where it fits, otherwise a first-party format with typed anchors; prefer a versioned JSON session (`*.vvv.json`) for MCP/automation, with TOML only if hand-editing becomes the primary scenario; embed each dataset's parsing profile in the session so reopening re-parses identically (see `docs/binjr-research.ru.md` §7.1). The provisional Stage 1 line-based session serialization module was removed before this task and is available in git history at commit `7e05940` if useful for recovery
- [ ] Hard `reset` and destructive-command confirmation (4.14): reserve `reset` for a settings reset to the profile/defaults, separate from `fit`. Keep the dataset and parsing profile; reset presentation, chart style, viewport and table UI; clear annotations only with an explicit opt-in. Add a shared `confirm=true` policy for destructive commands: a GUI/TTY prompt when omitted, while non-interactive/agent input fails with an actionable hint. Depends on `fit` and the per-axis view model; not part of Stage 2.
- [ ] Panels and tabs UI (4.15, Stage 4): implement the Session → panels → tabs → views hierarchy in `egui` (tab bar, split panels, tab move/fullscreen), driven by core session state and the command surface. This is the explicit home for UI tabs; they are not part of 0.1.0. Here `table` and `layout` move from global to targeted: table views take `view=`/`dataset=`/`series=`, split layout takes `panel=`/`group=`.
- [ ] Dataset/series tree panel (4.16): persistent binjr-style navigation tree of open datasets and their series inside the session panel (not a picker); shows open datasets with source/profile provenance and their series, lets the user add a chosen series to the current view (including drag-and-drop) or open it in a new view, and drives the same command/core API with explicit selectors; no separate business logic. Derived UI state comes from core session state; import/rebind/close remain explicit commands. Depends on 3.11 (series from multiple datasets), 4.15 (panels/tabs UI), 2.14 (picker) and 2.10/2.11 (focus/addressing); coordinate with 3.4/3.11 and reference `docs/session-model.ru.md`/`docs/binjr-research.ru.md`.

## Stage 5. MCP and Extension

- [ ] Command/script schema versioning and migration (5.1): give scripts and automation input an explicit schema version; record breaking command/alias changes in a migration table and auto-migrate older input (or fail with an actionable upgrade hint) before parsing. Cover renames such as `reset` → `fit`, moved options, and removed aliases; add fixtures for each migration and document the current schema alongside [docs/commands.md](docs/commands.md)
- [ ] MCP (5.2): expose the existing `vvv-core` command catalog, parser and structured payloads as MCP tools; no separate business logic
- [ ] Single-instance command pipe / IPC (5.3): feed commands into the running GUI, layered over the same command engine (only if it remains distinct from MCP)
- [ ] Refine cache and annotation file formats based on real usage (5.4)
- [ ] Optional scripting layer (5.5; not a blocker for early stages)

## Engineering Backlog (Far Horizon)

- Rename `ChartRenderer` to `FrameRenderer`/`ChartBackend` when the financial `Chart` path lands, so the name does not imply only `Chart`
- Restore `pedantic = { level = "warn", priority = -1 }` in the root `Cargo.toml` and fix the remaining Clippy warnings once the foundation stabilizes
- Add descriptions, readmes and publishing metadata to first-party crates before any crates.io publication
- Conditional command chaining (`&&`/`||`) only if rule or automation workflows need it; `|`/`&` require a stream/job model and are not planned

## Beyond the Near Horizon

- Live broker connections and order execution
- Cloud, multi-user mode
- Full strategy DSL
- Exotic chart types (polar, stem/needle, etc.) without real demand
- Log visualization research: a separate `binjr-log-research` spike on `indexes/parser`, `capture/`, `FacetEntry`/`FacetPillsContainer` and n-gram indexing (`logIndexNGramSize` etc. in `UserPreferences`); do not port the n-gram/Lucene index (same reasoning as the CSV index)
