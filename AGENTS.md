# AGENTS.md — vvv

## Project

Local-first tool for visualizing and exploring large 2D numerical datasets (math, time-series, harmonic, statistical, log, and market data).

Primary near-term focus: historical market data research and rule/system verification on history. The tool is not limited to market data.

Rust, edition 2024. Single binary. Chart is the center; UI grows around it (`egui` progressive disclosure). CLI available from the first prototype. See [README.md](README.md), [ROADMAP.md](ROADMAP.md), [docs/spec.md](docs/spec.md), [docs/architecture.md](docs/architecture.md), and [docs/tech-choice.ru.md](docs/tech-choice.ru.md).

## Layout (Target)

Code does not exist yet. Expected Cargo workspace structure once Stage 1 starts:

- `crates/` — first-party workspace crates
  - `vvv-core` (Domain Core) — parsing, axis model, series, logical annotations, research sessions, and later stats/similarity/rules
  - `vvv-chart` — first-party chart layer: adapters, domain series/trade overlays, custom indicators, and new rendering modules built on top of the engine
  - `vvv-ui` — `egui` (`eframe`) shell and progressive panels
  - `vvv-app` — single binary entry point: CLI command surface, headless execution, and GUI launcher (same operations for CLI, GUI, and future MCP)
- `vendor/` — isolated third-party slices (e.g., `vendor/ferrochart` for `wgpu` + `tiny-skia` rendering core)
  - Holds only original code and its internal refactoring/splits (preserving upstream copyright headers).
  - New domain-agnostic features and high-level chart logic go into `vvv-chart`, gradually replacing vendored parts over time.
- `docs/` — `spec.md` (requirements & axis model), `architecture.md` (layers & data flow), `tech-choice.ru.md` (RU, chart/data stack rationale), `existing-apps.ru.md` (RU, landscape review)
- `LICENSE` (Apache-2.0), `NOTICE` (upstream attributions), `REUSE.toml` (SPDX/copyright path rules)

## Commands

- Check: `cargo check --workspace`
- Test: `cargo test --workspace`
- Clippy: `cargo clippy --workspace --all-targets -- -D warnings` (after non-trivial changes)
- Release build: `cargo build --release -p vvv-app`
- License check: `reuse lint` (if installed)

## Tooling

- Search: always `rg`
- File discovery: `fd` if available, else `rg --files`

## Architecture Constraints

- **Chart engine is stateless w.r.t. files and history:** it receives a prepared series slice + viewport and only renders / navigates (pan, zoom, LOD).
- **Domain Core is the single source of truth:** owns CSV (later Parquet/cache) parsing, explicit axis model (`continuous X`, `discrete/indexed X`, `X–Y`, `categorical X`), series presentation, logical-coordinate annotations, and sessions.
- **Logical domain coordinates for all markup:** annotations must survive pan/zoom, resolution changes, and prepending historical data (on discrete axes, anchor to the underlying domain key/timestamp, never pixels or fragile row indices).
- **UI shell (`egui`) is progressive:** chart first, panels appear as needed. Architecture must allow UI growth without rewriting core or chart layers.
- **Unified command surface from the first prototype:** `vvv-core` defines a single command parser/dispatcher shared by the terminal CLI (args/stdin), the in-GUI command prompt (`:` Helix/SolidCraft/OpenCADStudio-style), and later MCP.
- **MCP (Stage 4):** a thin wrapper over the same core/CLI operations, never separate business logic.
- **Vendoring:** prefer vendoring a narrow slice of the chart engine over a heavy external dependency when control over interaction, overlays, or the axis model is needed.

## Rust Rules

- No `.unwrap()` / `.expect()` outside tests — propagate errors via `Result` + `?`
- Avoid unnecessary `.clone()` / `.to_string()` when borrowing (`&str`, slices) works
- No `unsafe` unless explicitly requested
- Prefer small binary size and modest resource use (target weak machines)
- Keep the chart render/update path allocation-light
- Include an `SPDX-License-Identifier` header in all source files (`Apache-2.0` for first-party files, using the project copyright from `NOTICE`). When adding a new crate/slice to `vendor/`, register its upstream attribution in `NOTICE` and `REUSE.toml`; when modifying vendored files, preserve upstream attribution and add a `Modified from <upstream>` notice with the project copyright.

## Workflow

1. Read relevant docs (`AGENTS.md`, `ROADMAP.md`, `docs/`) and existing modules with `rg` / file tools before editing
2. Make minimal, targeted changes aligned with the current stage in `ROADMAP.md`
3. Run `cargo check` and `cargo test` (plus `cargo clippy -- -D warnings` for non-trivial edits)
4. Fix any errors or warnings before ending the turn

## Language

Code, comments, CLI messages, and user-visible strings stay in English. Write commit messages in English following the **Conventional Commits** specification (e.g., `feat(core): ...`, `fix(chart): ...`, `docs: ...`). Core documentation (`README.md`, `ROADMAP.md`, `AGENTS.md`, `docs/spec.md`, `docs/architecture.md`) is in English; secondary/research docs (`docs/*.ru.md`) may remain in Russian with clear `(RU)` links.
