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
- [ ] Audit and vendor a narrow slice of FerroChart (`vendor/ferrochart`, core + render only, excluding docs/site/examples) with SPDX headers and upstream attributions in `NOTICE`
- [ ] Verify `eframe` (`wgpu` + `tiny-skia` CPU fallback) integration in `vvv-chart` with a minimal render smoke test before building full UI panels
- [ ] Unified command surface in `vvv-core`: terminal CLI (args/stdin) + in-GUI command prompt (`:` Helix-style) from the first prototype
- [ ] Application window (`egui` shell, progressive disclosure around the central chart)
- [ ] Load a local series (CSV; later Parquet/cache as needed)
- [ ] Render line and/or candlesticks on a shared axis model
- [ ] Pan / zoom at hundreds of thousands of points with allocation-light viewport slicing and viewport-width LOD/decimation
- [ ] Save and restore simple annotations in logical domain coordinates (domain keys/timestamps, not pixels or raw row indices)
- [ ] Stage 1 tests: `vvv-core` unit/integration tests (CSV parsing, axis mapping, logical annotation anchoring across prepend/pan/zoom, command parser) and `vvv-chart` LOD/render smoke test

Criterion: [minimal acceptance scenario](docs/spec.md#minimal-acceptance-scenario-stage-1-prototype) passes.

## Stage 2. Data and Verification

- [ ] Parsing profiles for "raw" CSVs (date/time, delimiters), smoother than typical `binjr` workflow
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
