# Stage 1 (Continued) — atomic tasks

Execution breakdown of the Stage 1 (Continued) items in [ROADMAP.md](../../ROADMAP.md). `ROADMAP.md` is the status source; this file is the working checklist. Mark a task done in both places.

Tasks marked `(agent-only)` can be executed end-to-end by an agent. `(user-in-the-loop)` tasks need the user's review or taste decisions; do not guess their outcome in a clean session.

Conventions: every task must keep `cargo check`, `cargo test`, and `cargo clippy --workspace --all-targets -- -D warnings` green. Tests are part of the task, not a separate phase unless stated.

Status (2026-12-06): Stage 1 is complete. `cargo test --workspace` is green, the minimal acceptance scenario is covered by `crates/vvv-core/tests/acceptance.rs` and the `vvv-chart` render tests.

## 1.1 Core axis model and typed anchors

Goal: make the axis explicit before the renderer switch.

- Add `AxisKind` to `vvv-core`: continuous numeric, continuous date/time, discrete/indexed (market bars), X–Y, categorical.
- Store the dataset's axis kind and the horizontal domain key type; `status` must report the axis kind instead of only a point count.
- Replace bare `f64` annotation coordinates with typed anchors: continuous `x`, timestamp, or category key. Keep serialization stable.
- CSV loading sets the axis kind from the parsed columns (numeric X vs. timestamp X) and keeps file order.
- Tests: axis-kind round trip, CSV classification, annotation anchor equality across a viewport change and a prepend.

Acceptance: no annotation or command API exposes a raw row index as an anchor; `status` reports the axis kind.

## 1.2 `PlotView` and renderer integration

Depends on: 1.1.

- Add `ferrochart-plot` to `[workspace.dependencies]` and to `vvv-chart`.
- Map the core axis model (`AxisKind`, typed domain keys) to `ferrochart-plot` axes (`Linear`/`Log`/`Category`/`Date` + `AxisFormat`) and render real numeric X values instead of `0..N-1` time slots (removes the `00:00:00` labels).
- Introduce a first-party `PlotView` (or equivalent) that owns one `Plot`, its `MarkId`s, and a data revision. `set_data`/`append` run only when the dataset changes.
- Navigation uses `Plot::set_view` / `handle_input`; repeated redraws with unchanged data must not rebuild `MarkData`.
- Let the existing backend wrapper render `Plot` frames (`ChartDataView::empty()`), keeping GPU/CPU selection and the RGBA access path for tests/fallback.
- Delete `ChartViewport`, `summary()`, and `visible_span`; use `vvv_core::Viewport`.
- Tests: render smoke on CPU and GPU; viewport change moves the visible range; data-set count does not grow on pan/zoom.

Acceptance: the UI renders a line series with real numeric X values and no `00:00:00` labels; unchanged-data redraws allocate no new mark columns.

## 1.3 `egui` input bridge and cursors

Depends on: 1.2.

- Convert `egui` pointer, wheel, pinch, double-click and leave events into engine `InputEvent`s over the chart rect; keep pointer capture when a drag starts on the chart. Key events are forwarded too, but `ferrochart-plot` ignores them until the vendor patch in task 1.12.
- Pass events to `Plot`/`Chart::handle_input`; apply `InputResult.cursor` through `ctx.set_cursor_icon`.
- Rely on the engine's built-in drag-to-pan, cursor-anchored wheel zoom, axis scaling, crosshair, hit-testing and kinetic pan instead of manual zoom/pan math in `vvv-ui`.
- Remove manual `zoom`/`pan` key math from `vvv-ui`; keep `zoom`/`pan` commands for CLI and scripts.
- Keep the `:` command bar, completion popups and status bar working; chart keys must not steal text input.
- Tests: event-mapping unit tests (wheel sign, modifiers, capture, leave); command-bar focus regression.

Acceptance: drag pans, wheel zooms around the pointer, axes scale, and the crosshair follows the pointer. Keyboard navigation is completed by task 1.12.

## 1.4 Annotations in logical coordinates

Depends on: 1.1, 1.2.

