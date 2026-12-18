<!--
SPDX-FileCopyrightText: 2026 Paul Bunch
SPDX-License-Identifier: Apache-2.0
-->

# vvv — Command Surface Specification

Unified text command grammar, current command catalog, and interactive completion/hint behavior shared across the terminal CLI (`vvv-app`), the in-GUI command prompt (`vvv-ui`), and future MCP tools. The approved addressing model and rationale live in [commands-model.ru.md](commands-model.ru.md) (RU); this file is the English specification of the current surface.

## 1. Execution Model

All user and programmatic operations go through a single command engine in `vvv-core`:

```text
Terminal CLI (args / stdin, headless) ──┐
In-GUI Prompt (`:`) ────────────────────┼──→ vvv_core::command::parse & execute ──→ CommandOutcome
MCP Adapter (Stage 5) ──────────────────┘
```

- **Single source of truth:** `vvv-core` owns the command AST, parser, `CommandSpec` catalog, and execution against `CoreState`. Neither `vvv-app` nor `vvv-ui` implements separate business logic.
- **Structured metadata for UI, CLI and MCP:** every command is one `CommandSpec` entry with `name`, `aliases`, `syntax`, `summary`, `category`, `positionals`, `options`, `selectors`, `target` class (`Global`, `Targeted`, `DataAndView`), `availability`, and `examples`. `help`, catalog completion, the Level-2 detail card, availability hints, and future MCP schemas read this metadata instead of a second catalog.
- **Structured outcomes:** executing a command returns `Result<CommandOutput, CommandError>` containing:
  - a human-readable status message (shown in the UI status line or printed to `stdout`),
  - an optional structured payload (`status` / `help` data),
  - state-change hints (viewport dirty, annotations dirty, quit requested).
- **Script and batch execution:** `CoreState::execute_script` runs multi-line text, one command per line, skipping blank lines and lines starting with `#`, and stops at the first error. `CoreState::execute_sequence` splits an interactive line on `;` outside double quotes and runs the commands in order (used by the in-GUI command bar); errors do not stop the sequence, while `quit` does. Feeding a command script (`.vvv`, one command per line) or pipe into `vvv` via `stdin` runs the same commands deterministically. A `--stdin` input is a command script, not a session file; session files are Stage 4 work (task 4.13).

## 2. Syntax & Lexical Rules

1. **Line-oriented grammar:**
   ```text
   <command> [positional_arg ...] [key=value ...]
   ```
2. **Case sensitivity:** command names, aliases, option keys, enum values, axis identifiers and boolean synonyms are matched ASCII case-insensitively (`OPEN` and `open` are equivalent; canonical names and keys are lowercase). File paths, string labels, dataset display names and series display names preserve case and match exactly unless a command documents otherwise.
3. **Quoting:** arguments containing whitespace may be wrapped in double quotes (`open "data/my series.csv"` or `vline 1700000000 label="Entry zone"`). `;` inside quotes is literal.
4. **Comments & whitespace:** leading/trailing whitespace is trimmed; blank lines and `# ...` lines are skipped by scripts. On an interactive line (in-GUI command bar), `;` outside quotes separates independent commands; CLI scripts use one command per line. There is no shell expansion, `%{...}` substitution, or focus interpolation.
5. **Logical coordinates:** all axis ranges, pan deltas, and annotation positions use **domain coordinates** (numeric X/Y values or ISO-8601 / Unix timestamps), never screen pixels.
6. **Errors:** parse and validation errors never panic; they return a descriptive `CommandError`. A repeated option key is a parse error (`duplicate option key`), not last-value-wins. Unknown commands and options are ordinary errors; names that are not in the catalog have no compatibility aliases or special hints. Empty list items are rejected. Documented empty values (`color=`, `stack=`, `search=`, `hide=`) reset that setting as described below.
7. **Atomic validation:** commands validate arguments, selectors, targets, values and mark/key compatibility before changing any state; a rejected command changes nothing.

### Command design principles

**Canon.** A command line is `command [positional ...] [key=value ...]`.

- Named options are only `key=value`: no `-o`, no `--option`, no space-separated `key value`.
- The terminal CLI, in-GUI prompt (`:`), scripts, session files and MCP share this one grammar; there is no surface-specific syntax.
- Faster input comes from completion and option hints ([ROADMAP](../ROADMAP.md), Stage 3, task 3.3), never from alternative grammar.

**Positionals are a deliberate exception** for:

- file paths: `open <path>`;
- domain coordinates and numeric operands: `range <min> <max>`, `zoom <factor>`, `pan <dx> [dy]`, `vline <x>`, `hline <y>`, `zone <x1> <x2>`;
- a single name or identifier: `profile-save <name>`, `profile-delete <name>`, `help [command]`.

**Positionals are not allowed** for flags and behaviour settings (`numbers`, `pad`, `label`, `delimiter`, `on-error`, `mark`, `visible`, ...): those are always `key=value`. Do not introduce subcommand-style options (`table numbers`) when `key=value` covers them.

**Booleans and lists.** Booleans accept `true`/`false` plus `1`/`0`, `yes`/`no`. Lists stay comma-separated inside one value (`y=open,high,low`, `axes=x,right`, `series=1,2`). An empty list value or empty item is rejected, except for keys that document an empty value by meaning (`color=`, `stack=`, `search=`, `hide=`).

**Multi-target.** Selectors that accept a comma-separated list (`axes=` and `series=` today; future list-valued selectors follow the same rule) apply the same `key=value` options to every listed target. `chart axes=x,right axis-line=true` draws the X and right axis lines but leaves the left untouched, and `chart series=1,2 mark=bars visible=false` changes both series. This is the same comma-list rule as `open y=2,3,4` and `table hide=a,b`:

- every listed target receives the same values; different values for different targets require separate commands (`chart series=1 mark=bars; chart series=2 mark=line`), not separate blocks in one line;
- a list has no `all` shorthand beyond a selector's own documented values (for example, `axes=all` is an axis selector token, not a list wildcard);
- an unknown, out-of-range or empty list item rejects the whole command before any state changes;
- duplicate targets collapse to their first occurrence and are not applied twice.

**Anti-patterns.** `-l`/`--label`/positional labels for annotations; mixing flag and `key=value` styles in one command; different grammar for GUI and headless.

**Annotation labels.** `label=<text>` (e.g. `vline 42 label=Breakout`, `vline 42 label="Entry zone"`) is the one canonical way to set annotation text, shared by the CLI, the in-GUI command bar, scripts and MCP. A positional label, space-separated `label text`, and short aliases such as `-l`/`--label` are intentionally **not** accepted: they would make `key=value` lines ambiguous. Typing options is accelerated in the GUI by argument/option hints after a space ([ROADMAP](../ROADMAP.md), Stage 3, task 3.3), not by alternative grammar.

### Addressing and selectors

The session focus path lives in `CoreState` (in 0.1.0 it collapses to the active view plus the active chart pane when the view is OHLC). Commands without a selector target the **focused view** and its derived defaults; explicit selectors target the named object without moving focus.

| Selector   | Arity          | Meaning                                                                                                                                                                                                            |
| :--------- | :------------- | :----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `view=`    | one numeric id | Target an existing view by its stable session-scoped `View id`; when omitted, use the focused view. `view=` never moves focus; an unknown or malformed id is an error with no fallback. Global commands reject it. |
| `pane=`    | one numeric id | Chart pane selector inside an OHLC view (`1` primary; `2` the volume pane when `volume=pane` and real volume data exists). In 2.12 only `chart` accepts `pane=`; every other command rejects it.                   |
| `axis=`    | exactly one id | One concrete side (`bottom`, `top`, `left`, `right`) or a group (`x`, `y`, `all`) that resolves to exactly one existing axis. A comma list is rejected.                                                            |
| `axes=`    | comma list     | One or more concrete sides or groups; `x` = `bottom` + `top`, `y` = `left` + `right`, `all` = every existing axis. Duplicates collapse to the first occurrence. `axis=` and `axes=` are mutually exclusive.        |
| `series=`  | comma list     | One or more references to series present on the target view: a view-scoped `Series id` (whole number) or exact display name. Requires a graphical view. Duplicates collapse; ambiguous names or out-of-range ids reject the command. With `dataset=`, every referenced series must belong to that dataset. |
| `dataset=` | one ref        | A `Dataset id` or unique display name. `chart` resolves it among datasets participating in the target view; `table` resolves it among all session datasets.                                                        |

