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
MCP Adapter (Stage 5) ──────────────────┘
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
- Faster input comes from completion and option hints ([ROADMAP](../ROADMAP.md), Stage 3, task 3.3), never from alternative grammar.

**Positionals are a deliberate exception** for:

- file paths: `open <path>`, `save [path]`, `load-session <path>`;
- domain coordinates and numeric operands: `range <min> <max>`, `zoom <factor>`, `pan <dx> [dy]`, `vline <x>`, `hline <y>`, `zone <x1> <x2>`;
- a single name or identifier: `profile-save <name>`, `help [command]`.

**Positionals are not allowed** for flags and behaviour settings (`numbers`, `pad`, `label`, `delimiter`, `on-error`, ...): those are always `key=value`. Do not introduce subcommand-style options (`table numbers`) when `key=value` covers them.

**Booleans and lists.** Booleans accept `true`/`false` plus the synonyms `open` already uses (`1`/`0`, `yes`/`no`); lists such as column names stay comma-separated inside one value (`y=open,high,low`).

**Multi-target.** Selectors that accept a comma-separated list (`axes=` and `series=` today; future selectors such as `view=`, `group=` and `panel=` follow the same rule) apply the same `key=value` options to every listed target. `chart axes=x,right axis-line=true` draws the X and right axis lines but leaves the left untouched, and `chart series=1,2 mark=bars visible=false` changes both series. This is the same comma-list rule as `open y=2,3,4` and `table hide=a,b`:

- every listed target receives the same values; different values for different targets require separate commands (`chart series=1 mark=bars; chart series=2 mark=line`), not separate blocks in one line;
- a list has no `all` shorthand beyond a selector's own documented values (for example, `axes=all` is an axis selector token, not a list wildcard);
- an unknown, out-of-range or empty list item rejects the whole command before any state changes.

**Anti-patterns.** `-l`/`--label`/positional labels for annotations; mixing flag and `key=value` styles in one command; different grammar for GUI and headless.

**Annotation labels.** `label=<text>` (e.g. `vline 42 label=Breakout`, `vline 42 label="Entry zone"`) is the one canonical way to set annotation text, shared by the CLI, the in-GUI command bar, scripts, sessions and MCP. A positional label, space-separated `label text`, and short aliases such as `-l`/`--label` are intentionally **not** accepted on Stage 1: they would make `key=value` lines ambiguous and create debt for scripts and session files. Typing options is accelerated in the GUI by argument/option hints after a space ([ROADMAP](../ROADMAP.md), Stage 3, task 3.3), not by alternative grammar.

### Column references

Several options take a column: `open` uses this rule for `x`, `y`, `exclude`, and `datetime-column`, and `table hide=` uses it for every item. One rule applies everywhere:

- An exact column name that matches exactly one column wins. A name shared by two or more columns is ambiguous and rejected; use the column number instead.
- Otherwise a whole number is a **1-based** column number (`1` is the first column).
- `#` has no special meaning, so a column literally named `#1` is selected by `hide=#1`.

Numeric references are 1-based in every command. This replaces the earlier 0-based `open x=<n>` / `y=<n>` behaviour and the temporary `table hide=#n` form.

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
| `ohlc`            | comma-separated column references, exactly four in open, high, low, close order | — | Parse a datetime-indexed OHLC bar series instead of Y series. |
| `volume`          | column reference                                   | —                      | Volume column for the OHLC bars; requires `ohlc`.      |
| `exclude`         | comma-separated column references                  | —                      | Columns dropped before Y selection.                    |
| `number-locale`   | BCP-47 locale such as `ru-RU`; empty resets to `.` | —                      | Decimal-separator locale for numeric cells.            |
| `on-error`        | `abort`, `ignore`                                  | `abort`                | Fail on the first malformed row, or skip it.           |

```text
open data/btcusd.csv
open data/btcusd.csv delimiter=";" header=true y=open,close number-locale=ru-RU
open data/btcusd.csv profile=btc-daily
open data/btc.csv ohlc=open,high,low,close volume=volume
open data/btc.csv datetime-column=time epoch=seconds ohlc=2,3,4,5 volume=6
```

