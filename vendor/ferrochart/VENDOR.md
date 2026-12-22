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

`ferrochart-plot` carries a series of narrow attributed patches (numbered below). The first adds inside rule labels: `mark.rs` adds `RuleLabelPlace` and `RuleOptions::label_place`; `draw.rs` draws inside labels (vertical rules at the bottom edge, horizontal rules at the right edge, zones at the top-left with a narrow-band fallback); `plot.rs` skips inside labels when reserving axis width and when hiding tick labels and otherwise keeps the upstream defaults; `lib.rs` re-exports `RuleLabelPlace`. Those four files carry the dual copyright header.

The second adds keyboard navigation to `interact.rs`, which upstream left to the time-series `Chart`: arrows pan the x axis by 10% and zoom it in or out against the right edge, and Home/End move the first or latest value (the mark extents; all categories for a category axis) to that edge while keeping the span. `interact.rs` carries the dual copyright header.

The third adds `AxisOptions::line_visible`, which draws or hides the axis line independently of ticks, labels and grid; `axis.rs` adds the field and its default, makes `hidden()` clear both flags, and `plot.rs` (`emit_axes`) gates only the line on it, so `visible: false` hides ticks and labels while `line_visible: true` still draws the line. Both files carry the dual copyright header.

The fourth adds a read-only `Plot::axis_auto(AxisId)`, exposing the existing `Axis::auto` state so the host can keep its own auto/manual Y mode in sync after input, `fit()` and `set_view()`; `plot.rs` carries the dual copyright header.

The fifth adds `WgpuRenderer::invalidate_cache`, which drops the cached background/main layers. The host keeps one `Plot` and one `Chart` on the same renderer and switches between them; because the cache is keyed by frame layer revisions, the other engine's frame would otherwise replay stale pixels. `ferrochart-render-wgpu/src/lib.rs` carries the dual copyright header (the file had none upstream).

The sixth adds `SeriesOptions::visible`: a hidden series keeps its data and is skipped by `Chart::autoscale`, `emit_series`/`emit_one`, the last-value label and price lines in `emit_marks`, `hit_series`, the crosshair magnet and dot, and `emit_markers`. Volume visibility is independent of its source series, so hiding candles does not hide the volume. `chart.rs` carries the dual copyright header (the file had none upstream).

The seventh extends the time-series chart: `Appearance::price_axis_line` and `Appearance::time_axis_line` draw each axis line independently of ticks, labels and its gutter (a line without its gutter sits on the frame edge; `Appearance::sparkline()` turns both off), and a volume series honours `SeriesOptions::color`/`down_color`. `appearance.rs` and `chart.rs` carry the dual copyright header.

The eighth aligns `ferrochart-plot` with the chart: without axis titles the plot starts at the top edge and a hidden axis reserves no gutter, so a plot without a left axis starts at the left edge; double-clicking an axis fits that axis only (`Plot::fit_axis`), while a double-click in the plot still fits every axis. `plot.rs` and `interact.rs` carry the dual copyright header.

The ninth aligns double-click and axis panning across both engines: in `Chart`, double-clicking the plot fits all panes, the time axis fits the content (instead of resetting the bar spacing) and the price axis returns to auto; `Shift`+wheel or `Shift`+drag over a price axis pans it, and `Shift`+drag over the time axis pans time. `Chart::set_fit_margin`/`TimeScale::fit_content_with_margin` give the fit the same horizontal air as `Plot` (the host sets 3%), so a double-click and the `fit` command share one rule. `ferrochart-plot` gets the same `Shift`+wheel/`Shift`+drag pan on its left/right axes and `Shift`+drag horizontal pan on its X axis. `ferrochart-core/src/{interaction.rs,time_scale.rs}` and `ferrochart-plot/src/interact.rs` carry the dual copyright header.

The tenth adds `Chart::volume_scale(PaneId)`, exposing a pane's overlay volume scale so the host can set the volume overlay height; `chart.rs` carries the dual copyright header.

The eleventh adds per-pane chrome overrides: `ferrochart_core::pane::PaneAppearance` (`price_axis`, `price_axis_line`, `grid_horizontal`, `grid_vertical`) on `Pane`, plus `Chart::pane_appearance(PaneId)` / `Chart::set_pane_appearance(PaneId, PaneAppearance)`; axis gutter/label layout, `price_axis_line` and grid emission honour each pane's overrides. `pane.rs` and `chart.rs` carry the dual copyright header.

The twelfth adds `Theme::separator` for pane separators and draws each pane separator across the full chart width in that token at one CSS pixel. `theme.rs` and `chart.rs` carry the dual copyright header.

The thirteenth aligns plot padding with the chart: `PlotOptions::padding`, `Plot::padding` and `Plot::set_padding` reuse `ferrochart_core::appearance::Padding`, and the plot layout insets the plot and axes by the same CSS padding semantics as `Chart`. `plot.rs` carries the dual copyright header.

The fourteenth hides the line or band of a rule whose axis is hidden, matching the label rule: `draw::rule` returns early when `Axis::opts.visible` is false, so a hidden value axis leaves no ghost rule on a fallback scale; `draw.rs` carries the dual copyright header.

