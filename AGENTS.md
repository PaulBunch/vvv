# AGENTS.md — vvv

## Project

Local-first tool for visualizing and exploring large 2D numerical datasets (math, time-series, harmonic, statistical, log, and market data). Primary near-term focus: historical market data research and rule/system verification; the tool is not limited to market data.

Rust, edition 2024, single binary. Chart is the center; UI grows around it (`egui` progressive disclosure). CLI is available from the first prototype. Start with [README.md](README.md), [ROADMAP.md](ROADMAP.md), [docs/spec.md](docs/spec.md), [docs/architecture.md](docs/architecture.md).

## Layout

Cargo workspace (`resolver = "3"`, edition 2024, `rust-version = 1.95`), single binary. Vendored crates are workspace members; add a vendored member to `[workspace.dependencies]` when a first-party crate starts using it, and reference it with `workspace = true`.

- `crates/vvv-core` — Domain Core: parsing, axis model, series/OHLC bars, presentation, logical annotations, research sessions; later stats/similarity/rules.
- `crates/vvv-chart` — first-party chart layer: `PlotView`, `ChartView`, adapters, theme, custom indicators/overlays built on the engine.
- `crates/vvv-ui` — `egui`/`eframe` shell and progressive panels.
- `crates/vvv-app` — binary entry point: CLI command surface, headless execution, GUI launcher (same operations for CLI, GUI, and future MCP).
- `vendor/ferrochart/` — isolated upstream slice: `ferrochart-core`, `-text`, `-render-cpu`, `-render-wgpu`, `-plot`. Keep `VENDOR.md` current; new domain-agnostic features and high-level chart logic go to `vvv-chart`.
- `docs/` — `spec.md`, `architecture.md`, `terminology.md` (canonical; short RU memo `terminology.ru.md`), `commands.md`, `command-bar-ui.md`, `tasks/` (atomic checklists; `ROADMAP.md` is the status source), plus RU research notes (`*.ru.md`).
- `scripts/` — developer helpers (`gui-sway-screenshot.sh`, `check-file-sizes.sh`); first-party shell.
- Root: `LICENSE` (Apache-2.0), `NOTICE` (upstream attributions), `REUSE.toml` (SPDX rules), `clippy.toml`.

## Commands

The workspace may live on NTFS/FAT/exFAT, where Cargo's incremental cache is unreliable. Prefix workspace check/test/clippy with `CARGO_INCREMENTAL=0`. Release builds are non-incremental by default.

- Check: `CARGO_INCREMENTAL=0 cargo check --workspace`
- Test: `CARGO_INCREMENTAL=0 cargo test --workspace`
- Clippy: `CARGO_INCREMENTAL=0 cargo clippy --workspace --all-targets -- -D warnings`
- Format check: `cargo fmt --all -- --check`
- File-size report (soft): `scripts/check-file-sizes.sh` — `SMALL` <40, `WARN` >=800, `ERROR` >=1500 total lines (tests included); medium files stay silent; exit code is always 0.
- Release build: `cargo build --release -p vvv-app`

If Cargo/rustc reports corrupted build metadata (`stream did not contain valid UTF-8`) or an ICE decoding the dependency graph, ask the user to run `cargo clean`; do not switch to a temporary target directory.

## Architecture Constraints

Hard rules (traps) — prefer these over reinventing layer boundaries. The full architecture map and rationale live in [docs/architecture.md](docs/architecture.md); do not restate architecture here.