Saved profiles live in `profiles.json` under the `vvv` config directory (`$VVV_CONFIG_DIR`, else `$XDG_CONFIG_HOME/vvv` or `~/.config/vvv`, `%APPDATA%\vvv` on Windows). Unknown options, zones, epoch units, axis kinds, and `on-error` values are rejected.

### Viewport & Navigation

| Command  | Alias | Syntax                               | Description                                                                     |
| :------- | :---- | :----------------------------------- | :------------------------------------------------------------------------------ |
| `range`  | `r`   | `range <min> <max> [axis=<id>]`      | Set the visible range of one axis explicitly.                                   |
| `zoom`   | `z`   | `zoom <factor> [axis=<id>]`          | Zoom the selected axis around its center (`> 1.0` zooms in, `< 1.0` zooms out). |
| `pan`    | `p`   | `pan <dx> [dy] [axis=<id>]`          | Shift the viewport by logical delta `dx` (and optional `dy`).                   |
| `fit`    | —     | `fit [axes=<id>[,<id>...]]`          | Auto-fit the selected axes to the visible series as drawn.                      |
| `range-mode` | — | `range-mode axis=<id> mode=<auto\|manual>` | Switch one axis between an automatic and a manual range.                  |

**Options — `range`, `zoom`, `pan`, `fit`, `range-mode`**

| Option | Values                                                 | Default                                     | Meaning                           |
| :----- | :----------------------------------------------------- | :------------------------------------------ | :-------------------------------- |
| `axis` | `x`, `left`, `right`                                   | `x` for `range`/`zoom`; `right` for Y `pan` | Single axis the value applies to. |
| `axes` | `all`, `x`, `left`, `right`, `y`; comma-separated list | `all`                                       | Axes fitted by `fit`.             |
| `mode` | `auto`, `manual`                                       | —                                           | Range mode set by `range-mode`.   |

`axis=` takes exactly one id and `axes=` takes a comma-separated list; a command accepts one or the other, never both. For `pan`, `dx` always moves X while `dy` moves the right value axis unless `axis=left` selects the left one; `axis=x` with `dy`, and any `axis=` without `dy`, are rejected.

`fit` fits the presentation that is actually drawn, not just the raw columns: only visible series are included, `bars` and `area` extend to their `base`, and stacked `bars`/`area` use the running sums. Every selected axis returns to its automatic range, so each value axis fits the series assigned to it. `range`, `zoom` and a non-zero `pan` component switch only the targeted axis to manual; panning by X never changes a Y mode, and a Y pan never changes X. `range-mode` switches one axis between `auto` and `manual` without moving its current visible range. Pan and zoom never re-fit; `fit` is the explicit refit. A vertical pan (`pan … dy`) or a restored session pins a value axis until a `fit` that includes it.

On a timestamp X axis, `range` accepts ISO-8601 datetimes (`YYYY-MM-DD`, `YYYY-MM-DDTHH:MM[:SS[.fff]][Z]`, optional `±HH:MM`); quote a value that contains a space. `pan` on X also accepts a duration made of `s`, `m`, `h`, `d` or `w` segments (`30m`, `1d5h32m`, `-2h30m`); a bare number stays Unix seconds. Y values are always plain numbers; a duration token on a numeric X axis is rejected with `expected a number`.

Mouse parity: double-clicking the plot fits the view, double-clicking an axis fits that axis; the fit uses the same auto-range air as `fit` (3% horizontal, 10% vertical). `Shift`+wheel or `Shift`+drag over a value axis pans that axis (left/right on a `Plot`, the right price axis on OHLC), and `Shift`+drag over the X axis pans the time axis.

Auto ranges leave 10% vertical and 3% horizontal air on both engines. An explicit `range`, `zoom` or `pan` pins the axis and shows exactly the requested bounds; the Chart restores its margins only when the axis returns to `auto`. If the whole OHLC span cannot fit at the minimum candle width, the 3% inset may be clamped on one side.