Axis naming is symmetric: concrete sides are `bottom`, `top`, `left`, `right`; groups are `x` (`bottom` + `top`), `y` (`left` + `right`), and `all`. There are at most four axes per view/chart pane, one per side; numbered side axes (`left2`, `right2`, `top2`, `bottom2`) do not exist. The current views have one horizontal axis on the bottom side, so `bottom` and `x` address the same axis, `top` has no axis and is rejected, and `left` targets the generic view's left value axis only. `axis=y` resolves to the single right axis on OHLC views; on a generic view `y` matches two axes and is rejected — use a concrete side or `axes=`. `axis=all` never resolves to one axis and is rejected by single-axis commands; use `axes=`. On OHLC the left value axis is unavailable and targeting it returns a descriptive error (`the left value axis is not available on OHLC datasets; ...`).

**Global vs targeted commands.**

- Global commands: `profile-save`, `profile-list`, `profile-delete`, `layout`, `status`, `table`, `help`, `quit`. They have no view target and reject view selectors (`view=`, `pane=`, `axis=`, `axes=`, `series=`, `group=`, `panel=`); `dataset=` is accepted only by `table` (dataset-addressed) and rejected by the other global commands.
- `open` is a data-and-view command: it registers a dataset and places a result in a view or in the dataset table (§3).
- Targeted commands: `range`, `zoom`, `pan`, `fit`, `pin`, `vline`, `hline`, `zone`, `clear-annotations`, `chart`, `series-add`. Without a selector they target the focused view; `view=` addresses another view without moving focus.
- A command rejects any selector it cannot apply; an unsupported selector is an error, never a silent no-op. `group=` and `panel=` are reserved for Stage 4 and are rejected now.

### Column references

Several options take a column: `open` and `series-add` use this rule for `x`, `y`, `ohlc`, `volume`, `exclude`, and `datetime-column`; `table hide=` uses it for every item. One rule applies everywhere:

- An exact column name that matches exactly one column wins. A name shared by two or more columns is ambiguous and rejected; use the column number instead.
- Otherwise a whole number is a **1-based** column number (`1` is the first column).
- `#` has no special meaning, so a column literally named `#1` is selected by `hide=#1`.

Numeric references are 1-based in every command.

## 3. Command Catalog

The catalog currently has 20 active commands grouped into five categories. Each category starts with a compact table: command, alias, canonical syntax, and a one-sentence description. Commands with options or selectors have detail blocks below the table. The approved view/series lifecycle and list commands in §7.4 are not yet active in the core catalog.

`help` lists the catalog grouped by category with aligned syntax and descriptions; `help <command>` renders the detail from `CommandSpec` metadata: syntax, summary, positionals, options, selectors, examples, aliases and category. The `vvv-core` catalog and this section are kept in sync.

Reserved but **not active** names: `counts` (3.13), `screenshot` (3.17), `cursor` (2.13), `reset` (4.14). The name `views` is not introduced. These names are absent from the catalog and return an ordinary unknown-command error.

### Datasets, series and ids

- **Dataset registry.** Every opened dataset is registered in `CoreState` with a session-scoped `Dataset id` (`1`, `2`, ...), path, content fingerprint, parsing profile, parsed dataset and table. `Dataset id` is never reused after a dataset leaves the registry; gaps are allowed. The display name is the file stem and may repeat; `dataset=` accepts a `Dataset id` or an exact unique display name.
- **Dataset identity.** Identity is `path + fingerprint + parsing options`. Reopening the same file with the same parsing options reuses the registered dataset and its `Dataset id`; opening it with different parsing options creates a new dataset with a new `Dataset id`. Mapping options (`x=`, `y=`, `ohlc=`, ...) are not part of dataset identity: applying another mapping reuses the dataset id and materializes the new mapping for the target view. A reused dataset keeps its registered table and initial dataset; each view owns its own materialized data and series list.
- **View series list.** Each graphical view holds a minimal series list; every series gets a view-scoped `Series id` (`1`, `2`, ...). `Series id` is stable while the series remains on that view and is reused after the view is replaced or a series leaves. A view's display names are separate and may repeat; `series=` accepts a `Series id` or an exact unique display name among the view's series.
- **Dataset table.** The table panel is bound to a dataset, not to the focused graphical view. It shows the last opened dataset by default; `table dataset=<ref>` selects another session dataset explicitly.

### Data & Session

| Command          | Alias | Syntax                                      | Description                                                                     |
| :--------------- | :---- | :------------------------------------------ | :------------------------------------------------------------------------------ |
| `open`           | `o`   | `open <path> [key=value ...]`               | Open a local CSV dataset; visualize only when unambiguous or explicitly mapped. |
| `layout`         | —     | `layout [split=<left\|right\|top\|bottom>]` | Set the global view layout and placement side.                                  |
| `profile-save`   | `ps`  | `profile-save <name>`                       | Save the active parsing profile under a name.                                   |
| `profile-list`   | `pl`  | `profile-list`                              | List saved parsing profiles.                                                    |
| `profile-delete` | `pd`  | `profile-delete <name>`                     | Delete a saved parsing profile.                                                 |

**`open` modes**

`open` never guesses an ambiguous visualization. It has three modes:

1. **Dataset-only.** With no mapping options and no unambiguous automatic case, the file is parsed and validated, the dataset is registered (or reused) and no graphical view is created or changed. The dataset table switches to it, opens, and receives keyboard focus; the structural focus path stays unchanged (or absent when no view existed). The message says the dataset was added/reused and that no view was created. `view=` cannot target a dataset-only open and is rejected. A parse or validation error is a command error, not dataset-only.
2. **Strict automatic visualization.** With no mapping options, visualization happens only for two documented cases:
   - one numeric column with a discrete row-index X and one value series;
   - a two-column table with one recognized datetime column and exactly one numeric column (datetime X and one series).

   Everything else is dataset-only: two numeric columns without time, a time column with several numeric columns, OHLC-like columns without explicit `ohlc=`, ambiguous column kinds or non-strict headers.
   
3. **Explicit mapping.** Any mapping option (`x=`, `x-kind=`, `y=`, `ohlc=`, `volume=`, `exclude=`, `datetime-column=`) makes the mapping explicit; the command requires `y=` or `ohlc=` and performs no guessing. Parsing options (`delimiter`, `comment`, `trim`, `header`, `datetime-format`, `zone`, `epoch`, `number-locale`, `on-error`) configure how the table is parsed and may be combined with automatic or explicit mapping; when only parsing options are present, the automatic rule applies. `datetime-column=` belongs to mapping (it chooses the datetime source column as X); the datetime format/zone/epoch rules remain parsing options.

`profile=<name>` applies a saved parsing profile and is exclusive with inline options. A saved profile stores both sections; if its mapping is non-empty it is treated as explicit mapping, otherwise the automatic rule applies. `profile-save <name>` saves the active profile (set by an `open` with inline options or `profile=`); bare `open` has no active profile. Unknown options, zones, epoch units, axis kinds, `on-error` values, places and splits are rejected.

**Profile and placement options**

| Option    | Values                           | Default                              | Meaning                                                                                |
| :-------- | :------------------------------- | :----------------------------------- | :------------------------------------------------------------------------------------- |
| `profile` | saved profile name               | —                                    | Apply a stored profile; exclusive with inline parsing/mapping options.                 |
| `place`   | `new`, `replace`                 | `new`                                | `new` creates a focused view; `replace` replaces the focused view or explicit `view=`. |
| `split`   | `left`, `right`, `top`, `bottom` | current `layout` (initially `right`) | Placement side for `place=new`; requires explicit `place=new`.                         |

**Parsing options**

