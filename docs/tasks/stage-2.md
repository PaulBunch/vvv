# Stage 2 — atomic tasks

Execution breakdown of the pre-0.1.0 tasks in [ROADMAP.md](../../ROADMAP.md), up to task 2.14. The 0.1.0 release gate and checklist live in [milestone-0.1.0.md](milestone-0.1.0.md); post-0.1.0 tasks live in [stage-3.md](stage-3.md). `ROADMAP.md` is the status source; this file is the working checklist.

Conventions: every task must keep `cargo check`, `cargo test`, and `cargo clippy --workspace --all-targets -- -D warnings` green. Tests are part of the task.

## 2.1 Research spike: binjr CSV and workspace UX

Goal: extract reusable design decisions from binjr before implementing parsing profiles.

Status: complete (2026-12-06) — see [binjr-research.ru.md](../binjr-research.ru.md).

- Study the binjr sources (`binjr` is Java) for: CSV/datetime parsing, regex/date templates, saved parsing profiles, column mapping, workspace/session model, and the load/refresh UX.
- Separate reusable ideas from Java- or JavaFX-specific implementation details.
- Write `docs/binjr-research.ru.md` (RU): parser/profile model, validation/error UX, workspace layout, ideas rejected and why, and concrete decisions for `vvv-core`.
- No production code in this task; the output is the document and a proposed parsing-profile schema.

Acceptance: the document answers how `vvv` will detect and persist a parsing profile, how it reports malformed rows, and which binjr behaviors are deliberately not copied.

## 2.2 CSV parsing profiles

Depends on: 2.1.

Profile schema reference: [docs/binjr-research.ru.md](../binjr-research.ru.md) §8. Sessions are written to be implemented one-per-context-window by a small model: each is self-contained (goal + files + acceptance + tests + context), owns a disjoint file set, and leaves `CARGO_INCREMENTAL=0 cargo test --workspace` green. 2.2.1 and 2.2.2 are independent and can run in parallel; 2.2.3 depends on 1+2, 2.2.4 depends on 1+2+3.

### 2.2.1 Profile data model + serde

Goal: define the profile type without touching the parser.

- Add `crates/vvv-core/src/profile.rs`: `ParsingProfile { schema_version, name, id, format: FormatOptions, datetime: DateTimeOptions, x: ColumnRef, y: Vec<String>, exclude: Vec<String>, number_locale: Option<String>, on_error: OnError }`.
  - `FormatOptions { delimiter: Option<String>, quote: Option<char>, comment: Option<char>, trim: bool, header: bool }`.
  - `DateTimeOptions { column: Option<String>, format: Option<String>, zone: Zone, epoch: Option<EpochUnit> }` (store `format` as a string here; parsing is 2.2.2).
  - `ColumnRef { column: Option<String>, kind: Option<AxisKind> }`; `OnError { Abort, Ignore }`; `Zone` and `EpochUnit` enums.
- Derive `Serialize`/`Deserialize`; add `serde` (workspace, `derive`) and `serde_json` to `vvv-core` deps; `pub mod profile` in `lib.rs`.
- Tests: JSON round-trip of a full profile and defaults; `on_error`/`kind`/`zone`/`epoch` serialize as stable strings; unknown enum value handling (reject or default — pick one, document).

Check (2026-12-07): `profile::ParsingProfile` + `FormatOptions`/`DateTimeOptions`/`ColumnRef`/`OnError` with `#[serde(default)]`; reuses `datetime::{Zone, EpochUnit}` (from 2.2.2) instead of duplicating them, and the `AxisKind` tokens. Enum tokens serialize as stable strings; unknown tokens are rejected on deserialization. 6 unit tests, clippy clean.

### 2.2.2 Datetime template parsing

Goal: turn `DateTimeOptions.format` into a timestamp, reusing the existing hand-rolled ISO code.

- Add `crates/vvv-core/src/datetime.rs`: parse a value against a template (year/month/day/hour/min/sec/fraction tokens plus literal separators), `epoch = seconds|millis`, and `zone` (UTC or a fixed offset; IANA names and `local` are deferred).
- `format` unset ⇒ keep the current `parse_timestamp` ISO auto-detect (existing tests stay green).
- Decision (locked): hand-roll — implemented in `crates/vvv-core/src/datetime.rs`.
- Tests: `%Y-%m-%d`, `%d/%m/%Y %H:%M:%S`, epoch seconds/millis, offset, fractional seconds, non-match → `None`.

Check (2026-12-06): `datetime::parse` (template / epoch / ISO-8601), `Zone` (UTC + fixed offset), `EpochUnit` (seconds/millis); 9 unit tests, clippy clean. Not yet wired to `DateTimeOptions` (2.2.1) or the `csv.rs` call site (2.2.3); IANA/`local` zone deferred.

### 2.2.3 Profile-driven CSV parsing + malformed-row reporting

Goal: make `csv.rs` honor a profile and report bad rows with context.

- Add `csv::parse_with_profile(text, &ParsingProfile)`; keep `parse`/`load` as the no-profile path. Wire `FormatOptions` (delimiter/quote/comment/trim/header), datetime via `datetime.rs`, and `on_error` (`Abort` = fail-fast, `Ignore` = skip row).
- Extend `CsvError::Parse` with `column` and the offending value; report `line`, `column`, truncated value, message.
- Bounded error summary: `parsed N, skipped M (K errors)` plus the first few full errors (cap detailed count, e.g. 20), the rest as a counter. No silent `NaN`: numeric failures honor `on_error` too.
- Tests: quoted fields, delimiter/comment/trim/header combos, bad timestamp and bad number (line/column/value), abort vs ignore, error cap, `parse` (no profile) unchanged.

Check (2026-12-07): `csv::parse_with_profile` returns `ProfileParse { series, summary }`; `FormatOptions` (delimiter/quote/comment/trim/header), datetime templates/epoch/zone and `on_error` are wired, with column-name or index mapping for `x`/`datetime.column`/first `y`. `CsvError::Parse` now carries `column` and the truncated `value`; `ParseSummary` caps full errors at `MAX_DETAILED_ERRORS` (20) and renders `parsed N, skipped M (K errors)`. Numeric failures honor `on_error` (no silent `NaN`); `parse`/`load` remain the no-profile path. 14 new unit tests; workspace tests and clippy green.

### 2.2.4 `open` options + named profile store

Goal: drive the profile from the `open` command and persist named profiles.

- Extend `open`: `open <path> [delimiter=... header=... comment=... trim=... datetime-column=... datetime-format=... zone=... epoch=... x=... x-kind=... y=... exclude=... number-locale=... on-error=...]` → build an inline profile (keys match `docs/binjr-research.ru.md` §8); unknown option → error.
- `open <path> profile=<name>` loads a named profile from the store.
- Add a profile store (`crates/vvv-core/src/profile_store.rs`): JSON file in a config directory resolved by a tiny hand-rolled helper (`$VVV_CONFIG_DIR` override, else `$XDG_CONFIG_HOME/vvv` or `~/.config/vvv` on Unix, `%APPDATA%\vvv` on Windows; no `dirs` dependency); commands `profile-save <name>`, `profile-list`, `profile-delete <name>` (or a single `profile` subcommand). Profiles are embedded in the session later (Stage 4) for reproducibility; the store is the reusable app-level registry.
- Tests: inline options parse; save/load round-trip; `profile=<name>` reproduces identical series; missing profile / unknown option errors.

Check (2026-12-07): `open` accepts the §8 `key=value` options and rejects unknown keys/values; `profile=<name>` loads from `profile_store` and cannot be mixed with inline options. New `profile_store` resolves `VVV_CONFIG_DIR` / `XDG_CONFIG_HOME` / `HOME` / `APPDATA` (no `dirs`) and offers `profile-save`/`profile-list`/`profile-delete`; `CoreState` keeps the active profile and an optional store path so tests never touch the real config. Inline profile, reopen-by-name, skipped-row summary and error paths covered; workspace tests and clippy green.

Acceptance (whole 2.2): a non-standard CSV can be opened reproducibly by reusing a profile; the same file with the same profile yields identical series.

## 2.3 Series mapping and selection

Depends on: 2.2.

### 2.3.1 Core: multi-series dataset + X/Y column mapping

Goal: one table → N named series in `vvv-core`, driven by the profile's `x`/`y`/`exclude`.

- Add `Dataset { name, series: Vec<NamedSeries> }` (or `NamedSeries { name, series: Series }`); change `CoreState.series: Option<Series>` → `Option<Dataset>`; adapt `series()`, `series_count`, `point_count`, `data_range`, `axis_kind`, `domain_key`, and `status` (list series names).
- Keep the existing single-`Series` accessors compiling in this session (e.g. `series()` returns the first series) so `vvv-chart` builds unchanged; switch it to the new API in 2.3.2.
- In `csv.rs`/`profile.rs`: map `x.column` (+`x.kind`) and `y[]` to columns by header name or index; `exclude[]` drops columns; emit one `Series` per Y. Support numeric/timestamp/categorical/indexed X via explicit `x.kind` (fall back to auto-classify when unset).
- Keep `open` (no profile) producing a single-series dataset so Stage 1 behavior is preserved.
- Tests: X/Y mapping, reordered columns, missing/duplicate names, switching X type, multiple Y, exclude, header-vs-index column refs.

Check (2026-12-07): `vvv-core` now has `Dataset { name, series: Vec<NamedSeries> }` and `CoreState.data: Option<Dataset>`; `series()` returns the first series so `vvv-chart`/`vvv-ui` build unchanged, while `series_count`, `point_count` (sum), `data_range` (union), `axis_kind`/`domain_key` (first) and `status` (series names) adapt. `csv::parse_with_profile` returns `ProfileParse { dataset, summary }` with one named series per `y` column, explicit `x`/`y` mapping by header or index, duplicate/same-column rejection, `x.kind = discrete-indexed` at the row position, and auto-Y naming from the header. No-profile `open` still builds a one-series `values` dataset. 7 new tests (6 in `csv`, 1 command); workspace tests and clippy green.

### 2.3.2 Chart + UI: render multiple series

Goal: render every series in the dataset (minimal multi-mark; presentation polish is 2.5/2.12).

- `vvv-chart`: change `PlotView::set_data` to accept the dataset and create one mark per series with one palette color per series (reuse `theme::GRUVBOX_DARK.series`); keep the single-mark path for one series.
- `vvv-ui`: pass the dataset through unchanged; confirm `status` output is readable.
- Tests: render smoke with 2+ series, color assignment by index, single-series path unchanged.

