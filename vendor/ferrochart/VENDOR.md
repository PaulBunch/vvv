# Vendored FerroChart

Upstream: [github.com/0x0077/ferrochart](https://github.com/0x0077/ferrochart)

- Version: 0.6.0 (released 2026-11-24, see the upstream `CHANGELOG.md`)
- Commit: `cea36cb233e313d5ebb94c7fb0bd69393b6f69bb`
- Snapshot date: 2026-11-24 (initial slice); `ferrochart-plot` added 2026-12-01 from the same upstream tree.

The snapshot was taken from the upstream `main` tree at version 0.6.0. The upstream archive carried no Git metadata, so the exact commit SHA is a recorded upstream reference rather than one derived from the archive.

## Vendored crates

- `crates/ferrochart-core` — platform-independent `Chart` (time-series financial chart), scales, input, `Frame`, data LOD, drawings, indicators, plugins.
- `crates/ferrochart-text` — font loading, text measurement, glyph atlas; bundled JetBrains Mono subset.
- `crates/ferrochart-render-cpu` — `tiny-skia` renderer.
- `crates/ferrochart-render-wgpu` — `wgpu` renderer (surface and offscreen).
- `crates/ferrochart-plot` — `Plot`: numeric, logarithmic, category and date axes; line, area, scatter, bars, waterfall and heatmap marks; rules, labels, hit testing, crosshair, pan/zoom.

Not vendored: `ferrochart-winit` (desktop host, superseded by the first-party `egui` shell), `ferrochart-indicators` (not needed before Stage 3), `ferrochart-orderflow` (order-flow data, out of scope), `ferrochart-wasm` / `ferrochart-py` / `ferrochart-ffi` (bindings), `ferrochart-bench` (benchmark harness), and `examples/`.

## Modifications

`ferrochart-plot` carries four narrow attributed patches. The first adds inside rule labels: `mark.rs` adds `RuleLabelPlace` and `RuleOptions::label_place`; `draw.rs` draws inside labels (vertical rules at the bottom edge, horizontal rules at the right edge, zones at the top-left with a narrow-band fallback); `plot.rs` skips inside labels when reserving axis width and when hiding tick labels and otherwise keeps the upstream defaults; `lib.rs` re-exports `RuleLabelPlace`. Those four files carry the dual copyright header.

The second adds keyboard navigation to `interact.rs`, which upstream left to the time-series `Chart`: arrows pan the x axis by 10% and zoom it in or out against the right edge, and Home/End move the first or latest value (the mark extents; all categories for a category axis) to that edge while keeping the span. `interact.rs` carries the dual copyright header.

The third adds `AxisOptions::line_visible`, which draws or hides the axis line independently of ticks, labels and grid; `axis.rs` adds the field and its default, makes `hidden()` clear both flags, and `plot.rs` (`emit_axes`) gates only the line on it, so `visible: false` hides ticks and labels while `line_visible: true` still draws the line. Both files carry the dual copyright header.

The fourth adds a read-only `Plot::axis_auto(AxisId)`, exposing the existing `Axis::auto` state so the host can keep its own auto/manual Y mode in sync after input, `fit()` and `set_view()`; `plot.rs` carries the dual copyright header.

The fifth adds `WgpuRenderer::invalidate_cache`, which drops the cached background/main layers. The host keeps one `Plot` and one `Chart` on the same renderer and switches between them; because the cache is keyed by frame layer revisions, the other engine's frame would otherwise replay stale pixels. `ferrochart-render-wgpu/src/lib.rs` carries the dual copyright header (the file had none upstream).

The sixth adds `SeriesOptions::visible`: a hidden series keeps its data and is skipped by `Chart::autoscale`, `emit_series`/`emit_one`, the last-value label and price lines in `emit_marks`, `hit_series`, the crosshair magnet and dot, and `emit_markers`. A volume series is also hidden when its source OHLC series is hidden. `chart.rs` carries the dual copyright header (the file had none upstream).

`ferrochart-text` adds `TextEngine::set_default_font`, the font that answers `FontId(0)`, so the host can make its own font the engine default without changing `Plot`/`Chart`; its `src/lib.rs` carries the dual copyright header. The first-party Lilex font lives outside the vendor tree in `crates/vvv-chart/assets/fonts`; the bundled JetBrains subset stays in the engine as the fallback for glyphs Lilex lacks (`□ ▲ ▼`).

All other library source files (`src/`) are unmodified from upstream. Keyboard navigation for time-charts stays in `ferrochart-core`; the `ferrochart-plot` implementation is a separate, minimal copy of the same semantics, so the two crates remain independent. A shared helper can be considered if the duplication becomes a problem or the changes are sent upstream.

Non-library directories and files (tests, benches, examples, golden images, and proptest regressions) along with their `dev-dependencies` were removed because this workspace builds only the library crates. For `ferrochart-plot` this means `benches/`, `tests/` (including `tests/decimation.proptest-regressions`), and the `criterion`, `image`, renderer and text dev-dependencies. `proptest` and `ferrochart-core` with the `testing` feature remain as dev-dependencies because `src` unit tests and doctests use them.

The removed external suites are not restored: they cover unrelated upstream features (decimation, interaction, golden images, zero-alloc benches) and would pull heavy dev-dependencies back in. The behavior this slice patches is covered by targeted `src` unit tests instead: `ferrochart-plot/src/plot.rs` checks that axis rule labels still widen the axis, that inside labels do not, that inside labels stay hidden during gradual reveal, that axis line visibility leaves labels and grid intact, that `line_visible` can draw a line with labels hidden, and that `hidden()` clears both flags. `ferrochart-text/src/lib.rs` checks the default font answers `FontId(0)`, restores, and ignores out-of-range ids. First-party end-to-end frame tests live in `vvv-chart` (`annotation_labels_are_drawn_inside_the_plot`, `zone_label_disappears_when_the_band_leaves_the_view`, `lilex_covers_cyrillic`).

Crate `Cargo.toml` manifests are built against the parent `vvv` workspace (which defines shared workspace metadata and lints; note that the parent `[workspace.package]` sets `version = "0.1.0"`, whereas upstream `CHANGELOG.md` records release `0.6.0`). The upstream homepage is set explicitly in each vendored manifest because the `vvv` workspace does not define one.

The bundled JetBrains Mono subset under `crates/ferrochart-text/assets/fonts` is retained and embedded via `include_bytes!` in `src/lib.rs`.

Licenses: Apache-2.0 for the vendored library sources, except for the fonts under `crates/ferrochart-text/assets/fonts` under SIL Open Font License 1.1 (see `assets/fonts/OFL.txt`).
