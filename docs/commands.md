<!--
SPDX-FileCopyrightText: 2026 Paul Bunch
SPDX-License-Identifier: Apache-2.0
-->

# vvv — Command Surface Specification

Unified text command grammar, Stage 1 command catalog, and interactive completion/hint behavior shared across the terminal CLI (`vvv-app`), the in-GUI command prompt (`vvv-ui`), and future MCP tools.

## 1. Execution Model

All user and programmatic operations go through a single command engine in `vvv-core`:

```text
Terminal CLI (args / stdin, headless) ──┐
In-GUI Prompt (`:`) ────────────────────┼──→ vvv_core::command::parse & execute ──→ CommandOutcome
MCP Adapter (Stage 4) ──────────────────┘
```

- **Single source of truth:** `vvv-core` owns the command AST, parser, metadata registry (names, aliases, signatures, descriptions), and execution against `CoreState`. Neither `vvv-app` nor `vvv-ui` implements separate business logic.
- **Structured registry for UI & CLI:** `vvv-core` exposes a static/queryable catalog of `CommandSpec` entries (`name`, `aliases`, `syntax`, `summary`, `category`). `vvv-ui` uses this catalog to render live completion popups, and `vvv-app` uses it to render `help` output.
- **Structured outcomes:** executing a command returns `Result<CommandOutput, CommandError>` containing:
  - human-readable status message (shown in the UI status line or printed to `stdout`),
  - optional structured payload (e.g., `status` / `help` data),
  - state-change hints (e.g., viewport dirty, annotations dirty, quit requested).
- **Script / batch execution:** `vvv-core` supports executing multi-line text (`execute_script`), skipping blank lines and lines starting with `#`. Feeding a command script (`.vvv`, one command per line) or pipe into `vvv` via `stdin` runs the exact same commands deterministically. A `--stdin` input is a command script, not a saved session; sessions are loaded with `load-session`.

## 2. Syntax & Lexical Rules

1. **Line-oriented grammar:**
   ```text
   <command> [positional_arg ...] [key=value ...]
   ```
2. **Case sensitivity:** command names, aliases, and option keys are ASCII case-insensitive (`OPEN` and `open` are equivalent; canonical names are lowercase). File paths and string labels preserve case.
3. **Quoting:** arguments containing whitespace may be wrapped in double quotes (`open "data/my series.csv"` or `vline 1700000000 label="Entry zone"`).
4. **Comments & whitespace:** leading/trailing whitespace is trimmed; empty lines and `# ...` comments are ignored.
5. **Logical coordinates:** all axis ranges, pan deltas, and annotation positions use **domain coordinates** (numeric X/Y values or ISO-8601 / Unix timestamps), never screen pixels.
6. **Errors:** parse and validation errors never panic; they return a descriptive `CommandError` with the expected syntax.

### Command design principles

**Canon.** A command line is `command [positional ...] [key=value ...]`.

- Named options are only `key=value`: no `-o`, no `--option`, no space-separated `key value`.
- The terminal CLI, in-GUI prompt (`:`), scripts, session files and MCP share this one grammar; there is no surface-specific syntax.
- Faster input comes from completion and option hints ([ROADMAP](../ROADMAP.md), Stage 2, task 2.13), never from alternative grammar.

**Positionals are a deliberate exception** for:

- file paths: `open <path>`, `save [path]`, `load-session <path>`;
- domain coordinates and numeric operands: `range <x_min> <x_max>`, `zoom <factor>`, `pan <dx> [dy]`, `vline <x>`, `hline <y>`, `zone <x1> <x2>`;
- a single name or identifier: `profile-save <name>`, `help [command]`.

**Positionals are not allowed** for flags and behaviour settings (`numbers`, `pad`, `label`, `delimiter`, `on-error`, ...): those are always `key=value`. Do not introduce subcommand-style options (`table numbers`) when `key=value` covers them.

**Booleans and lists.** Booleans accept `true`/`false` plus the synonyms `open` already uses (`1`/`0`, `yes`/`no`); lists such as column names stay comma-separated inside one value (`y=open,high,low`).

**Anti-patterns.** `-l`/`--label`/positional labels for annotations; mixing flag and `key=value` styles in one command; different grammar for GUI and headless.

