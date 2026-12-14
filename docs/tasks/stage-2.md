# Stage 2 — atomic tasks

Execution breakdown of Stage 2 in [ROADMAP.md](../../ROADMAP.md), including the 0.1.0 release gate after task 2.7. `ROADMAP.md` is the status source; this file is the working checklist.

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
- Add a profile store (`crates/vvv-core/src/profile_store.rs`): JSON file in a config directory resolved by a tiny hand-rolled helper (`$VVV_CONFIG_DIR` override, else `$XDG_CONFIG_HOME/vvv` or `~/.config/vvv` on Unix, `%APPDATA%\vvv` on Windows; no `dirs` dependency); commands `profile-save <name>`, `profile-list`, `profile-delete <name>` (or a single `profile` subcommand). Profiles are embedded in the session later (Stage 3) for reproducibility; the store is the reusable app-level registry.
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

Goal: render every series in the dataset (minimal multi-mark; presentation polish is 2.5/2.7).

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

### 2.4.2 UI: read-only table panel with search, filter and virtualization

Goal: render `TableData` in a toggleable panel without leaving the chart window.

- Add `crates/vvv-ui/src/table.rs`: pure `TableFilter` logic (row `matches` query across columns, column-visibility state) with unit tests, and a `TablePanel` that draws only the visible window of rows via `egui::ScrollArea::show_rows` and shows "N rows · M matched".
- Add the panel to `app.rs` as a right `SidePanel` toggled by a `table` command, kept out of the chart input path. Store the selected row index in a `TableState` as the seam for later chart linking (no chart wiring in this session).
- Tests: filtering, search, column visibility, large-table smoke (only visible rows are instantiated), row/filter count.

Check (2026-12-08): `table::TableFilter` (case-insensitive search, per-column visibility, cached matched indices keyed on query + `data_generation`) and `TableState` (selected raw row index) with unit tests; `table::show` renders the search box, column-visibility toggles, and virtualized rows via `egui::ScrollArea::show_rows` (the `M / N rows` counter lives in the status bar, shown only while the table is open with data). `CoreState::show_table` plus a `table` command (alias `t`) toggle a right `egui::Panel` (`table numbers=true` adds a row-number gutter); `handle_chart_input` yields to a focused text field so `:` opens the command bar only when the search box is not editing. Render smoke and large-table (100k rows) virtualization smoke plus a core command test; workspace tests and clippy green. Row selection stores the index but is not wired to the chart yet. UI polish pass: header and body share fixed column widths from cached max character counts with one horizontal scroll; row numbers stay frozen in a padded gutter while columns scroll under it; all cells are left-aligned (row numbers right-aligned) and `table pad=<n>` sets the column gap. Arrows and `PageUp`/`PageDown` move the selected row, `Left`/`Right`/`Home`/`End` scroll columns while the table owns the keyboard (`Tab` toggles search/row focus). The search row is Zed-styled on the `window` surface with `egui::Painter`-drawn Lucide icons (no SVG rasteriser), the header hovers with a pointer cursor, and separators span the panel edge-to-edge.

Check (2026-12-09): header clicks hide a column; a floating Lucide eye button at the right edge of the header row (painted over the horizontally scrolling headers, so they pass under it) opens a Zed-styled dropdown listing every column with right-aligned checks plus `Show all`, scrolling for wide tables. Hidden columns disappear from the header and body and their width collapses into the neighbours, so the remaining columns close the gap; `Left`/`Right`/`Home`/`End` snap to visible column starts only, and the search scans only visible cells, re-running the cached matches when visibility changes. Core-owned `TableColumns` (`hide`/`toggle`/`show_all`) backs both the GUI controls and the command; search and filtering are unchanged. The same hidden set is reachable from the command surface through `table hide=<columns>` (exact names or 1-based column numbers; empty `hide=` shows all; a new list replaces the previous set). Tests: header click hides, hidden space collapses (header and body), dropdown lists all columns and toggles a row, `Show all` restores, hidden cells are ignored by search, the eye does not hide the header under it, and `table hide=` accepts names/indices while rejecting unknown columns and bad indices; workspace tests and clippy green.

Check (2026-12-10): the column dropdown now follows the Zed `Change Model` menu instead of stock `egui` checkboxes. Fixed `200 px` content plus `1 px` borders (`202 px` total), content-height list capped at `320 px` with vertical scroll, `6 px` top/bottom padding inside the scroll content, hover plates inset `4 px` from the side edges, ellipsis-truncated names and a right-aligned Lucide check in `focus` colour for visible columns only. A `1 px` `border_subtle` edge-to-edge divider is followed by a `6 px` padded, full-width outlined `Show all` button (`22 px` high). The popup owns a Zed-style `Frame` (`raised` fill, `border_subtle` stroke, `8 px` radius, single-layer shadow approximation), sits flush under the eye's `20 px` hover plate and `8 px` in from the panel's right edge. The eye and clear icons use `text_primary`; the eye turns `warn` while any column is hidden and `focus` while the menu is open, and its hover plate is suppressed while open. Header labels keep `text_primary` and dissolve into the panel colour across `30 px` before the opaque eye strip. Metrics and sources are recorded in `docs/column-menu-reference.ru.md` and the exception in `docs/ui-style.md`. Tests cover fixed width, visible-only checks, no stock checkbox, full-row click, long-name truncation, `Show all`, inner list padding, hover inset and layout stability, and menu render smoke; workspace tests and clippy green.

