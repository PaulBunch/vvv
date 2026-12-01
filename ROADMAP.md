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

Atomic breakdown: [docs/tasks/stage-1-continued.md](docs/tasks/stage-1-continued.md).

- [x] Bind the core axis model (`vvv-core` `AxisKind`, typed domain keys) to `ferrochart-plot` axes (`Linear`/`Log`/`Category`/`Date` + `AxisFormat`) and render real numeric X values instead of `0..N-1` time slots (removes the `00:00:00` labels)
- [ ] Chart pointer & keyboard interaction: convert `egui` events to `InputEvent`, forward to `Plot`/`Chart::handle_input`, apply `InputResult::cursor`; rely on built-in drag-to-pan, cursor-anchored wheel zoom, axis scaling, crosshair, hit-testing and kinetic pan instead of manual zoom/pan math
- [ ] Pan / zoom at hundreds of thousands of points: set `MarkData`/`SeriesData` once per dataset change, navigate via `Plot::set_view`/`handle_input`, rely on `Plot` per-pixel-column decimation and `Chart` LOD/GPU chunks; remove per-redraw `Vec` rebuilding from `vvv-chart`
- [ ] Save and restore simple annotations with typed logical anchors (continuous `x`, timestamp, or category key; never pixels or raw row indices): `Plot` rules/labels for lines, zones and text; `Chart` drawings for `(time, price)` on the discrete market axis
- [ ] Zero-copy GPU rendering: share eframe's `wgpu` device with the vendored renderer and draw through `egui_wgpu::CallbackTrait` (as in upstream `examples/egui`), keeping RGBA texture upload as the CPU fallback
- [ ] First-prototype UI/UX polish: flat minimalist Helix/Zed-style visual system (zero corner rounding, no shadows or 3D bevels, crisp `1px` borders, shared dark palette tokens between `egui` and `Plot`/`Chart`), consistent typography with monospace numeric readouts, aligned command bar/popups/status/chart edges, non-clipped command bar overlays, cursor at the end after `Tab` completion, and no chart/command-bar resize when popups appear
- [ ] Stage 1 tests: `vvv-core` unit/integration tests (CSV parsing, axis mapping, logical annotation anchoring across prepend/pan/zoom, command parser) and `vvv-chart` tests (plot input/hit-test/decimation + render smoke, stable viewport after data set once)

Criterion: [minimal acceptance scenario](docs/spec.md#minimal-acceptance-scenario-stage-1-prototype) passes.

## Stage 2. Data and Verification

Atomic breakdown: [docs/tasks/stage-2.md](docs/tasks/stage-2.md).

- [ ] Research spike: study binjr (Java) CSV/datetime parsing, reusable parsing profiles, workspace/session UX, and record reusable patterns plus rejected ideas in `docs/binjr-research.ru.md` (RU)
- [ ] Parsing profiles for "raw" CSVs (date/time, delimiters, column mapping), smoother than typical `binjr` workflow
- [ ] Candlestick (OHLC) series rendering on the shared axis model using `ferrochart-core::Chart` (`SeriesKind::Candlestick`/`Volume`, time-indexed discrete X, optional panes) rather than a first-party candlestick glyph
- [ ] Working cache for large series (columnar binary: Parquet / Arrow / custom)
- [ ] Screenshot-overlay: image underlay anchored to axis values; the engine has no image draw command, so implement it as a first-party `vvv-chart` layer or `egui` composition using `Plot::value_to_px`/`px_to_value` for scaling and anchoring
- [ ] Multiple series / panels: multiple marks with left/right axes on one `Plot`; multiple panes via `Chart` panes + `SyncGroup`, or several `Plot` instances with `vvv-chart` view synchronization (`PlotEvent::ViewChanged`)

## Stage 3. Research and Systems

- [ ] Manual annotation of zones/setups and search for similar fragments in history; reuse typed anchors and, where applicable, `Plot` rules/labels or `Chart` drawing tools instead of new markup primitives
- [ ] Run simple rules over a series with trigger visualization; evaluate vendoring `ferrochart-indicators` when technical indicators are actually needed
- [ ] Basic statistics over selections and annotations; use `ferrochart_plot::compute` (histogram, KDE, quantiles) where it fits and first-party math for domain-specific metrics
- [ ] Save research session (view + annotations + data references); use `ChartState` (`serde` feature) where it fits, otherwise a first-party session format with typed anchors

## Stage 4. MCP and Extension

- [ ] MCP: expose the existing `vvv-core` command catalog, parser and structured payloads as MCP tools; no separate business logic
- [ ] Refine cache and annotation file formats based on real usage
- [ ] Optional scripting layer (not a blocker for early stages)

## Beyond the Near Horizon

- Live broker connections and order execution
- Cloud, multi-user mode
- Full strategy DSL
- Exotic chart types (polar, etc.) without real demand