- Map `vvv-core` annotations to `Plot` `RuleOptions`/`LabelOptions`: vertical/horizontal lines, bands (`to`), text labels.
- On the discrete market axis, map typed anchors to `Chart` drawings for `(time, price)` instead of pixels or raw row indices.
- On category axes, store the category key and resolve it to the current slot index at draw time; never persist the slot index.
- Rebuild rules/labels only when annotations or the dataset change; viewport changes do not recreate them.
- Tests: save/load round trip; anchors survive pan/zoom, resize and a prepended dataset; category re-indexing.

Acceptance: all Stage 1 annotations render and restore in logical coordinates.

## 1.5 Large-series performance

Depends on: 1.2.

- Load a several-hundred-thousand-point series and exercise pan/zoom with the CPU fallback and GPU path.
- Set `MarkData`/`SeriesData` once per dataset change and navigate via `Plot::set_view`/`handle_input`.
- Rely on `Plot` per-pixel-column decimation and `Chart` LOD/GPU chunks; do not add a second first-party decimator unless a real gap is measured.
- Keep viewport changes allocation-light; record a simple before/after check in the task report (not a benchmark suite).
- Tests: decimation keeps per-column extremes (reuse the upstream invariant as a first-party test); pan/zoom smoke at target volume.

Acceptance: no per-redraw `Vec` rebuilds, no frame drops in the target range on the development machine; the CPU fallback remains usable.

Check (2026-12-02): 300k points, 800×400 CPU, release — 24 pan/zoom frames in 292 ms (~12 ms/frame, ~82 fps); debug — 1.48 s. `MarkData` is installed once (`data_revision == 1`), the decimated polyline stays within `4·width+8` vertices and keeps both spikes. No per-redraw `Vec` rebuild in `vvv-chart`.

## 1.6 Zero-copy `wgpu` rendering via `egui_wgpu::CallbackTrait`

Depends on: 1.2.

- Share eframe's `wgpu` device/queue/adapter with the vendored renderer (`GpuContext` from `eframe::CreationContext::wgpu_render_state`).
- Draw the offscreen chart texture through an `egui_wgpu::CallbackTrait` paint callback instead of `rgba()` readback; keep the RGBA texture upload as the CPU fallback.
- Handle target sRGB/non-sRGB formats as in the upstream `examples/egui`; keep screenshot support.
- Reference: upstream `examples/egui/src/main.rs` and §5.3 of [../ferrochart-audit.ru.md](../ferrochart-audit.ru.md) (RU).
- Tests: GPU smoke render through the callback path; CPU fallback still uploads a texture; screenshot capture still contains the chart.

Acceptance: the GPU path never calls `ChartRenderer::rgba()`; the CPU path is unchanged.

Check (2026-12-02): baseline on the pre-1.6 GPU path, 300k points at 1280×720: offscreen render 12.1 ms + `rgba()` readback 4.24 ms (3,686,400 bytes) per changed frame, before the UI's `ColorImage` copy and texture upload. After 1.6 the GPU path samples the offscreen texture through `egui_wgpu::CallbackTrait`; `ChartRenderer::rgba()` is not called and no CPU pixel copy/upload happens. CPU fallback still uploads the RGBA texture.

## 1.7 UI visual design (user-in-the-loop)

Depends on: 1.3.

- This task intentionally needs user review; do not guess the final look in a clean agent session.
- Start from the product UVP (why vvv exists: chart-first, local, precise, fast) and derive 3–4 UI/UX principles in the form `value → visual rule → anti-pattern`. These principles are the design filter; they are not a separate marketing document.
- Iterate with the user on the flat Helix/Zed-style visual system derived from those principles: palette tokens, typography scale, spacing, `1px` borders, square structural geometry (`0` radius on panels/tabs/chart/command bar) with one small accent-radius token on non-structural elements (value and exact roles TBD in the visual pass), no shadows/bevels, and the shared chart theme.
- Decide annotation label placement and the default annotation appearance (color, line width, dash, label background/offset), leaving a seam for user overrides later.
- Write `docs/ui-style.md` starting with the principles/filter section, followed by the agreed palette, typography, and border tokens plus the rules shared by `egui` and `Plot`/`Chart`.

Acceptance: the user approves the visual pass; `docs/ui-style.md` matches the implemented tokens.

