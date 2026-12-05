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

`ferrochart-plot` carries one narrow attributed patch: `mark.rs` adds `RuleLabelPlace` and `RuleOptions::label_place`; `draw.rs` draws inside labels (vertical rules at the bottom edge, horizontal rules at the right edge, zones at the top-left with a narrow-band fallback); `plot.rs` skips inside labels when reserving axis width and when hiding tick labels and otherwise keeps the upstream defaults; `lib.rs` re-exports `RuleLabelPlace`. Those four files carry the dual copyright header.

`ferrochart-text` adds `TextEngine::set_default_font`, the font that answers `FontId(0)`, so the host can make its own font the engine default without changing `Plot`/`Chart`; its `src/lib.rs` carries the dual copyright header. The first-party Lilex font lives outside the vendor tree in `crates/vvv-chart/assets/fonts`; the bundled JetBrains subset stays in the engine as the fallback for glyphs Lilex lacks (`□ ▲ ▼`).

All other library source files (`src/`) are unmodified from upstream.

Non-library directories and files (tests, benches, examples, golden images, and proptest regressions) along with their `dev-dependencies` were removed because this workspace builds only the library crates. For `ferrochart-plot` this means `benches/`, `tests/` (including `tests/decimation.proptest-regressions`), and the `criterion`, `image`, renderer and text dev-dependencies. `proptest` and `ferrochart-core` with the `testing` feature remain as dev-dependencies because `src` unit tests and doctests use them.

Crate `Cargo.toml` manifests are built against the parent `vvv` workspace (which defines shared workspace metadata and lints; note that the parent `[workspace.package]` sets `version = "0.1.0"`, whereas upstream `CHANGELOG.md` records release `0.6.0`). The upstream homepage is set explicitly in each vendored manifest because the `vvv` workspace does not define one.

The bundled JetBrains Mono subset under `crates/ferrochart-text/assets/fonts` is retained and embedded via `include_bytes!` in `src/lib.rs`.

Licenses: Apache-2.0 for the vendored library sources, except for the fonts under `crates/ferrochart-text/assets/fonts` under SIL Open Font License 1.1 (see `assets/fonts/OFL.txt`).