Check (2026-12-10): table data is inset by two monospace character cells left and right inside the horizontal scroll content, with `6 px` top and bottom inside the vertical row body. The padding scrolls with the content, the clip rect stays the panel's data area, and the last visible column drops its inter-column gap so the right inset is the padding alone. Keyboard navigation to the first and last row scrolls to the content edges, revealing the top and bottom padding; interior rows include the selection band's half-gap so the focus ring is not clipped. Tests cover the first-column and first-row inset, the last-column header width, keyboard edge scrolling, and the focus ring kept clear of the clip edges and header separator; workspace tests and clippy green.

Check (2026-12-10): the column menu now uses `Columns` and `Rows` sections with one shared section header, row and divider layout (`section_header`, `menu_row`, `section_divider`): a muted `10 px` title with equal `8 px` above and below, a `6 px` bottom pad before each divider, and the `Numbers` switch drawn like a column row. Row numbers are on by default (`CoreState` has a manual `Default` with `show_row_numbers = true`), and the row returns `TableAction::ToggleNumbers`, which `app` applies through the new `CoreState::set_row_numbers` setter; `table numbers=false` still turns the gutter off. The eye colour is unchanged because it still derives only from `TableColumns` visibility. Tests cover the section labels, the row click, the check following the flag, the shared vertical rhythm and bottom pads, the eye staying `warn` with a hidden column in both gutter states, and the on-by-default core state; workspace tests and clippy green.

Acceptance (whole 2.4): a user can inspect and filter the parsed data without leaving the chart window.

## 2.5 Chart type and presentation

Depends on: 2.3.