Check (2026-12-05): the four-principle filter and review checklist are agreed; Gruvbox Dark palette, mono typography (`13/12/10` with a `24 px` command-bar line), spacing/density, command-bar geometry, series palette (8), annotation line/plate style, provenance and `3%` chart breathing room are recorded in `docs/ui-style.md` and `docs/command-bar-ui.md`. Accent radius is the single `2 px` value. Closed (2026-12-05): the user approved the visual pass; deferred items live in Stage 3 (status/fuzzy/hints, theme system) and Stage 4 (annotation label collision).

## 1.8 Mechanical UI and annotation text (agent-only)

Depends on: 1.7 for the agreed tokens; the Cyrillic work can start earlier.

- Apply the agreed dark tokens to the `egui` shell and the `Plot`/`Chart` theme: one monospace family (`13/12/10`), `1 px` borders, zero structural radius, no `egui` rounding/shadows, Zed status metrics (`30 px` high, `12 px` inset, `12 px` text).
- Apply the command-bar geometry from `docs/command-bar-ui.md`: full-width Level-1, 10 rows of `24 px`, equal adaptive columns, zero gaps, width-limited Level-2, and Level-2 visibility only on `Tab`/exact match. Nothing is row-highlighted until list navigation; the selection is an inverted filled plate with the single accent radius. The status bar shows the dataset basename, a short outcome and compact stats (`N pts`, `N ann`). Level-1 and Level-2 have independent height limits.
- Annotation appearance: solid `1 px` lines, label plates in the line color, and labels moved inside the plot (vertical rule at the bottom edge, horizontal rule at the right edge, zone at its top-left inset). This requires a narrow attributed `ferrochart-plot` patch for `RuleOptions` label placement; an `egui` overlay is rejected because it would bypass frames/exports. Add a first-party frame test for the label position.
- Add chart breathing room in the fitted viewport (`3%` per side until the user tunes it).
- Pick one mono family and add its Cyrillic coverage: the vendored `JetBrainsMono-Regular-subset.ttf` is Latin/symbol-only (verified: no U+04xx glyphs). Evaluate **Lilex** (OFL, already covers U+04xx, less vertically stretched at small sizes) as the preferred candidate, with the JetBrains Mono Cyrillic subset as the fallback; do not ship both families. Load the chosen font through the renderer's text engine (keeping the vendored font as font 0 if it stays) and replace the `egui` mono family with it; update `NOTICE`/`REUSE.toml`.
- Ensure command-bar overlays are not clipped and popups never resize the chart rect.
- Keep the README credits current: FerroChart is code attribution (Apache-2.0, linked to `NOTICE`); Helix (MPL-2.0) and Zed (GPL-3.0-or-later) are design references only, since no source code from them is included.
- Tests: Cyrillic annotation label renders; overlay/popup layout regression; no chart resize.

Acceptance: Russian labels render, overlays are stable, and no manual design decisions are needed in this task.

Check (2026-12-05): 1.8a is applied — shared Gruvbox Dark palette, one mono family at `13/12` with a `24 px` command line, status/command bar `30 px` of content under a `1 px` top separator (Zed parity) with `12 px` inset and vertically centered text, command mode on `bg.canvas` vs idle `bg.chrome`, square structural geometry with the accent-radius widgets, disabled `egui` shadows, full-width Level-1 with 10 rows of `24 px` and no selection until navigation, an inverted filled selection plate, independent Level-1/Level-2 height limits with a deterministic Level-1 height (no Level-2 jitter), calmer cream Level-2 card (`#EBDBB2`) with top/right separators and `12 px` padding with `20 px` lines, compact status content, muted axis labels (`text.muted`), hidden axis lines (grid only), reordered bright series palette (`#FABD2E` first), `8 px` chart field inset plus `3%` viewport breathing room. 1.8b is applied — annotation labels render inside the plot (`RuleLabelPlace::Inside` in the attributed `ferrochart-plot` patch): vertical rules at the bottom edge, horizontal rules at the right edge, zones at the top-left with a narrow-band fallback, plus a first-party frame test (`annotation_labels_are_drawn_inside_the_plot`). The mono/Cyrillic choice is done: **Lilex Regular 2.630** (SIL OFL-1.1, `crates/vvv-chart/assets/fonts`) is the single family for the `egui` shell and the chart `TextEngine`; Lilex is the engine's default font (`TextEngine::set_default_font`, answers `FontId(0)`), and the bundled ASCII subset stays the fallback for glyphs Lilex lacks. Cyrillic coverage is tested (`lilex_covers_cyrillic`).