| Option            | Values                                          | Default           | Meaning                                                         |
| :---------------- | :---------------------------------------------- | :---------------- | :-------------------------------------------------------------- |
| `delimiter`       | one character, `\t` (tab), or `space`           | auto-detect       | Field separator; `space` splits on whitespace.                  |
| `comment`         | one character; empty disables comments          | `#`               | Lines starting with this character are skipped.                 |
| `trim`            | boolean                                         | `true`            | Trim surrounding whitespace from every field.                   |
| `header`          | boolean                                         | `true`            | Treat the first row as column names.                            |
| `datetime-format` | datetime template                               | auto (ISO-8601)   | Explicit timestamp template for the datetime X source.          |
| `zone`            | `UTC`/`Z`, `+HH`, `+HHMM`, `+HH:MM`, `-HH[:MM]` | `UTC`             | Zone applied when a timestamp carries no offset.                |
| `epoch`           | `seconds`/`s`, `millis`/`ms`                    | — (parse as text) | Read the datetime X column as Unix epoch in this unit.          |
| `number-locale`   | BCP-47 locale such as `ru-RU`; empty resets     | —                 | Decimal-separator locale for numeric cells.                     |
| `on-error`        | `abort`, `ignore`                               | `abort`           | Fail on the first malformed row, or skip it with a row summary. |

**Mapping options**

| Option            | Values                                                                               | Default                 | Meaning                                                                       |
| :---------------- | :----------------------------------------------------------------------------------- | :---------------------- | :---------------------------------------------------------------------------- |
| `datetime-column` | column reference                                                                     | auto                    | Datetime source column used as X (its parsing rules stay in parsing options). |
| `x`               | column reference                                                                     | auto (first column, or row index for the single-column case) | Source column used as X.                 |
| `x-kind`          | `continuous-numeric`, `continuous-datetime`, `discrete-indexed`, `xy`, `categorical` | auto                    | Axis kind for X; classified from data when omitted.                           |
| `y`               | comma-separated column references                                                    | auto (one value column) | Columns plotted as Y series; duplicates and the X column are rejected.        |
| `ohlc`            | comma-separated column references, exactly four in open, high, low, close order      | —                       | Parse a datetime-indexed OHLC bar series instead of Y series.                 |
| `volume`          | column reference                                                                     | —                       | Volume column for OHLC bars; requires `ohlc=`.                                |
| `exclude`         | comma-separated column references                                                    | —                       | Columns ignored by automatic/mapped selection.                                |

`ohlc=` and `y=` cannot be combined; `volume=` requires `ohlc=`; `ohlc=` requires a datetime X axis (set `datetime-column=`, `epoch=`, or `x-kind=continuous-datetime` as needed). `profile=` is an option accepted by `open` alongside placement options; it cannot be combined with inline parsing/mapping options.

**Placement and replacement (2.12).** With a visualization, `place=new` is the default: it creates a new view (the root `View id` 1 when no view exists) and always focuses it. To create an empty view and populate it from an already registered dataset, use `view-open` followed by `series-add` (§7.4). `place=replace` replaces the focused view, or the explicit `view=<id>` target without moving focus; `view=<id>` must reference an existing view and requires an explicit `place=replace` (`view=` without `place=` is an error, and `place=new` with `view=` is an error). If `place=replace` targets no existing view, the root view is created and focused. `split=` is accepted only with an explicit `place=new` (with `place=replace` or without `place=`, it is an error); the default side is the current `layout` (initially `right`). An explicit `split=` also updates the global `layout` and places the new view before or after the focused view (`left`/`top` before, `right`/`bottom` after). Replacement resets every dataset-derived part of the target view: series, viewport, annotations, and the table state (hidden columns and search); the view's chart style and sync scope are preserved. The table switches to the opened dataset. Dataset-only open rejects `view=`, `place=` and `split=`, leaves view contents unchanged and updates the table state to the opened dataset.

```text
open data/daily.csv x=time y=close
open "data/my file.csv" delimiter=; header=false
open data/table.csv
open data/btc.csv x=time ohlc=open,high,low,close volume=volume
open data/btc.csv datetime-column=time epoch=seconds ohlc=2,3,4,5 volume=6
open data/btc.csv profile=btc-daily
open data/day2.csv x=time y=close place=replace view=2
```

Saved profiles live in `profiles.json` under the `vvv` config directory (`$VVV_CONFIG_DIR`, else `$XDG_CONFIG_HOME/vvv` or `~/.config/vvv`, `%APPDATA%\vvv` on Windows). `profile-save` requires an active profile; `profile-list` prints `no saved profiles` or the names; `profile-delete` removes the named profile and clears the active profile when it was that profile.

**`layout` (2.12 interim).** `layout [split=left|right|top|bottom]` sets the one global layout/placement side (default `right`) and reports `layout: <side>`. It is global: positionals, view selectors (`view=`, `pane=`, `axis=`, `axes=`, `series=`), `place=` and unknown keys are rejected; it never changes focus. In 2.12 one side applies to the whole view area: `left`/`right` arrange views horizontally in `view_ids()` order and `top`/`bottom` arrange them as a vertical column. With 0 or 1 views the command sets the side for future opens; an explicit `split=` on `open place=new` also updates this global side. The target tree-layout direction and preliminary `layout` forms are in §7.4.

### Viewport & Navigation

| Command | Alias | Syntax                                      | Description                                                            |
| :------ | :---- | :------------------------------------------ | :--------------------------------------------------------------------- |
| `range` | `r`   | `range <min> <max> [axis=<id>] [view=<id>]` | Set a manual visible range on one axis.                                |
| `zoom`  | `z`   | `zoom <factor> [axis=<id>] [view=<id>]`     | Zoom one axis around its center (`> 1.0` zooms in, `< 1.0` zooms out). |
| `pan`   | `p`   | `pan <dx> [dy] [axis=<id>] [view=<id>]`     | Shift the viewport by logical delta `dx` and optional `dy`.            |
| `fit`   | —     | `fit [axes=<list>] [view=<id>]`             | Fit the selected axes to the drawn series and make them automatic.     |
| `pin`   | —     | `pin [axis=<id>] [view=<id>]`               | Freeze the current visible axis range as manual without refitting.     |

**Selectors — `range`, `zoom`, `pan`, `fit`, `pin`**

| Selector | Values                                                                                                | Default                                           | Meaning                           |
| :------- | :---------------------------------------------------------------------------------------------------- | :------------------------------------------------ | :-------------------------------- |
| `axis`   | `bottom`, `top`, `left`, `right`, `x`, `y`, `all` (single id or group resolving to one existing axis) | `x` for `range`/`zoom`/`pin`; `right` for `pan` Y | Single axis the value applies to. |
| `axes`   | comma-separated sides/groups `bottom`, `top`, `left`, `right`, `x`, `y`, `all`                        | `all`                                             | Axes fitted by `fit`.             |
| `view`   | one `View id`                                                                                         | focused view                                      | Target view without moving focus. |

A command accepts either `axis=` or `axes=`, never both, and only the selectors it documents (`range`, `zoom`, `pan`, `pin` take `axis` and `view`; `fit` takes `axes` and `view`); any other option or selector is rejected. On a timestamp X axis, `range` accepts ISO-8601 datetimes (`YYYY-MM-DD`, `YYYY-MM-DDTHH:MM[:SS[.fff]][Z]`, optional `±HH:MM`); quote a value that contains a space. `pan` on X also accepts a duration made of `s`, `m`, `h`, `d` or `w` segments (`30m`, `1d5h32m`, `-2h30m`); a bare number stays Unix seconds. Y values are always plain numbers; a duration token on a numeric X axis is rejected with `expected a number`.

For `pan`, `dx` always moves X while `dy` moves the right value axis unless `axis=left` selects the left one; `axis=x` with `dy`, and any `axis=` without `dy`, are rejected. `pan 1 -2 axis=left` moves X by 1 and the left value axis by -2.

Symmetric axis rules from §2 apply: `bottom` and `x` are the horizontal axis; `top` has no axis and is rejected; `axis=y` resolves to the single right axis on OHLC and is rejected on generic views; `axis=all` is rejected by single-axis selectors. On OHLC datasets only `x`/`bottom` and `right` exist: `axis=left` returns a descriptive error, `fit axes=all` and `fit axes=y` fit the right axis (plus X for `all`), `fit axes=left` is rejected, and `fit` accepts `axes=bottom,right` etc. Empty list items and unknown axes are rejected.

`range` checks finite bounds with `min < max` before changes. `zoom` requires `factor > 0` and scales the current visible range about its center. Both set the targeted axis to manual. A non-zero `pan` component likewise switches only the targeted axis to manual; panning by X never changes a Y mode, and a Y pan never changes X.

