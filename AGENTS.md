# AGENTS.md — vvv

## Project

Local-first tool for visualizing and exploring large 2D numerical datasets (math, time-series, harmonic, statistical, log, and market data).

Primary near-term focus: historical market data research and rule/system verification on history. The tool is not limited to market data.

Rust, edition 2024. Single binary. Chart is the center; UI grows around it (`egui` progressive disclosure). CLI available from the first prototype. See [README.md](README.md), [ROADMAP.md](ROADMAP.md), [docs/spec.md](docs/spec.md), [docs/architecture.md](docs/architecture.md), and [docs/tech-choice.ru.md](docs/tech-choice.ru.md).

## Layout

Cargo workspace (`resolver = "3"`, edition 2024, `rust-version = 1.95`), single binary. Vendored crates are workspace members; a vendored member is added to `[workspace.dependencies]` when a first-party crate starts using it, and referenced from that manifest via `workspace = true`.

- `crates/` — first-party workspace crates
  - `vvv-core` (Domain Core) — parsing, axis model, series, logical annotations, research sessions, and later stats/similarity/rules
  - `vvv-chart` — first-party chart layer: adapters, domain series/trade overlays, custom indicators, and new rendering modules built on top of the engine
  - `vvv-ui` — `egui` (`eframe`) shell and progressive panels
  - `vvv-app` — single binary entry point: CLI command surface, headless execution, and GUI launcher (same operations for CLI, GUI, and future MCP)
- `vendor/` — isolated third-party slices (`vendor/ferrochart/` for the `wgpu` + `tiny-skia` rendering core and the generic plot layer: `ferrochart-core`, `-text`, `-render-cpu`, `-render-wgpu`, `-plot`)
  - Each vendor tree has a `VENDOR.md` recording upstream URL, version, commit, snapshot date, what was removed, and how manifests were adapted (`vendor/ferrochart/VENDOR.md`).
  - Holds only original code and its internal refactoring/splits (preserving upstream copyright headers).
  - New domain-agnostic features and high-level chart logic go into `vvv-chart`, gradually replacing vendored parts over time.
- `docs/` — `spec.md` (requirements & axis model), `architecture.md` (layers & data flow), `commands.md` (command grammar & Stage 1 catalog), `command-bar-ui.md` (in-GUI command bar UI/UX), `ferrochart-audit.ru.md` (RU, upstream crate audit and host decision), `binjr-research.ru.md` (RU, binjr CSV/datetime/workspace research for parsing profiles), `session-model.ru.md` (RU, draft session/panel/tab/view hierarchy), `annotation-ux.md` (Stage 3 near-cursor annotation palette candidate), `ui-style.md` (UI principles and style tokens), `tech-choice.ru.md` (RU, chart/data stack rationale), `existing-apps.ru.md` (RU, landscape review), `tasks/` (atomic execution checklists; `ROADMAP.md` remains the status source)
- `LICENSE` (Apache-2.0), `NOTICE` (upstream attributions), `REUSE.toml` (SPDX/copyright path rules), `clippy.toml` (workspace lint config)

## Commands

This workspace may live on NTFS/FAT/exFAT mounts, where Cargo's incremental cache is unreliable. Prefix workspace check/test/clippy commands with `CARGO_INCREMENTAL=0` (as shown) to avoid stale-cache build failures and repeated retries. Release builds do not use incremental compilation by default.

If Cargo or rustc fails with corrupted build metadata (`stream did not contain valid UTF-8`) or an ICE while decoding the dependency graph, ask the user to run `cargo clean` before retrying. Do not switch to a temporary target directory as a workaround.

- Check: `CARGO_INCREMENTAL=0 cargo check --workspace`
- Test: `CARGO_INCREMENTAL=0 cargo test --workspace`
- Clippy: `CARGO_INCREMENTAL=0 cargo clippy --workspace --all-targets -- -D warnings` (after non-trivial changes)
- Release build: `cargo build --release -p vvv-app`