## 1.9 Command-bar UX (agent-only)

Depends on: the existing command bar from Stage 1; independent of the visual-design task.

- Fix `Shift+Tab`: it currently behaves like `Tab`; backward cycling must move to the previous candidate.
- Navigate candidates in Helix column order: top-to-bottom within the first visible column, then the next visible column; at the bottom of the last visible column, the next `Tab` scrolls one column set right and selects the top of the first newly visible column. `Shift+Tab` mirrors the order.
- Add ghost autocomplete: show the untyped suffix of the best candidate, accept it with `Right`, keep `Tab`/`Shift+Tab` for cycling, keep the caret at the end after completion, and never block normal typing or paste.
- Keep the Level-2 card closed on activation and on partial prefixes; open it only for `Tab`/`Shift+Tab` cycling or an exact command/alias match (the state flag is `CommandPrompt::details`).
- Define the Level-2 text contract: use `CommandSpec` for summary, syntax, aliases, options and the unavailable reason; wrap long summaries inside the `54em` card without breaking the `20 px` line rhythm; cap the card height and keep long descriptions readable. Add a layout test with a long summary and an unavailable command.
- Support multiple commands in one input separated by `;` (outside quotes), executed sequentially with per-command status; errors are reported but do not stop the sequence, while `quit` does. Implement only `;` in Stage 1; `&&`/`||` are evaluated later with rules (Stage 4) or automation (Stage 5), and `&`/`|` require a job/stream model that does not exist yet.
- Update `docs/command-bar-ui.md` for the navigation order, ghost text and separators.
- Tests: `Shift+Tab` direction, column-major order and scroll-at-edge, ghost acceptance/caret, quoted separators, stop on `quit`.

Check (2026-12-05): `Shift+Tab` was swallowed by the plain-`Tab` check because `egui::InputState::consume_key` ignores extra Shift/Alt; `CommandKeys::read` now consumes Shift+Tab first and a regression test covers it. Verified through `scripts/gui-sway-screenshot.sh -x ':' -m 'Shift+Tab'`.

Check (2026-12-06): Level-1 windows its columns (`candidate_rows` / `first_candidate_column`), ghost text is accepted with plain `Right` and leaves the caret at the end, `Tab`/`Shift+Tab` substitutions also move the caret to the end, the Level-2 card starts with the summary, shows `Args:` without repeating the command name, uses one text color except `Unavailable:`, stacks lines on the `20 px` rhythm and reserves seven lines before scrolling, and `;` sequences live in `vvv_core::command::split_sequence` / `CoreState::execute_sequence`. The Level-2 `Area` id is keyed by command/width/availability so a longer card can grow after a shorter one; cards are pre-measured when the prompt opens and `fade_in` is disabled, so switching commands does not blink. Verified with `scripts/gui-sway-screenshot.sh -R 420x400 -x ':' -k Tab -K 2` (five `save` lines with the full Level-1 list). Tests cover scroll-at-edge, ghost/Tab caret placement, quoted separators, continue-on-error and stop-on-quit.

Acceptance: the command bar behaves like a Helix-style completion list and can apply a short annotation sequence in one line.

## 1.10 CLI semantics clarity (agent-only)

Depends on: the existing `vvv-core` command parser; independent of the visual-design and command-bar tasks.

- Bare `vvv` opens the GUI (empty now; the last session may become its default later).
- Every other CLI invocation is headless: `vvv open data.csv`, `vvv exec ...`, `-c/--command`, `--stdin` and `--headless`. State this at the top of `--help`, in the README/CLI docs and in every example.
- Do not add `--session` flags or `vvv <file>` GUI shortcuts in Stage 1. A dataset is opened inside the GUI via `:open`; the stateful GUI entry point will be the Session file (`vvv <session-file>`) once the session model exists.
- If the first positional looks like a file path rather than a known command, return a hint: run `vvv` and `:open ...`, or use `vvv open ...` headlessly.
- Keep `exec` as the headless multi-command runner for now and document it as such.
- Tests: bare `vvv` selects GUI; every command path is headless; the help text contains the rule; an unknown path produces the hint.