**Annotation labels.** `label=<text>` (e.g. `vline 42 label=Breakout`, `vline 42 label="Entry zone"`) is the one canonical way to set annotation text, shared by the CLI, the in-GUI command bar, scripts, sessions and MCP. A positional label, space-separated `label text`, and short aliases such as `-l`/`--label` are intentionally **not** accepted on Stage 1: they would make `key=value` lines ambiguous and create debt for scripts and session files. Typing options is accelerated in the GUI by argument/option hints after a space ([ROADMAP](../ROADMAP.md), Stage 2, task 2.13), not by alternative grammar.

### Column references

Several options take a column: `open` uses this rule for `x`, `y`, `exclude`, and `datetime-column`, and `table hide=` uses it for every item. One rule applies everywhere:

- An exact column name that matches exactly one column wins. A name shared by two or more columns is ambiguous and rejected; use the column number instead.
- Otherwise a whole number is a **1-based** column number (`1` is the first column).
- `#` has no special meaning, so a column literally named `#1` is selected by `hide=#1`.

Numeric references are 1-based in every command. This replaces the earlier 0-based `open x=<n>` / `y=<n>` behaviour and the temporary `table hide=#n` form.

### Chart & series presentation (design note for 2.5.4)

Status: implemented end to end. `chart` (alias `c`) is in `CATALOG` (19 entries) under the **Chart & Series** category, §3 below is synced with it, and the chart renderer applies `ChartStyle` plus each series' `Presentation` through the presentation revision. The egui settings panel remains out of scope.

**Objects.** Presentation has two scopes, served by one command:

- **chart** (view-level): axis ticks/labels, axis line and grid, applied to every axis of the focused chart;
- **series** (data-level): mark, color, width, dash, Y axis, log, stack and visibility of one loaded series.

**Verb.** One idempotent verb keeps the catalog small and avoids the awkward `series series=close` form:

```text
chart [series=<ref>] [key=value ...]
```

No positionals: presentation flags are always `key=value`. Chart-level keys never need `series=`; series-level keys use `series=` to pick the target. Chart-level and series-level keys may be **combined in one command** when `series=` is present and at least one series-level key is given; coupling `series=` with only chart-level keys is rejected rather than ignored.

**Alias.** `c` (free in the current catalog); the canonical name stays `chart`.

**Series addressing.** `series=` follows the column-reference rule above: an exact, unique series name wins; otherwise a whole number is a **1-based** series index. A name shared by several series is ambiguous and rejected — use the number. Examples: `chart series=close mark=bars`, `chart series=2 y-axis=left`.

**Omitted `series=`.** With series-level keys and no `series=`, the sole loaded series is the target. With two or more series the command is rejected and the message lists the loaded series, so a typo never silently restyles data. There is no implicit bulk edit: use `;`-separated commands. Chart-level keys never depend on `series=`.

**Option keys — chart scope**

| Option      | Values                                        | Default | Meaning                                                |
| :---------- | :-------------------------------------------- | :------ | :----------------------------------------------------- |
| `axis`      | `true`/`false`/`auto` (+ `1`/`0`, `yes`/`no`) | `auto`  | Ticks and labels on every axis.                        |
| `axis-line` | same                                          | `auto`  | Axis line only, independent of ticks, labels and grid. |
| `grid`      | same                                          | `auto`  | Grid lines on every axis.                              |

`auto` restores the derived behavior: the grid follows the axis kind (on for numeric and date axes, off for category axes), labels are shown, and a value axis with no visible series stays hidden. `true`/`false` force the setting on every axis, including the otherwise auto-hidden unused side. The axis line is independent of ticks and labels, so `axis=false` with `axis-line=true` draws the line without labels. The chart style is view state, so `open` does **not** reset it; per-series `Presentation` is recreated with the dataset.

**Option keys — series scope**

| Option       | Values                                 | Default     | Meaning                                                         |
| :----------- | :------------------------------------- | :---------- | :-------------------------------------------------------------- |
| `series`     | unique series name or 1-based index    | sole series | Target of the series-level keys.                                |
| `mark`       | `line`, `scatter`, `bars`, `histogram` | `line`      | Mark kind; `histogram` draws bars until 2.5.5 adds binning.     |
| `color`      | `#rrggbb`; empty clears                | palette     | Explicit series color; empty returns to the positional palette. |
| `line-width` | finite number `> 0`                    | `2.0`       | Stroke width in logical pixels.                                 |
| `line-style` | `solid`, `dashed`, `dotted`            | `solid`     | Dash pattern of line-like marks.                                |
| `y-axis`     | `left`, `right`                        | `right`     | Value axis the series is measured against.                      |
| `log`        | `true`/`false` (+ `1`/`0`, `yes`/`no`) | `false`     | Logarithmic value axis on this series' side.                    |
| `stack`      | name; empty clears                     | overlay     | Stack group; series sharing a name stack together.              |
| `visible`    | `true`/`false` (+ `1`/`0`, `yes`/`no`) | `true`      | Draw the series.                                                |