## Architecture Constraints

- **Chart engine is stateless w.r.t. files and history:** it receives a prepared series slice + viewport and only renders / navigates (pan, zoom, LOD).
- **`Plot` for generic axes, `Chart` for the market axis:** use vendored `ferrochart-plot` for continuous numeric/date X, X–Y, logarithmic and categorical charts; use `ferrochart-core::Chart` for time-indexed OHLC/volume, panes and financial drawing tools. Do not emulate numeric X by filling a time axis with `0..N-1`.
- **One `Chart` per `ChartRenderer`:** create the chart once and update its series/viewport across frames instead of rebuilding it. The vendored GPU backend caches background/main layers by frame layer revisions; a fresh `Chart` restarts them, so the cache looks valid and replays stale pixels (blank chart). The same rule applies to `Plot` and its internal LOD/hit-test state.
- **Set data once, change only the viewport:** converting core columns into `MarkData`/`SeriesData` every frame is prohibited on the pan/zoom path. Data conversion happens on dataset changes; navigation uses `Plot::set_view` / `handle_input` or `Chart::time_scale` / `price_scale`.
- **Input belongs to the engine:** `vvv-ui` converts `egui` events to `InputEvent`, passes them to `handle_input`, and applies `InputResult::cursor`. Pan/zoom/axis-scaling/hit-testing math stays in the vendored engine, not in the shell.
- **UI host is `egui`/`eframe`:** `ferrochart-winit` is not vendored; see [docs/ferrochart-audit.ru.md](docs/ferrochart-audit.ru.md) (RU).
- **Domain Core is the single source of truth:** owns CSV (later Parquet/cache) parsing, explicit axis model (`continuous X`, `discrete/indexed X`, `X–Y`, `categorical X`), series presentation, logical-coordinate annotations, and sessions.
- **Logical domain coordinates for all markup:** annotations must survive pan/zoom, resolution changes, and prepending historical data (on discrete axes, anchor to the underlying domain key/timestamp, never pixels or fragile row indices).
- **UI shell (`egui`) is progressive:** chart first, panels appear as needed. Architecture must allow UI growth without rewriting core or chart layers. Command bar layout, states, and key handling: [docs/command-bar-ui.md](docs/command-bar-ui.md).
- **Unified command surface from the first prototype:** `vvv-core` defines a single command parser/dispatcher shared by the terminal CLI (args/stdin), the in-GUI command prompt (`:` Helix-style), and later MCP. Grammar and Stage 1 catalog: [docs/commands.md](docs/commands.md). Canon is `command [positionals...] [key=value...]`; every named option is `key=value`, and positionals are a deliberate exception for file paths and domain coordinates. Details and anti-patterns: [docs/commands.md](docs/commands.md) §2.
- **MCP (Stage 4):** a thin wrapper over the same core/CLI operations, never separate business logic.
- **Vendoring:** prefer vendoring a narrow slice of the chart engine over a heavy external dependency when control over interaction, overlays, or the axis model is needed. Keep the vendored set minimal: `ferrochart-indicators` and `-orderflow` are deferred until a concrete stage needs them.

## Rust Rules

- No `.unwrap()` / `.expect()` outside tests — propagate errors via `Result` + `?`
- Avoid unnecessary `.clone()` / `.to_string()` when borrowing (`&str`, slices) works
- No `unsafe` unless explicitly requested
- Prefer small binary size and modest resource use (target weak machines)
- Keep the chart render/update path allocation-light

## SPDX headers

- **First-party code and config files** (`crates/**/*.rs`, `Cargo.toml`, `.github/**/*.yml`, scripts, etc.):

  ```rust
  // SPDX-FileCopyrightText: 2026 Paul Bunch
  // SPDX-License-Identifier: Apache-2.0
  ```

- **Markdown documentation** (`*.md`): do **not** add inline SPDX headers; they are covered by `REUSE.toml`.