```text
range 1700000000 1710000000
range 2024-01-02 2024-01-03
range 2024-01-02T00:00:00 2024-01-03T00:00:00
range 0 10 axis=left
zoom 2 axis=left
pan 5 -3
pan 1d
pan 1d5h32m
pan -2h30m
pan 2 axis=left
fit
fit axes=left,right
range-mode axis=right mode=manual
range-mode axis=x mode=auto
```

### Logical Annotations

| Command             | Alias | Syntax                                        | Description                                               |
| :------------------ | :---- | :-------------------------------------------- | :-------------------------------------------------------- |
| `vline`             | `vl`  | `vline <x> [label=<text>] [axis=x]`           | Place a vertical marker line at logical coordinate `x`.   |
| `hline`             | `hl`  | `hline <y> [label=<text>] [axis=left\|right]` | Place a horizontal marker line at logical coordinate `y`. |
| `zone`              | `zn`  | `zone <x1> <x2> [label=<text>] [axis=x]`      | Highlight a logical X interval `[x1, x2]`.                |
| `clear-annotations` | `ca`  | `clear-annotations`                           | Remove all user annotations from the active state.        |

**Options — `vline`, `hline`, `zone`**

| Option  | Values                                              | Default      | Meaning                                   |
| :------ | :-------------------------------------------------- | :----------- | :---------------------------------------- |
| `label` | text; quote it when it has spaces                   | none         | Annotation caption shown with the marker. |
| `axis`  | `x` for `vline`/`zone`; `left`, `right` for `hline` | `x`, `right` | Axis the annotation is anchored to.       |

`vline` and `zone` mark the horizontal axis, so `axis=x` is their only accepted value. `hline` defaults to the right value axis and rejects `axis=x`. On a timestamp X axis, `vline` and `zone` accept ISO-8601 datetimes in the same forms as `range`.

```text
vline 42 label=Breakout
vline 42 axis=x
vline 2024-01-02T09:30:00 label=Open
hline 3 axis=left
hline 1.25 label=Resistance axis=right
zone 100 200 label="Entry zone"
zone 2024-01-02 2024-01-03 label="Day one"
```

### Chart & Series

| Command | Alias | Syntax                                                   | Description                                  |
| :------ | :---- | :------------------------------------------------------- | :------------------------------------------- |
| `chart` | `c`   | `chart [axes=<selector>] [series=<ref>] [key=value ...]` | Set chart-level and per-series presentation. |

**Options — `chart`**

`chart` takes no positional arguments: every presentation setting is `key=value`. The keys have two scopes:

- **chart-level** (`axis`, `axis-line`, `grid`) control the focused view's axis chrome, scoped by the `axes=` selector;
- **series-level** (`mark`, `color`, `line-width`, `line-style`, `marker-size`, `fill-alpha`, `base`, `step`, `y-axis`, `log`, `stack`, `visible`, `band`) change how one loaded series is drawn.

Series-level keys target one loaded series. `series=` is an exact unique series name or a 1-based series number (the same rule as column references), and may be omitted only when exactly one series is loaded; series-level keys require an opened dataset. Chart- and series-level keys may be combined in one command when `series=` is present and at least one series-level key is given. All values are validated before any state changes.

Chart-level options:

| Option      | Values                                                 | Default | Meaning                                                |
| :---------- | :----------------------------------------------------- | :------ | :----------------------------------------------------- |
| `axes`      | `all`, `x`, `left`, `right`, `y`; comma-separated list | `all`   | Axis selector for the chart-level keys that follow.    |
| `axis`      | `true`/`false`/`auto` (+ `1`/`0`, `yes`/`no`)          | `auto`  | Ticks and labels on the selected axes.                 |
| `axis-line` | same                                                   | `auto`  | Axis line only, independent of ticks, labels and grid. |
| `volume`    | `true`/`false` (+ `1`/`0`, `yes`/`no`)                 | `true`  | OHLC only: draw the volume bars.                       |
| `grid`      | same                                                   | `auto`  | Grid lines on the selected axes.                       |