Check (2026-12-07): `PlotView::set_data` and `ChartRenderer::prepare_plot` take `&Dataset`; each series gets one line mark with `theme::GRUVBOX_DARK.series[i % 8]`, marks are reused by index across revisions and extras are removed when a later dataset has fewer series. `vvv-ui` passes `CoreState::data()` unchanged. Unit tests cover palette assignment and mark pruning; CPU render smoke runs with two series; single-series path unchanged.

Acceptance (whole 2.3): a loaded table is plotted as one or more chosen series without reparsing the file; mapping is explicit once overridden.

## 2.4 Data table

Depends on: 2.2.

Read-only inspection of the parsed rows alongside the chart: search, column visibility and virtualization. Sessions run one-per-context-window by a small model, own a disjoint file set, and leave `CARGO_INCREMENTAL=0 cargo test --workspace` green. 2.4.1 (core tabular snapshot) comes first; 2.4.2 (UI) depends on it.

### 2.4.1 Core: retain a tabular snapshot

Goal: keep enough of the parsed CSV to back a read-only table, without changing the series the chart consumes.

- Add `crates/vvv-core/src/table.rs`: `TableData { columns: Vec<String>, rows: Vec<Vec<String>> }` plus the source-column→series mapping the table needs to mark plotted columns. Extend the parse result and `CoreState` to carry it next to `Dataset`; expose `CoreState::table()`.
- In `csv.rs`, retain the header while parsing (synthesize `column_1..N` for headerless files) and the raw string rows. `exclude[]` still drops columns from the series, but the table keeps every column for inspection.
- The chart and all existing series accessors stay unchanged; `TableData` is only read by the UI.
- Tests: header retained; headerless synthetic names; `exclude` keeps the column in the table but not in the series; empty file → empty table.

Check (2026-12-08): `table::TableData { columns, rows, x, series }` keeps the raw strings, records the X source column (`None` for row-position axes) and maps each dataset series to its source column; `csv::parse_with_table` / `load_with_table` and `ProfileParse.table` build it (header names or `column_1..N`, `exclude` still affects only the series), and `CoreState::table()` carries it beside `Dataset` for both profiled and plain `open`. `TableData::is_plotted` marks X and Y source columns. Chart and series accessors unchanged; 5 new unit + 2 integration tests; workspace tests and clippy green.

### 2.4.2 UI: read-only dataset table with search, filter and virtualization

(Originally shipped as a right side panel toggled by `show_table`; moved to a layout-tree `table` view on 2026-12-20 — see the transfer check below.)

Goal: render `TableData` in a toggleable panel without leaving the chart window.

- Add `crates/vvv-ui/src/table.rs`: pure `TableFilter` logic (row `matches` query across columns, column-visibility state) with unit tests, and a `TablePanel` that draws only the visible window of rows via `egui::ScrollArea::show_rows` and shows "N rows · M matched".
- Add the panel to `app.rs` as a right `SidePanel` toggled by a `table` command, kept out of the chart input path. Store the selected row index in a `TableState` as the seam for later chart linking (no chart wiring in this session).
- Tests: filtering, search, column visibility, large-table smoke (only visible rows are instantiated), row/filter count.

Check (2026-12-08): `table::TableFilter` (case-insensitive search, per-column visibility, cached matched indices keyed on query + `data_generation`) and `TableState` (selected raw row index) with unit tests; `table::show` renders the search box, column-visibility toggles, and virtualized rows via `egui::ScrollArea::show_rows` (the `M / N rows` counter lives in the status bar, shown only while the table is open with data). `CoreState::show_table` plus a `table` command (alias `t`) toggle a right `egui::Panel` (`table numbers=true` adds a row-number gutter); `handle_chart_input` yields to a focused text field so `:` opens the command bar only when the search box is not editing. Render smoke and large-table (100k rows) virtualization smoke plus a core command test; workspace tests and clippy green. Row selection stores the index but is not wired to the chart yet. UI polish pass: header and body share fixed column widths from cached max character counts with one horizontal scroll; row numbers stay frozen in a padded gutter while columns scroll under it; all cells are left-aligned (row numbers right-aligned) and `table pad=<n>` sets the column gap. Arrows and `PageUp`/`PageDown` move the selected row, `Left`/`Right`/`Home`/`End` scroll columns while the table owns the keyboard (`Tab` toggles search/row focus). The search row is Zed-styled on the `window` surface with `egui::Painter`-drawn Lucide icons (no SVG rasteriser), the header hovers with a pointer cursor, and separators span the panel edge-to-edge.

Check (2026-12-09): header clicks hide a column; a floating Lucide eye button at the right edge of the header row (painted over the horizontally scrolling headers, so they pass under it) opens a Zed-styled dropdown listing every column with right-aligned checks plus `Show all`, scrolling for wide tables. Hidden columns disappear from the header and body and their width collapses into the neighbours, so the remaining columns close the gap; `Left`/`Right`/`Home`/`End` snap to visible column starts only, and the search scans only visible cells, re-running the cached matches when visibility changes. Core-owned `TableColumns` (`hide`/`toggle`/`show_all`) backs both the GUI controls and the command; search and filtering are unchanged. The same hidden set is reachable from the command surface through `table hide=<columns>` (exact names or 1-based column numbers; empty `hide=` shows all; a new list replaces the previous set). Tests: header click hides, hidden space collapses (header and body), dropdown lists all columns and toggles a row, `Show all` restores, hidden cells are ignored by search, the eye does not hide the header under it, and `table hide=` accepts names/indices while rejecting unknown columns and bad indices; workspace tests and clippy green.

Check (2026-12-10): the column dropdown now follows the Zed `Change Model` menu instead of stock `egui` checkboxes. Fixed `200 px` content plus `1 px` borders (`202 px` total), content-height list capped at `320 px` with vertical scroll, `6 px` top/bottom padding inside the scroll content, hover plates inset `4 px` from the side edges, ellipsis-truncated names and a right-aligned Lucide check in `focus` colour for visible columns only. A `1 px` `border_subtle` edge-to-edge divider is followed by a `6 px` padded, full-width outlined `Show all` button (`22 px` high). The popup owns a Zed-style `Frame` (`raised` fill, `border_subtle` stroke, `8 px` radius, single-layer shadow approximation), sits flush under the eye's `20 px` hover plate and `8 px` in from the panel's right edge. The eye and clear icons use `text_primary`; the eye turns `warn` while any column is hidden and `focus` while the menu is open, and its hover plate is suppressed while open. Header labels keep `text_primary` and dissolve into the panel colour across `30 px` before the opaque eye strip. Metrics and sources are recorded in `docs/column-menu-reference.ru.md` and the exception in `docs/ui-style.md`. Tests cover fixed width, visible-only checks, no stock checkbox, full-row click, long-name truncation, `Show all`, inner list padding, hover inset and layout stability, and menu render smoke; workspace tests and clippy green.

Check (2026-12-10): table data is inset by two monospace character cells left and right inside the horizontal scroll content, with `6 px` top and bottom inside the vertical row body. The padding scrolls with the content, the clip rect stays the panel's data area, and the last visible column drops its inter-column gap so the right inset is the padding alone. Keyboard navigation to the first and last row scrolls to the content edges, revealing the top and bottom padding; interior rows include the selection band's half-gap so the focus ring is not clipped. Tests cover the first-column and first-row inset, the last-column header width, keyboard edge scrolling, and the focus ring kept clear of the clip edges and header separator; workspace tests and clippy green.

Check (2026-12-10): the column menu now uses `Columns` and `Rows` sections with one shared section header, row and divider layout (`section_header`, `menu_row`, `section_divider`): a muted `10 px` title with equal `8 px` above and below, a `6 px` bottom pad before each divider, and the `Numbers` switch drawn like a column row. Row numbers are on by default (`CoreState` has a manual `Default` with `show_row_numbers = true`), and the row returns `TableAction::ToggleNumbers`, which `app` applies through the new `CoreState::set_row_numbers` setter; `table numbers=false` still turns the gutter off. The eye colour is unchanged because it still derives only from `TableColumns` visibility. Tests cover the section labels, the row click, the check following the flag, the shared vertical rhythm and bottom pads, the eye staying `warn` with a hidden column in both gutter states, and the on-by-default core state; workspace tests and clippy green.

Check (2026-12-20): table-view transfer. The read-only table moved from the right `egui::Panel` into layout-tree `ViewKind::Table` views (`table` command alias `t`, targeted with `view=`/`dataset=`, bare `table` errors with no panel toggle). Core owns per-view `TableViewState` (dataset, `TableColumns`, search, row numbers, pad) and dataset-owned rows; dataset-only `open` creates/replaces and focuses placed table views using standard placement (`place=`/`split=`/`view=`), visual `open` does not mutate table views, `view-list` reports `type=table` with `series=0`, and `view-remove` removes table views while datasets survive. UI removed `show_table`/`table_panel`/side panel and renders each table view inside its layout cell (`app/table_view.rs` -> `table::show`) with per-view `TableFilter`/`TableState`, keyboard focus, click-to-focus and view-id badges; table views never get a `ChartRenderer`. Docs synchronized (`commands.md`, `commands-model.ru.md`, `terminology.md`, `terminology.ru.md`, `architecture.md`, this note). File-size cleanup: `ViewKind` split to `layout/view_kind.rs` and table-cell rendering to `app/table_view.rs`; `scripts/check-file-sizes.sh` now reports WARN for `catalog.rs` (1237), `command/tests/query.rs` (903) and `command/tests/data.rs` (827), plus existing SMALL facades.

Acceptance (whole 2.4): a user can inspect and filter the parsed data without leaving the chart window.

## 2.5 Chart type and presentation

Depends on: 2.3.