Check (2026-12-06): bare `vvv` still launches the GUI; every other form is headless and exits after printing; `--headless` is accepted as an optional explicit prefix. Usage states the rule at the top, README/`commands.md`/`architecture.md` repeat it and explain that a single command exits, `--stdin` is a command script (not a saved session), a path-like first positional returns the `:open` / `vvv open ...` hint, and unknown commands print a separate `hint:` line that points to `vvv --help` first and `vvv help` second. Tests cover GUI selection, headless prefixes, help text, the path hint and the unknown-command hint.

Acceptance: help and docs leave no doubt that CLI commands are headless; only bare `vvv` starts the GUI.

## 1.11 Command grammar usability (user-in-the-loop)

Depends on: 1.10.

- Keep `label=<text>` as the only annotation-label form (`vline 42 label=Breakout`, `vline 42 label="Entry zone"`). It is canonical for the CLI, command bar, scripts, sessions and MCP.
- Do not add a positional label, space-separated `label text`, or a short `-l`/`--label` alias on Stage 1: they would make `key=value` lines ambiguous and add debt for scripts, session files and MCP.
- Speed up option entry in the GUI through argument/option hints after a space (Stage 3, task 3.3), not through alternative grammar.
- Record the decision in `docs/commands.md`. The existing parser, `CATALOG`, tests and `prompt.rs` already match it and stay unchanged.

Check (2026-12-06): `label=` remains canonical; no sugar was added; option hints are scheduled in Stage 3, task 3.3; the decision is documented in `docs/commands.md`.

Acceptance: the user has tried the variants and the chosen syntax is documented and tested.

## 1.12 Vendor `Plot` keyboard navigation (agent-only)

Depends on: 1.3.

- `ferrochart-plot` currently ignores `InputEvent::Key`; patch it to handle arrows and Home/End with the same navigation semantics as `ferrochart-core::Chart` (pan by 10%, zoom, jump to first/latest), or document why a first-party `vvv-chart` adapter is preferable.
- Prefer the vendor patch: keep it minimal, add the modified-file SPDX header, update `vendor/ferrochart/VENDOR.md`, and add a first-party test that forwards a key event and checks the visible range.
- Do not put pan/zoom key math in `vvv-ui`.

Check (2026-12-06): `ferrochart-plot/src/interact.rs` handles `InputEvent::Key` (arrows pan 10%/zoom against the right edge, Home/End jump to the first/latest mark extent), carries the dual copyright header, and is documented in `vendor/ferrochart/VENDOR.md` and `docs/ferrochart-audit.ru.md`. The first-party test `keyboard_navigation_moves_the_visible_range` forwards key events through `PlotView` and checks the visible range. No pan/zoom math was added to `vvv-ui`.

Acceptance: keyboard navigation reaches the plot and changes the viewport; the vendor modification is attributed.

## 1.13 Stage 1 test pass (agent-only)

Runs alongside the tasks above.

- `vvv-core`: CSV parsing, axis mapping, annotation anchoring across prepend/pan/zoom, command parser and script execution.
- `vvv-chart`: plot input/hit-test/decimation, stable viewport after data is set once, CPU/GPU render smoke.
- `vvv-ui`: event mapping, command-bar focus/history, cursor mapping.
- No `.unwrap()`/`.expect()` outside tests.

Check (2026-12-06): `cargo test --workspace` is green. `vvv-core` covers CSV parsing/errors, axis classification, annotation anchoring across viewport/prepend, command parsing/aliases/quoting/`;`-sequences/script execution, and `tests/acceptance.rs` runs the minimal scenario (open CSV, pan/zoom, annotate, save session, reopen, restore). `vvv-chart` covers plot input, hit-test, decimation, stable data/viewport revisions, and CPU/GPU render smoke. `vvv-ui` covers event/pointer/cursor mapping, prompt focus/history, and chart redraw. No `.unwrap()`/`.expect()` exists outside test modules.

Acceptance: `cargo test --workspace` is green and the minimal acceptance scenario in [../spec.md](../spec.md#minimal-acceptance-scenario-stage-1-prototype) passes.