`axes=` is a selector, not a presentation value: it scopes the chart-level keys in the same command and must accompany at least one of `axis`, `axis-line` or `grid`. With `axes=` absent every chart-level key applies to all axes. `volume=` is OK only for an OHLC dataset and cannot be combined with `axes=` alone. `x` targets the horizontal axis; `left` and `right` target that value axis; `y` targets both value axes; `all` targets every axis. `top`/`bottom` are not accepted while the plot has a single horizontal axis (a second X axis is deferred to multi-X, see [tasks/stage-3.md](tasks/stage-3.md) §3.7). The selector is case-insensitive, and an unknown value is rejected with the allowed set.

`auto` restores the derived behavior: the grid follows the axis kind (on for numeric and date axes, off for category axes), labels are shown, and a value axis with no visible series stays hidden. `true`/`false` force the setting on the selected axes, including an otherwise auto-hidden unused side. Axis lines stay hidden under `auto`; `axis-line=true` draws them, and the line is independent of ticks and labels, so `axis=false` with `axis-line=true` draws the line without labels.

`grid` follows the vendor plot's single horizontal grid: `axes=x` toggles only the vertical grid, while `axes=left`, `axes=right` and `axes=y` all set the shared horizontal grid, so they target both value axes. `axes=all` sets both directions. The chart style is view state, so `open` does not reset it; every command validates all values, including `axes=`, before any state changes.

**Multi-target selectors.** A comma-separated `axes=` or `series=` list follows the **Multi-target** rule in §2 (`chart axes=x,right axis-line=true`, `chart series=1,2 mark=bars visible=false`). Because any Y selector drives the shared horizontal `grid`, `axes=x,right grid=false` clears the vertical grid and both Y grids.

Series-level options:

| Option       | Values                                 | Default     | Meaning                                                            |
| :----------- | :------------------------------------- | :---------- | :----------------------------------------------------------------- |
| `series`     | unique series name or 1-based index; comma-separated list | sole series | Target of the series-level keys.                |
| `mark`       | `line`, `area`, `scatter`, `bars`, `candles`, `ohlc-bars` | `line` (X–Y), `candles` (OHLC) | Mark kind; `candles`/`ohlc-bars` are OHLC-only. |
| `color`      | `#rrggbb` or `#up,#down`; `color=` clears both | palette | Explicit series color(s); an empty side keeps its current color. |
| `line-width` | finite number `> 0`                    | `2.0`       | Stroke width of lines/area edges; ignored by `bars`/`scatter`.     |
| `marker-size` | finite number `> 0`                   | vendor      | Scatter dot diameter; `scatter` only.                              |
| `line-style` | `solid`, `dashed`, `dotted`            | `solid`     | Dash of lines and area edges; ignored by `bars`/`scatter`.         |
| `fill-alpha` | finite number in `0.0..=1.0`           | `0.25` area, `1.0` others | Opacity of fills: `area`, `bars`, `scatter`; ignored by `line`. |
| `base`       | finite number                          | `0`         | Base line `area`/`bars` grow from; ignored when stacked and by `line`/`scatter`. |
| `step`       | `true`/`false` (+ `1`/`0`, `yes`/`no`) | `false`     | Draw `line`/`area` edges as steps instead of straight segments.    |
| `y-axis`     | `left`, `right`                        | `right`     | Value axis the series is measured against.                         |
| `log`        | `true`/`false` (+ `1`/`0`, `yes`/`no`) | `false`     | Logarithmic value axis on this series' side.                       |
| `stack`      | name; empty clears                     | overlay     | Bars/area stack group; same name and mark kind add from 0.         |
| `visible`    | `true`/`false` (+ `1`/`0`, `yes`/`no`) | `true`      | Draw the series.                                                   |
| `band`       | finite number `0 < band <= 1`          | vendor      | Bar slot fraction; unset keeps the vendor gap.                     |

**Key support by mark.** `XY` = generic `Plot`; `OHLC` = market chart; `XY+OHLC` = both; `—` = not applicable/rejected; `XY*` = accepted on Plot but stored without a visual effect.