Values are the stable tokens already exposed by `Presentation` (`MarkKind::as_str`, `LineStyle::as_str`, `YAxis::as_str`, `Color::to_token`), so commands, stored settings and future session files share one vocabulary. Empty values clear `color` and `stack`, mirroring `table search=`.

Colour reset needs one small model cleanup: `Presentation.color == None` becomes the only "palette" value and `resolved_color` falls back to the series index; the current `SERIES_PALETTE[0]` sentinel is dropped. Rendered defaults are unchanged; the 2.5.1/2.5.2 tests that assert the sentinel are updated.

**Validation and atomicity.** Every key and value is validated before any state changes, like `table`. Unknown series or options, bad tokens, and a non-positive `line-width` are rejected and leave state untouched. `log` is per-series but renders as a per-side axis, so `log=true` requests a log axis for that whole side: if any visible series on that side — including the target — has non-positive Y values, the command is rejected as a log conflict, naming the offending series. The axis is never silently switched or partially skipped. Series-level keys require an opened dataset.

**State and invalidation.** The chart style lives in `CoreState` as `ChartStyle { axis_visible, axis_line_visible, grid }`, each `Option<bool>` where `None` means `auto`; each series keeps its `Presentation` on `NamedSeries`. Both are mutated through core setters that bump a new `presentation_revision`; `open` also bumps it because it replaces the series (it does not change `ChartStyle`). The UI keeps using `generation` for redraw, and `PlotView::set_data` / `ChartRenderer::prepare_plot` compare `(data_revision, presentation_revision)` so a style command re-applies axes and mark options once instead of being swallowed by the `data_revision` early return. No new `Effects` flag is needed: `generation` already invalidates the next frame and the revision covers the chart layer.

**Extension points.** The default target is the focused view. A future `view=<n|name>` (and later `panel=`/`tab=`) is an additive key, not a new grammar or a positional, and the same `chart` command then applies to the selected view. Session restore persists `ChartStyle` plus each `Presentation`; a future GUI settings panel writes the same core setters, so the command surface stays the only grammar.

Examples:

```text
chart grid=false axis-line=false
chart axis=auto
chart series=close mark=bars color=#fb4934 line-width=1.5 line-style=dashed
chart series=2 y-axis=left log=true
chart series=volume visible=false
chart series=close color=
```

Out of scope for 2.5.4: the egui settings panel, theme editor, OHLC chrome, and the full session/tab model.

## 3. Command Catalog

The catalog covers the minimal prototype scenario (loading a series, navigating the viewport, managing logical annotations, inspecting state, saving/restoring markup), Stage 2 parsing profiles, and chart/series presentation.

Each category starts with a compact table: command, alias, canonical syntax, and a one-sentence description. Commands that take named options have an **Options** block below the table with one row per `key=value`: allowed values, default, and meaning, plus short examples. `help` prints the one-sentence description; `help <command>` also prints the option summary, aliases, and category. The `vvv-core` catalog and this section are kept in sync.

### Data & Session

| Command          | Alias | Syntax                        | Description                                                 |
| :--------------- | :---- | :---------------------------- | :---------------------------------------------------------- |
| `open`           | `o`   | `open <path> [key=value ...]` | Load a local CSV dataset and reset the viewport.            |
| `save`           | `w`   | `save [path]`                 | Save annotations and session state next to the dataset.     |
| `load-session`   | —     | `load-session <path>`         | Restore annotations and viewport state from a session file. |
| `profile-save`   | `ps`  | `profile-save <name>`         | Save the active parsing profile under a name.               |
| `profile-list`   | `pl`  | `profile-list`                | List saved parsing profiles.                                |
| `profile-delete` | `pd`  | `profile-delete <name>`       | Delete a saved parsing profile.                             |

**Options — `open`**

`open` accepts the parsing-profile fields as inline options, or one saved profile. `profile=<name>` cannot be combined with inline options. A bare `open <path>` auto-detects the delimiter and header; when any inline option is present, parsing starts from the defaults in the table below.