`fit` is the **only** command that returns axes to automatic mode and refits them; it never asks for confirmation. It fits the presentation that is actually drawn, not just raw columns: only visible series are included, `bars` and `area` extend to their `base`, and stacked `bars`/`area` use the running sums. Every selected axis returns to automatic mode and its fitted range. `pin` sets the targeted axis to manual while keeping its current visible bounds unchanged; it does not refit. `range`, `zoom`, `pin` and `fit` have no `mode=` option; an unknown option such as `mode=auto` is rejected as an ordinary unknown option. `pin` is distinct from the future axis-range clamp task (3.16): `pin` changes only the range mode, while a clamp will restrict how far pan/zoom can move.

Auto ranges leave 10% vertical and 3% horizontal air on the plot engines; core fitting adds 3% breathing room per side. An explicit `range`, `zoom`, `pan` (on the moved component) or `pin` leaves the axis manual and shows its requested bounds; the Chart restores its margins only when `fit` returns the axis to automatic. If the whole OHLC span cannot fit at the minimum candle width, the 3% inset may be clamped on one side.

Mouse parity: double-clicking the plot fits the view, double-clicking an axis fits that axis; the fit uses the same auto-range air as `fit` (3% horizontal, 10% vertical). `Shift`+wheel or `Shift`+drag over a value axis pans that axis (left/right on a `Plot`, the right price axis on OHLC), and `Shift`+drag over the X axis pans the time axis. Pan and zoom never re-fit; `fit` is the explicit refit. A vertical pan (`pan … dy`) leaves a value axis manual until a `fit` that includes it.

```text
range 0 100
range 2024-01-02 2024-01-03
range "2024-01-02 03:04:05" "2024-01-03 03:04:05"
range 0 10 axis=right
range 0 10 axis=bottom
zoom 2
zoom 0.5 axis=left
pan 5 -3
pan 1d
pan 1d5h32m
pan -2h30m
pan 1 2 axis=left
fit
fit axes=left,right
fit axes=x,right
pin
pin axis=right
```

### Logical Annotations

| Command             | Alias | Syntax                                                  | Description                                               |
| :------------------ | :---- | :------------------------------------------------------ | :-------------------------------------------------------- |
| `vline`             | `vl`  | `vline <x> [label=<text>] [axis=<id>] [view=<id>]`      | Place a vertical marker line at logical coordinate `x`.   |
| `hline`             | `hl`  | `hline <y> [label=<text>] [axis=<id>] [view=<id>]`      | Place a horizontal marker line at logical coordinate `y`. |
| `zone`              | `zn`  | `zone <x1> <x2> [label=<text>] [axis=<id>] [view=<id>]` | Highlight a logical X interval `[x1, x2]`.                |
| `clear-annotations` | `ca`  | `clear-annotations [view=<id>]`                         | Remove all user annotations from the target view.         |

**Options and selectors — `vline`, `hline`, `zone`, `clear-annotations`**

| Key     | Kind                              | Values and rules               | Default                                     | Meaning                                   |
| :------ | :-------------------------------- | :----------------------------- | :------------------------------------------ | :---------------------------------------- |
| `label` | option (`vline`/`hline`/`zone`)   | text; quote when it has spaces | none                                        | Annotation caption shown with the marker. |
| `axis`  | selector (`vline`/`hline`/`zone`) | `vline`/`zone`: `x` or `bottom` only; `hline`: `left`, `right`, or `y` when it resolves to one axis (right on OHLC; rejected on generic) | `x` for `vline`/`zone`; `right` for `hline` | Axis the annotation is anchored to. |
| `view`  | selector                          | one `View id`                  | focused view                                | Target view; never moves focus.           |

`vline` and `zone` mark the horizontal axis, so `axis=x` or `axis=bottom` is their only accepted value; other sides/groups are rejected. `hline` defaults to the right value axis, accepts `left`/`right`, accepts `axis=y` only when it resolves to one axis (on OHLC it targets right; on a generic view `y` matches both value axes and is rejected), rejects `x`/`bottom`/`top`/`all`, and reports the unavailable left axis on OHLC. On a timestamp X axis, `vline` and `zone` accept ISO-8601 datetimes in the same forms as `range`. `zone` requires `x1 < x2`. `clear-annotations` accepts only `view=`, clears annotations on the target view, and takes no other options or positionals.

```text
vline 42 label=Breakout
vline 42 axis=bottom
vline 2024-01-02T09:30:00 label=Open
hline 3 axis=left
hline 1.25 label=Resistance axis=right
zone 100 200 label="Entry zone"
zone 2024-01-02 2024-01-03 label="Day one"
clear-annotations
clear-annotations view=2
```

### Chart & Series

| Command      | Alias | Syntax                                                                           | Description                                                      |
| :----------- | :---- | :------------------------------------------------------------------------------- | :--------------------------------------------------------------- |
| `chart`      | `c`   | `chart [axes=<selector>] [series=<ref>] [pane=<id>] [view=<id>] [key=value ...]` | Set chart-level and per-series presentation.                     |
| `series-add` | —     | `series-add [view=<id>] dataset=<id\|name> [mapping ...]`                        | Add series from a registered dataset without rereading the file. |

**Selectors — `chart`**

`chart` takes no positional arguments and requires at least one option. Chart-level keys (`axis`, `axis-line`, `grid`, `volume`) control the target view's chart style; series-level keys (`mark`, `color`, `line-width`, `marker-size`, `line-style`, `fill-alpha`, `base`, `step`, `y-axis`, `log`, `stack`, `visible`, `band`) change how one or more loaded series are drawn. Chart- and series-level keys may be combined in one command; series-level keys resolve to `series=` when given, otherwise to the sole series. All values, targets and compatibility rules are validated before any state changes.

| Selector  | Multi-target | Values                                                                     | Default      | Meaning                                                                            |
| :-------- | :----------- | :------------------------------------------------------------------------- | :----------- | :--------------------------------------------------------------------------------- |
| `axes`    | yes          | sides/groups `bottom`, `top`, `left`, `right`, `x`, `y`, `all`             | `all`        | Scopes `axis`, `axis-line` and `grid`; must accompany at least one of those three. |
| `series`  | yes          | `Series id` or unique view display name; comma-separated list              | sole series on the view (or the sole series matching `dataset=`) | Target of series-level keys; requires at least one series-level key. |
| `dataset` | no           | `Dataset id` or unique display name among datasets used by the target view | —            | Limits series selection to that dataset; requires at least one series-level key.   |
| `view`    | no           | one `View id`                                                              | focused view | Target view without moving focus.                                                  |
| `pane`    | no           | `1` (primary) or `2` (volume pane when available)                          | primary pane | Chart pane selector; accepted only by `chart` in 2.12 on OHLC views.               |

`pane=` is accepted only by `chart` in 2.12; every other command rejects it (`<command>: selector `pane=` is not supported by this command`). On a generic view `chart` rejects `pane=` (`pane= is only available on OHLC views`). `pane=1` addresses the primary pane. `pane=2` is available only when `volume=pane` and the OHLC data has real volume data; otherwise it returns an availability error (`chart: pane 2 is not available on the target view`). `pane=` must accompany at least one option applicable to that pane; in 2.12 pane 2 has no view series and no chart-level options of its own, so series-level and chart-level options on `pane=2` are rejected rather than ignored. `chart` with `pane=` and no applicable operation is rejected. Any other unknown option or selector is rejected.

`dataset=` resolves among datasets participating in the target view; a dataset id not used by the view, an unknown name, or a duplicated name is an error. With `dataset=` and no `series=`, the command applies to the series from that dataset; if only one series matches it is selected automatically, otherwise the command is rejected listing the names. With `series=` and no `dataset=`, references resolve across all series of the view. For `series=`, a whole number is a view-scoped `Series id`, otherwise the value must be an exact unique display name among the view's series; ambiguous names, unknown names and out-of-range numbers are rejected. With `dataset=` and `series=`, every referenced series must belong to that dataset. Duplicate references collapse to the first occurrence. `log=true` is rejected when any visible series on that Y side has non-positive values, naming the offending series.

**Chart-level options**