| Option        | scatter    | line       | area       | bars       | candles    | ohlc-bars  |
| :------------ | :--------- | :--------- | :--------- | :--------- | :--------- | :--------- |
| `color`       | XY+OHLC    | XY+OHLC    | XY+OHLC    | XY+OHLC    | OHLC       | OHLC       |
| `line-width`  | —          | XY+OHLC    | XY+OHLC    | —          | —          | —          |
| `marker-size` | XY+OHLC    | —          | —          | —          | —          | —          |
| `line-style`  | XY*        | XY+OHLC    | XY+OHLC    | XY*        | —          | —          |
| `fill-alpha`  | XY+OHLC    | XY*        | XY+OHLC    | XY+OHLC    | OHLC       | OHLC       |
| `base`        | XY*        | XY*        | XY+OHLC    | XY+OHLC    | —          | —          |
| `step`        | XY*        | XY+OHLC    | XY+OHLC    | XY*        | —          | —          |
| `y-axis`      | XY         | XY         | XY         | XY         | —          | —          |
| `log`         | XY+OHLC    | XY+OHLC    | XY+OHLC    | XY+OHLC    | OHLC       | OHLC       |
| `stack`       | XY*        | XY*        | XY         | XY         | —          | —          |
| `band`        | XY*        | XY*        | XY*        | XY         | —          | —          |
| `visible`     | XY+OHLC    | XY+OHLC    | XY+OHLC    | XY+OHLC    | OHLC       | OHLC       |
| `volume`      | OHLC       | OHLC       | OHLC       | OHLC       | OHLC       | OHLC       |

`XY*` is stored but has no visual effect for that mark (for example, `stack` on a line); on OHLC the same key is rejected by mark instead. `volume` is chart-level and independent of `mark` (it applies only to OHLC datasets, which are the only ones with volume).

`series=` follows the column-reference rule: an exact unique name wins, otherwise a whole number is a 1-based series number. An ambiguous name, an unknown name, and an out-of-range number are rejected. With no `series=` and several loaded series the command is rejected and lists their names; a bare `series=` needs at least one series option. `log=true` is rejected when any visible series on that Y side has non-positive values, naming the offending series.

`stack` is applied by the bar and area renderers: visible series with the same `stack` name and the same mark kind accumulate (positive and negative values separate), and a later series in the stack sits on top. It is a no-op on `line` and `scatter` marks, which store the name but are not stacked, so stacking is currently visible only on `bars` and `area`. Setting `stack` on a `line`/`scatter` series is still stored (so switching to `mark=bars`/`area` later applies it), but the status message flags it as `inactive until mark=bars|area`.

A stack always grows from `0`: `base` is ignored for stacked series (and the status message flags it when `base` or `stack` is set). A series belongs to at most one stack group at a time (setting a new name replaces the old). Stack floors follow the dataset series order, not the order in `series=`; user-defined draw and stack ordering is part of the Stage 4 layer-ordering task (see [../ROADMAP.md](../ROADMAP.md)).


`area` fills between the series and a base line of `0` (the vendor `base_value`, overridable with `base=`); the fill is the up color above the base and the down color below it. `fill-alpha` is the single fill-opacity key for every fill mark: `area` defaults to `0.25`, while `bars` and `scatter` default to `1.0`; `line` has no fill and ignores it. For `area` the edge stays opaque (the vendor fades only the fill); for bars and dots the alpha sits on the fill color. `base` also sets where `bars` start; it is ignored by `line` and `scatter`, and ignored when stacked. `step=true` draws `line` and `area` edges as horizontal-then-vertical steps; the vendor offers only straight or step, not smooth/spline interpolation. `line-width` and `line-style` apply to `line` and `area` edges and are ignored by `bars` and `scatter` (bars have no outline and dots use icons); per-mark border width/style is a planned vendor patch, see [../ROADMAP.md](../ROADMAP.md) task 3.20.

`chart color=` sets the up color; the optional second value after a comma sets the down color (`color=#26a269,#c01c28`). An empty side keeps the current color (`color=#up` changes only up; `color=,#down` changes only down); only a fully empty `color=` clears both. On OHLC candles the two colors are the up/down candle colors and the volume bars follow the same hues at the theme's translucent volume alpha; on a line/area mark the up color is the line and a down color applies to an area fill below the base. `fill-alpha` sets the candle body/wick opacity, and the close-projection `area`/`bars`/`scatter` fills (it is ignored by `line`, as on Plot); `base` sets the close `area`/`bars` baseline and is ignored by `line`/`scatter`/candles.

