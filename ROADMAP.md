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

- [ ] Audit full upstream `ferrochart` repository against `vvv` requirements and document crate responsibilities in `docs/`
- [ ] Compare `egui` (`vvv-ui`) shell vs. native `winit` (`ferrochart-winit`) host for input handling, cursors, command prompt `:`, and progressive UI panels
- [ ] Vendor required upstream crates into `vendor/ferrochart` (excluding examples, benchmarks, binaries, and test artifacts per `AGENTS.md` rules)
- [ ] Re-evaluate workspace crate boundaries (`vvv-core`, `vvv-chart`, `vvv-ui`, `vvv-app`) and `docs/architecture.md` to eliminate redundant adapter layers
- [ ] Refine remaining Stage 1 and Stage 2 tasks in `ROADMAP.md` based on audit findings

Criterion: architecture and vendored crate set are aligned in `docs/architecture.md`, `AGENTS.md`, and `vendor/ferrochart/VENDOR.md`.

## Stage 1 (Continued). Minimal Visualization Prototype

- [ ] Numeric X-axis formatting and domain X coordinates (replace default `00:00:00` time labels with actual numeric `x` values)
- [ ] Chart pointer & keyboard interaction in `vvv-ui` (drag-to-pan, cursor-anchored wheel zoom, axis/plot hit-testing and contextual mouse cursors)
- [ ] Pan / zoom at hundreds of thousands of points with allocation-light viewport slicing and viewport-width LOD/decimation
- [ ] Save and restore simple annotations in logical domain coordinates (domain keys/timestamps, not pixels or raw row indices)
- [ ] First-prototype UI/UX polish: readable spacing, typography/palette contrast, non-clipped command bar overlays, clear empty/status feedback, and responsive chart layout
- [ ] Stage 1 tests: `vvv-core` unit/integration tests (CSV parsing, axis mapping, logical annotation anchoring across prepend/pan/zoom, command parser) and `vvv-chart` LOD/render smoke test

Criterion: [minimal acceptance scenario](docs/spec.md#minimal-acceptance-scenario-stage-1-prototype) passes.

## Stage 2. Data and Verification

- [ ] Parsing profiles for "raw" CSVs (date/time, delimiters, column mapping), smoother than typical `binjr` workflow
- [ ] Candlestick (OHLC) series rendering using mapped columns on the shared axis model
- [ ] Working cache for large series (columnar binary: Parquet / Arrow / custom)
- [ ] Screenshot-overlay: image underlay, scaling and anchoring to axes/reference point
- [ ] Multiple series / panels, basic X-axis sync where appropriate

## Stage 3. Research and Systems

- [ ] Manual annotation of zones/setups and search for similar fragments in history
- [ ] Run simple rules over a series with trigger visualization
- [ ] Basic statistics over selections and annotations
- [ ] Save research session (view + annotations + data references)

## Stage 4. MCP and Extension

- [ ] MCP: data loading, navigation, annotation, statistics queries
- [ ] Refine cache and annotation file formats based on real usage
- [ ] Optional scripting layer (not a blocker for early stages)

## Beyond the Near Horizon

- Live broker connections and order execution
- Cloud, multi-user mode
- Full strategy DSL
- Exotic chart types (polar, etc.) without real demand
