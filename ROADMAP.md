# ROADMAP

## Task rules

- Max 12 words per task; one line, scannable at a glance
- Format: `- [ ] Name (ID) — 3–6 word outcome.`
- Details, commands, constraints and dependencies live in `docs/tasks/stage-N.md`

## Stage 0. Repository and Documentation Skeleton

Goal — repository, license, and documentation skeleton.
Details: [docs/tasks/stage-0.md](docs/tasks/stage-0.md)

- [x] Specification and landscape review (0.1) — baseline requirements and landscape captured
- [x] Technical direction (0.2) — chart and data layer chosen
- [x] ROADMAP refinement (0.3) — staged task plan established
- [x] High-level architecture (0.4) — engine, core, UI, CLI boundaries defined
- [x] Apache-2.0 license (0.5) — LICENSE and NOTICE added
- [x] Authoring AGENTS.md (0.6) — contributor rules recorded
- [x] Documentation translation (0.7) — core docs translated; Russian linked
- [x] README and AGENTS alignment (0.8) — structure matches repository
- [x] Initial public repository and CI (0.9) — initial commit and optional CI

## Stage 1. Minimal Visualization Prototype

Goal — one working minimal scenario: full-window chart from a CSV with no unnecessary shell.
Details: [docs/tasks/stage-1.md](docs/tasks/stage-1.md)

- [x] Cargo workspace and CLI (1.0.1) — single binary, headless CLI scaffold
- [x] FerroChart narrow vendor slice (1.0.2) — core and render vendored with attribution
- [x] eframe integration verification (1.0.3) — wgpu and CPU fallback smoke-tested
- [x] Unified command surface (1.0.4) — CLI and prompt share parser
- [x] Application window shell (1.0.5) — progressive egui UI around chart
- [x] Local series loading (1.0.6) — CSV series loaded locally
- [x] Line series rendering (1.0.7) — line chart on shared axes

## Stage 1.a. FerroChart Audit & Architecture Re-alignment

Goal — verify the vendored crate slice and UI host choice against upstream FerroChart before building interaction, LOD, and annotations.
Details: [docs/tasks/stage-1.md](docs/tasks/stage-1.md)

- [x] Upstream FerroChart audit (1.a.1) — crate responsibilities documented
- [x] UI host comparison (1.a.2) — egui shell versus native winit
- [x] Required vendor crates vendored (1.a.3) — examples and binaries excluded
- [x] Crate boundary re-evaluation (1.a.4) — redundant adapter layers removed
- [x] Stage 1–2 task refinement (1.a.5) — remaining roadmap tasks revised

## Stage 1 (Continued). Minimal Visualization Prototype

Goal — finish the minimal prototype: interaction, annotations, performance, and UX polish.
Details: [docs/tasks/stage-1-continued.md](docs/tasks/stage-1-continued.md)

- [x] Axis model and anchors (1.1) — explicit axes and typed anchors
- [x] PlotView renderer integration (1.2) — real numeric X rendered
- [x] Pointer input bridge (1.3) — engine handles pan, zoom, cursors
- [x] Logical-coordinate annotations (1.4) — anchored notes survive navigation
- [x] Large-series performance (1.5) — pan/zoom at hundreds of thousands
- [x] Zero-copy GPU rendering (1.6) — wgpu texture shared; CPU fallback
- [x] UI visual design (1.7) — visual principles and tokens approved
- [x] Mechanical UI and annotation text (1.8) — unified tokens and Cyrillic font
- [x] Command-bar UX (1.9) — Helix-style completion and command sequences
- [x] CLI semantics clarity (1.10) — bare invocation opens GUI; rest headless
- [x] Command grammar usability (1.11) — canonical label key; no aliases
- [x] Plot keyboard navigation patch (1.12) — arrows and Home/End added
- [x] Stage 1 test pass (1.13) — acceptance scenario covered, tests green

## Stage 2. Data and Verification

Goal — data import, verification, hierarchy, and multi-view foundation for 0.1.0.
Details: [docs/tasks/stage-2.md](docs/tasks/stage-2.md)

- [x] binjr research spike (2.1) — parsing and workspace lessons recorded
- [x] CSV parsing profiles (2.2) — reusable profiles drive reproducible parsing
- [x] Series mapping and selection (2.3) — explicit X/Y column selection persisted
- [x] Data table panel (2.4) — virtualized searchable rows beside chart
- [x] Chart types and presentation (2.5) — marks, axes, grid configured by commands
- [x] Candlestick and volume rendering (2.6) — OHLC bars on shared axis model
- [x] Chart/Plot parity on OHLC (2.7) — annotations, presentation, read-back match
- [x] Helix research (2.8) — command and focus patterns documented
- [x] Terminology and hierarchy approval (2.9) — session and view model fixed
- [x] Focus model approval (2.10) — focus path and view ids defined
- [x] Command model, focus and alignment (2.11) — model approved; commands aligned
- [x] Multiple series, panes, axes, sync (2.12) — view layout tree and sync implemented
- [x] Cursor and crosshair settings (2.13) — opt-in per-view cursor settings
- [ ] Simple interactive picker (2.14) — files, datasets, series, views chooser
- [ ] Milestone 0.1.0 release (M0.1.0) — public release after Stage 2 acceptance