| Option            | Values                                             | Default                | Meaning                                                |
| :---------------- | :------------------------------------------------- | :--------------------- | :----------------------------------------------------- |
| `profile`         | saved profile name                                 | —                      | Apply a stored profile; exclusive with inline options. |
| `delimiter`       | one character, `\t` (tab), or `space`              | auto-detect            | Field separator; `space` splits on whitespace.         |
| `comment`         | one character; empty disables comments             | `#`                    | Lines starting with this character are skipped.        |
| `trim`            | `true`/`false`, `1`/`0`, `yes`/`no`                | `true`                 | Trim surrounding whitespace from every field.          |
| `header`          | `true`/`false`, `1`/`0`, `yes`/`no`                | `true`                 | Treat the first row as column names.                   |
| `datetime-column` | column reference                                   | auto                   | Column parsed as the datetime X axis.                  |
| `datetime-format` | datetime template                                  | auto (ISO-8601)        | Explicit timestamp template for `datetime-column`.     |
| `zone`            | `UTC`/`Z`, `+HH`, `+HHMM`, `+HH:MM`, `-HH[:MM]`    | `UTC`                  | Zone applied when a timestamp carries no offset.       |
| `epoch`           | `seconds`/`s`, `millis`/`ms`                       | — (parse as text)      | Read `datetime-column` as Unix epoch in this unit.     |
| `x`               | column reference                                   | auto                   | Column used as the X axis.                             |
| `x-kind`          | `continuous-numeric`, `continuous-datetime`, `discrete-indexed`, `xy`, `categorical` | auto | Axis kind; classified from the data when omitted. |
| `y`               | comma-separated column references                  | auto (first available) | Columns plotted as Y series.                           |
| `exclude`         | comma-separated column references                  | —                      | Columns dropped before Y selection.                    |
| `number-locale`   | BCP-47 locale such as `ru-RU`; empty resets to `.` | —                      | Decimal-separator locale for numeric cells.            |
| `on-error`        | `abort`, `ignore`                                  | `abort`                | Fail on the first malformed row, or skip it.           |

```text
open data/btcusd.csv
open data/btcusd.csv delimiter=";" header=true y=open,close number-locale=ru-RU
open data/btcusd.csv profile=btc-daily
```

Saved profiles live in `profiles.json` under the `vvv` config directory (`$VVV_CONFIG_DIR`, else `$XDG_CONFIG_HOME/vvv` or `~/.config/vvv`, `%APPDATA%\vvv` on Windows). Unknown options, zones, epoch units, axis kinds, and `on-error` values are rejected.

### Viewport & Navigation

| Command | Alias | Syntax                  | Description                                                                           |
| :------ | :---- | :---------------------- | :------------------------------------------------------------------------------------ |
| `range` | `r`   | `range <x_min> <x_max>` | Set the visible horizontal domain range explicitly.                                   |
| `zoom`  | `z`   | `zoom <factor>`         | Zoom the horizontal viewport around its center (`> 1.0` zooms in, `< 1.0` zooms out). |
| `pan`   | `p`   | `pan <dx> [dy]`         | Shift the visible viewport by logical delta `dx` (and optional `dy`).                 |
| `reset` | —     | `reset`                 | Reset viewport bounds to fit the active series (`auto-fit`).                          |

### Logical Annotations

| Command             | Alias | Syntax                          | Description                                               |
| :------------------ | :---- | :------------------------------ | :-------------------------------------------------------- |
| `vline`             | `vl`  | `vline <x> [label=<text>]`      | Place a vertical marker line at logical coordinate `x`.   |
| `hline`             | `hl`  | `hline <y> [label=<text>]`      | Place a horizontal marker line at logical coordinate `y`. |
| `zone`              | `zn`  | `zone <x1> <x2> [label=<text>]` | Highlight a logical X interval `[x1, x2]`.                |
| `clear-annotations` | `ca`  | `clear-annotations`             | Remove all user annotations from the active state.        |

**Options — `vline`, `hline`, `zone`**

| Option  | Values                            | Default | Meaning                                   |
| :------ | :-------------------------------- | :------ | :---------------------------------------- |
| `label` | text; quote it when it has spaces | none    | Annotation caption shown with the marker. |

```text
vline 42 label=Breakout
zone 100 200 label="Entry zone"
```

### Chart & Series

| Command | Alias | Syntax                                 | Description                                  |
| :------ | :---- | :------------------------------------- | :------------------------------------------- |
| `chart` | `c`   | `chart [series=<ref>] [key=value ...]` | Set chart-level and per-series presentation. |