The fifteenth adds cursor modes and drawn-geometry hit/snap to `ferrochart-plot`: `PlotOptions::crosshair_mode` (default `Hidden`) and `PlotOptions::crosshair_style` (default `CrosshairStyle::default()`) replace the boolean `crosshair` and reuse `ferrochart_core`'s `CrosshairMode`/`CrosshairStyle`; `Plot::crosshair_mode`/`set_crosshair_mode`, `crosshair_style`/`set_crosshair_style` and `hover_highlight`/`set_hover_highlight` bump `Invalidation::Cursor` only when the value changes. The overlay draws follow-at-pointer (`Normal`), magnet-to-nearest-drawn-element (`Magnet`), style-gated lines, axis coordinate labels and dot, and the hover cursor uses `Crosshair` only when the mode is not `Hidden`. Hit testing and snapping use drawn bar/area geometry: stacked layers select the running-sum layer under the pointer, `Hit.y` is the upper drawn boundary (running-sum end for stacks, series value otherwise), the hit anchor is the drawn upper edge for bars/areas and `base` shifts the drawn band. `ferrochart-plot/src/{plot.rs,hit.rs,shapes.rs,draw.rs,interact.rs}` carry the dual copyright header. `ferrochart-core/src/interaction.rs` gates the plot `Crosshair` cursor on `crosshair_shown()` (not `Hidden`) and carries the dual copyright header.

The sixteenth refines the cursor model across both engines: the mouse crosshair icon is independent of the crosshair mode, the magnet snapping radius is configurable in CSS px, and point hover/magnet use one radius. `Chart` gains `cursor_crosshair`/`set_cursor_crosshair` (default `true`) and `cursor_radius`/`set_cursor_radius` (default `f32::INFINITY`); `hover_cursor` reads the icon flag instead of the mode, pointer-down keeps the hover icon until a drag starts (no `Crosshair` flicker), both magnet paths (`emit_crosshair` and `anchor_at`) gate OHLC snapping to the radius in physical px and ignore values outside the plot band, and the crosshair price label aligns with axis tick labels (`pane.plot.right() + pad`). `PlotOptions` gains `cursor_crosshair` (default `false`) and `cursor_radius_css` (default `6.0`), with `Plot::cursor_crosshair`/`set_cursor_crosshair` and `cursor_radius`/`set_cursor_radius`; `hover_cursor` uses the flag and the overlay falls back to the raw pointer in magnet mode when no target is in radius. Hit testing and `snap_at` are radius-gated: sorted and unsorted lines use Euclidean proximity (no unlimited-Y sorted-X branch), areas require the band plus x proximity, scatter uses half symbol plus radius, bars/cells/waterfall keep rect containment/distance within radius, and sorted bar/line searches stay bounded. `Plot` renders labels with lines off, formats date crosshair labels with `format_crosshair_time`, and draws labels for every visible left/right Y axis. Changed files carry the dual copyright header: `ferrochart-core/src/{chart.rs,interaction.rs}` and `ferrochart-plot/src/{plot.rs,hit.rs,interact.rs,draw.rs}`. Targeted unit tests cover Chart icon/drag flicker, radius-gated magnet and price-label alignment, plus Plot line proximity, magnet radius/fallback, labels-only, date-time labels, both Y labels, cursor icons and existing stacked hit/snap cases.

`ferrochart-text` adds `TextEngine::set_default_font`, the font that answers `FontId(0)`, so the host can make its own font the engine default without changing `Plot`/`Chart`; its `src/lib.rs` carries the dual copyright header. The first-party Lilex font lives outside the vendor tree in `crates/vvv-chart/assets/fonts`; the bundled JetBrains subset stays in the engine as the fallback for glyphs Lilex lacks (`□ ▲ ▼`).

All other library source files (`src/`) are unmodified from upstream. Keyboard navigation for time-charts stays in `ferrochart-core`; the `ferrochart-plot` implementation is a separate, minimal copy of the same semantics, so the two crates remain independent. A shared helper can be considered if the duplication becomes a problem or the changes are sent upstream.

Non-library directories and files (tests, benches, examples, golden images, and proptest regressions) along with their `dev-dependencies` were removed because this workspace builds only the library crates. For `ferrochart-plot` this means `benches/`, `tests/` (including `tests/decimation.proptest-regressions`), and the `criterion`, `image`, renderer and text dev-dependencies. `proptest` and `ferrochart-core` with the `testing` feature remain as dev-dependencies because `src` unit tests and doctests use them.

The removed external suites are not restored: they cover unrelated upstream features (decimation, interaction, golden images, zero-alloc benches) and would pull heavy dev-dependencies back in. The behavior this slice patches is covered by targeted `src` unit tests instead: `ferrochart-plot/src/plot.rs` checks that axis rule labels still widen the axis, that inside labels do not, that inside labels stay hidden during gradual reveal, that axis line visibility leaves labels and grid intact, that `line_visible` can draw a line with labels hidden, and that `hidden()` clears both flags; `plot.rs` covers cursor modes, lines, labels and magnet rendering, while `hit.rs` covers drawn stacked bar/area layers, anchors and magnet search. `ferrochart-text/src/lib.rs` checks the default font answers `FontId(0)`, restores, and ignores out-of-range ids. First-party end-to-end frame tests live in `vvv-chart` (`annotation_labels_are_drawn_inside_the_plot`, `zone_label_disappears_when_the_band_leaves_the_view`, `lilex_covers_cyrillic`).

Crate `Cargo.toml` manifests are built against the parent `vvv` workspace (which defines shared workspace metadata and lints; note that the parent `[workspace.package]` sets `version = "0.1.0"`, whereas upstream `CHANGELOG.md` records release `0.6.0`). The upstream homepage is set explicitly in each vendored manifest because the `vvv` workspace does not define one.

The bundled JetBrains Mono subset under `crates/ferrochart-text/assets/fonts` is retained and embedded via `include_bytes!` in `src/lib.rs`.

Licenses: Apache-2.0 for the vendored library sources, except for the fonts under `crates/ferrochart-text/assets/fonts` under SIL Open Font License 1.1 (see `assets/fonts/OFL.txt`).