## Stage 3. Post-0.1.0 Data, Views and Polish

Goal — post-0.1.0 data import, view capabilities, and UI polish.
Details: [docs/tasks/stage-3.md](docs/tasks/stage-3.md)

- [ ] Column introspection command (3.1) — list CSV column count and names
- [ ] Semantic X validation (3.2) — duplicate keys reported; no coercion
- [ ] Command bar polish (3.3) — fuzzy highlights, hints, history, status copy
- [ ] Data composition (3.4) — concatenate files with ordering and provenance
- [ ] Columnar working cache (3.5) — binary column cache for large series
- [ ] FerroChart convergence study (3.6) — core/plot fork decision recorded
- [ ] Per-series X columns (3.7) — different X columns per series
- [ ] Multiple OHLC price series (3.8) — several price groups share one view
- [ ] Percentage and indexed OHLC scale (3.9) — relative price axis with read-back
- [ ] Percentage/indexed Plot scale (3.10) — relative value axes read back
- [ ] Cross-dataset series in one view (3.11) — series retain source dataset provenance
- [ ] Chart legend and visibility (3.12) — native legend drives presentation commands
- [ ] Derived counts overlay (3.13) — histogram bars over chosen X source
- [ ] Counts per X source (3.14) — multiple compatible count layers
- [ ] Distribution view (3.15) — histogram opens separate generic view
- [ ] Axis range clamp (3.16) — limits constrain pan and zoom
- [ ] Image export (3.17) — views or window captured by command
- [ ] Screenshot overlay annotation (3.18) — calibrated image underlay in logical coordinates
- [ ] Theme system (3.19) — light theme, font choice, editable themes
- [ ] Chart settings panel (3.20) — GUI drives existing command API
- [ ] N-ary view layout branches (3.21) — variable-arity containers with per-child shares
- [ ] Status output scopes (3.22) — global and per-view status reports

## Stage 4. Research and Systems

Goal — research workflows, annotation UX, panels, sessions, and statistics.
Details: [docs/tasks/stage-4.md](docs/tasks/stage-4.md)

- [ ] Annotation UX (4.1) — tool palette, styles, storage review
- [ ] Annotation label collision resolution (4.2) — overlapping labels stack adaptively
- [ ] Zone annotation and similarity search (4.3) — setups and matching historical fragments
- [ ] Simple rules with triggers (4.4) — rule runs and trigger visualization
- [ ] Layer ordering (4.5) — configurable z-order for series and annotations
- [ ] Selection and annotation statistics (4.6) — basic metrics over selected ranges
- [ ] Histogram binning strategies (4.7) — automatic Freedman–Diaconis binning
- [ ] Windowed value-axis auto range (4.8) — Plot auto Y fits visible X
- [ ] Heatmap density mark (4.9) — deferred until real 2D use case
- [ ] Per-series value scaling (4.10) — linear y transform for comparisons
- [ ] Chart-to-table synchronization (4.11) — table filters to chart X viewport
- [ ] Data table polish (4.12) — search highlights, tooltips, scrollbar fixes
- [ ] Session lifecycle and format (4.13) — portable session files with profiles
- [ ] Reset and destructive confirmation (4.14) — scoped reset and confirm policy
- [ ] Panels and tabs UI (4.15) — egui panel, tab and split hierarchy
- [ ] Dataset and series tree panel (4.16) — persistent navigation tree with drag-and-drop

## Stage 5. MCP and Extension

Goal — automation, MCP, IPC, and file-format evolution.
Details: [docs/tasks/stage-5.md](docs/tasks/stage-5.md)

- [ ] Command schema versioning and migration (5.1) — automatic migration for breaking changes
- [ ] MCP integration (5.2) — command catalog exposed as tools
- [ ] Single-instance command pipe (5.3) — IPC feeds running GUI engine
- [ ] Format refinement from usage (5.4) — cache and annotation formats evolve
- [ ] Optional scripting layer (5.5) — deferred until core stabilizes

## Engineering Backlog (Far Horizon)

Details: [docs/tasks/backlog.md](docs/tasks/backlog.md)

- [ ] ChartRenderer rename (EB1) — name reflects both engines
- [ ] Restore pedantic Clippy (EB2) — fix warnings after foundation
- [ ] Crate publishing metadata (EB3) — descriptions and readmes before release
- [ ] Conditional command chaining (EB4) — only for rule workflows; streams unplanned

## Beyond the Near Horizon

Details: [docs/tasks/backlog.md](docs/tasks/backlog.md)

- [ ] Live broker connections and order execution (FH1) — deferred far horizon
- [ ] Cloud and multi-user mode (FH2) — deferred far horizon
- [ ] Full strategy DSL (FH3) — deferred far horizon
- [ ] Exotic chart types (FH4) — polar, stem, needle; on demand
- [ ] Log visualization research spike (FH5) — separate binjr log research