| Option        | Values                                                                                | Default   | Meaning                                                                     |
| :------------ | :------------------------------------------------------------------------------------ | :-------- | :-------------------------------------------------------------------------- |
| `axes`        | `bottom`, `top`, `left`, `right`, `x`, `y`, `all`; comma-separated list               | `all`     | Axis selector for the chart-level keys (`axis`, `axis-line`, `grid`).       |
| `axis`        | `true`/`false`/`auto` (+ `1`/`0`, `yes`/`no`)                                         | `auto`    | Ticks and labels on the selected axes.                                      |
| `axis-line`   | same                                                                                  | `auto`    | Axis line only, independent of ticks, labels and grid.                      |
| `volume`      | `overlay`, `pane`, `off`, plus `true`/`1`/`yes` → `overlay`, `false`/`0`/`no` → `off` | `overlay` | OHLC only: draw volume as an overlay, in its own pane, or hidden.           |
| `volume-size` | finite number `0.05..=0.5`                                                            | `0.25`    | OHLC only: fraction of the visible height used by volume (overlay or pane). |
| `grid`        | same                                                                                  | `auto`    | Grid lines on the selected axes.                                            |

`axes=` is a selector, not a presentation value: it scopes the chart-level keys in the same command and must accompany at least one of `axis`, `axis-line` or `grid`. With `axes=` absent every chart-level key applies to all axes (`all`). `volume=` and `volume-size=` are chart-level, not axis-scoped: they are valid only for an OHLC dataset and cannot accompany `axes=` alone (another axis chart key is required alongside them). `x` and `bottom` target the horizontal axis; `left` and `right` target that value axis; `y` targets both value axes on a generic view and the right axis on OHLC; `all` targets every existing axis. `top` is rejected with `no axis on the top side`; `left` on OHLC is rejected (`left value axis not available`); numbered side axes are not accepted. Axis values in a comma list follow the Multi-target rule; duplicates collapse to the first occurrence.

`auto` restores the derived behavior: the grid follows the axis kind (on for numeric and date axes, off for category axes), labels are shown, and a value axis with no visible series stays hidden. `true`/`false` force the setting on the selected axes, including an otherwise auto-hidden unused side. Axis lines stay hidden under `auto`; `axis-line=true` draws them, and the line is independent of ticks and labels, so `axis=false` with `axis-line=true` draws the line without labels.

`grid` follows the vendor plot's single horizontal grid: `axes=x` toggles only the vertical grid, while `axes=left`, `axes=right` and `axes=y` all set the shared horizontal grid, so they target both value axes. `axes=all` sets both directions. The chart style is view state, so `open` replacement preserves it; every command validates all values, including `axes=`, before any state changes.

**Series-level options**

| Option        | Values                                                    | Default     | Meaning                                                                          |
| :------------ | :-------------------------------------------------------- | :---------- | :------------------------------------------------------------------------------- |
| `series`      | unique series name or `Series id`; comma-separated list   | sole series | Target of the series-level keys.                                                 |
| `mark`        | `line`, `area`, `scatter`, `bars`, `candles`, `ohlc-bars` | `line` (X–Y), `candles` (OHLC) | Mark kind; `candles`/`ohlc-bars` are OHLC-only.               |
| `color`       | `#rrggbb` or `#up,#down`; `color=` clears both            | palette     | Explicit series color(s); an empty side keeps its current color.                 |
| `line-width`  | finite number `> 0`                                       | `2.0`       | Stroke width of lines/area edges; rejected on `scatter`; ignored by `bars`.      |
| `marker-size` | finite number `> 0`                                       | vendor      | Scatter dot diameter; `scatter` only.                                            |
| `line-style`  | `solid`, `dashed`, `dotted`                               | `solid`     | Dash of lines and area edges; ignored by `bars`/`scatter`.                       |
| `fill-alpha`  | finite number in `0.0..=1.0`                              | `0.25` area, `1.0` others | Opacity of fills: `area`, `bars`, `scatter`; ignored by `line`.    |
| `base`        | finite number                                             | `0`         | Base line `area`/`bars` grow from; ignored when stacked and by `line`/`scatter`. |
| `step`        | `true`/`false` (+ `1`/`0`, `yes`/`no`)                    | `false`     | Draw `line`/`area` edges as steps instead of straight segments.                  |
| `y-axis`      | `left`, `right`                                           | `right`     | Value axis the series is measured against (generic views).                       |
| `log`         | `true`/`false` (+ `1`/`0`, `yes`/`no`)                    | `false`     | Logarithmic value axis on this series' side.                                     |
| `stack`       | name; empty clears                                        | overlay     | Bars/area stack group; same name and mark kind add from 0.                       |
| `visible`     | `true`/`false` (+ `1`/`0`, `yes`/`no`)                    | `true`      | Draw the series.                                                                 |
| `band`        | finite number `0 < band <= 1`                             | vendor      | Bar slot fraction; unset keeps the vendor gap.                                   |

**Key support by mark.** `XY` = generic `Plot`; `OHLC` = market chart; `XY+OHLC` = both; `—` = not applicable/rejected on that engine; `XY*` = accepted on Plot and stored without a visual effect.

| Option        | scatter    | line       | area       | bars       | candles    | ohlc-bars  |
| :------------ | :--------- | :--------- | :--------- | :--------- | :--------- | :--------- |
| `color`       | XY+OHLC    | XY+OHLC    | XY+OHLC    | XY+OHLC    | OHLC       | OHLC       |
| `line-width`  | —          | XY+OHLC    | XY+OHLC    | XY*        | —          | —          |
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

`XY*` is stored but has no visual effect for that mark (for example, `stack` on a line); on OHLC the same key is rejected by mark instead. `y-axis`, `stack` and `band` are rejected on OHLC for every mark. `line-width` on `scatter` is rejected on both engines (`use marker-size`), and `marker-size` is rejected outside `scatter`. `volume` is chart-level and independent of `mark` (it applies only to OHLC datasets, which are the only ones with volume).

`stack` is applied by the bar and area renderers: visible series with the same `stack` name and the same mark kind accumulate (positive and negative values separate), and a later series in the stack sits on top. It is a no-op on `line` and `scatter` marks, which store the name but are not stacked, so stacking is currently visible only on `bars` and `area`. Setting `stack` on a `line`/`scatter` series is still stored (so switching to `mark=bars`/`area` later applies it), but the status message flags it as `inactive until mark=bars|area`.

A stack always grows from `0`: `base` is ignored for stacked series (and the status message flags it when `base` or `stack` is set). A series belongs to at most one stack group at a time (setting a new name replaces the old). Stack floors follow the dataset series order, not the order in `series=`; user-defined draw and stack ordering is part of the Stage 4 layer-ordering task (see [../ROADMAP.md](../ROADMAP.md)).

`area` fills between the series and a base line of `0` (the vendor `base_value`, overridable with `base=`); the fill is the up color above the base and the down color below it. `fill-alpha` is the single fill-opacity key for every fill mark: `area` defaults to `0.25`, while `bars` and `scatter` default to `1.0`; `line` has no fill and ignores it. For `area` the edge stays opaque (the vendor fades only the fill); for bars and dots the alpha sits on the fill color. `base` also sets where `bars` start; it is ignored by `line` and `scatter`, and ignored when stacked. `step=true` draws `line` and `area` edges as horizontal-then-vertical steps; the vendor offers only straight or step, not smooth/spline interpolation. `line-width` and `line-style` apply to `line` and `area` edges; on a generic `Plot` they are accepted and stored for other marks without a visual effect (`line-width` on `scatter` is rejected with a hint to use `marker-size`), and on OHLC inapplicable marks are rejected. Per-mark border width/style is a planned vendor patch, see [../ROADMAP.md](../ROADMAP.md) task 3.20.

`chart color=` sets the up color; the optional second value after a comma sets the down color (`color=#26a269,#c01c28`). An empty side keeps the current color (`color=#up` changes only up; `color=,#down` changes only down); only a fully empty `color=` clears both. On OHLC candles the two colors are the up/down candle colors and the volume bars follow the same hues at the theme's translucent volume alpha; on a line/area mark the up color is the line and a down color applies to an area fill below the base. `fill-alpha` sets the candle body/wick opacity, and the close-projection `area`/`bars`/`scatter` fills (it is ignored by `line`, as on Plot); `base` sets the close `area`/`bars` baseline and is ignored by `line`/`scatter`/candles.