Sessions run one-per-context-window by a small model, own a disjoint file set, and leave `CARGO_INCREMENTAL=0 cargo test --workspace` green. 2.5.1 (core presentation model) and 2.5.3 (vendored axis-line patch) are independent and can run in parallel; 2.5.2 depends on 2.5.1, and 2.5.4 (command surface) depends on 2.5.1 and 2.5.2 (plus 2.5.3 for axis-line options). 2.5.5 (histogram mark) is superseded: the mark was removed, and derived counts/distribution are planned after 0.1.0 (see [Derived counts and distribution view](#derived-counts-and-distribution-view-post-0100)). The chart settings GUI panel is not part of 0.1.0; it moves to 2.19 (after 0.1.0).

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

Check (2026-12-11): `chart` (alias `c`) is in `CATALOG` and §3, with no positionals and separate chart/series scopes. `ChartStyle` and each series' `Presentation` live in `CoreState`/`NamedSeries`; `set_chart_style` and `set_series_presentation` bump `presentation_revision` (a successful `open` does too). The vendor patch makes `line_visible` independent of `visible`, so `axis=false` + `axis-line=true` draws a line without labels. `PlotView::set_data_styled` and `ChartRenderer::prepare_plot` compare `(data_revision, presentation_revision)`, re-applying axis and mark options once; a presentation-only change does not rebuild `MarkData`, and a mark-kind switch replaces the mark at the same index. `update_chart` passes both revisions and `ChartStyle`, so grid and mark commands repaint without reloading the dataset. The `SERIES_PALETTE[0]` color sentinel is gone (`None` means palette by index). Command tests cover tri-state keys, addressing, omitted `series=`, atomic validation, log conflicts, the alias and help; chart tests cover axis flags, auto grids, color fallback and revisioning; UI tests cover grid and mark repaints. `chart axes=<all|x|left|right|y>` scopes the chart-level keys per axis: `ChartStyle` now holds one `AxisStyle` per side (`x`, `left`, `right`), `axis`/`axis-line` target the selected axes while `grid` maps any Y selector to the shared horizontal grid, and `axes=` requires at least one chart-level key with `top`/`bottom` rejected until multi-X (§2.15). Comma-separated `axes=` and `series=` lists apply one key set to each listed target, rejecting unknown or empty items before mutation. Workspace tests, clippy and fmt green.

### 2.5.5 Histogram mark (superseded)

**Superseded (2026-12-12):** the `histogram` mark was removed from the core, chart and command layers (including `Presentation.bins`, the `bins=` key and `vvv-chart::derived`). It is not part of 0.1.0. Derived counts and the distribution view are re-planned after 0.1.0 — see [Derived counts and distribution view](#derived-counts-and-distribution-view-post-0100) and [ROADMAP.md](../../ROADMAP.md). The task text and checks below are kept as history only.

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

- Use `ferrochart-core::Chart` with `SeriesKind::Candlestick` and `SeriesKind::Volume`; horizontal axis is the time-indexed discrete market axis.
- Map parsed OHLCV columns into `OhlcColumns`; keep gaps compressed by the engine's time scale.
- Reuse the same `vvv-core` dataset/session model as line charts; no separate candlestick dataset type in the UI.
- Tests: OHLC validation (low/high bounds, ascending time), render frame non-empty, volume series attached to the candle series.

Check (2026-12-12): `open ohlc=<four cols> volume=<col>` parses OHLCV into `OhlcBars`, validating low/high bounds and ascending time under `on-error` (`abort`/`ignore`), and saved profiles round-trip the OHLC mapping. `ChartView` draws candles and the attached volume through `ferrochart-core::Chart` (no first-party glyph) with one `Chart` per `ChartRenderer`, created once and updated only on a dataset change. `ChartRenderer` switches Plot/Chart on `Dataset::has_bars`; X navigation and read-back work, Y is auto, while `chart`, value-axis `range`/`zoom`/`pan`/`range-mode` and annotations are rejected with descriptive errors. A narrow vendor patch makes `WgpuRenderer::invalidate_cache` handle engine switches. New core/parser/commands/chart/UI/CLI tests; `check`, `test`, `clippy` and `fmt` green. The OHLC command guards are lifted by 2.7.1.

Acceptance: a CSV with OHLC columns renders candles and volume without first-party glyph code.

## 2.7 Chart/Plot parity, multiple series, panels and axes

Depends on: 2.2, 2.3, 2.5, 2.6.

The user should not be able to tell which engine draws the view. 2.7.1 closes the UX gap for OHLC; 2.7.2 covers multiple series, panes, axes and synchronized views. Both are part of 0.1.0. `Plot` already supports left/right value axes through `chart ... y-axis=`; a per-axis linear transform (`y-scale=k*y+b`) is a later follow-up, not part of 2.7.

### 2.7.1 Chart/Plot parity on OHLC

Goal: every interaction and command that works for a line view has an explicit, equivalent behavior on the OHLC view, or a documented limitation; no accepted-but-ignored command.

- Annotations: render the core `Annotation` model on the `Chart` with a first-party `LayerPlugin` overlay in logical coordinates, not vendor drawings. Keep `vline`/`hline`/`zone` + `label` visuals aligned with `Plot`; remove the OHLC guards in `command_vline`/`hline`/`zone` and the early return in `ChartRenderer::apply_annotations`. Core remains the single source of truth; the overlay does not participate in the engine's drawing undo/selection.
- Presentation: apply `Presentation` to the Chart (`color`, `down_color`, `line_width`, `line_style`, where meaningful for candles) and `ChartStyle` to `Appearance` (`price_axis`, `time_axis`, `grid`). `chart` must no longer reject every key on OHLC. Decide the two vendor gaps explicitly: series `visible` (`SeriesOptions` has no field; remove/re-add or a narrow vendor field) and independent `axis-line` (Chart has no equivalent; narrow patch or a documented limitation).
- Value axes: apply and read back the supported price scale through `Chart::price_scale`; `range`/`zoom`/`pan`/`range-mode` stop being rejected on the right axis. The vendor exposes only the right scale; a left value axis on OHLC is either vendor work or a documented 0.1.0 limitation.
- Cursor: the pre-release crosshair task defines `off`/`follow`/`snap`; both engines must honor it (Chart has `CrosshairMode`, Plot needs the narrow patch).
- Tests: the annotation overlay draws and survives pan/zoom/prepend; command parity; presentation changes repaint without reloading data; Y read-back; no command is accepted but ignored.
- Acceptance: on OHLC, the same annotation, presentation, cursor and value-axis controls work as on Plot, or the limitation is explicit in `docs/commands.md` and the release notes.

Check (2026-12-13): core `Annotation`s render on the OHLC main pane through a first-party `LayerPlugin` overlay in logical coordinates; `vline`/`hline`/`zone` are accepted and survive pan/zoom/prepend. `ChartView` applies `Presentation` (`color`, `visible`) and `ChartStyle` (`price_axis`, `time_axis`, `grid`) on a separate presentation revision without rebuilding the OHLC columns. `chart` supports `axis`/`axis-line`/`grid`/`mark`/`color`/`fill-alpha`/`base`/`visible`; `line-width`, `line-style`, `step`, `log`, `stack`, `band` and the other inapplicable keys return a specific `not applicable to OHLC` error. The right price scale is applied and read back, so `range`/`zoom`/`pan`/`range-mode` and `save`/`status` stay consistent; the left axis and `fit axes=left` are documented 0.1.0 limitations. Cursor modes remain the separate pre-release crosshair task. New core/chart/render tests; the UI passes `presentation_revision` and `ChartStyle` to the OHLC view. `check`, `test`, `clippy` and `fmt` green.

Follow-up refinements (2026-12-13): `chart color=` takes an optional down color (`#up,#down`); volume bars follow the candle up/down hues at the theme's translucent volume alpha. `chart mark=` covers `candles` (the OHLC default) and the close-projection `line`/`area`/`scatter`/`bars`. Timestamp X commands (`range`, `vline`, `zone`, and `pan` durations) accept ISO-8601 and `status` prints X as UTC ISO-8601. `axis-line` is controllable on the Chart through `Appearance::price_axis_line`/`time_axis_line`. Annotation label plates now use the Plot's `axis_padding/2` geometry and touch the plot edge; a narrow zone centres its label. Plot takes the Chart's outer margins (no top/left gutter when the axes are hidden) and a double-click on a Plot axis fits only that axis.

Latest pass (2026-12-13): `color=#up` and `color=,#down` change only the named side, while only a fully empty `color=` resets both; `pan` accepts composite durations (`1d5h32m`) and a duration on a numeric axis reports `expected a number`. OHLC gains `fill-alpha` (candle body/wick and close fills), `base` (area/histogram baseline), `mark=ohlc-bars`, and native `Baseline`/`Histogram`/`Points`/`Line` close rendering; area fills to `base` instead of the pane bottom, the default area opacity is `0.25` with the up color above the base and the down color below it, and volume stays visible across mark switches (with `chart volume=false` to hide it). Chart and Plot both hide axis lines under `auto` and share the air policy: auto ranges leave 10% vertical and 3% horizontal room, while an explicit `range`/`pan`/`zoom` shows exactly the requested bounds. Scatter size is its own `marker-size` key (`line-width` no longer sizes dots). Chart double-click now fits the plot, the time axis or the price axis as appropriate and uses the same 3% horizontal air as `fit`; `Shift`+wheel / `Shift`+drag pans a value axis on both engines, while `Shift`+drag on the X axis pans time.

### 2.7.2 Multiple series, panes, axes and synchronized views

Goal: more than one series/panel/view, with the two kinds of "panels" kept distinct.

- Multiple marks on one `Plot` with independent left/right axes; per-series visibility through the command surface from 2.5.4 (no GUI legend in 0.1.0; the legend is 2.20).
- Chart-internal panes (volume, indicators): `Chart::add_pane` + `add_series`; one shared time scale, no `SyncGroup` inside one `Chart`; pane heights and per-pane price scales.
- Separate synchronized views: several `Plot` instances via `PlotEvent::ViewChanged`, or several `Chart` instances via `SyncGroup`. Define which axis drives the sync and what happens with different ranges; avoid feedback loops.
- `y-axis=left|right` already covers the current multi-axis need. A per-axis `y-scale=k*y+b` transform is a later follow-up, not part of 2.7.
- Tests: two synchronized views stay aligned after pan/zoom; independent Y scales; no feedback loop; the volume pane shares X but has its own price scale; multiple marks on one Plot.
- Enables the post-0.1.0 derived `counts` overlay to share a plot and its left/right Y axes (see [Derived counts and distribution view](#derived-counts-and-distribution-view-post-0100)).

Acceptance: chart-internal panes share X without sync plumbing, and at least two synchronized views of the same dataset pan/zoom together without drift. 2.7.1 acceptance also applies.

## Cursor/crosshair mode (pre-release)

- Make the snapping crosshair opt-in: off by default; add a per-chart cursor mode (off / follow-pointer / snap-to-nearest).
- Expose the cursor mode through the unified command surface (e.g. `cursor mode=off|follow|snap`), reusing the chart-level command style established in 2.5.4; default `off`, state lives in core so it persists with the session. No GUI-only setting and no second grammar.
- Reuse the vendor crosshair toggle/style where it suffices; otherwise add a narrow `ferrochart-plot` patch.
- Note: `PlotView` currently sets `crosshair: true` (a boolean) on the generic `Plot`; the vendor `ferrochart-core::Chart` has a richer `CrosshairStyle { vertical, horizontal, labels, dot }` + `CrosshairMode`, but `Plot` has only the boolean, so off/follow/snap likely needs a narrow `ferrochart-plot` patch. Cursor mode shares the same chart-level command style as 2.5.4; implementing it is not part of 2.5.4.
- Hit-testing and snapping must follow the **drawn** position, not the raw series values: stacked bars/areas report the running-sum layer the pointer is on (and which series that layer belongs to), and `base`/future `y_scale` offsets shift the snap target accordingly. The vendor currently reports the raw value for stacked bars, so fix this in the chart layer or with a narrow hit-test patch before wiring cursor snapping.
- Tests: default off, each mode renders, the choice persists.

Acceptance: the crosshair does not appear unless the user enables it; the snapping mode is an explicit choice, settable by command and defaulting to off.

## Milestone 0.1.0 — first public release

Cut the first public release after 2.7.1 and 2.7.2 (plus the crosshair mode), before the remaining Stage 2 tasks. This is a release gate, not a feature task: it does not add scope beyond 2.1–2.7 and the crosshair mode.

**In 0.1.0**

- 2.1–2.7: binjr research decisions, reusable CSV parsing profiles, explicit X/Y series mapping, a read-only data table, chart types and presentation (configured via commands), candlesticks with volume, Chart/Plot parity for OHLC, and multiple series/panels/Y axes.
- Stage 1 capabilities: headless CLI and GUI, pan/zoom/hit-testing/keyboard navigation, typed logical annotations, and session save/restore.

**Not in 0.1.0** (post-release): data composition (2.8), columnar cache (2.9), screenshot-overlay (2.10), image export (2.11), the Stage 2 test/documentation sweep (2.12), command-bar/status polish (2.13), the theme system (2.14), the chart settings GUI panel (2.19), the chart legend (2.20), and UI panels/tabs (Stage 3 session model).

**Release checklist**

- [ ] Scope: 2.1–2.7 acceptance criteria pass, including 2.7.1 parity and 2.7.2 series/panes/sync; no release-blocking bugs remain.
- [ ] End-to-end smoke: open a profile-based CSV, remap columns, switch presentation, render candles + volume, annotate on both line and OHLC views, open multiple series/panes, then save and restore a session; repeat the supported paths through the headless CLI.
- [ ] Version/tag: workspace version `0.1.0` (already set), `vvv --version` reports it, `Cargo.lock` is committed, and an annotated `v0.1.0` tag is created on `main`.
- [ ] Release notes: user-facing summary, known limitations (including any deferred Chart capability such as a left value axis or independent `axis-line`) and compatibility notes; add `CHANGELOG.md` or use the GitHub release notes for 0.1.0.
- [ ] Docs: update `README.md`, `docs/spec.md`, `docs/architecture.md` and `docs/commands.md`; keep `ROADMAP.md` and this file in sync.
- [ ] CI (currently absent): add a GitHub Actions workflow on Linux with `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` and a release build; cache Cargo; keep GPU tests on the CPU fallback where no adapter is available.
- [ ] Binary packaging: build `vvv-app`, attach archives (`.tar.gz` on Linux/macOS, `.zip` on Windows) with SHA-256 checksums to the GitHub Release.
- [ ] Organization: create the `0.1.0` milestone and issue labels, decide the release owner, and release from `main`; a `CONTRIBUTING.md` and issue templates are optional for 0.1.0.

**Open questions**

- Target platform matrix: propose Linux x86_64 and Windows x86_64 as tier 1, macOS arm64/x86_64 as tier 2 or source-build only; decide before the first artifact build.
- Code signing/notarization: Windows Authenticode and macOS notarization need accounts and cost; 0.1.0 can ship unsigned if that is acceptable.
- Distribution: GitHub Releases only; crates.io publication stays deferred until the first-party crates have metadata and a stable API.
- Release cadence and support: 0.x may change session/command formats; state the compatibility policy in the release notes.
- MSRV: advertise Rust 1.95 or keep the current workspace requirement as build-from-source guidance.
- CI depth: whether tag builds alone produce artifacts or every `main` push also runs the release profile.

## 2.8 Data composition

Depends on: 2.2, 2.3.

- Concatenate series from several files (for example adjacent market-data days) with explicit source provenance and ordering.
- Research note: binjr's closest analog is multi-file source binding (`TextFilesBinding`/`LogFilesBinding`, plus RRD/JRDS adapters reading directories) — not `ParsingFailureMode.CONCAT`, which is line-level log folding. Study that when scoping this task.
- Keep the duplicate-X policy (keep first/last/reject) as a recorded follow-up decision; it must not block basic concatenation.
- Keep the original files unchanged; the composed series is a view/session artifact.
- Tests: adjacent files, unsorted input, missing rows; overlap handling can be a follow-up test once the duplicate policy is chosen.

Acceptance: several files can be plotted as one logical series with a documented duplicate policy.

## 2.9 Columnar working cache

Depends on: 2.2.

- Choose the format (Parquet, Arrow IPC, or a compact SoA) based on measured load/parse time and memory.
- Cache parsed columns and metadata (axis kind, time range, row count); invalidate on source mtime/size change.
- Read only needed columns where the format allows it; keep the initial implementation "series in RAM + LOD".
- Tests: cache round trip, invalidation, corrupted cache fallback, parity with CSV parsing.

Acceptance: reopening a large CSV uses the cache and produces the same series/axis metadata as a direct parse.

## 2.10 Screenshot overlay

Depends on: 2.3, 2.5.

- Add an image underlay with calibration: place two reference points on the image and map them to two logical axis points; scale/rotate as needed (rotation optional if calibration is axis-aligned).
- Anchor in logical coordinates; survive pan/zoom/resize. The engine has no image draw command, so implement the layer in `vvv-chart` or compose it in `egui`; use `Plot::value_to_px`/`px_to_value`.
- Keep opacity and visibility controls; persist the image reference and calibration in the session.
- Tests: calibration math, anchor stability across viewport changes, missing image file handling.

Acceptance: an external chart screenshot can be aligned to a numerical series and restored with the session.

## 2.11 Image export

Depends on: 2.3.

- Add `screenshot <path> [target=chart|window]` to the unified command surface; default to `chart`.
- `chart` captures the active chart area only (offscreen render, independent of tabs/panels); `window` captures the composed egui viewport later.
- Core produces a capture request; `vvv-app`/`vvv-ui` execute it. CLI and GUI share the request, no separate business logic.
- Use a real PNG encoder; do not copy the uncompressed writer from the upstream example.
- Tests: chart-only PNG dimensions/content, headless CLI export, window-capture request path, missing path errors.

Acceptance: a chart image can be exported from the CLI and the GUI with the same command.

## 2.12 Stage 2 test and documentation pass

- Integration fixtures for each parsing profile and OHLC file.
- Render smoke tests for candles, volume, overlay, table and multi-view.
- Update `docs/spec.md`, `docs/architecture.md`, and `docs/commands.md` for any new commands (`open` profile options, overlay commands, panel commands, `screenshot`).
- Update this file and `ROADMAP.md` statuses together.

Acceptance: the Stage 2 acceptance scenarios are executable from the CLI and the in-GUI prompt.

## 2.13 Command bar and status polish

Depends on: the Stage 1 command bar and status bar.

- **Fuzzy-match character highlight in Level-1.** Extend `filter_candidates`/`rank` to return matched character ranges (prefix, alias prefix, substring) and paint only those characters in an accent while the user types, Zed/Helix(boo-berry) style. Keep the row selection plate a separate state: `Tab` navigation clears the character highlight, and the first text edit restores it. Do not rely on color alone; the command name must stay readable without the highlight.
- **Status line and `Ctrl+C` contract.** Define what belongs to the status bar (dataset identity, base statistics, transient outcome/error, what is deliberately excluded) and how it is displayed (single line, truncation, error color, compact numbers). Make copy predictable: one target, no competing label/text-selection copy; decide whether `Ctrl+C` copies the visible line or the full context and document the rule. Add a clipboard test and update `docs/command-bar-ui.md`.
- **`help` result widget.** Render `Payload::Help` in a dedicated scrollable panel or overlay (category sections with aligned command/description columns) instead of squeezing it into the status line; `?` and `:help` open it, `Esc` closes it, and the CLI text message stays the fallback format. Reuse the same `HelpReport` payload; no separate help data in `vvv-ui`.
- **Command/status baseline.** Verify that the `24 px` command line and the `12 px` status line share a baseline and do not visibly jump when switching modes; tune the status line box if needed without changing the command font size.
- **Argument hints after a space.** Once the command verb is complete and a space is typed, switch Level-1 from command names to command-specific argument, option and value hints. For `open`/`save`, offer filesystem paths and directory contents; for options, offer option names/values. Use the Helix completion menu as a UX reference, but keep one completion model in `vvv-core` (catalog metadata plus a path source) so CLI, GUI and MCP stay identical. Level-1 stays full width and keeps the same row metrics; the command list remains reachable by deleting back to the verb.

Acceptance: fuzzy matches are visible without losing readability, the status/copy behavior is documented and tested, and after `command ` the popup offers the command's arguments or paths instead of unrelated command names.

## 2.14 Theme system

- Add a light theme from the same role map as the current dark theme.
- Support font selection (Lilex default, JetBrains Mono option) and user-editable themes.
- Keep one palette/typography source shared by the shell and the chart.

Acceptance: switching theme updates the shell and chart from one source; no hard-coded colours live outside the theme definitions.

## 2.15 Per-series X columns

Depends on: 2.3.

- Assign different X columns to different Y series within one table (continuous-numeric / continuous-datetime / `xy`); keep the shared-X fast path for the common case.
- Follow-up (post-0.1.0): a derived `counts` overlay may target a non-default X column once this lands; several counts layers on one plot are allowed only when their `AxisKind` is compatible. See [Derived counts and distribution view](#derived-counts-and-distribution-view-post-0100); depends on counts v1 (shared X) and this task.
- Vendor prerequisite for per-axis X selectors: `ferrochart_plot::AxisId` currently exposes only `X`, `Left` and `Right`, with one horizontal axis. If distinct X columns need visible top/bottom axes, first extend the vendored `Plot` with a second horizontal axis (new `AxisId`, layout, hit-testing, grid/axis options); then extend `chart axes=` with `top`/`bottom` (decide what is meant by `x`: whether it remains the primary horizontal axis, or if it refers to both the bottom and top axes—by analogy with `y`) and map each series' X to its axis. Do not emulate extra X axes on a time axis.
- Tests: two Y series reading X from different columns; mixed numeric/datetime X.

Acceptance: within one CSV, series can use distinct X columns on continuous/`xy` axes.

## 2.16 Viewport/axis range clamp

Depends on: 2.5.

- Optional per-axis limits (default: data min/max ± padding) that keep pan/zoom inside the range; independent X and Y.
- The vendor has `AxisRange::{Auto,Fixed}` and `locked`, but no interactive clamp — implement first-party (clamp the view after input).
- Tests: pan/zoom cannot leave the range; padding respected; per-axis independence.

Acceptance: the viewport stays within configured bounds while pan/zoom stays free inside them.

## 2.17 `columns` introspection command

- `columns [path]` prints a CSV's column count and names, honoring the profile/delimiter; unknown/missing path errors cleanly.
- Note: reuse the existing header/`collect_records` (and delimiter sniffing) logic from `csv.rs` rather than re-implementing.
- Tests: header and headerless files, custom delimiter, count + names output.

Acceptance: a user can list columns to author a profile's `x`/`y` without loading the full dataset.

## 2.18 Semantic X validation

Depends on: 2.3.

- Detect duplicate categorical keys and report them (decide: warn-and-dedupe vs reject); datetime/epoch already rejects non-finite — keep it, no silent coercion.
- Tests: duplicate category keys detected; non-finite epoch/datetime rejected.

Acceptance: semantically invalid X is surfaced to the user, not silently coerced.

## 2.19 Chart settings panel (GUI)

Depends on: 2.5.4 command surface; benefits from 2.7 (multi-view) and optionally 2.14 (theme).

- Goal: an `egui` panel that **only** drives the existing commands/core API (toggles and fields map to the same `key=value` operations), for axis/grid and per-series presentation.
- Prerequisite on the same track: per-series border width/style for bars and dot marks. Add a narrow `ferrochart-plot` patch (`MarkOptions` border fields → `IconInst` for points, a drawn outline for bars). Fill opacity stays a single `fill-alpha` across area/bars/scatter, and the border color derives from the series color (an independent border color is optional and deferred). Surface the new keys through 2.5.4 and the panel.
- Do not add parallel business logic in the widget: it reads state from core and writes through the command/core path used by 2.5.4.
- Tests: every control has a command equivalent; the panel can be absent while headless/scripts still configure the chart.

Acceptance: every panel control has a command equivalent, and the chart is fully configurable without the panel.

## 2.20 Chart legend and series visibility (GUI)

Depends on: 2.7 (multi-series) and 2.5.4 (command surface); benefits from 2.14 (theme).

- Add a chart-native legend (series name plus color sample) and per-series visibility controls; both read `Presentation` from core and write through the same command/core path as 2.5.4, with no parallel state.
- The legend is chart chrome (rendered near the plot), not an egui settings panel; keep it optional and collapsible. This restores the `docs/ui-style.md` rule that a legend is required beyond four series; 0.1.0 ships command-driven visibility without it.
- Tests: the legend lists visible series with resolved colors; toggling visibility updates the chart and is reproducible through the command; hidden series disappear from both legend and plot.

Acceptance: series can be identified and toggled from the chart, and every legend/visibility action has a command equivalent.

## 2.21 FerroChart core/plot convergence study

Depends on: 0.1.0.

- Compare the then-current upstream `ferrochart-core` and `ferrochart-plot` with our snapshot (`0.6.0`, commit in `VENDOR.md`) **before** our patches: how far upstream has moved, which of our patches still apply, and which are now upstream.
- Inventory duplicated concepts (axes/scales, input/gestures, rules/labels, theme/frame, hit-testing, layout/padding, annotation rendering) and OHLC-unique concepts (time-indexed X, panes, candles/volume, drawings/indicators).
- Estimate (a) a unified fork with shared primitives and thin `Plot`/`Chart` frontends, (b) keeping the split slice plus the `vvv-chart` adapter, (c) the upstream contribution path. Record the migration/port effort for our patch set.
- Output: an English decision note under `docs/`, with `VENDOR.md` and the ROADMAP updated. No code changes until the decision is accepted.

Acceptance: the document compares the raw upstream `core`/`plot` with our pre-patch slice, quantifies duplication and patch-port cost, and recommends one path with a rationale.

## 2.22 Multiple price series on one OHLC view

Depends on: 0.1.0 (2.7.2), 2.3, 2.6; benefits from 2.20.

- Core: allow one table to produce several OHLC-backed `NamedSeries` (each with its own `bars` and optional volume) instead of exactly one. Keep the single dataset/session model and the dataset-wide `has_bars` decision; per-series presentation and `series=` targeting already exist.
- Chart: add one candlestick/OHLC-bar series per price group to the main market pane on the shared time axis and the single right price scale. The vendor merges per-series timestamps into one union axis and reports `TimeAxisMerged` when a series inserts slots between existing bars, so define the supported gap/misalignment policy and surface the warning rather than hiding it.
- Presentation: per-series `color`/`down_color`/`visible` through the existing `chart series=` surface; the volume source is explicit (one volume column per price series or one chosen series) and follows the 2.7.2 pane placement. Price series must not become chart panes: panes stay for volume/indicators, and a different dataset stays a separate view.
- Command grammar: `ohlc=` currently takes exactly one group. Decide and document the declaration before coding (a documented group list inside one value, or a companion `series-add` command); never use `;` inside a value, and validate every group before mutating state.
- Tests: two OHLC series render in the main pane with one time axis and one right scale; independent colors/visibility; volume source selection; differing timestamps follow the documented union/gap policy and warning; invalid groups reject before mutation; `status` lists both series.

Acceptance: one OHLC view displays at least two independent price series on one shared time axis and one right price scale, with a documented volume-source and timestamp policy.

## 2.23 Percentage and indexed price scale on OHLC

Depends on: 0.1.0 (2.7.1); 2.22 for the multi-series comparison use case.

- The vendored `PriceScaleMode` already has `Percentage` and `IndexedTo100`: every series on the scale normalizes to its own first visible value, so series at different price levels compare directly; switching into or out of a relative mode re-enables auto-scale.
- Core: add a pane-level mode for the market chart (for example `chart price-scale=normal|percent|indexed`), stored with the chart view state and read back by `status`. Define the interaction with the existing per-series `log` key on OHLC: one pane scale cannot be linear, log and relative at once, so either reject conflicting keys or let `price-scale` own the mode and keep `log` as its OHLC synonym.
- Chart: apply the vendor scale mode on the right price scale without rebuilding the OHLC columns; manual `range`/`zoom`/`pan` read back in the relative units; annotations keep raw price coordinates while the axis labels show percent/index, with the rule documented.
- Tests: percent and indexed modes repaint without a data reload; two series at different price levels normalize independently from their first visible values; switching modes re-enables auto-scale; `range`/`zoom`/`pan`/`status` agree in relative units; conflicting `log`/`price-scale` keys reject before mutation.
- Vendor-native: no patch expected; confirm against the vendored `price_scale.rs` before implementing.

Acceptance: the OHLC right price axis switches between absolute, percent and indexed modes through one command, compares series from different price levels, and the state is visible in `status`.

## Derived counts and distribution view (post-0.1.0)

Plan only: no counts or histogram view is implemented now. `mark=histogram` was removed on 2026-12-12 and is not promised for 0.1.0. This plan replaces the old 2.5.5 series mark.

**Contract**

- **A. Overlay counts:** `counts [series=<ref[,ref...]>] [x=<col>] [bins=<n>] [band=<0..=1>] [y-axis=<left|right>] [color=] [visible=<bool>]` draws derived bars over one X source without changing any series `mark`. Derived layers live outside `Dataset.series` (not in the data table and not targeted by `chart series=`).
  - `series=` bins the X of the selected sources; layers are deduplicated by `(source_x, bins[, band])` (same bins reuse one layer, different bins stay distinct). `x=<col>` targets an explicit X column once 2.15 lands. Without a selector it is allowed only when exactly one X source is visible; otherwise it errors and lists the sources.
  - `bins` is the equal-interval count (default 20), `band` defaults to 1.0 so bins touch. `counts visible=false` removes all layers; `counts series=… visible=false` hides one.
  - Counts may share a value axis with series: default to the left axis when it is free (so the main right axis does not rescale), otherwise the source series' axis; `y-axis=` overrides. `fit`/auto-range include the counts on their axis.
- **B. Distribution view:** `histogram <column> [bins=<n>]` opens a separate view where X is the column's values and Y is the counts; the source XY view and its series are untouched. The actionable task lives in the ROADMAP Stage 3 list (after Panels and tabs UI).

**Stages**

1. **Now (done 2026-12-12):** `mark=histogram`, the `bins=` key, `Presentation.bins` and `vvv-chart::derived` are removed; no histogram feature is promised in 0.1.0.
2. **After 0.1.0 — counts v1 on shared X.** Add the `counts` command, a derived bars layer over the shared X source, per-layer visibility, and the `(source_x, bins[, band])` dedupe. Depends on: the 0.1.0 release, 2.5.4 (command surface) and 2.7 (multi-series axes). Resolved sequencing: the 0.1.0 gate stays 2.7 + cursor, so counts starts after the release, not before the cursor.
3. **With/after 2.15 — counts per X source.** Allow several counts layers for different X columns on one plot only when their `AxisKind` is compatible and the columns are deliberately overlaid on one domain; mixing timestamp and numeric X stays rejected. Depends on: counts v1 and 2.15.
4. **After Stage 3 (Panels and tabs UI) — distribution view.** `histogram <column> [bins=<n>]` as a separate view (X = values, Y = counts) without touching the source XY view; tracked in the ROADMAP Stage 3 list. Depends on: Stage 3 panels/tabs/views and the counts binning.

The Stage 3 "Histogram binning strategies" task applies to these derived layers, not to a series mark.

**Tests (when implemented):** one layer per distinct X source; dedupe by `(source_x, bins[, band])` (different `bins` stay distinct); per-layer visibility; the left-if-free Y default and `y-axis=` override; `fit` includes the counts; derived layers are absent from the data table and from `chart series=`; invalid selectors/values reject before mutation.