Sessions run one-per-context-window by a small model, own a disjoint file set, and leave `CARGO_INCREMENTAL=0 cargo test --workspace` green. 2.5.1 (core presentation model) and 2.5.3 (vendored axis-line patch) are independent and can run in parallel; 2.5.2 depends on 2.5.1, and 2.5.4 (command surface) depends on 2.5.1 and 2.5.2 (plus 2.5.3 for axis-line options). 2.5.5 (histogram mark) is superseded: the mark was removed, and derived counts/distribution are planned after 0.1.0 (see [Derived counts and distribution view](stage-3.md#derived-counts-and-distribution-view)). The chart settings GUI panel is not part of 0.1.0; it moves to 3.20 (after 0.1.0).

### 2.5.1 Core: per-series presentation model

Goal: turn "how a series is drawn" into a first-party property with defaults in the shared style tokens; no duplicated "chart mode" state.

- Add `crates/vvv-core/src/presentation.rs`: `Presentation { mark: MarkKind, color: Option<Color>, line_width: f32, line_style: LineStyle, y_axis: YAxis, log: bool, stack: Option<String>, visible: bool }`; first-party `MarkKind { Line, Area, Scatter, Bars }`, `LineStyle { Solid, Dashed, Dotted }`, `YAxis { Left, Right }`, and a small first-party `Color` (RGB, not the vendor `Rgba`).
- Attach `presentation: Presentation` to `NamedSeries` with a `Default` that draws from the `theme` series colors (a const default builder, not per-series boilerplate). `Dataset`/chart stay untouched this session.
- Tests: defaults; stable tokens for the enums; `log` flag round-trips (non-positive rejection is 2.5.2).

Check (2026-12-10): `presentation::Presentation`/`MarkKind`/`LineStyle`/`YAxis`/`Color` with stable `as_str`/`from_token`/`Display` tokens and `#rrggbb` color tokens; `NamedSeries::new` attaches `Presentation::default()` and `with_palette_index` wraps the shared `SERIES_PALETTE`. The palette was moved into `vvv-core` and `vvv-chart::theme` now maps it to vendor `Rgba`, so core stays free of vendor types. 9 unit tests (defaults, wrapped palette, tokens, color, JSON round-trip); workspace tests, clippy and fmt green.

### 2.5.2 Chart: map presentation to marks and axes

Goal: render each series with its declared mark and visual properties.

- `crates/vvv-chart/src/plot_view.rs`: replace the hard-coded `MarkKind::Line` in `set_data` with a mapping from `Presentation` → vendor `MarkKind`/`MarkOptions` (`color`, `line_width`, `line_style`, `y_axis`, `stack`, `base_value`). Map `log` to `AxisOptions::log()` and reject a non-positive axis as a domain error before rendering.
- Switching mark kind must preserve data and anchors: marks stay reused by index and data is set once per revision (keep that invariant). Stacking/overlay extents come from the engine's `stack`/`base_value`.
- Tests: kind switch preserves data/anchors; color/width/dash/y-axis applied; log rejects non-positive values; stack vs overlay extents.

Check (2026-12-10): `PlotView::set_data` maps each series' `Presentation` to the vendor mark kind and `MarkOptions` (`color`, `line_width`, `line_style`, `y_axis`, `stack`, `visible`), reusing a mark while the kind is unchanged and replacing it at the same index when the kind switches (the vendor has no kind setter). The default color stays positional (`resolved_color` treats `SERIES_PALETTE[0]` as unset), so multi-series defaults keep the per-index palette. `log` selects `AxisOptions::log()` per side and rejects non-positive visible values with `Error::InvalidArgument` before touching the plot; stack names map to stable per-dataset ids, and `Presentation::default` now uses the right axis (the plot's primary/viewport axis). 4 new tests; workspace tests, clippy and fmt green.

### 2.5.3 Vendored patch: axis-line visibility

Goal: show/hide the axis line independently of ticks and labels.

- `vendor/ferrochart/crates/ferrochart-plot/src/axis.rs` + `plot.rs`: add `AxisOptions::line_visible: bool` (or `axis_line: Option<Rgba>`). Today `visible: false` hides the line **and** ticks/labels; make `line_visible` control only the line (grid and labels keep their own flags). Update `emit_axes`/`emit_grid` accordingly.
- Update `vendor/ferrochart/VENDOR.md`, `NOTICE` and `REUSE.toml` for the modified files (two copyright lines + modification notice).
- Tests: the label/grid/line combinations (`visible=false` + `line_visible`, `visible=true` + `!line_visible`, grid on/off).

Check (2026-12-10): `AxisOptions::line_visible` defaults to `true`, so existing axes keep drawing their line. `emit_axes` gates the axis line only on `line_visible`, while ticks/labels follow `visible` and grid follows `grid`; `hidden()` clears both flags, while `visible: false` + `line_visible: true` draws the line without ticks or labels. `axis.rs` and `plot.rs` carry the dual header, and `VENDOR.md` records the third `ferrochart-plot` patch (`NOTICE` and `REUSE.toml` already attribute the vendor tree). 3 new `ferrochart-plot` tests cover line/label/grid independence, the four `visible`/`line_visible` combinations on X and Y, and `hidden()` clearing both flags; workspace tests, clippy and fmt green.

### 2.5.4 Command surface: chart & series presentation

Goal: design and implement **commands** that set chart-level and per-series presentation, consistent with [`docs/commands.md`](../commands.md), without a GUI settings widget.

**Design constraints** (document them in the task text or a short subsection):

- Canon: `command [positionals…] [key=value…]`; named options are **only** `key=value` (no `-o`, no subcommand flags like `table numbers`).
- Positionals are **not** used for presentation flags (paths and coordinates remain the documented exceptions elsewhere).
- The same commands serve the CLI, the in-GUI `:`, scripts, future session restore and MCP.
- Address series stably: by name (`series=close`) and/or 1-based index; define the behaviour when `series=` is omitted (single series / focused / error — pick one rule and state it).
- Chart/view-level and series-level options must be separable (axis/grid/line_visible vs mark/color/width/style/y-axis/log/stack/visible).
- **Scaling hooks (design only, do not implement sessions/tabs):** settings live in core presentation/axis state, not in egui widgets; a later session persists the same snapshot; the default target is the focused view; an optional future `view=`/`panel=` is an extension point, not required now.
- Prefer **few verbs + `key=value`** over many micro-commands; commands should be idempotent.
- **Out of scope for 2.5.4:** the egui settings panel, theme editor, OHLC-specific chrome, and implementing the full session model.

**Suggested split** (run in order):

1. **Design note** — a short write-up in `docs/commands.md` (catalog + principles) and/or a brief subsection: objects (chart vs series), addressing, chosen verb(s), option keys, the omitted-`series=` rule, and extension points for multi-view/session. No production feature code in this bullet beyond docs if the next bullets implement.
2. **Core + parser** — parse/validate/apply into `Presentation` / axis options / `CoreState`; reject unknown series, bad colors and an invalid log domain; mirror the bool/token conventions used by `open`/`table`.
3. **Chart wire-through** — ensure command apply updates what `PlotView` already maps in 2.5.2; no second source of truth in the UI.
4. **Tests + docs** — parser/execute tests; `docs/commands.md` catalog lines; help/catalog strings; workspace tests green.

Concrete command names and keys may be chosen by the implementer **within** the constraints above; do not invent a second grammar.

Acceptance (2.5.4): axis/grid/line visibility and per-series presentation can be changed via commands alone; state lives in core; no settings panel is required.

Check (2026-12-11): `chart` (alias `c`) is in `CATALOG` and §3, with no positionals and separate chart/series scopes. `ChartStyle` and each series' `Presentation` live in `CoreState`/`NamedSeries`; `set_chart_style` and `set_series_presentation` bump `presentation_revision` (a successful `open` does too). The vendor patch makes `line_visible` independent of `visible`, so `axis=false` + `axis-line=true` draws a line without labels. `PlotView::set_data_styled` and `ChartRenderer::prepare_plot` compare `(data_revision, presentation_revision)`, re-applying axis and mark options once; a presentation-only change does not rebuild `MarkData`, and a mark-kind switch replaces the mark at the same index. `update_chart` passes both revisions and `ChartStyle`, so grid and mark commands repaint without reloading the dataset. The `SERIES_PALETTE[0]` color sentinel is gone (`None` means palette by index). Command tests cover tri-state keys, addressing, omitted `series=`, atomic validation, log conflicts, the alias and help; chart tests cover axis flags, auto grids, color fallback and revisioning; UI tests cover grid and mark repaints. `chart axes=<all|x|left|right|y>` scopes the chart-level keys per axis: `ChartStyle` now holds one `AxisStyle` per side (`x`, `left`, `right`), `axis`/`axis-line` target the selected axes while `grid` maps any Y selector to the shared horizontal grid, and `axes=` requires at least one chart-level key with `top`/`bottom` rejected until multi-X (see [stage-3.md](stage-3.md) §3.7). Comma-separated `axes=` and `series=` lists apply one key set to each listed target, rejecting unknown or empty items before mutation. Workspace tests, clippy and fmt green.

### 2.5.5 Histogram mark (superseded)

**Superseded (2026-12-12):** the `histogram` mark was removed from the core, chart and command layers (including `Presentation.bins`, the `bins=` key and `vvv-chart::derived`). It is not part of 0.1.0. Derived counts and the distribution view are re-planned after 0.1.0 — see [Derived counts and distribution view](stage-3.md#derived-counts-and-distribution-view) (tasks 3.13–3.15) and [ROADMAP.md](../../ROADMAP.md). The task text and checks below are kept as history only.

Goal: add `Histogram` as a derived mark built from a series via `ferrochart_plot::compute`.

- Semantics: bin the series' **X values** (continuous numeric or date), not Y; bars at the bin centers `(edge[k] + edge[k+1]) / 2` scaled by the plot's `x_scale`, height = counts. This keeps the shared X axis, viewport and annotations. Y-binning (value distributions), categorical X and time-of-day/day-of-week bucketing are out of scope until a concrete need appears.
- `Presentation.bins: usize` (default `20`, `1..=1_000_000`) as the `bins=<n>` series key; only `Bins::Count` (no `Width`/auto).
- Add `crates/vvv-chart/src/derived.rs`: `histogram(series, bins, x_scale)` → `MarkData` from `compute::histogram`. Route `MarkKind::Histogram` in the `set_data` mapping added in 2.5.2 to this helper. Histogram marks use `band = 1.0` so bins touch; expose the vendor gap as `band=<0..=1>` (unset keeps vendor defaults: bars `0.8`).
- Rebuild derived data when the dataset changes, when `bins` changes, and when the core `MarkKind` switches `Bars` ↔ `Histogram` (both map to vendor `Bars`, so the vendor kind alone is not enough).
- Tests: bin edges/counts for a known sample; bin count respected; empty series → empty mark; a `bins` change rebuilds on a presentation-only revision.

Historical check (2026-12-12; the implementation was later removed): `Presentation.bins` (default `20`, `1..=1_000_000`) and `Presentation.band` (default `None`) round-trip through serde; `chart bins=<n>` and `chart band=<0..=1>` validate before any mutation alongside the other series keys. `vvv-chart::derived::histogram` uses the first-party `vvv_core::histogram` with the vendor `Bins::Count` semantics (a parity test compares both), scales bin centers by `x_scale` and returns `MarkData::xy(centers, counts)`; empty and constant series follow the vendor result. `PlotView` keeps a parallel `Vec<MarkKind>` so it can tell `Bars` from `Histogram` even though both map to vendor `Bars`, and rebuilds derived data on a new dataset, a core mark switch, or a presentation-only revision while the core mark is `Histogram`. `MarkOptions.band` is `1.0` for a histogram without an explicit `band`, otherwise the explicit value or the vendor default. 5 chart tests cover bin centers/counts, `bins` changes without new data, an empty series, bars ↔ histogram switching and band defaults; command tests cover parsing, persistence and atomic rejection of `bins=0`, `bins=1000001`, `bins=abc`, `band=0` and `band=1.5`; workspace tests, clippy and fmt green.

Follow-up (2026-12-12): `Dataset::display_bounds` fits the core/headless `fit` to the drawn presentation instead of raw Y: it excludes hidden series, includes `base` for bars/area, uses stack running sums, and matches the vendor auto-range edge cases (empty values, positive/negative bar stacks). In the GUI both value axes use the vendor `AxisRange::Auto` and `Plot::fit`, so moving a series between left and right refits each axis independently; `range`, `zoom` and a non-zero `pan` component switch only the targeted axis to manual, so panning by X never changes a Y mode. `range-mode axis=<id> mode=<auto|manual>` switches one axis explicitly, and the modes round-trip through sessions. 6 core tests, 2 command tests and 2 chart tests cover the range computation, `fit` and the auto/manual split; workspace tests, clippy and fmt green.

Acceptance (whole 2.5): the same series can be presented in the supported forms (line, area, scatter, bars) without reloading or losing annotations, and presentation, axis and grid are reachable from the unified command surface (a GUI panel is not part of 2.5 acceptance).

## 2.6 Candlestick and volume rendering

Depends on: 2.2.

- Use `ferrochart-core::Chart` with `SeriesKind::Candlestick` and `SeriesKind::Volume`; horizontal axis is the time-indexed discrete market axis; panes are optional (pane work lands in 2.12).
- Map parsed OHLCV columns into `OhlcColumns`; keep gaps compressed by the engine's time scale.
- Reuse the same `vvv-core` dataset/session model as line charts; no separate candlestick dataset type in the UI.
- Tests: OHLC validation (low/high bounds, ascending time), render frame non-empty, volume series attached to the candle series.

Check (2026-12-12): `open ohlc=<four cols> volume=<col>` parses OHLCV into `OhlcBars`, validating low/high bounds and ascending time under `on-error` (`abort`/`ignore`), and saved profiles round-trip the OHLC mapping. `ChartView` draws candles and the attached volume through `ferrochart-core::Chart` (no first-party glyph) with one `Chart` per `ChartRenderer`, created once and updated only on a dataset change. `ChartRenderer` switches Plot/Chart on `Dataset::has_bars`; X navigation and read-back work, Y is auto, while `chart`, value-axis `range`/`zoom`/`pan`/`range-mode` and annotations are rejected with descriptive errors. A narrow vendor patch makes `WgpuRenderer::invalidate_cache` handle engine switches. New core/parser/commands/chart/UI/CLI tests; `check`, `test`, `clippy` and `fmt` green. The OHLC command guards are lifted by 2.7.

Acceptance: a CSV with OHLC columns renders candles and volume without first-party glyph code.

## 2.7 Chart/Plot parity on OHLC

Depends on: 2.2, 2.3, 2.5, 2.6.

The user should not be able to tell which engine draws the view. This task closes the UX gap for OHLC; task 2.12 covers multiple series, panes, axes and synchronized views. Both are part of 0.1.0. `Plot` already supports left/right value axes through `chart ... y-axis=`; a per-axis linear transform (`y-scale=k*y+b`) is a later follow-up (Stage 4, task 4.10), not part of 2.7.

Goal: every interaction and command that works for a line view has an explicit, equivalent behavior on the OHLC view, or a documented limitation; no accepted-but-ignored command.

- Annotations: render the core `Annotation` model on the `Chart` with a first-party `LayerPlugin` overlay in logical coordinates, not vendor drawings. Keep `vline`/`hline`/`zone` + `label` visuals aligned with `Plot`; remove the OHLC guards in `command_vline`/`hline`/`zone` and the early return in `ChartRenderer::apply_annotations`. Core remains the single source of truth; the overlay does not participate in the engine's drawing undo/selection.
- Presentation: apply `Presentation` to the Chart (`color`, `down_color`, `line_width`, `line_style`, where meaningful for candles) and `ChartStyle` to `Appearance` (`price_axis`, `time_axis`, `grid`). `chart` must no longer reject every key on OHLC. Decide the two vendor gaps explicitly: series `visible` (`SeriesOptions` has no field; remove/re-add or a narrow vendor field) and independent `axis-line` (Chart has no equivalent; narrow patch or a documented limitation).
- Value axes: apply and read back the supported price scale through `Chart::price_scale`; `range`/`zoom`/`pan`/`range-mode` stop being rejected on the right axis. The vendor exposes only the right scale; a left value axis on OHLC is either vendor work or a documented 0.1.0 limitation.
- Cursor: the pre-release crosshair task (2.13) defines per-view cursor settings (`lines`, `labels`, `icon`, `magnet`, `magnet-radius`, Plot-only `highlight`); both engines must honor them (Chart has `CrosshairMode`, Plot needs the narrow patch).
- Tests: the annotation overlay draws and survives pan/zoom/prepend; command parity; presentation changes repaint without reloading data; Y read-back; no command is accepted but ignored.
- Acceptance: on OHLC, the same annotation, presentation, cursor and value-axis controls work as on Plot, or the limitation is explicit in `docs/commands.md` and the release notes.

Check (2026-12-13): core `Annotation`s render on the OHLC primary pane through a first-party `LayerPlugin` overlay in logical coordinates; `vline`/`hline`/`zone` are accepted and survive pan/zoom/prepend. `ChartView` applies `Presentation` (`color`, `visible`) and `ChartStyle` (`price_axis`, `time_axis`, `grid`) on a separate presentation revision without rebuilding the OHLC columns. `chart` supports `axis`/`axis-line`/`grid`/`mark`/`color`/`fill-alpha`/`base`/`visible`; `line-width`, `line-style`, `step`, `log`, `stack`, `band` and the other inapplicable keys return a specific `not applicable to OHLC` error. The right price scale is applied and read back, so `range`/`zoom`/`pan`/`range-mode` and `save`/`status` stay consistent; the left axis and `fit axes=left` are documented 0.1.0 limitations. Cursor settings remain the separate pre-release crosshair task. New core/chart/render tests; the UI passes `presentation_revision` and `ChartStyle` to the OHLC view. `check`, `test`, `clippy` and `fmt` green.

Follow-up refinements (2026-12-13): `chart color=` takes an optional down color (`#up,#down`); volume bars follow the candle up/down hues at the theme's translucent volume alpha. `chart mark=` covers `candles` (the OHLC default) and the close-projection `line`/`area`/`scatter`/`bars`. Timestamp X commands (`range`, `vline`, `zone`, and `pan` durations) accept ISO-8601 and `status` prints X as UTC ISO-8601. `axis-line` is controllable on the Chart through `Appearance::price_axis_line`/`time_axis_line`. Annotation label plates now use the Plot's `axis_padding/2` geometry and touch the plot edge; a narrow zone centres its label. Plot takes the Chart's outer margins (no top/left gutter when the axes are hidden) and a double-click on a Plot axis fits only that axis.

Latest pass (2026-12-13): `color=#up` and `color=,#down` change only the named side, while only a fully empty `color=` resets both; `pan` accepts composite durations (`1d5h32m`) and a duration on a numeric axis reports `expected a number`. OHLC gains `fill-alpha` (candle body/wick and close fills), `base` (area/histogram baseline), `mark=ohlc-bars`, and native `Baseline`/`Histogram`/`Points`/`Line` close rendering; area fills to `base` instead of the pane bottom, the default area opacity is `0.25` with the up color above the base and the down color below it, and volume stays visible across mark switches (with `series-style volume=false` to hide it). Chart and Plot both hide axis lines under `auto` and share the air policy: auto ranges leave 10% vertical and 3% horizontal room, while an explicit `range`/`pan`/`zoom` shows exactly the requested bounds. Scatter size is its own `marker-size` key (`line-width` no longer sizes dots). Chart double-click now fits the plot, the time axis or the price axis as appropriate and uses the same 3% horizontal air as `fit`; `Shift`+wheel / `Shift`+drag pans a value axis on both engines, while `Shift`+drag on the X axis pans time.

## 2.8 Helix research: commands, buffers, windows and focus

Goal: extract reusable command/buffer/window/focus design decisions from Helix before approving the terminology, command addressing model and multi-view interaction.

Depends on: none (research task; it can run alongside the remaining pre-release work). No production code in this task.

- Study the Helix repository (source and docs) for:
  - commands, `:`-commands, command palette, aliases, arguments, option handling and completion;
  - buffers, windows/splits (panes in Helix terms), and opening several views of the same buffer;
  - focus, the "current buffer/view" notion, and how a command decides what it targets;
  - pickers and selection of targets (names, numbers, buffers, files);
  - what is convenient and what should deliberately not be copied.
- Write a Russian report, for example `docs/helix-research.ru.md` (RU): findings, concrete examples from Helix, mapping onto our addressing/focus rules, and rejected ideas with reasons.
- Compare with the current `vvv` command surface ([docs/commands.md](../commands.md)) and the draft session hierarchy ([docs/session-model.ru.md](../session-model.ru.md)); compare tab/panel models only where Helix has an equivalent, rather than looking for our exact `tab`/`pane` objects in Helix.
- List conclusions and open questions; do not change code, tests, vendor files or existing behavioural decisions.

Check (2026-12-15): `docs/helix-research.ru.md` created; covers commands/`:`-commands/palette/aliases/arguments/completion, buffers/windows/splits/focus/pickers/multiple views of one buffer, mapping onto `docs/commands.md` and `docs/session-model.ru.md`, findings, rejected ideas and open questions; no production code changed.

Acceptance: the Russian report covers commands/`:`-commands/palette/aliases/arguments/completion, buffers, windows/splits, focus, pickers and multiple views of one buffer; it maps those patterns to our addressing rules and lists findings and open questions; no production code changed.

## 2.9 Terminology and hierarchy approval

Goal: after the Helix research, approve the canonical vocabulary and session/view hierarchy so later command and view work has one stable model.

Depends on: 2.8.

- Approve the hierarchy: `Session → Session panel → Tab group → Tab → View → Chart pane`; keep **tab group** and **split layout** terminology (no standalone "UI split" entity).
- Confirm **one tab = one View**; if the target documents already require a different explicit model, record that decision instead of keeping both.
- Confirm the **view type is independent of the dataset**: a generic/Plot view may open over an OHLC dataset (for example a price histogram or another derived representation), not only an OHLC view; an OHLC dataset does not force the `Chart` engine by itself.
- Record the **view kinds** and their synchronization behavior: chart view (OHLC or generic), dataset table view (not synchronized with the chart viewport), series table view (can synchronize with the chart). State explicitly that binjr-style multi-view tabs are deferred or remain an open question.
- Clarify the definition of a **series**: Y column, OHLC group, X–Y pair, derived series — state which entities exist and how they map to `Dataset`/`Series`/view content.

- Update [docs/terminology.md](../terminology.md), [docs/terminology.ru.md](../terminology.ru.md) and [docs/session-model.ru.md](../session-model.ru.md); include an ASCII hierarchy diagram and a list of open questions.
- Treat the hierarchy approved here as the baseline: if the Zed research in 2.10 shows that the vocabulary or focus scope needs refinement, 2.10 records that change and synchronizes [docs/terminology.md](../terminology.md), [docs/terminology.ru.md](../terminology.ru.md) and [docs/session-model.ru.md](../session-model.ru.md) in that same task.
- No production code in this task; terminology documents only.

Check (2026-12-15): updated `docs/terminology.md`, `docs/terminology.ru.md` and `docs/session-model.ru.md` with the approved `Session → Session panel → Tab group → Tab → View → Chart pane` hierarchy, split layout, one-tab/one-view (binjr-style multi-view tabs deferred), view-type independence from dataset, view kinds and synchronization table, and the series model; `docs/session-model.ru.md` hierarchy diagram and definitions now match the canon, with open questions preserved and extended; `ROADMAP.md` marks 2.9 done. No production code, tests, vendor files or commits changed.

Acceptance: the canonical and Russian terminology documents agree on the hierarchy, one-tab/one-view, view-type independence, view kinds and their synchronization behavior, and the series definition; the ASCII diagram and open questions are present; no code changed.

## 2.10 Focus model and interaction targets approval

Goal: after the approved hierarchy (2.9), define focus as an explicit, visible target before the command addressing model (2.11) and before 0.1.0.

Depends on: 2.8, 2.9.

- Define where focus lives in `Session → Session panel → Tab group → Tab → View → Chart pane`: a single session-level focus path with remembered active child per container; how the active session panel, tab group, tab, view and chart pane are selected, and what happens to focus in a split layout.
- Define focus as the default command target and the coordinates derived from it: the active view and the addresses a command may need (`panel`, `group`, `tab`, `view`, `dataset`, `series`, `pane`, `axis`); record how implicit default focus relates to explicit flat selectors (the selector syntax itself stays in 2.11).
- Define focus transitions: user activation (tab, click, split/close, picker or command), command-driven focus changes, and fallback when the focused target is closed or replaced. Hover and scrolling must not change the persistent focus. Decide whether focus history/back-forward is needed in 0.1.0 or deferred.
- Define stable numeric view identifiers/names for targeting an inactive view/tab (single `view=<id>` selector; no separate tab-level or generic target key is introduced): how they are assigned, shown on the tab chip/GUI, scoped to a session and persisted, without path syntax.
- Define visual focus indication: compact focus coordinates in the status bar and, while the `:` command bar is open (it replaces the status line), on the right side of the command bar; if needed, in the Level-2 detail card only when it does not add noise. Specify a short readable format.
- Research Zed (`tmp/zed-main/`, if needed `tmp/AGENTS-zed.md`) for its widget hierarchy and focus/panel/tab/pane model; write a short Russian note (for example `docs/zed-research.ru.md` or a section in `docs/focus-model.ru.md`), and revisit the focus/window/target open questions in `docs/helix-research.ru.md`.
- A working draft is already started in [docs/focus-model.ru.md](../focus-model.ru.md); extend it with the Zed research, resolve the open questions, make the decisions and approve the focus model.
- Result: complete and approve the Russian focus model in `docs/focus-model.ru.md`, covering scope, transitions, addressing coordinates, view ids, visual indication, rejected ideas and open questions; if the vocabulary changes, synchronize `docs/terminology.md`, `docs/terminology.ru.md` and `docs/session-model.ru.md`. No production code.

Check (2026-12-15): approved `docs/focus-model.ru.md` with the single session-level `Session panel → Tab group → Tab → View → [Chart pane]` focus path, separate transient keyboard focus, command targeting and activation rules, close/replace fallback, stable session-scoped numeric view ids shown in the GUI and addressed by `view=` (no separate tab-level or generic target key), status/command-bar focus coordinates and session persistence rules; full Zed technical research saved in `docs/zed-research.ru.md` with references and terminology crosswalk, while `focus-model.ru.md` keeps the semantic conclusions and rejected ideas; synchronized `docs/terminology.md`, `docs/terminology.ru.md`, `docs/session-model.ru.md`; `ROADMAP.md` marks 2.10 done. No production code, tests or vendor files changed.

Acceptance: the focus model document exists and covers placement/scope, transitions, implicit focus versus explicit targets, view ids, visual indication, Zed findings, rejected ideas and open questions; the terminology/session-model links agree; no code changed.

## 2.11 Command model, focus basics and command alignment

Goal: approve a scalable command/addressing model, implement the focus/addressing core, and align the existing command surface with the approved model before multi-view work (2.12).

Depends on: 2.8, 2.9, 2.10.

The task is sequenced in three parts: 2.11.1 draft/approval (documentation only), 2.11.2 focus core implementation, and 2.11.3 current command alignment.

### 2.11.1 Command model and addressing draft approval

Goal: prepare and approve a Russian draft `docs/commands-model.ru.md` before changing command code.

- Prepare the Russian draft covering:
  - focus plus flat selectors: `view=` (single view-level key; stable simple numeric view id), `pane=`, `axis=`, `axes=`, `series=`, `dataset=`, and later `group=`, `panel=`; no alternate or generic target key (`tab=`/`target=`) and no path syntax;
  - the **Multi-target** concept: list the current and future multi-target selectors (`axes=`, `series=`, later `view=`, `group=`, `panel=`), the rule that one command applies the same `key=value` to every listed target, atomic validation before any state change, no `all` shorthand unless explicitly documented, ordering and duplicates, and that different values for different targets require separate commands; compare with the Helix report;
  - how `series=` is resolved when several datasets are loaded in one view: when `dataset=` is required, and how names/indices scope to a dataset;
  - the rule separating global from targeted commands, and the classification of current/future commands;
  - the decision on `range`/`mode=`/`fit`: `fit` is the explicit way to return an axis to automatic range and refit visible data; `range <min> <max>` sets an explicit manual range; freezing the current visible range is a separate useful operation (for example `range mode=manual` or a short command such as `pin`); `mode=auto` duplicates `fit` and should be removed/rejected with a hint to use `fit` (or kept only as an explicitly justified alias);
  - the fate of the current command `range-mode` (likely removed after replacing its useful manual-pin behavior);
  - the generic rules for `open`/replace/new view and their focus effects (coordinate with 2.12/2.14);
  - headless/CLI/MCP focus/selector rules and scalable `CommandSpec` metadata for help/completion/availability/MCP schemas;
  - the deliberate absence of path syntax in 0.1.0.
- Compare the draft with the Helix report (2.8), the approved hierarchy (2.9), the focus model (2.10) and Zed research; record findings and open questions.
- A migration table for current commands is only an internal working aid for 2.11.3, not a required published document; pre-0.1.0 allows free command changes.
- No production code changes in this part.

Check (2026-12-15): prepared official Russian draft `docs/commands-model.ru.md` covering the syntax canon; focus path, stable numeric `View id` and flat selectors (`view=`, `pane=`, `axis=`/`axes=`, `series=`, `dataset=`, reserved `group=`/`panel=`, no `tab=`/`target=` or path syntax); multi-target rules; `file → dataset → series` and dataset-scoped `series=` resolution for 3.11; global-vs-targeted classification incl. removal of `save`/`load-session` and `range-mode`; `range`/`fit`/`pin` and the distinction from 3.16 clamp; `open`/replace/new-view rules; headless/CLI/MCP rules; scalable `CommandSpec` metadata; comparison with Helix/Zed/focus-model/terminology, rejected ideas and open questions. Service migration note kept outside the official docs for 2.11.3 and removed after alignment. `ROADMAP.md` marks 2.11.1 done while 2.11 remains open until 2.11.2–2.11.3. No production code, tests or vendor files changed.

Acceptance: the Russian draft exists, covers focus/selectors/multi-target/global-vs-targeted/dataset-scoped series resolution/range-mode/fit/path syntax, compares with Helix, and lists open questions; command code is unchanged.

### 2.11.2 Focus core implementation

Goal: implement the approved focus model basics in core/session state so 2.12 and later tasks rely on a real focus/addressing foundation.

Depends on: 2.11.1 (approved command/focus model).

- Implement the single session-level focus path `Session panel → Tab group → Tab → View → [Chart pane]`, with remembered active child per container and the 0.1.0 degenerate path (implicit session panel/tab group/tab + active view, optional active chart pane). Keep the authoritative path in core/session state, not only in UI.
- Keep transient keyboard focus (chart, table, command bar, picker/search, modal) separate from the focus path; opening/closing the command bar or modal, or cancelling a picker, restores keyboard focus without changing the focus path; preview must not mutate core focus.
- Implement stable simple numeric `View id`s (`1`, `2`, ...), assigned at view creation, persisted with the session, unaffected by reorder/move and never reused within a session; expose the single `view=<id>` resolution in core/state. Explicit `view=` selects a target and never moves focus; unknown id is an error (no fallback to focused view).
- Implement explicit focus transitions and fallback: user activation, command-driven activation where documented, close/replace fallback (last active/MRU, neighbour, first available, or no focus when no views remain); hover and wheel scrolling are no-ops on the focus path.
- Expose compact focus coordinates as flat `key:value` tokens with one-/two-letter display keys (`pl:<id>`, `g:<id>`, `v:<id>`, optional `p:<id>`; only necessary levels) for the status bar and the right side of the command bar; Level-2 does not duplicate them.
- Provide persistence/restore validation of structural focus state (active children, view ids, focus path) for the future session format, with deterministic fallback for a missing target; do not persist keyboard focus, open modals/command bar, or runtime UI handles and do not add `save`/`load-session` commands.
- Tests: focus path transitions/fallback, hover/scroll no-op, view id assignment/non-reuse, `view=` resolution without focus mutation, persistence round-trip and missing-target fallback, displayed focus coordinates; `CARGO_INCREMENTAL=0 cargo test/check/clippy` green.

Check (2026-12-16): implemented `vvv-core::focus` with the session-level `FocusState`/`FocusPath` (0.1.0 collapsed active view + optional pane), per-view remembered active pane, MRU activation history and deterministic transitions; stable monotonic numeric `ViewId`s assigned at creation, preserved by move, never reused after close and persisted in `FocusSnapshot` with JSON round-trip plus restore validation/fallback (MRU → first available → none); `CoreState::resolve_view` resolves `view=<id>` or the focused view without mutating focus and rejects malformed/unknown ids; `open` creates/focuses the root view and keeps its id/focus on replacement; transient `KeyboardFocus` with a restore stack is separate from the focus path; wheel/hover and picker preview do not change the path; `focus_coordinates()` emits compact colon tokens with numeric ids (`v:1`, optional `p:<id>` for a non-primary pane; `pl:`/`g:` reserved for Stage 4) in the rightmost section of the GUI status bar and command line, while Level-2 is unchanged; verbal focus names are excluded from the documentation and numeric pane ids are used (`PaneId`, primary pane 1). No changes to `save`/`load-session`, `range-mode`, axes, range or dataset registry; 15 new core focus tests plus UI coordinate/keyboard/no-op tests; workspace check/test/clippy and fmt are green.

Acceptance: the approved focus basics are implemented and tested in core/state, 2.12 can build on them, and existing behavior does not regress.

### 2.11.3 Align current commands with the approved model

Goal: bring the current command surface, catalog, parser, handlers, UI/CLI and docs into conformance with the approved command/focus model.

Depends on: 2.11.1, 2.11.2.

- Apply flat selectors (`view=`, `pane=`, `axis=`/`axes=`, `series=`, `dataset=`), default focus target, global-vs-targeted command rules and atomic validation-before-mutation across `vvv-core`, `vvv-ui`, `vvv-app`, `docs/commands.md`, tests and examples; reject unsupported selectors/keys instead of ignoring them.
- Introduce the minimal session **dataset registry** (`Dataset id`, path, fingerprint, parsing profile, parsed dataset, table) and minimal per-view **series list** (`Series id`, source dataset/series, `Presentation`); implement `Dataset id` non-reuse, view-scoped reusable `Series id`, `dataset=` and `series=` resolution (name/id), and expose datasets in `status`. Split parsing options from series/view mapping in the profile data model before 2.12; mapping changes do not create or reparse a dataset.
- Implement the approved `open` behavior: strict automatic visualization only for the documented unambiguous cases (one numeric column or recognized time + exactly one numeric Y; OHLC only with explicit `ohlc=`), dataset-only mode for ambiguous valid files with the dataset shown in the dataset table (keyboard focus moves to the table; structural focus path unchanged/absent), explicit mapping without guessing, parsing-profile-aware dataset identity/reuse, and `x=`/`y=` kept as source-column mapping. In 0.1.0 support only `place=replace` (default) and `view=` placement; reject `place=new`/`split=` until 2.12; root view becomes focused when created.
- Decouple the dataset table panel from the graphical view: it is dataset-addressed, defaults to the last opened dataset, and supports explicit `table dataset=<id>` (or unique name); table view selectors remain for 4.15. Reserve future `series-add` for adding series from a registered dataset without reopening the file. (Later table-view transfer: `table` is now targeted `ViewKind::Table` with `view=`/`dataset=`, per-view state and no side panel; chart series table view remains 4.15 — see 2.4.2 check 2026-12-20.)
- Adopt symmetric axis naming: concrete sides `bottom`, `top`, `left`, `right`; groups `x` (`bottom`+`top`), `y` (`left`+`right`), `all`; `axis=` accepts one concrete side or a group resolving to exactly one existing axis; `axes=` accepts a side/group list with Multi-target rules; no numbered side axes. Update range/zoom/pan/fit/chart/annotation commands and OHLC availability errors accordingly.
- Implement `range`/`fit`/`pin`: `fit` is the only auto/refit command, `range <min> <max>` sets an explicit manual range, `pin [axis=]` freezes the current visible range as manual; remove `range-mode` with no aliases/hints, reject `range mode=` as an unknown option without special messages, and distinguish `pin` from task 3.16 clamp.
- Remove `save` and `load-session` from the catalog, dispatcher, CLI/UI/help, `docs/commands.md` and tests; remove the internal provisional session serialization module and its state/tests (recover from git history at commit `7e05940` if useful in 4.13); leave no compatibility shims or hints for removed names.
- Extend `CommandSpec` metadata (positionals, options/selectors, target class, availability, examples) as the single source for help/completion/Level-2/availability/MCP; keep `layout` reserved (not `views`) and `series-add` reserved for later tasks.
- No accepted-but-ignored commands; breaking command changes are allowed before 0.1.0 without shims. The service migration note was removed after alignment.
- Tests: selectors/targeting, focus behavior, atomic validation, open modes/output, dataset registry/table decoupling, axis naming, range/fit/pin behavior, removed commands absent, CLI/UI command paths; keep `CARGO_INCREMENTAL=0 cargo check/test/clippy --workspace` and `cargo fmt --all -- --check` green.

Check (2026-12-17): aligned the command surface with the approved model: 18-command catalog with `CommandSpec` metadata (positionals, options, selectors, target class, availability, examples) driving help/Level-2/availability/MCP; flat selectors and focus-default addressing (`view=` never moves focus, global commands reject selectors); dataset registry with non-reused `Dataset id`, view-scoped reusable `Series id`, and `dataset=`/`series=` resolution; split parsing vs mapping and dataset identity `path + fingerprint + parsing options`; `open` dataset-only (table shown and keyboard-focused), strict automatic and explicit-mapping modes; 0.1.0 placement (`place=replace`/`view=`, rejecting `place=new`/`split=`); dataset-addressed table with `table dataset=`; symmetric `bottom`/`top`/`left`/`right` axes with `x`/`y` groups and OHLC availability errors; `range`/`fit`/`pin` semantics; `range-mode`, `save` and `load-session` removed with the provisional session module and no shims or hints; `layout`/`series-add` reserved. Synchronized `docs/commands.md`, `docs/command-bar-ui.md`, `docs/commands-model.ru.md` (approved; migration note removed), `docs/terminology.md`, `docs/terminology.ru.md`, `docs/session-model.ru.md`, `docs/focus-model.ru.md`, `README.md` and `ROADMAP.md`; migration note file deleted.

Acceptance: every current command conforms to the approved model and `docs/commands.md`, tests cover selectors/focus/open/range behavior, and workspace checks are green.

Acceptance (whole 2.11): all three parts are complete and consistent; the model is approved, focus core is implemented, and the current command surface conforms to it.

## 2.12 Multiple series, panes, axes and synchronized views

Depends on: 2.2, 2.3, 2.5, 2.6, 2.7, 2.11.

Goal: more than one series/panel/view, with the two kinds of "panels" kept distinct.

Current baseline after 2.11.3 (2026-12-17): `CoreState` already has the dataset registry (`DatasetId`, `DatasetEntry`, `datasets()`, `dataset(id)`), a per-view series list (`ViewSeries` with view-scoped `SeriesId`) in private `ViewContent` (materialized `Dataset`, `ChartStyle`, `ViewState`, annotations), focus view operations (`resolve_view`, `create_view`, `activate_view`, `move_view`, `remove_view`), `dataset=`/`series=` resolution, dataset-addressed `table dataset=`, `chart` left/right value-axis presentation on Plot, and `CommandSpec` metadata. `open` still rejects `place=new`/`split=`, `layout` and `series-add` are reserved and absent, the UI/`ChartRenderer` render one focused view, and `DatasetEntry.dataset` is mapping-derived and overwritten on reuse. Preserve the command-model contracts (flat selectors, `view=` without focus mutation, `CommandSpec` as the single metadata source, no `views` command).

- Extend the per-view series list from 2.11.3 (`Series id`, source dataset/series, `Presentation`) to multiple marks on one `Plot` with independent left/right axes and per-series visibility through the command surface from 2.5.4 (no GUI legend in 0.1.0; the legend is 3.12). Add `series-add` for adding series from an already registered dataset to a view (`[view=] dataset= x= y= ...`), without reopening/revalidating the file; the full cross-dataset case is 3.11. `series-add` reads only the registered `DatasetEntry.table` plus its `ParsingOptions` (never the file), validates mapping keys (`x=`, `y=`, `ohlc=`, `volume=`; `dataset=` accepts id or unique name) atomically, allocates the smallest free view-scoped `SeriesId`, appends to `ViewContent.series` and the materialized `Dataset` with default presentation, bumps the presentation revision, and leaves focus unchanged for explicit `view=`. Decide/document duplicate-series policy and make the dataset representation safe for multiple series/datasets (needed for 3.11).
- Chart-internal panes (volume, indicators): `Chart::add_pane` + `add_series`; one shared time scale, no `SyncGroup` inside one `Chart`; pane heights and per-pane price scales; `pane=` addressing for pane-scoped commands (only OHLC views; reject `pane=` on generic/table and on commands without pane operations). Currently `PaneId` exists only in focus (primary pane 1); no pane content or pane-addressed command exists yet. Decide the command key for switching volume between overlay/pane/off and pane height; keep the semantics consistent with `CommandSpec` metadata.
- Separate synchronized views: several `Plot` instances via `PlotEvent::ViewChanged`, or several `Chart` instances via `SyncGroup`. Current core already stores a `ViewState` per view in `ViewContent`, while `ChartRenderer`/UI are single-view. Define the sync contract explicitly (source view, whether X and/or value axes sync, behavior with differing ranges, no read-back echo/feedback loop) and whether sync is always on in 0.1.0 or needs explicit state; core `ViewState` remains the single desired viewport.
- View placement and layout: `open` with visualization defaults to `place=new` creating a focused adjacent view on the right (`split=right`); `place=replace` (focused or explicit `view=`) remains explicit; no open-without-focus. Update docs/commands.md and tests that currently assert `place=new`/`split=` rejection. Clarify `view=` with `place=new` (reject unless explicitly allowed), and the exact semantics of the global `layout` command using the shared explicit sides `split=left|right|top|bottom` (default `right`: arrangement of existing views vs default placement for new views, focus effect, `place=` rejected). Do not introduce `single`/`side`/`stack`. (Later table-view transfer: `table` became a targeted `ViewKind::Table` layout view with per-view state; the right UI panel and `show_table` toggle were removed. See the 2026-12-20 check in 2.4.2.)
- `y-axis=left|right` already covers the current multi-axis need; axis naming follows `bottom`/`top`/`left`/`right` with group `x`/`y`. A per-axis `y-scale=k*y+b` transform is a later follow-up (Stage 4, task 4.10), not part of 2.12.
- Tests: two synchronized views stay aligned after pan/zoom; independent Y scales; no feedback loop; the volume pane shares X but has its own price scale; multiple marks on one Plot; `place=new`/`split=` defaults and explicit `place=replace`; `layout split=`; `series-add` from a registered dataset without file I/O; `Series id` stability/reuse on view series changes; `pane=` availability errors.
- Enables the post-0.1.0 derived `counts` overlay to share a plot and its left/right Y axes (see [Derived counts and distribution view](stage-3.md#derived-counts-and-distribution-view)).

Decisions recorded for 2.12:

- **Sync scope/driver.** Separate graphical views with a compatible X `AxisKind` always synchronize X only; value axes stay independent. The source is the view whose live engine state is recorded (`CoreState::record_engine_view_state_for`); peers are never read back, so there is no echo/feedback loop. `SyncScope { x, left, right }` is stored per view (default X on) as the extension point for future selective axis sync; no sync command exists in 2.12.
- **`layout` semantics.** View layout is a tree of view leaves and split nodes (orientation + ratio). `layout split=left|right|top|bottom` sets only the default placement side (initially `right`) used by `open place=new`/`view-add` without explicit `split=`; explicit `split=` requires explicit `place=new` and splits the focused view's cell before (`left`/`top`) or after (`right`/`bottom`) without changing the default. `layout view=<id> move=... [relative-to=<id>]` moves a view relative to an anchor, and `layout [view=<id>] ratio=<0..1>` sets its share in the parent split (root leaf rejected). `layout` rejects positionals, `place=`, and mixing `split=` with `move=`/`ratio=`/`view=`; all layout edits are focus-preserving and atomic. `open` with visualization defaults to `place=new` creating a focused view of the mapping-derived type (`plot`/`chart`); `place=replace` replaces the focused or explicit `view=` target (no focus move for a non-focused view), preserves a non-empty view type and rejects an incompatible mapping, and on an `empty` target accepts either mapping and sets the resulting type; `place=new` + `view=` and `view=` without explicit `place=replace` are errors.
- **Volume and chrome keys/height.** The overloaded `chart` command is split without aliases into `view-style` (view chrome) and `series-style` (series presentation). `series-style volume=overlay|pane|off` (boolean synonyms map to overlay/off) is valid only on OHLC and stored per OHLC series (`Presentation::volume`); `view-style overlay-ratio=` sets the overlay share (currently volume overlay in the primary pane) and `view-style pane=<id> ratio=` sets an auxiliary pane's share (renamed from `height=` before the first release). `overlay-ratio=` accepts the half-open range `0 < h <= 1` (default `0.25`; 1 is allowed because the overlay is a background in the primary pane), while pane and view ratios accept the open range `0 < h < 1`; headless validation checks only the numeric range. In the GUI, `overlay-ratio=` is clamped to keep at least `MIN_PANE_HEIGHT_CSS = 24` CSS px of the primary pane and the command message reports the adjusted ratio, requested value and minimum. `pane=1` is the primary pane; `pane=2` is available only with `volume=pane` and real volume data. In 2.12 `range`/`zoom`/`pan`/`fit`/`pin` and `view-style` accept `pane=` for applicable operations, `series-style` rejects `pane=2` (no view series there yet), and other commands reject `pane=`. `view-style pane=<id> ratio=` accepts both the primary and auxiliary panes, and when the GUI reports the rendered pane area height the fraction is clamped to the vendor minimum `MIN_PANE_HEIGHT_CSS = 24` px with the adjusted ratio reported in the command message. Layout ratio edits use the same core pixel-to-share clamp with `MIN_VIEW_WIDTH_CSS = 96` px and `MIN_VIEW_HEIGHT_CSS = 24` px.
- **`series-add` duplicate policy.** Reads only the registered `DatasetEntry.table` plus the parsing profile (never the file); rejects parsing options and unsupported selectors; `dataset=` is required and resolves by id or unique session name. In 2.12 a non-empty view shows one dataset (cross-dataset series are 3.11); mixing OHLC bars and non-OHLC series on one view is rejected; an exact duplicate (same dataset + same name/column) rejects the whole command atomically; new `SeriesId`s are the smallest free view-scoped ids; series are added synchronously to view series and materialized data; focus is never moved by `series-add`.
- **Universal empty view.** `ViewKind` has three kinds: `empty` (default, no series, no panes), `plot` and `chart`; the invariant is `empty` ⇔ no series and `plot`/`chart` ⇔ series present. `view-add` adds an `empty` view and rejects `type=`. On an `empty` view the first `series-add` sets the kind from the mapping (`y=` → `plot`, `ohlc=` → `chart`) and a chart view gets `PRIMARY_PANE`; `series-add` rejects an incompatible mapping on `plot`/`chart`. `series-remove` returns a view to `empty` (clearing active pane and pane-height/pane-view state) when the last series is removed. `view_panes(empty)` is empty and pane-targeted commands reject it; `view_is_ohlc` stays `chart` only. `view-list` reports `type=empty`. Snapshot restoration normalizes every restored view to `empty` (restored views have no series), including legacy snapshots with `plot`/`chart` kinds on empty views.

Check (2026-12-17, updated 2026-12-18, updated 2026-12-19, updated 2026-12-20): implemented the command catalog with `layout` (`split=` default side, `move=`/`relative-to=`/`ratio=` layout tree edits), `view-add`, `view-focus`, `view-remove` (confirm policy and focus fallback), `view-list` (`Payload::ViewList`; default `format=tree` layout map, `format=list` keeps the flat lines), `series-add`, `view-style`, `series-style` and `series-list` in `CommandSpec` (`chart` removed without alias); `ViewKind` `empty`/`plot`/`chart` (universal `empty` until first series; `open place=new` type derived from mapping; `open place=replace` preserves a non-empty type and rejects incompatible mapping while an `empty` target takes the mapping type; `series-add` sets the kind on `empty` and validates against it otherwise; `series-remove` of the last series returns `empty`; snapshot restore normalizes to `empty`); layout tree in `FocusSnapshot` with deterministic linear fallback; `open` default `place=new` (focused new view splitting the focused cell, root view 1 when none), explicit `place=replace`/`view=`, explicit `split=` only with `place=new` splitting the focused cell without changing the global default side, placement errors, dataset reuse without overwriting `DatasetEntry.dataset`; `series-add` from the registered table without file I/O with mapping keys, smallest free `SeriesId`, one-dataset/OHLC-mix/duplicate checks and status series updates; `series-style volume=overlay|pane|off`, `view-style overlay-ratio=` in `(0, 1]` and `pane=<id> ratio=` in `(0, 1)` with vendor-derived bounds, `pane=` on `range`/`zoom`/`pan`/`fit`/`pin` and `view-style` with pane 2 availability, per-pane right-scale readback/apply and applicable-option errors; multi-mark Plot with independent left/right axes; ChartView volume overlay/pane/off with shared time, own right scale and per-pane chrome; pane-spanning `vline`/`zone` with `vline` labels above the bottom-most pane's time axis, pane-targeted `hline` (active pane by default) with confirm-protected clearing when its pane disappears, and `zone` labels at the top of the primary pane; shared view `Padding` in `Chart` and `Plot` so view surfaces fill layout cells; core `ViewState` X-only sync (`record_engine_view_state_for`, no echo, per-view `SyncScope`); multi-view UI with one `ChartRenderer` per view, shared `ChartGpu`, layout-tree rendering with universal empty views, 1px theme separators, drag-resize ratio edits, and shared pane/view pixel-minimum clamping (`MIN_VIEW_WIDTH_CSS = 96` px, `MIN_VIEW_HEIGHT_CSS = 24` px; `layout ratio=` clamps from the GUI-reported layout area). Updated `docs/commands.md`, `docs/commands-model.ru.md`, `docs/architecture.md`, `docs/terminology.md`, `docs/terminology.ru.md`, `docs/tasks/stage-2.md`, `ROADMAP.md`; added CLI integration tests for `layout`, `open` placement, `series-add`, `series-style` volume/pane, `view-style` heights and pane selector acceptance/rejection. `cargo check`, `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all -- --check` green; after the table-view transfer and file-size cleanup, `scripts/check-file-sizes.sh` reports WARN for the pre-existing `catalog.rs` (1237) and test-heavy `command/tests/query.rs` (903) and `command/tests/data.rs` (827), plus existing SMALL facades. Follow-up branch ids: layout split nodes now carry stable session-scoped `BranchId`s (`b:<id>` in tree/UI, `b<id>` or `root` in `relative-to=`, allocated monotonically and never reused after collapse; root is the current root branch, a single-view root is a leaf with no branch); `view-list` tree/list/payload expose branch ids (`branch=b<id>|-`, `ViewListReport.views[].branch`/`root_branch`/`layout`); `FocusSnapshot` persists branch ids and the next-id counter with deterministic pre-order normalization for legacy trees; active-command ID badges show the immediate parent branch (`b:<id> v:<id>`); docs synchronized (`commands.md`, `commands-model.ru.md`, `terminology.md`, `terminology.ru.md`, `architecture.md`, `command-bar-ui.md`).

Acceptance: chart-internal panes share X without sync plumbing, and at least two synchronized views of the same dataset pan/zoom together without drift. `open`/layout placement and per-view series behavior follow the command model. 2.7 acceptance also applies.

## 2.13 Cursor/crosshair settings (pre-release)

Depends on: 2.11.

Pre-2.13 baseline (historical after 2.11.3): `cursor` is reserved and absent from the catalog; `CoreState` has per-view `ViewContent`/`ChartStyle` but no cursor settings; `PlotView` sets the boolean `crosshair: true` (so the vendor crosshair may appear by default), while vendor `Chart` has `CrosshairStyle`/`CrosshairMode`. Final model (2026-12-22 follow-up): per-view orthogonal `CursorSettings` — `lines=off|cross|horizontal|vertical` (default `off`), `labels=<bool>` (default `false`), `highlight=<bool>` (default `true`, Plot only), `icon=cross|arrow` (default `cross`), `magnet=<bool>` (default `false`) and `magnet-radius=<px>` (finite CSS px `> 0`, default `12`); `mode=`/`CursorMode` and the `off|follow|magnet` presets are gone. Add `cursor [lines=<off|cross|horizontal|vertical>] [labels=<bool>] [highlight=<bool>] [icon=<cross|arrow>] [magnet=<bool>] [magnet-radius=<px>] [view=<id>]` with `CommandSpec` metadata/options/selectors/availability/examples, and update docs/tests. Canonical cursor semantics live in [cursor.ru.md](../cursor.ru.md).

- Make the drawn crosshair opt-in: `lines=off` and `labels=false` by default; magnet is an explicit per-view boolean with a configurable radius, not a mode.
- Expose cursor settings through the unified command surface (`cursor ...`, targeted to the focused view and accepting explicit `view=<id>` without moving focus, at least one setting key), reusing the chart-level command style established in 2.5.4; defaults above, state lives in core so it persists with the session. No GUI-only setting and no second grammar.
- Reuse the vendor crosshair toggle/style where it suffices; add narrow `ferrochart-plot` patches for style parity (vertical/horizontal/labels/dot), labels with lines off, independent mouse icon and cursor radius, drawn-geometry hit/snap and radius-gated magnet. `Chart` maps active `lines`/`labels` + `magnet` to `Normal`/`Magnet` and otherwise `Hidden`; `Plot` implements pointer fallback and radius-gated magnet with the same semantics.
- Note: `PlotView` currently sets `crosshair: true` (a boolean) on the generic `Plot`; the vendor `ferrochart-core::Chart` has `CrosshairStyle { vertical, horizontal, labels, dot }` + `CrosshairMode`, but `Plot` has only the boolean, so style parity, labels without lines, icon and radius need the `ferrochart-plot` patch. Cursor settings share the same chart-level command style as 2.5.4; implementing them is not part of 2.5.4.
- Hit-testing and snapping must follow the **drawn** position, not the raw series values: stacked bars/areas report the running-sum layer the pointer is on (and which series that layer belongs to), and `base`/future `y_scale` offsets shift the snap target accordingly. The vendor currently reports the raw value for stacked bars, so fix this in the chart layer or with a narrow hit-test patch before wiring cursor snapping.
- Tests: defaults (lines off, labels false, highlight true, icon cross, magnet false, radius 12), lines/labels/icon/magnet/radius render and persist, labels without lines, date/time label format, both Y labels, Plot radius-gated magnet fallback and Euclidean point hover for sorted/unsorted data, Chart drag icon without Crosshair flicker and aligned price label, `view=` targeting without focus mutation.

Acceptance: the drawn crosshair and labels do not appear unless enabled; magnet snapping is explicit, off by default, and radius-gated; the mouse icon is independent (default cross).

Decisions recorded for 2.13 (2026-12-22; final settings model follow-up):

- **Settings, no modes.** `mode=`/`CursorMode` removed; orthogonal per-view `CursorSettings`: `lines=off|cross|horizontal|vertical` (default `off`), `labels=<bool>` (default `false`), `highlight=<bool>` (default `true`, Plot only; explicit key rejected on Chart), `icon=cross|arrow` (default `cross`), `magnet=<bool>` (default `false`), `magnet-radius=<px>` (finite `> 0`, default `12`). `lines=off` with `labels=true` works; `highlight` and `icon` are independent; `magnet=true` with `lines=off` and `labels=false` is stored and inert. Old presets map to combinations: `off` = `lines=off labels=false magnet=false`; `follow` = `lines=cross labels=true magnet=false`; `magnet` = `lines=cross labels=true magnet=true` (icon cross and highlight true independent). GUI presets are later convenience. `dot` stays a non-command vendor default-off field.
- **Icon, labels and fixes.** Mouse icon is independent of lines/magnet (`icon=cross` default, `arrow` default icon); contextual axis/pan/drawing icons are unaffected. Chart pointer-down returns the hover cursor and drag gives `Grabbing` (no `Crosshair` flicker with arrow/off), and the price crosshair label aligns with axis labels (`pane.plot.right() + pad`). Plot time labels use full `YYYY-MM-DD [HH:MM]` via `format_crosshair_time` with axis offset; categories show category names and numeric axes use the axis format; Plot draws Y labels for both visible left/right axes and hidden axes suppress theirs.
- **Drawn geometry, radius and hover.** Hit-testing/snapping uses the drawn position: stacked bars/areas select the running-sum layer under the pointer, `Hit.mark` is the owning series, `Hit.y` is the upper drawn boundary (running-sum end for stacks), `base` changes the drawn band/selection, and future `y_scale` transforms both edges. Magnet snaps only when the nearest visible drawn element/layer is within `magnet-radius` CSS px; otherwise the pointer is used (Plot overlay follows the pointer). Plot uses drawn geometry/layers/upper boundary; Chart keeps X at bar center and snaps Y to nearest OHLC only within radius and plot band, else pointer Y. Plot point-like hover (line/area/scatter) uses Euclidean proximity for sorted and unsorted data with the shared cursor radius (+ symbol/vertex/touch); bars/cells/waterfall stay rect-based; sorted searches are bounded.
- **Targets and persistence.** `cursor` accepts only `plot`/`chart` views with series and rejects `empty`/`table`; at least one setting key is required; `view=` never moves focus. The view remembers its cursor settings across `series-remove` (when it becomes `empty`) and returns them when a series is added; becoming `table` resets them to defaults; visual `open place=replace` preserves settings; snapshot/restore preserves them (legacy snapshots default to `lines=off`/`labels=false`/`highlight=true`/`icon=cross`/`magnet=false`/`radius=12`).
- **Vendor and docs.** Fifteenth and sixteenth patches recorded in `VENDOR.md`: `ferrochart-plot` crosshair mode/style/labels/hover-highlight, drawn hit/snap, independent cursor icon/radius, radius-gated hover/magnet, labels-only/date-time/both-Y; `ferrochart-core` icon flag, pointer-down/drag cursor fix, radius-gated Chart magnet, aligned price label; dual SPDX notices. Canonical cursor semantics live in [cursor.ru.md](../cursor.ru.md); `commands.md` holds syntax/keys/defaults and links to it; `status [view=<id>]` read-back is deferred to 3.22.

Check (2026-12-22): implemented `CursorLines`/`CursorIconMode`/`CursorSettings` in `vvv-core` (`cursor.rs`; `mode=`/`CursorMode` removed) and per-view persistence in `ViewContent`, `FocusSnapshot` and `restore_focus_snapshot` (legacy snapshots default; empty views remember settings across `series-remove`/`series-add`; table conversion resets; visual `open place=replace` preserves on graphical views). Active `cursor` command added to the catalog (at least one setting key required; omitted keys preserve; `highlight=` rejected on Chart; only `plot`/`chart` views with series; `view=` never moves focus; message `cursor: lines=<...> labels=<bool> highlight=<bool> icon=<...> magnet=<bool> magnet-radius=<number>`). `PlotView`/`ChartView` map settings to the engine (active = lines or labels; Normal/Magnet/Hidden) and `ChartRenderer` applies per-view settings. Fifteenth and sixteenth narrow vendor patches (`ferrochart-plot` crosshair mode/style/labels/hover-highlight, drawn hit/snap, independent icon/radius, Euclidean point hit, labels-only/date-time/both-Y, radius-gated magnet fallback; `ferrochart-core` independent icon, no pointer-down Crosshair flicker, radius-gated magnet, aligned price label) with dual SPDX headers and `VENDOR.md` entries. Tests run: `cargo test --workspace --quiet` green (1 ignored); core cursor command/catalog/persistence, chart/plot mapping, icon/radius/labels/hover/magnet geometry and renderer settings, and UI repaint/`view=` targeting tests. Docs updated: `docs/cursor.ru.md`, `docs/commands.md`, `docs/commands-model.ru.md`, `docs/terminology.md`, `docs/terminology.ru.md`, `docs/tasks/stage-2.md`, `ROADMAP.md`. `status [view=<id>]` read-back remains deferred to 3.22.

## 2.14 Simple picker for interactive target selection

Goal: lower the entry barrier with a small reusable interactive chooser for files, datasets, series and views that drives the same command/core operations as the command surface; it is not a persistent dataset browser.

Depends on: 2.10, 2.11; benefits from 2.12.

Current baseline after 2.11.3: no picker exists; the command bar with Level-1/Level-2 overlays is in `vvv-ui`; `open` supports only `place=replace`/`view=` until 2.12 adds `place=new`/`split=`; `table dataset=` and `series-add` (2.12) are the target operations; view activation uses `CoreState::activate_view` (no separate `focus` command unless explicitly decided); dataset-only `open` now creates/replaces and focuses a placed `table` view (after the table-view transfer).

- One reusable picker overlay: fuzzy filter, columns, preview where useful, keyboard navigation, Enter for the default action, Esc to cancel; the UI owns no domain state; preview never mutates core focus.
- Categories:
  - file to open, with an explicit placement choice following the 2.11/2.12 rules: `place=replace` (focused view) vs `place=new` (new view/tab, default right / `split=left|right|top|bottom`), or an unambiguous dataset-only result placed as a `table` view;
  - dataset to show in the dataset table (`table dataset=<id>`) and/or add its series to the current/selected view via `series-add` with explicit `view=`/`dataset=`/column selectors, without reopening the file;
  - series to add or show in the current/selected view using `Series id`/name and `view=`/`dataset=`;
  - current view to move focus to, using `View id` coordinates from 2.10 via `CoreState::activate_view` (no separate `focus` command unless explicitly decided);
  - tabs only if they exist.
- Every picker action maps to an existing command/core operation with explicit selectors and introduces no separate business rules; choosing a view or confirming an action that activates focus uses the documented focus transition; cancel changes nothing.
- Out of scope: a persistent dataset/series tree and drag-and-drop (Stage 4, task 4.16).
- Tests: filter/navigation/preview; action equivalence to the command surface; focus/selection updates; cancel leaves state unchanged; large lists stay responsive.

Acceptance: from the GUI, a user can open a file, choose a dataset/series and switch the focused view without typing selectors, and every action has an equivalent command path.

## Milestone 0.1.0

The release gate after tasks 2.1–2.14 (including the research/approval tasks 2.8–2.11, 2.7 parity, 2.12 series/panes/sync, 2.13 cursor settings and 2.14 simple picker) and the release checklist are maintained in [milestone-0.1.0.md](milestone-0.1.0.md). Post-0.1.0 tasks live in [stage-3.md](stage-3.md).