`chart mark=candles` is the OHLC default; `mark=ohlc-bars` draws classic OHLC bars from the same data; `mark=line`, `area`, `scatter` and `bars` draw the close projection instead (with native line/area/histogram/points rendering). The volume series stays visible across mark switches. `candles`/`ohlc-bars` are rejected on X–Y datasets.

`histogram` is not a `mark` kind: derived `counts` over an X source and a separate distribution view are planned after 0.1.0 (see [../ROADMAP.md](../ROADMAP.md) Stage 3 and [tasks/stage-3.md](tasks/stage-3.md) tasks 3.13–3.15).

**OHLC datasets.** A dataset opened with `ohlc=` is parsed as OHLC bars and renders candles with volume on the time-indexed market chart. Annotations, presentation and value-axis commands work as on a `Plot`, with these documented limits:

- `vline`, `hline` and `zone` are drawn by a first-party logical-coordinate overlay on the primary pane; the core `Annotation` model remains the single source of truth and the overlay does not participate in the engine's drawing undo/selection.
- `chart` accepts the chart-level `axis`/`axis-line`/`grid`/`volume` keys and the series-level `mark`/`color`/`fill-alpha`/`base`/`visible` keys, scoped by `axes=`/`series=`. `mark=candles` (the default) draws candles and volume; `mark=ohlc-bars` draws OHLC bars; `mark=line|area|scatter|bars` draws the close projection (area fills to `base`, not to the pane bottom). `color` sets the up and optional down color (see above); `fill-alpha` applies to candle bodies/wicks and close `area`/`bars`/`scatter` fills (`line` ignores it); `base` applies to close `area`/`bars`; `visible=false` hides the drawn mark without dropping the data. Volume stays drawn across mark switches; `volume=false` hides it independently. `axis-line=false` hides the price or time axis line independently of its labels and gutter; under `auto` the axis lines are hidden, as on Plot.
- `line-width`, `line-style`, `step`, `y-axis`, `log`, `stack` and `band` are not supported on OHLC datasets and return `not applicable to OHLC datasets`; the command is rejected before any state changes.
- The market chart has only the right value axis. `range`, `zoom`, `pan` and `range-mode` work on `axis=x` and `axis=right`; `axis=left` returns a descriptive error. `fit` keeps working on `axes=all`/`axes=y` by fitting the right axis, while an explicit `fit axes=left` is rejected. `chart`'s `axes=y` targets the right axis.
- Cursor/crosshair modes are the separate pre-release task; the snapping crosshair is not part of this parity slice.

X navigation (`range`/`zoom`/`pan` on X) and `fit` keep working. A deferred Chart capability is an explicit limitation here, never a silent no-op.