`chart mark=candles` is the OHLC default; `mark=ohlc-bars` draws classic OHLC bars from the same data (`mark=ohlc` is accepted as a token synonym for `ohlc-bars`); `mark=line`, `area`, `scatter` and `bars` draw the close projection instead (with native line/area/histogram/points rendering). The volume overlay stays visible across mark switches. `candles`/`ohlc-bars` are rejected on X–Y datasets (`only available for OHLC datasets`).

`histogram` is not a `mark` kind: derived `counts` over an X source and a separate distribution view are planned after 0.1.0 (see [../ROADMAP.md](../ROADMAP.md) Stage 3 and [tasks/stage-3.md](tasks/stage-3.md) tasks 3.13–3.15).

**OHLC datasets.** A dataset opened with `ohlc=` is parsed as OHLC bars and renders candles with a volume overlay on the time-indexed market chart. Annotations, presentation and value-axis commands work as on a `Plot`, with these documented limits:

- `vline`, `hline` and `zone` are drawn by a first-party logical-coordinate overlay; the core `Annotation` model remains the single source of truth and the overlay does not participate in the engine's drawing undo/selection. `vline` and `zone` render in every pane; `hline` and annotation labels render only in the main pane.
- `chart` accepts chart-level `axis`/`axis-line`/`grid`/`volume`/`volume-size` and series-level keys on OHLC with these rules: `mark`, `color`, `fill-alpha`, `visible` and `log` apply to every OHLC mark; `line-width`, `line-style` and `step` apply only to close `mark=line|area`; `base` applies only to close `mark=area|bars`; `marker-size` applies only to `mark=scatter`. Inapplicable keys return a mark-specific error; `y-axis`, `stack` and `band` are rejected for every OHLC mark with `not applicable to OHLC datasets`. `mark=candles` (the default) draws candles and volume; `mark=ohlc-bars` draws OHLC bars; `mark=line|area|scatter|bars` draws the close projection (area fills to `base`, not to the pane bottom). `color` sets the up and optional down color (see above); `fill-alpha` applies to candle bodies/wicks and close `area`/`bars`/`scatter` fills (`line` ignores it); `visible=false` hides the drawn mark without dropping the data. Volume renders as an overlay in the primary pane (`volume=overlay`), its own pane below the price pane (`volume=pane`), or not at all (`volume=off`); boolean synonyms map to overlay/off. `volume=pane` requires real volume data; OHLC data without a volume column rejects it with `chart: volume=pane requires volume data`. `volume-size` sets the fraction of the visible height used by volume (`0.05..=0.5`, default `0.25`) for both overlay and separate pane. A volume pane shares the chart time scale and has its own right price scale; it exists only when real volume data is present. Volume stays drawn across mark switches; `volume=off` hides it independently. `axis-line=false` hides the price or time axis line independently of its labels and gutter; under `auto` the axis lines are hidden, as on Plot.
- The market chart has only the right value axis. `range`, `zoom`, `pan`, `pin` work on `axis=x`/`bottom` and `axis=right` (and `axis=y` resolves to right); `axis=left` returns a descriptive error. `fit` keeps working on `axes=all`, `axes=x`, `axes=right` and `axes=y` (right only), while explicit `fit axes=left` is rejected. `chart`'s `axes=y` targets the right axis; `axes=top` is rejected. `hline` accepts `right` and `y` (right); `left` is rejected.
- Cursor/crosshair modes are the separate pre-release task (2.13); the snapping crosshair is not part of this parity slice.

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
chart series=ohlc mark=candles
chart series=ohlc mark=ohlc-bars
chart volume=false
chart axes=x axis-line=true
chart view=2 dataset=daily series=close mark=area
chart series=close color=
chart volume=pane volume-size=0.35
chart volume=overlay
chart pane=1 series=1 mark=line
```

**`series-add`**

`series-add [view=<id>] dataset=<id|name> [x=<col>] [x-kind=<kind>] y=<col>[,<col>...]` adds `plot`/generic series from an already registered dataset to a view; the `chart`/OHLC form uses `ohlc=<o,h,l,c> [volume=<col>]`. `exclude=` and `datetime-column=` are accepted mapping keys. `dataset=` is required and resolves by `Dataset id` or unique display name among session datasets. `view=` targets an existing view without moving focus; an unknown view is an error. Mapping must match the target view type (`plot` takes `y=`, `chart` takes `ohlc=`). The companion planned commands `series-remove` and `series-list` are specified in §7.4.

| Key / selector    | Kind     | Values                                                                               | Default      | Meaning                                                 |
| :---------------- | :------- | :----------------------------------------------------------------------------------- | :----------- | :------------------------------------------------------ |
| `view`            | selector | one `View id`                                                                        | focused view | Target view without moving focus.                       |
| `dataset`         | selector | `Dataset id` or unique display name among session datasets                           | — (required) | Registered dataset supplying the series.                |
| `x`               | mapping  | column reference                                                                     | auto         | Source column used as X.                                |
| `x-kind`          | mapping  | `continuous-numeric`, `continuous-datetime`, `discrete-indexed`, `xy`, `categorical` | auto         | Axis kind for X.                                        |
| `y`               | mapping  | comma-separated column references                                                    | —            | Generic/Plot Y series; requires the non-OHLC form.      |
| `ohlc`            | mapping  | comma-separated column references, exactly four in open, high, low, close order      | —            | OHLC bars for a Chart view; requires a datetime X axis. |
| `volume`          | mapping  | column reference                                                                     | —            | Volume column for OHLC bars; requires `ohlc=`.          |
| `exclude`         | mapping  | comma-separated column references                                                    | —            | Columns ignored by mapped selection.                    |
| `datetime-column` | mapping  | column reference                                                                     | auto         | Datetime source column used as X.                       |

Parsing options (`delimiter`, `header`, `trim`, `comment`, `datetime-format`, `zone`, `epoch`, `number-locale`, `on-error`, `profile`) are rejected: `series-add` reads only the registered `DatasetEntry.table` plus the dataset's parsing profile and never rereads the file. Selectors other than `view=` and `dataset=` (`pane=`, `axis=`, `axes=`, `series=`, `group=`, `panel=`) are rejected. In 2.12 a non-empty view shows one dataset (cross-dataset series are task 3.11); mixing OHLC bars and non-OHLC series on one view is rejected. An exact duplicate (same dataset and same series name/column) is rejected atomically. Each new series gets the smallest free view-scoped `Series id`; the new series are added synchronously to the view's series list and materialized data, with default presentation (OHLC marks default to candles), and focus does not change. The success message names the added series and ids, e.g. `added b (2) to view 1`.

```text
series-add dataset=1 x=x y=b
series-add view=2 dataset=daily x=time y=open,high
series-add dataset=1 ohlc=open,high,low,close volume=volume
```

**Planned series and view commands.** `series-remove`, `series-list`, `dataset-list`, `view-open`, `view-close`, `view-focus` and `view-list` are approved in the model and documented with syntax/examples in §7.4; they are not yet in the active catalog.

### Views, Layout and Synchronization (2.12)

- **Layout.** `layout` and `open place=new` share one global side (`left|right|top|bottom`, default `right`). `left`/`right` arrange views in a horizontal row in `view_ids()` order; `top`/`bottom` arrange them in a vertical column. In the UI views are laid out by this side; with 0–1 views the side is stored for future opens.
- **Synchronization.** Separate graphical views synchronize X only: it is always enabled for graphical views with a compatible X `AxisKind`; left and right value axes stay independent. The source is the view whose live state is recorded (`CoreState::record_engine_view_state_for`); its enabled axes propagate to compatible peers, and peers are never read back, so there is no echo or feedback loop. `SyncScope { x, left, right }` is stored per view as an extension for future selective axis synchronization; no sync management command exists in 2.12.
- **UI input routing.** Pointer/wheel/pinch input goes to the view under the cursor; a drag stays with the view that captured it; keyboard input goes to the focused view; a click activates a view; an open command prompt blocks views from receiving input.

### Introspection & Control

| Command  | Alias  | Syntax                                  | Description                                                          |
| :------- | :----- | :-------------------------------------- | :------------------------------------------------------------------- |
| `status` | `info` | `status`                                | Report datasets, focus, axis, point count, viewport and annotations. |
| `table`  | `t`    | `table [dataset=<ref>] [key=value ...]` | Toggle or configure the read-only dataset table panel.               |
| `help`   | `?`    | `help [command]`                        | List available commands or show one command in detail.               |
| `quit`   | `q`    | `quit`                                  | Exit the application or terminate `stdin` batch execution.           |

**Selectors and options — `table`**

Bare `table` toggles the panel; any option or `dataset=` implies the panel is shown. Options and selectors are validated before any state changes; legacy positional forms (`table numbers`, `table pad 2`) are rejected. View selectors (`view=`, `pane=`, `axis=`, `axes=`, `series=`, `group=`, `panel=`) are rejected: the table is a dataset-addressed UI panel, not a graphical view.

| Key       | Kind     | Values                                              | Default | Meaning                                                                      |
| :-------- | :------- | :-------------------------------------------------- | :------ | :--------------------------------------------------------------------------- |
| `dataset` | selector | `Dataset id` or unique display name; empty rejected | last opened dataset | Dataset shown in the table panel. Selecting another dataset resets hidden columns and search; it does not change view focus. |
| `numbers` | option   | `true`/`false`, `1`/`0`, `yes`/`no`                 | `true`  | Show the 1-based original row-number gutter.                                 |
| `pad`     | option   | integer `>= 1`                                      | `2`     | Blank character cells between columns.                                       |
| `hide`    | option   | comma-separated column references; empty shows all  | none    | Replace the hidden-column set; columns not listed stay visible.              |
| `search`  | option   | text; empty clears; quote to include spaces         | empty   | Replace the row filter with a case-insensitive substring over visible cells. |

`hide=` is declarative: it replaces any previous set, including columns hidden through the header click or column menu, and requires a dataset in the table; an empty item or unknown/ambiguous column rejects the command. `search=` works without a dataset filter requirement and is independent of column visibility. The hidden-column set and search string are core state, so the panel, the CLI, and future MCP read and write the same values. `open` selects the opened dataset in the table and clears both hidden columns and search with the rest of the table state.

`status` is global and takes no options, positionals or selectors; `help` takes an optional command name and no options/selectors; `quit` takes no arguments or selectors.

```text
table
table dataset=2
table dataset=daily hide=open numbers=false
table numbers=false pad=3 hide=time,volume search=breakout
table search="open high"
table search=
```

### Output Conventions

`status` prints one `field: value` per line in this order:

| Field         | Content                                                                                      |
| :------------ | :------------------------------------------------------------------------------------------- |
| `dataset`     | Dataset path of the focused view, or `<none>`.                                               |
| `datasets`    | Registered datasets as `id=name path` entries separated by `; `, with ` displayed` appended when the dataset feeds series in the focused view or is shown in the open table panel; `<none>` when empty. |
| `focus`       | Compact focus coordinates (`v:<id>`, optional `p:<id>` for a non-primary pane), or `<none>`. |
| `axis`        | Axis kind (`continuous-numeric`, `continuous-datetime`, `discrete-indexed`, `xy`, `categorical`) of the focused view, or `<none>`. |
| `series`      | Loaded series names in mapping order; omitted when there are none.                           |
| `data`        | Exact domain bounds as `x [min, max] y [min, max]`; omitted when no data is loaded.          |
| `points`      | Loaded point count.                                                                          |
| `annotations` | Number of user annotations on the focused view.                                              |
| `viewport`    | Current logical viewport as `x [min, max] y [min, max]`.                                     |
| `view`        | Per-axis modes and ranges; an OHLC view prints `left n/a on OHLC`.                           |

On a timestamp X axis, X bounds in `data`, `viewport` and `view` are printed as UTC ISO-8601 (`2024-01-02T03:04:05Z`); Y bounds stay numbers.

`help` groups commands by category and aligns syntax and description into two columns; `help <command>` adds positionals, options, selectors, examples, aliases and category, all generated from `CommandSpec`. Unknown commands return `unknown command: <name>` from the core; the terminal CLI prints `error: <message>` followed by a separate `hint:` line pointing to `-h/--help` (CLI usage) and `help` (DSL commands). `help <unknown>` returns an error beginning `help: unknown command`. The GUI shows the returned error in the status bar.

## 4. Terminal CLI (`vvv-app`) Contract

- **Bare `vvv` opens the GUI.** Every other invocation is headless: it executes commands, prints their results to `stdout`, exits, and never opens a window.
- **Single command:** `vvv open data/btcusd.csv` runs the command, prints its message, and exits. Headless state is fresh per invocation; multiple commands that share state go through `exec`, `-c` or `--stdin`.
  ```sh
  vvv open data/btcusd.csv
  ```
- **Multiple commands via `exec`:** `exec` takes one command line per argument and runs them in order in one state.
  ```sh
  vvv exec "open data/btcusd.csv x=time y=close" "range 100 500" "status"
  ```
- **One command line via `-c` / `--command`:**
  ```sh
  vvv -c "open data/sample.csv x=x y=y"
  ```
- **Batch / pipe via `stdin`:** the input is a command script (one command per line, `#` comments allowed), not a session file. A script stops at the first error.
  ```sh
  vvv --stdin << 'EOF'
  open data/sample.csv x=x y=y
  vline 42 label="Breakout"
  status
  EOF
  ```