- **Test data fixtures** (`**/tests/fixtures/**/*.csv` etc.): do **not** add SPDX headers. Real-world CSV samples normally have none, and adding them changes the data (line numbers, header detection). They are covered by `REUSE.toml`.

- **Unmodified vendored files**: prefer leaving upstream headers intact. If the file has none, rely on the corresponding entry in `REUSE.toml` (`path = "vendor/ferrochart/**"` etc.) and do **not** invent a header.

- **Modified vendored files** (any change, even one line):
  Always use **two** copyright lines + an explicit modification notice:

  ```
  // SPDX-FileCopyrightText: <Upstream Project contributors>
  // SPDX-FileCopyrightText: 2026 Paul Bunch (modifications)
  // SPDX-License-Identifier: Apache-2.0
  //
  // Modified from <Upstream Project> <version>.
  // <optional one-line description of the change>
  // See the top-level NOTICE and REUSE.toml for full upstream attribution.
  ```

  Replace the placeholders:
  - `<Upstream Project contributors>` → e.g. `FerroChart contributors` (or the exact copyright string if the upstream file already has one)
  - `<Upstream Project> <version>` → e.g. `FerroChart 0.6.0`
  - Use the correct comment style for the file (`//`, `#`, `/* */`, etc.)

  Never replace upstream attribution with only your own copyright.

- **Adding a new third-party / vendored component** (`vendor/<name>/…`):
  1. Add `vendor/<name>/VENDOR.md`: upstream URL, version, commit SHA, snapshot date, removed files, and manifest adaptations. Update it when the snapshot changes.
  2. Register the upstream attribution in `NOTICE` (project name, URL, license, copyright holders if known).
  3. Add a corresponding `[[annotations]]` entry in `REUSE.toml` with `precedence = "closest"`, the correct `SPDX-FileCopyrightText` and `SPDX-License-Identifier`.
  4. If you modify any of the newly added files, apply the **Modified vendored files** header rules above.

  Do not leave a new vendor tree without `VENDOR.md` and entries in both `NOTICE` and `REUSE.toml`.

- Do not run `reuse lint` in sandboxed agent environments; maintain header formatting manually according to the rules above. On local developer machines, enable the repository pre-push hook (`git config core.hooksPath .githooks`) to run `reuse lint` automatically before pushing.

## Workflow

1. Read relevant docs (`AGENTS.md`, `ROADMAP.md`, `docs/`) and existing modules before editing
2. Make minimal, targeted changes aligned with the current stage in `ROADMAP.md`
3. Run the verification commands from **Commands** (`cargo check`, `cargo test`, and `cargo clippy` for non-trivial edits)
4. Fix any errors or warnings before ending the turn

## Language

- Code, comments, CLI messages, and user-visible strings stay in English.
- Write commit messages in English following the **Conventional Commits** specification (`<type>(<scope>): <summary>`).
  - Prefer short, lowercase scopes matching the affected crate or subsystem (e.g., `core`, `chart`, `ui`, `app`, `csv`, `command`, `scripts`, `vendor`, `workspace`, `docs`, `license`), or omit the scope for cross-cutting changes.
  - For non-trivial commits, include a concise bulleted body summarizing the concrete changes (`- ...`). Start each bullet with a capital letter and omit trailing periods (e.g., `- Add headless screenshot helper script`).
  - Separate the subject and body with exactly one blank line. Keep body bullets consecutive with no blank lines between them.
- Every commit must leave the workspace compiling and the application runnable; do not split a change into commits that leave the tree uncompilable. Verify with `cargo check --workspace` before committing.
- Core documentation (`README.md`, `ROADMAP.md`, `AGENTS.md`, `docs/spec.md`, `docs/architecture.md`, etc.) is in English; secondary/research docs (`docs/*.ru.md`) may remain in Russian with clear `(RU)` links.
- Reply to the user in the same language as their prompt.
