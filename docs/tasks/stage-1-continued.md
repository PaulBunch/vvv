# Stage 1 (Continued) — atomic tasks

Execution breakdown of the Stage 1 (Continued) items in [ROADMAP.md](../../ROADMAP.md). `ROADMAP.md` is the status source; this file is the working checklist. Mark a task done in both places.

Conventions: every task must keep `cargo check`, `cargo test`, and `cargo clippy --workspace --all-targets -- -D warnings` green. Tests are part of the task, not a separate phase unless stated.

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
- Introduce a first-party `PlotView` (or equivalent) that owns one `Plot`, its `MarkId`s, and a data revision. `set_data`/`append` run only when the dataset changes.
- Navigation uses `Plot::set_view` / `handle_input`; repeated redraws with unchanged data must not rebuild `MarkData`.
- Let the existing backend wrapper render `Plot` frames (`ChartDataView::empty()`), keeping GPU/CPU selection and the RGBA access path for tests/fallback.
- Delete `ChartViewport`, `summary()`, and `visible_span`; use `vvv_core::Viewport`.
- Tests: render smoke on CPU and GPU; viewport change moves the visible range; data-set count does not grow on pan/zoom.

Acceptance: the UI renders a line series with real numeric X values and no `00:00:00` labels; unchanged-data redraws allocate no new mark columns.

## 1.3 `egui` input bridge and cursors

Depends on: 1.2.

- Convert `egui` pointer, wheel, pinch, key, double-click and leave events into engine `InputEvent`s over the chart rect; keep pointer capture when a drag starts on the chart.
- Pass events to `Plot`/`Chart::handle_input`; apply `InputResult.cursor` through `ctx.set_cursor_icon`.
- Remove manual `zoom`/`pan` key math from `vvv-ui`; keep `zoom`/`pan` commands for CLI and scripts.
- Keep the `:` command bar, completion popups and status bar working; chart keys must not steal text input.
- Tests: event-mapping unit tests (wheel sign, modifiers, capture, leave); command-bar focus regression.

Acceptance: drag pans, wheel zooms around the pointer, axes scale, crosshair follows the pointer, and keyboard navigation reaches the engine.

## 1.4 Annotations in logical coordinates

Depends on: 1.1, 1.2.

- Map `vvv-core` annotations to `Plot` `RuleOptions`/`LabelOptions`: vertical/horizontal lines, bands (`to`), text labels.
- On category axes, store the category key and resolve it to the current slot index at draw time; never persist the slot index.
- Rebuild rules/labels only when annotations or the dataset change; viewport changes do not recreate them.
- Tests: save/load round trip; anchors survive pan/zoom, resize and a prepended dataset; category re-indexing.

Acceptance: all Stage 1 annotations render and restore in logical coordinates.

## 1.5 Large-series performance

Depends on: 1.2.

- Load a several-hundred-thousand-point series and exercise pan/zoom with the CPU fallback and GPU path.
- Rely on `Plot` per-pixel-column decimation; do not add a second first-party decimator unless a real gap is measured.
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

## 1.7 UI polish

Depends on: 1.3.

- Apply a flat, minimalist linear visual style inspired by Helix and Zed: zero corner rounding (`corner_radius = 0`), no shadows or 3D bevels, crisp `1px` borders, and unified dark palette tokens shared between the `egui` shell and the `Plot`/`Chart` theme (background, grid, axes, accents).
- Establish a consistent typography scale (family, sizes, weights, and contrast) with monospace alignment for numeric readouts, axis ticks, and command prompt input.
- Align UI elements geometrically (command bar, popups, status feedback, and chart viewport edges) with readable spacing and responsive layout.
- Ensure non-clipped command bar overlays, move the text cursor to the end of the input on `Tab`/`Shift+Tab` candidate completion, provide clear empty/status feedback, and ensure the chart rect and command bar do not resize each other when popups appear.


Acceptance: the minimal acceptance scenario can be completed without visual, alignment, or focus glitches.

## 1.8 Stage 1 test pass

Runs alongside the tasks above.

- `vvv-core`: CSV parsing, axis mapping, annotation anchoring across prepend/pan/zoom, command parser and script execution.
- `vvv-chart`: plot input/hit-test/decimation, stable viewport after data is set once, CPU/GPU render smoke.
- `vvv-ui`: event mapping, command-bar focus/history, cursor mapping.
- No `.unwrap()`/`.expect()` outside tests.

Acceptance: `cargo test --workspace` is green and the minimal acceptance scenario in [../spec.md](../spec.md#minimal-acceptance-scenario-stage-1-prototype) passes.