**Options — `chart`**

Chart-level keys apply to every axis of the focused chart. Series-level keys target one loaded series; `series=` is an exact unique series name or a 1-based series number (the same rule as column references), and may be omitted only when exactly one series is loaded. Chart- and series-level keys may be combined in one command when `series=` is present. All values are validated before any state changes.

Chart-level options:

| Option      | Values                                        | Default | Meaning                                                |
| :---------- | :-------------------------------------------- | :------ | :----------------------------------------------------- |
| `axis`      | `true`/`false`/`auto` (+ `1`/`0`, `yes`/`no`) | `auto`  | Ticks and labels on every axis.                        |
| `axis-line` | same                                          | `auto`  | Axis line only, independent of ticks, labels and grid. |
| `grid`      | same                                          | `auto`  | Grid lines on every axis.                              |

`auto` restores the derived behavior; `true`/`false` force the setting on every axis. The chart style is view state, so `open` does not reset it.

Series-level options:

| Option       | Values                                 | Default     | Meaning                                                         |
| :----------- | :------------------------------------- | :---------- | :-------------------------------------------------------------- |
| `series`     | unique series name or 1-based index    | sole series | Target of the series-level keys.                                |
| `mark`       | `line`, `scatter`, `bars`, `histogram` | `line`      | Mark kind; `histogram` draws bars until 2.5.5 adds binning.     |
| `color`      | `#rrggbb`; empty clears                | palette     | Explicit series color; empty returns to the positional palette. |
| `line-width` | finite number `> 0`                    | `2.0`       | Stroke width in logical pixels.                                 |
| `line-style` | `solid`, `dashed`, `dotted`            | `solid`     | Dash pattern of line-like marks.                                |
| `y-axis`     | `left`, `right`                        | `right`     | Value axis the series is measured against.                      |
| `log`        | `true`/`false` (+ `1`/`0`, `yes`/`no`) | `false`     | Logarithmic value axis on this series' side.                    |
| `stack`      | name; empty clears                     | overlay     | Stack group; series sharing a name stack together.              |
| `visible`    | `true`/`false` (+ `1`/`0`, `yes`/`no`) | `true`      | Draw the series.                                                |

`series=` follows the column-reference rule: an exact unique name wins, otherwise a whole number is a 1-based series number. An ambiguous name, an unknown name, and an out-of-range number are rejected. With no `series=` and several loaded series the command is rejected and lists their names; a bare `series=` needs at least one series option. `log=true` is rejected when any visible series on that Y side has non-positive values, naming the offending series.

```text
chart grid=false axis-line=false
chart axis=auto
chart series=close mark=bars color=#fb4934 line-width=1.5 line-style=dashed
chart series=2 y-axis=left log=true
chart series=volume visible=false
chart series=close color=
```

### Introspection & Control

| Command  | Alias  | Syntax                  | Description                                                          |
| :------- | :----- | :---------------------- | :------------------------------------------------------------------- |
| `status` | `info` | `status`                | Report dataset, axis, point count, viewport bounds, and annotations. |
| `table`  | `t`    | `table [key=value ...]` | Toggle the read-only data-table panel.                               |
| `help`   | `?`    | `help [command]`        | List available commands or show one command in detail.               |
| `quit`   | `q`    | `quit`                  | Exit the application or terminate `stdin` batch execution.           |

**Options — `table`**

Bare `table` toggles the panel; any option implies the panel is shown. Options are validated before any state changes, and legacy positional forms (`table numbers`, `table pad 2`) are rejected.

| Option    | Values                                             | Default | Meaning                                                                      |
| :-------- | :------------------------------------------------- | :------ | :--------------------------------------------------------------------------- |
| `numbers` | `true`/`false`, `1`/`0`, `yes`/`no`                | `true`  | Show the 1-based original row-number gutter.                                 |
| `pad`     | integer `>= 1`                                     | `2`     | Blank character cells between columns.                                       |
| `hide`    | comma-separated column references; empty shows all | none    | Replace the hidden-column set; columns not listed stay visible.              |
| `search`  | text; empty clears; quote to include spaces        | empty   | Replace the row filter with a case-insensitive substring over visible cells. |

```text
table numbers=false pad=3 hide=time,volume search=breakout
table search="open high"
table search=
```