- **`--headless`** is accepted before any command form for explicitness; commands are headless whether or not it is present.
- **GUI entry point:** run bare `vvv` and open a dataset with `:open <path>`. There is no `vvv <file>` GUI shortcut and no `--session` flag; a stateful session-file entry point (`vvv <session-file>`) belongs to Stage 4 sessions (task 4.13).
- **Path-like positional hint:** `vvv data.csv` returns a hint to run `vvv` and open it with `:open data.csv`, or to run `vvv open data.csv`, instead of reporting a bare unknown command.
- **Unknown commands:** the core returns `unknown command: <name>`; the CLI prints `error: unknown command: <name>` to `stderr` and a separate ``hint: run `vvv --help` for CLI usage, or `vvv help` for the command list`` line. No special hints exist for commands that are not in the catalog.
- **Exit codes:** `0` when all commands succeed; non-zero on parse/execution failure (printing the error message to `stderr`).

## 5. In-GUI Command Prompt (`vvv-ui`)

The command bar is the `vvv-ui` presentation of the same engine. Its layout, states, candidate popup, detail card, and key handling are specified in [command-bar-ui.md](command-bar-ui.md); this section summarizes the contract.

1. **Modal Command Bar (`:`):**
   - Pressing `:` when the chart has focus opens the command line. `:` is the single activation key; it moves the transient keyboard focus to the input without changing the structural focus path.
   - `Esc` cancels and closes the prompt without modifying state; `Enter` executes the line against the existing focus path and records it in session command history (`Up` / `Down` cycles history).
   - A line may contain several commands separated by `;` outside quotes; they run in order, each outcome is shown, errors do not stop the line, and `quit` does.
2. **Candidate Popup and Detail Card:**
   - As the user types after `:`, a multi-column candidate popup appears above the bottom panel. Level-1 entries show only canonical command names; aliases, syntax, and descriptions live in the Level-2 detail card.
   - Candidates are filtered against `vvv_core::command::catalog()` (`CommandSpec` list) by prefix first, then substring match across canonical names and aliases.
   - `Tab` / `Shift+Tab` (also `Ctrl+N` / `Ctrl+P`) select the next/previous candidate and substitute its canonical name into the input. There is no separate accept step: continue with a space and arguments, or press `Enter`.
   - The Level-2 card is rendered from the highlighted `CommandSpec`: summary, syntax args, aliases and the availability reason; option details stay in `help <command>`.
3. **Availability and Help:**
   - Availability comes from `CommandSpec::availability` / `CommandSpec::unavailable_reason(&CoreState)` (`Always`, `NeedsAnnotations`, `NeedsProfile`); unavailable commands stay visible and dimmed and execution still validates in the core.
   - The status bar shows the last command outcome, compact focus coordinates, and live chart context; it does not permanently display key-binding hints.
   - `help` details and the command reference are generated from the same `CommandSpec` metadata.

## 6. Current Implementation Boundaries

