# Stage 2 — atomic tasks

Execution breakdown of Stage 2 in [ROADMAP.md](../../ROADMAP.md). `ROADMAP.md` is the status source; this file is the working checklist.

Conventions: every task must keep `cargo check`, `cargo test`, and `cargo clippy --workspace --all-targets -- -D warnings` green. Tests are part of the task.

## 2.1 Research spike: binjr CSV and workspace UX

Goal: extract reusable design decisions from binjr before implementing parsing profiles.

- Study the binjr sources (`binjr` is Java) for: CSV/datetime parsing, regex/date templates, saved parsing profiles, column mapping, workspace/session model, and the load/refresh UX.
- Separate reusable ideas from Java- or JavaFX-specific implementation details.
- Write `docs/binjr-research.ru.md` (RU): parser/profile model, validation/error UX, workspace layout, ideas rejected and why, and concrete decisions for `vvv-core`.
- No production code in this task; the output is the document and a proposed parsing-profile schema.

Acceptance: the document answers how `vvv` will detect and persist a parsing profile, how it reports malformed rows, and which binjr behaviors are deliberately not copied.

## 2.2 CSV parsing profiles

Depends on: 2.1.

- Delimiter/header detection; explicit column mapping; date/time format templates (including regex or template-based extraction where needed); numeric locale; skip/comment rows.
- Save, load, and reapply named profiles; keep the raw file unchanged.
- Deterministic errors with row/column context; no panics.
- Tests: real-world-style fixtures, malformed rows, quoted fields, multiple datetime formats, profile round trip.

Acceptance: a non-standard CSV can be opened reproducibly by reusing a profile; the same file with the same profile yields identical series.

## 2.3 Candlestick and volume rendering

Depends on: 1.2 (chart/axis integration).

- Use `ferrochart-core::Chart` with `SeriesKind::Candlestick` and `SeriesKind::Volume`; horizontal axis is the time-indexed discrete market axis.
- Map parsed OHLCV columns into `OhlcColumns`; keep gaps compressed by the engine's time scale.
- Reuse the same `vvv-core` dataset/session model as line charts; no separate candlestick dataset type in the UI.
- Tests: OHLC validation (low/high bounds, ascending time), render frame non-empty, volume series attached to the candle series.

Acceptance: a CSV with OHLC columns renders candles and volume without first-party glyph code.

## 2.4 Columnar working cache

- Choose the format (Parquet, Arrow IPC, or a compact SoA) based on measured load/parse time and memory.
- Cache parsed columns and metadata (axis kind, time range, row count); invalidate on source mtime/size change.
- Read only needed columns where the format allows it; keep the initial implementation "series in RAM + LOD".
- Tests: cache round trip, invalidation, corrupted cache fallback, parity with CSV parsing.

Acceptance: reopening a large CSV uses the cache and produces the same series/axis metadata as a direct parse.

## 2.5 Screenshot overlay

Depends on: 1.2, 1.4.

- Add an image underlay with calibration: place two reference points on the image and map them to two logical axis points; scale/rotate as needed (rotation optional if calibration is axis-aligned).
- Anchor in logical coordinates; survive pan/zoom/resize. The engine has no image draw command, so implement the layer in `vvv-chart` or compose it in `egui`; use `Plot::value_to_px`/`px_to_value`.
- Keep opacity and visibility controls; persist the image reference and calibration in the session.
- Tests: calibration math, anchor stability across viewport changes, missing image file handling.

Acceptance: an external chart screenshot can be aligned to a numerical series and restored with the session.

## 2.6 Multiple series, panels and X-axis sync

Depends on: 1.2.

- Multiple marks on one `Plot` with independent left/right axes; legend/visibility controls.
- Panels: `Chart` panes for financial views; for generic plots, several `Plot` instances synchronized by `PlotEvent::ViewChanged` in `vvv-chart`.
- Provide a clear rule for which axis drives the sync and what happens with different ranges.
- Tests: two plots stay aligned after pan/zoom; independent Y scales; no feedback loop when copying view ranges.

Acceptance: at least two synchronized views of the same dataset pan/zoom together without drift.

## 2.7 Stage 2 test and documentation pass

- Integration fixtures for each parsing profile and OHLC file.
- Render smoke tests for candles, volume, overlay and multi-view.
- Update `docs/spec.md`, `docs/architecture.md`, and `docs/commands.md` for any new commands (`open` profile options, overlay commands, panel commands).
- Update this file and `ROADMAP.md` statuses together.

Acceptance: the Stage 2 acceptance scenarios are executable from the CLI and the in-GUI prompt.