```text
chart grid=false axis-line=false
chart axes=x grid=false
chart axes=left axis-line=true
chart axes=x,right axis-line=true
chart axes=y axis=false
chart axes=all grid=auto
chart axis=auto
chart series=close mark=bars color=#fb4934 line-width=1.5 line-style=dashed
chart series=close mark=area fill-alpha=0.4
chart series=close mark=area base=10
chart series=close mark=line step=true
chart series=1,2 mark=bars visible=false
chart series=2 y-axis=left log=true
chart series=1,2 mark=bars stack=total
chart series=close mark=bars band=0.6
chart series=close color=#26a269,#c01c28
chart series=close color=,#c01c28
chart series=close fill-alpha=0.4
chart series=close mark=candles
chart series=close mark=ohlc-bars
chart volume=false
chart axes=x axis-line=true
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

`status` prints one `field: value` per line in the order `dataset`, `axis`, `data`, `points`, `annotations`, `viewport`; both `data` and `viewport` use `x [min, max] y [min, max]`. On a timestamp X axis the X bounds are printed as UTC ISO-8601 (`2024-01-02T03:04:05Z`); Y bounds stay numbers. An OHLC dataset reports `axis: continuous-datetime`, the time-indexed market axis model, and its `view` line marks the unavailable left axis as `left n/a on OHLC`. `help` groups commands by category and aligns syntax and description into two columns; `help <command>` adds the option summary, aliases, and category. Unknown commands print an `error:` line followed by a separated `hint:` line pointing to `-h/--help` (CLI usage) and `help` (DSL commands).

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

## 7. Approved Command-Model Decisions

These decisions are implemented in the catalog above: `fit` replaced the old auto-fit `reset`, and the `axis=`/`axes=` selectors are available. The hard `reset` in §7.3 remains a future task.

### 7.1 Axis selectors

Axes are first-class targets, but the verb stays short. Two selectors encode intent and arity:

| Selector              | Arity       | Used by        | Meaning                                      |
| :-------------------- | :---------- | :------------- | :------------------------------------------- |
| `axis=<id>`           | exactly one | `range`, `zoom`, `pan` (Y component), `range-mode`, `vline`, `hline`, `zone` | The single concrete side axis (`bottom`, `top`, `left`, `right`), or a group `x`/`y` that resolves to exactly one existing axis. |
| `axes=<id>[,<id>...]` | one or more | `chart`, `fit` | Apply the same setting to every listed axis. |

Rules:

- A command accepts either `axis=` or `axes=`, never both.
- `axis=` rejects a comma list; `axes=` accepts a comma-separated list.
- `chart` keeps `axes=`; `fit` uses `axes=`; single-value view and annotation commands use `axis=`.
- Defaults: horizontal commands use `x` (the single horizontal axis wherever it is placed); Y commands default to `right`.
- Axis identifiers are symmetric for X and Y: concrete sides `bottom`, `top`, `left`, `right`; groups `x` = `bottom` + `top`, `y` = `left` + `right`, and `all` = every existing axis. There are at most four axes per view/chart pane, one per side; numbered side axes such as `left2`, `right2`, `top2` are not planned. `bottom` and `top` are placement sides, not a "main" axis: the single logical X axis may sit at either side and is addressed by `x` regardless of placement. Different series units are handled by a linear transform or percentage/indexed normalization, not by extra axes. In `axis=`, a group token is accepted only when it resolves to one existing axis; otherwise use a concrete side or `axes=`.

```text
chart axes=x,right grid=false
fit axes=left,right
range 0 10 axis=right
range 0 10 axis=bottom
hline 1.25 axis=left
vline 42 axis=x
```

### 7.2 Range and mode commands

- `fit [axes=...]` auto-fits the selected axes (default: all). It never asks for confirmation.
- `range`, `zoom` and `pan` set the targeted axis to manual. `pan` by X never changes a Y mode.
- `range-mode axis=<id> mode=auto|manual` switches one axis explicitly without changing its current range. Switching to manual keeps the current visible range; switching to auto hands the axis back to the data.
- Range modes are per axis and persisted with the viewport in sessions.
- `auto` currently means the vendor `AxisRange::Auto` over all visible data. Fitting Y to only the data inside the current X viewport is a separate future mode (`auto-window`, see [ROADMAP.md](../ROADMAP.md)).

### 7.3 Destructive commands and `reset`

- `reset` is reserved for a hard settings reset and is **not** an alias of `fit`. It is a separate future task, not part of Stage 2 (tracked in [ROADMAP.md](../ROADMAP.md) Stage 4, task 4.14).
- The hard reset keeps the dataset and parsing profile, resets presentation, chart style, viewport and table UI to the profile/defaults, and clears annotations only with explicit opt-in.
- Destructive commands use a shared `confirm=true` policy:
  - interactive GUI: show a confirmation dialog when the key is omitted;
  - interactive TTY CLI: ask before running;
  - headless/script/agent input: fail with an actionable hint to rerun with `confirm=true` instead of blocking on a prompt.
- `confirm=true` is an explicit opt-in, not a replacement for validation; a rejected command still changes nothing.

Implementation status: the catalog above implements `fit`, per-axis `auto`/`manual`, and the `axis=`/`axes=` selectors. The hard `reset` and the other destructive commands in §7.3 remain future work.