- **Use the canonical vocabulary.** A chart pane, a view, a tab, a UI panel and a session panel are different objects; the engines are Chart (OHLC) and Plot (generic). Read [docs/terminology.md](docs/terminology.md) before naming new types, commands or docs. Keep the short Russian summary in [docs/terminology.ru.md](docs/terminology.ru.md) in sync in the same commit; the English file is canonical.
- **`Plot` for generic axes, `Chart` for the market axis.** Use `ferrochart-plot` for continuous numeric/date X, X–Y, logarithmic and categorical charts; use `ferrochart-core::Chart` for time-indexed OHLC/volume, financial panes and drawing tools. Never emulate numeric X with `0..N-1`. Panes inside one `Chart` share its time scale; separate views synchronize through the core `ViewState` (vendor `SyncGroup` is time-only and does not cover value axes).
- **One engine instance per renderer.** `ChartRenderer` holds one `PlotView` and one `ChartView`, creates each once, and switches on `Dataset::has_bars`; never recreate an engine per frame. The GPU backend caches layers by frame revisions, so invalidate that cache when the active engine changes. The same reuse rule applies to `Plot` LOD/hit-test state.
- **Set data once, change only the viewport.** Convert core columns on a dataset revision; navigation uses `Plot::set_view` / `handle_input` or `Chart::time_scale` / `price_scale`. No per-frame data conversion on the pan/zoom path.
- **Input belongs to the engine.** `vvv-ui` maps `egui` events to `InputEvent`, passes them to the active engine, and applies `InputResult::cursor`. Pan/zoom/axis-scaling/hit-testing math stays in the engine.
- **Domain Core is the single source of truth.** It owns parsing, the explicit axis model, series (OHLC bars in `Series.bars`; `Series.points` is the close projection for shared X–Y code), presentation, logical annotations, and sessions.
- **Logical coordinates for all markup.** Annotations must survive pan/zoom, resolution changes and prepends; anchor to domain keys/timestamps, never pixels or row indices. On the Chart, render core annotations with a first-party `LayerPlugin` overlay (2.7.1); do not mirror them into vendor drawings (that creates a second source of truth and conflicts with engine undo/selection).
- **Chart/Plot parity is a release gate.** OHLC must not feel like a different application: annotations, presentation, cursor modes and value-axis read-back are parity items. No command may be accepted but ignored; a deferred capability must be an explicit documented limitation.
- **UI host is `egui`/`eframe`.** `ferrochart-winit` is not vendored; see [docs/ferrochart-audit.ru.md](docs/ferrochart-audit.ru.md) (RU). UI is progressive: chart first, panels appear as needed.
- **Unified command surface.** `vvv-core` owns one parser/dispatcher shared by CLI args/stdin, the in-GUI `:` prompt, scripts, sessions, and MCP. Canon: `command [positionals...] [key=value...]`; named options are always `key=value`, with file paths and domain coordinates as the documented positional exceptions. Details: [docs/commands.md](docs/commands.md) §2.
- **MCP (Stage 4)** is a thin wrapper over the same operations, never separate business logic.
- **Vendoring is narrow.** Prefer a small vendored slice over a heavy dependency when control over interaction, overlays or the axis model is needed. Keep the set minimal (`ferrochart-indicators`/`-orderflow` stay deferred until a stage needs them).

## Rust Rules

- No `.unwrap()` / `.expect()` outside tests; propagate errors with `Result` + `?`.
- Avoid unnecessary `.clone()` / `.to_string()` when borrowing works.
- No `unsafe` unless explicitly requested.
- Prefer a small binary and modest resource use (target weak machines); keep the render/update path allocation-light.
- Comment only non-obvious intent, constraints or tradeoffs.

## Code organization

- Prefer extending an existing file when the change belongs to the same responsibility; avoid creating many small files.
- Avoid both extremes: no piles of tiny 20-line crumbs, and no file with more than ~800 lines of production code without a clear split into focused modules.
- Soft targets: ~400–800 lines of production code per file; up to ~1000–1200 total including tests is fine. When tests dominate the file, move them to a sibling `tests.rs` (`#[cfg(test)] mod tests;`); if that is still over the `WARN` threshold, split it into `foo/tests/<topic>.rs` under the same `tests.rs` root.
- Split by responsibility, not by an arbitrary line count. A slightly larger focused file is better than several vague 80-line modules. A split widens internal visibility: keep helpers private, use `pub(super)` only for a real sibling caller and `pub(crate)` sparingly, and let the facade re-export the public API; when several siblings need one helper, move it to a shared module instead of widening it repeatedly.
- Prefer `src/foo.rs` over `src/foo/mod.rs`; do not add new `mod.rs` files. A split `foo.rs` is a facade: public items plus `mod`/`pub use`. Its `SMALL` line is expected and is not a reason to merge files back.
- After non-trivial edits, run `scripts/check-file-sizes.sh`. It is a soft report, not a commit gate: `ERROR` is a split candidate, `WARN` a signal to review, `SMALL` a tiny-file prompt (facades and existing single-purpose files excepted).

## SPDX headers

- **First-party code/config** (`crates/**/*.rs`, `Cargo.toml`, `.github/**/*.yml`, scripts):

  ```rust
  // SPDX-FileCopyrightText: 2026 Paul Bunch
  // SPDX-License-Identifier: Apache-2.0
  ```

