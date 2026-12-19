# Stage 1 — Minimal Visualization Prototype

Initial Stage 1 tasks and the FerroChart audit from [ROADMAP.md](../../ROADMAP.md). The atomic continuation lives in [stage-1-continued.md](stage-1-continued.md). Status source: [ROADMAP.md](../../ROADMAP.md).

## Stage 1. Minimal Visualization Prototype

Goal: one working minimal scenario — full-window chart from a CSV with no unnecessary shell.

- Initialize Cargo workspace (`vvv-core`, `vvv-chart`, `vvv-ui`, `vvv-app`) with a single binary target and headless CLI support.
- Audit and vendor a narrow slice of FerroChart (`vendor/ferrochart`, core + render only, excluding docs/site/examples) with SPDX headers and upstream attributions in `NOTICE`.
- Verify `eframe` (`wgpu` + `tiny-skia` CPU fallback) integration in `vvv-chart` with a minimal render smoke test before building full UI panels.
- Unified command surface in `vvv-core`: terminal CLI (args/stdin) + in-GUI command prompt (`:` Helix-style) from the first prototype.
- Application window (`egui` shell, progressive disclosure around the central chart).
- Load a local series (CSV; later Parquet/cache as needed).
- Render line series on a shared axis model.

## Stage 1.a. FerroChart Audit & Architecture Re-alignment

Goal: verify the vendored crate slice and UI host choice against upstream FerroChart before building interaction, LOD, and annotations.

- Audit full upstream `ferrochart` repository against `vvv` requirements and document crate responsibilities in `docs/`.
- Compare `egui` (`vvv-ui`) shell vs. native `winit` (`ferrochart-winit`) host for input handling, cursors, command prompt `:`, and progressive UI panels.
- Vendor required upstream crates into `vendor/ferrochart` (excluding examples, benchmarks, binaries, and test artifacts per `AGENTS.md` rules).
- Re-evaluate workspace crate boundaries (`vvv-core`, `vvv-chart`, `vvv-ui`, `vvv-app`) and `docs/architecture.md` to eliminate redundant adapter layers.
- Refine remaining Stage 1 and Stage 2 tasks in `ROADMAP.md` based on audit findings.

Criterion: architecture and vendored crate set are aligned in `docs/architecture.md`, `AGENTS.md`, and `vendor/ferrochart/VENDOR.md`. Audit and host decision: [docs/ferrochart-audit.ru.md](../ferrochart-audit.ru.md) (RU).