- **Core:** `vvv-core` implements the command AST, parser (`parse`, `split_sequence`), `CommandSpec` catalog with metadata, and `CoreState::execute` / `execute_sequence` / `execute_script`, including focus/address resolution, dataset registry, per-view series list, parsing profiles, dataset table and presentation. Unit and integration tests cover valid commands, aliases, quoting, comments, selectors, open modes, datasets, axes, range/fit/pin and error cases.
- **CLI:** `vvv-app` wires argument commands, `-c`/`--command`, `exec`, `--stdin` and bare-GUI launch against the same engine; headless integration tests cover the CLI paths.
- **GUI:** `vvv-ui` provides the prompt state/filtering helpers and temporary overlays (Level-1/Level-2) backed by the `CommandSpec` catalog, with focus coordinates in the status/command bar.
- **File I/O:** CSV loading, parsing-profile stores and dataset tables are implemented directly; there are no stub file-I/O hooks for `open`.
- **Views and layout (2.12):** `CoreState` owns multiple views, the global layout side, per-view series/data/chart style/sync scope, `layout`, `series-add`, `open place=new`/`place=replace`/`split=` and `chart` pane/volume options. `vvv-ui` renders one `ChartRenderer` per view with shared GPU resources (`ChartGpu`) and routes input by pointer/focus. The single global side is an interim 2.12 layout; the approved target is the view layout tree and preliminary `layout` forms in §7.4 (Group B).
- **Deferred:** session file format and persistence belong to Stage 4 (task 4.13); reserved names (`counts`, `screenshot`, `cursor`, `reset`) are not in the catalog yet; `pane=` is accepted only by `chart` in 2.12; cross-dataset series in one view are task 3.11; selective axis sync commands are future work (`SyncScope` flags are stored per view, only X syncs); `views` is not introduced.

## 7. Approved Command-Model Decisions

These decisions are implemented in the catalog above and in `vvv-core` (2.11.3, extended by 2.12): flat selectors, the default focus target, global-vs-targeted rules, `range`/`fit`/`pin`, symmetric axis names, the dataset registry and dataset table, strict `open` modes, and `CommandSpec` metadata. Task 2.12 adds `layout`, `series-add`, `open` placement defaults, `chart` pane/volume modes and X-only core `ViewState` synchronization. The approved model also adds the view/series lifecycle and list commands in §7.4, the view-kind names `plot`/`chart`, and the preliminary tree-layout direction; these are not yet active. The hard `reset` in §7.3 remains a future task.

### 7.1 Axis selectors

Axes are first-class targets, but the verb stays short. Two selectors encode intent and arity:

| Selector              | Arity       | Used by        | Meaning                                      |
| :-------------------- | :---------- | :------------- | :------------------------------------------- |
| `axis=<id>`           | exactly one | `range`, `zoom`, `pan` (Y component), `pin`, `vline`, `hline`, `zone` | The single concrete side axis (`bottom`, `top`, `left`, `right`), or a group `x`/`y` that resolves to exactly one existing axis. |
| `axes=<id>[,<id>...]` | one or more | `chart`, `fit` | Apply the same setting to every listed axis. |

Rules:

- A command accepts either `axis=` or `axes=`, never both.
- `axis=` rejects a comma list; `axes=` accepts a comma-separated list and collapses duplicate axes to the first occurrence.
- `chart` keeps `axes=`; `fit` uses `axes=`; single-value view and annotation commands use `axis=`.
- Defaults: horizontal commands use `x` (the single horizontal axis wherever it is placed); `pan` Y defaults to `right`.
- Axis identifiers are symmetric for X and Y: concrete sides `bottom`, `top`, `left`, `right`; groups `x` = `bottom` + `top`, `y` = `left` + `right`, and `all` = every existing axis. There are at most four axes per view/chart pane, one per side; numbered side axes such as `left2`, `right2`, `top2`, `bottom2` are not planned. `bottom` and `top` are placement sides, not a "main" axis: the single logical X axis may sit at either side and is addressed by `x` regardless of placement. Different series units are handled by a linear transform or percentage/indexed normalization, not by extra axes. In `axis=`, a group token is accepted only when it resolves to one existing axis; otherwise use a concrete side or `axes=`. Currently the horizontal axis is on the bottom (`bottom`/`x`), `top` has no axis and is rejected, and on OHLC the left axis is unavailable (`axis=left` is rejected; `axis=y` resolves to `right`).

```text
chart axes=x,right grid=false
fit axes=left,right
range 0 10 axis=right
range 0 10 axis=bottom
hline 1.25 axis=left
vline 42 axis=x
pin axis=right
```

### 7.2 Range, fit and pin commands

- `fit [axes=...]` auto-fits the selected axes (default: all) and returns them to automatic mode. It never asks for confirmation. It is the only command that returns an axis to automatic mode and refits.
- `range <min> <max> [axis=]` sets an explicit manual range; `zoom` and `pan` set only the targeted axis to manual. `pan` by X never changes a Y mode, and a Y pan never changes X.
- `pin [axis=]` freezes the current visible range of the targeted axis as manual without changing its bounds and without refitting. It is distinct from the future axis-range clamp (task 3.16): `pin` changes only the mode, while a clamp will constrain how far pan/zoom may move.
- `range`, `zoom`, `fit`, `pin` and `pan` have no `mode=` option; any unknown option is rejected as an ordinary unknown option.
- Range modes are per axis and live in core state now; they will be persisted with the viewport in sessions.
- `auto` currently means the vendor `AxisRange::Auto` over all visible data. Fitting Y to only the data inside the current X viewport is a separate future mode (`auto-window`, see [ROADMAP.md](../ROADMAP.md)).

### 7.3 Destructive commands and `reset`

- `reset` is reserved for a hard settings reset and is **not** an alias of `fit`. It is a separate future task, not part of Stage 2 (tracked in [ROADMAP.md](../ROADMAP.md) Stage 4, task 4.14).
- The hard reset keeps the dataset and parsing profile, resets presentation, chart style, viewport and table UI to the profile/defaults, and clears annotations only with explicit opt-in.
- Destructive commands use a shared `confirm=true` policy:
  - interactive GUI: show a confirmation dialog when the key is omitted;
  - interactive TTY CLI: ask before running;
  - headless/script/agent input: fail with an actionable hint to rerun with `confirm=true` instead of blocking on a prompt.
- `confirm=true` is an explicit opt-in, not a replacement for validation; a rejected command still changes nothing.

Implementation status: the catalog above implements `fit`, per-axis automatic/manual behavior through `fit` and `pin`, and the `axis=`/`axes=` selectors. The hard `reset` and the other destructive commands in §7.3 remain future work; the planned `view-close` uses this policy.

### 7.4 View and series lifecycle commands (approved model; not yet active)

Semantics are defined in [commands-model.ru.md](commands-model.ru.md) (§4.6, §7.5–§7.6); this section records the approved command forms and examples only.

```text
view-open [type=plot|chart] [split=left|right|top|bottom]
view-focus <id> [pane=<id>]
view-close [view=<id>] [confirm=true]
view-list
dataset-list
series-list [view=<id>]
series-remove [view=<id>] series=<list> [dataset=<ref>]
```

```text
view-open type=plot split=right
series-add dataset=1 x=x y=close
view-focus 2 pane=1
view-list
dataset-list
series-list view=2
series-remove view=2 series=close
view-close view=2 confirm=true
```

- `view-open` creates an empty focused view (`type=plot` default, `type=chart` for the market chart; `split=right` default) and never touches files or registered datasets; `series-add` populates it.
- `view-focus <id> [pane=<id>]` is the only command whose explicit id activates a view and moves the structural focus path; `pane=` is valid only on an OHLC view and an existing pane.
- `view-close` uses the shared `confirm=true` policy in §7.3; closing a view removes its view-series and annotations, frees `Series id`s and keeps datasets.
- `dataset-list`, `view-list` and `series-list` are read-only; `series-list` takes `view=` without moving focus; CLI prints their multi-line result and the GUI shows it in a temporary overlay.
- `view` kinds are `plot` and `chart` (later `table`/dataset and series table views); OHLC is a dataset kind, not a view kind.

**Layout (preliminary direction).** The target layout is a tree of view leaves and split nodes; the current 2.12 single global side is interim. Preliminary forms (exact keys and ratios to be refined in Group B):

```text
layout view=<id> move=left|right|top|bottom [relative-to=<view-id>]
layout [view=<id>] ratio=<0.01..=0.99>
```

`open place=new split=` and `view-open split=` split the focused view's cell and insert the new view beside it; mouse dragging a separator updates the same core ratio. `place=` is not accepted by `layout`.