- **Markdown docs and test fixtures** (`*.md`, `**/tests/fixtures/**`): no inline headers; they are covered by `REUSE.toml`. Adding one to a CSV would change the data.
- **Unmodified vendored files:** leave upstream headers intact. If there is none, rely on the `vendor/**` entry in `REUSE.toml`; do not invent one.
- **Modified vendored files** (any change): use two copyright lines plus a modification notice, with the file's comment style:

  ```
  // SPDX-FileCopyrightText: <Upstream Project contributors>
  // SPDX-FileCopyrightText: 2026 Paul Bunch (modifications)
  // SPDX-License-Identifier: Apache-2.0
  //
  // Modified from <Upstream Project> <version>.
  // <optional one-line description of the change>
  // See the top-level NOTICE and REUSE.toml for full upstream attribution.
  ```

  Never replace upstream attribution with only your own copyright.
- **New vendor tree:** add `VENDOR.md` (URL, version, commit, snapshot date, removals, manifest changes), register it in `NOTICE`, and add a `REUSE.toml` annotation. Do not leave a tree without all three.
- Do not run `reuse lint` in sandboxed environments; maintain headers manually. Locally, enable the pre-push hook (`git config core.hooksPath .githooks`).

## Agent workflow

### Roles

- **Arbiter** (multi-step or multi-crate tasks): owns the plan, writes self-contained prompts, assigns disjoint scopes, reviews diffs, runs the final checks, and commits only when the user asks. Delegate heavy research, broad searches, bulk implementation and long test logs to subagents.
- **Subagent/implementer:** receives the repo root, exact scope, files to read, non-goals, verification commands and report format. It does not rediscover the whole repository, does not edit outside its scope, and does not commit unless asked.
- **Skills:** the arbiter may load the `skill` tool and tell a subagent to load a relevant skill (for example `ponytail` for a minimal-code task) when it materially helps.
- **Context hygiene:** if the arbiter's context is saturated or the task drifts, propose a fresh arbiter session with a short handoff (state, commits, next prompt). Suggest rather than silently degrading.

### Tooling

- Prefer native IDE tools: `read_file`, `grep`, `find_path`, `list_directory`, `edit_file`, `write_file`, `diagnostics`.
- If `read_file` returns an outline for a large file, call it again with `start_line`/`end_line`; do not switch to `sed`/`cat` for that.
- Batch independent reads/searches in one step.
- Use `terminal` only for build/test/git/scripts, or when no native tool applies. Minimize `cat`, `sed`, `head`, `tail`, `echo` and shell `rg`/`find` for source reading; prefer the native tools. Shell `rg`/`fd` is fine when it is genuinely simpler.
- For long command output, write to `target/*.log` and inspect only the summary/tail. Before opening a full log on failure, check its size (`wc -l` / `ls -lh`): if it is abnormally large (> 1024 KB or > 10,000 lines), stop, do not read it into context, and warn the user.

### Reporting

- Report in the user's language. Be concise and human: what changed in behavior, what was verified, what is left.
- If all checks pass, one line is enough: "checks passed, no issues."
- If something fails, give the cause, the failing command, and the next step; do not dump the whole log.
- Answer the user's explicit questions. Call out only changes that affect architecture, UX, data safety, or the public command surface; a file-by-file dump is unnecessary otherwise.

### Definition of done

1. Read `AGENTS.md`, `ROADMAP.md` and the relevant `docs/` before editing.
2. Make minimal, targeted changes aligned with the current stage; keep the workspace compiling.
3. Run `check`, `test`, and `clippy` for non-trivial edits; fix errors and warnings.
4. Leave the tree in a state the user can review; commit only when asked.

The file-size report is optional after non-trivial edits; `ERROR` is a split candidate, `WARN` a soft signal. Do not block a commit on it.

## Rules hygiene

- Keep this file high-signal: rules are traps to avoid, not an architecture map; details belong in `docs/`.
- Add a new rule only if it is non-obvious, has come up repeatedly, and is specific enough to act on.
- Prefer clarifying or merging an existing rule over appending a new one.

## Language

- Code, comments, CLI messages, user-visible strings, and commit messages are in English.
- Commit messages follow Conventional Commits (`<type>(<scope>): <summary>`) with short lowercase scopes (e.g., `core`, `chart`, `ui`, `app`, `csv`, `command`, `scripts`, `vendor`, `docs`, `license`, `workspace`), or no scope for cross-cutting changes. For non-trivial commits, add one blank line followed by consecutive `- ...` bullets with no blank lines between them; capitalize each bullet and omit trailing periods (e.g., `- Add headless screenshot helper script`).
- Every commit must leave the workspace compiling and runnable (never split a change into non-compiling commits); verify with `cargo check --workspace` before committing.
- Core docs (`README.md`, `ROADMAP.md`, `AGENTS.md`, `docs/spec.md`, `docs/architecture.md`, `docs/commands.md`, etc.) are in English; `docs/*.ru.md` may remain in Russian with `(RU)` links.
- Reply in the same language as the user's prompt.