The hidden-column set and the search string are core state, so the panel, the CLI, and future MCP read and write the same values. `open` clears both with the rest of the table state. `hide=` is declarative: it replaces any previous set, including columns hidden through the header click or column menu, and requires an opened dataset.

### Output Conventions

`status` prints one `field: value` per line in the order `dataset`, `axis`, `data`, `points`, `annotations`, `viewport`; both `data` and `viewport` use `x [min, max] y [min, max]`. `help` groups commands by category and aligns syntax and description into two columns; `help <command>` adds the option summary, aliases, and category. Unknown commands print an `error:` line followed by a separated `hint:` line pointing to `-h/--help` (CLI usage) and `help` (DSL commands).

## 4. Terminal CLI (`vvv-app`) Contract

- **Bare `vvv` opens the GUI.** Every other invocation is headless: it executes commands, prints their results to `stdout`, exits, and never opens a window.
- **Single command:** `vvv open data/btcusd.csv` loads the file, prints `opened ...`, and exits. This is useful in scripts and for validating a path; to inspect the data visually run bare `vvv` and use `:open`.
  ```sh
  vvv open data/btcusd.csv
  ```
- **Multiple commands via `exec`:** `exec` takes one command line per argument and runs them in order.
  ```sh
  vvv exec "open data/btcusd.csv" "range 100 500" "status"
  ```
- **One command line via `-c` / `--command`:**
  ```sh
  vvv -c "vline 42 label=Breakout"
  ```
- **Batch / pipe via `stdin`:** the input is a command script (one command per line, `#` comments allowed), not a saved session.
  ```sh
  vvv --stdin << 'EOF'
  open data/sample.csv
  vline 42 label="Breakout"
  save data/sample.session.vvv
  status
  EOF
  ```
- **`--headless`** is accepted before any command form for explicitness; commands are headless whether or not it is present.
- **GUI entry point:** run bare `vvv` and open a dataset with `:open <path>`. There is no `vvv <file>` GUI shortcut and no `--session` flag in Stage 1; the stateful entry point becomes the Session file (`vvv <session-file>`) once the session model exists.
- **Path-like positional hint:** `vvv data.csv` returns a hint to run `vvv` and `:open data.csv`, or to run `vvv open data.csv`, instead of reporting a bare unknown command.
- **Unknown commands** suggest the command list: `unknown command: exe; run `help` to list commands`.
- **Exit codes:** `0` when all commands succeed; non-zero on parse/execution failure (printing the error message to `stderr`).

## 5. In-GUI Command Prompt (`vvv-ui`)

The command bar is the `vvv-ui` presentation of the same engine. Its layout, states, candidate popup, detail card, and key handling are specified in [command-bar-ui.md](command-bar-ui.md); this section summarizes the contract.

1. **Modal Command Bar (`:`):**
   - Pressing `:` when the chart has focus opens the command line. `:` is the single activation key.
   - `Esc` cancels and closes the prompt without modifying state; `Enter` executes the line and records it in session command history (`Up` / `Down` cycles history).
2. **Candidate Popup and Detail Card:**
   - As the user types after `:`, a multi-column candidate popup appears above the bottom panel. Level-1 entries show only canonical command names; aliases, syntax, and descriptions live in the Level-2 detail card.
   - Candidates are filtered against `vvv_core::command::catalog()` by prefix first, then substring match across canonical names and aliases.
   - `Tab` / `Shift+Tab` (also `Ctrl+N` / `Ctrl+P`) select the next/previous candidate and substitute its canonical name into the input. There is no separate accept step: continue with a space and arguments, or press `Enter`.
3. **Status and Help:**
   - The status bar shows the last command outcome and live chart context; it does not permanently display key-binding hints.
   - `?` / `help` provides the command and key reference when needed.

## 6. Stage 1 Implementation Boundaries

For Stage 1 Task 4 (_Unified command surface_), keep the scope tight:

- Implement the command AST, parser, static catalog, and `CoreState::execute` / `execute_script` in `vvv-core` with unit tests covering valid commands, aliases, quoted arguments, comments, and error cases.
- Wire CLI argument and `--stdin` batch execution in `vvv-app` with headless integration tests; bare `vvv` alone launches the GUI.
- Provide the prompt state/filtering helper (or minimal `egui` command-bar widget) in `vvv-ui` backed by the `vvv-core` catalog, without building full side panels yet.
- File I/O in `open` / `save` may use lightweight state/stub hooks if Stage 1 Task 6 (CSV loader) is not yet implemented, keeping the command signatures stable.
