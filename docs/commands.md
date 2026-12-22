<!--
SPDX-FileCopyrightText: 2026 Paul Bunch
SPDX-License-Identifier: Apache-2.0
-->

# vvv — Command Reference

English reference for the unified command surface: syntax, command catalog, option tables and examples. Shared grammar, addressing, lifecycle and approved model rules live in [commands-model.ru.md](commands-model.ru.md) (RU); GUI presentation and key handling live in [command-bar-ui.md](command-bar-ui.md); layering and engine boundaries live in [architecture.md](architecture.md). Current status and deferred work are tracked in [ROADMAP.md](../ROADMAP.md).

Status markers in §3: *planned* = approved in the model but not yet in the active code catalog; *interim* = active in code but scheduled for replacement or refinement.

## 1. Execution Model

- **One engine.** All user and programmatic operations go through a single command engine in `vvv-core`: the terminal CLI (`vvv-app`), the in-GUI `:` prompt (`vvv-ui`), scripts, sessions and future MCP tools share one parser/dispatcher and one catalog. Neither `vvv-app` nor `vvv-ui` implements separate business logic.
- **Metadata-driven surface.** Every command is one `CommandSpec` entry (`name`, `aliases`, `syntax`, `summary`, `category`, `positionals`, `options`, `selectors`, target class, `availability`, `examples`). `help`, completion, the Level-2 detail card, availability hints and future MCP schemas read this metadata instead of a second catalog (model §9).
- **Structured outcomes.** Executing a command returns a human-readable message (status line or `stdout`), an optional structured payload (`status` / `help` data / lists), and state-change hints (viewport dirty, annotations dirty, quit requested).
- **Scripts and sequences.** A command script is one command per line, skipping blank lines and `#` comments, and stops at the first error; an interactive line runs commands separated by `;` outside double quotes in order — errors do not stop the sequence, `quit` does (§5). `--stdin` input is a command script, not a session file (sessions are Stage 4, task 4.13).

## 2. Syntax & Common Key Groups

```text
<command> [positional ...] [key=value ...]
```

Complete lexical and addressing rules: [commands-model.ru.md](commands-model.ru.md) §1–§3. Short reference:

- Command names, aliases, option keys, enum values, axis identifiers and boolean synonyms are matched ASCII case-insensitively; canonical names/keys are lowercase. File paths, labels, dataset display names and series display names preserve case and match exactly unless documented otherwise.
- Arguments with whitespace use double quotes (`open "data/my file.csv"`, `vline 42 label="Entry zone"`); `;` inside quotes is literal. Leading/trailing whitespace is trimmed; blank lines and `# ...` lines are skipped in scripts. No shell expansion, `%{...}` substitution or focus interpolation.
- All ranges, pan deltas and annotation positions use **domain coordinates** (numbers or ISO-8601 / Unix timestamps), never screen pixels.
- Positionals are only for file paths (`open <path>`, `screenshot <path>`), domain coordinates/numeric operands (`range`, `zoom`, `pan`, `vline`, `hline`, `zone`), and a single name/id (`profile-save`, `profile-delete`, `view-focus`, `help`). Flags and settings are always `key=value`; annotation text is always `label=`.
- Parse/validation errors never panic and are validated atomically before any state changes; unknown commands/options are ordinary errors; no accepted-but-ignored behavior (model §1.2).

| Shared group                     | Form | Canonical rules |
| :------------------------------- | :--- | :-------------- |
| `<bool>`                         | `true`/`false`, `1`/`0`, `yes`/`no`; enum-mapped keys document synonyms inline (e.g. `volume`) | model §1.3 |
| Lists                            | comma-separated inside one value (`y=open,high,low`, `series=1,2`); duplicates collapse to first occurrence; empty items rejected except documented reset keys (`color=`, `stack=`, `search=`, `hide=`, `comment=`, `number-locale=`) | model §1.3 |
| `confirm=true`                   | destructive-command opt-in: GUI dialog / TTY ask / headless error with hint when omitted; does not replace validation | model §1.3 |
| `place=new\|replace`             | placement for the `open` result (visualizing `plot`/`chart` or dataset-only `table` view); default `new`; `view=` requires explicit `place=replace`; rejected by `layout`/`view-add` | model §1.3 |
| `split=left\|right\|top\|bottom` | placement side for `open place=new` and `view-add`, and default placement side for `layout split=`; default `right` (or current `layout` side); explicit `split=` splits the focused view's cell without changing the default | model §1.3, §7.6 |
| Selectors                        | `view=`, `pane=`, `axis=`, `axes=`, `series=`, `dataset=` (flat `key=value` only) | model §2.3 |
| Axes                             | sides `bottom`, `top`, `left`, `right`; groups `x` = `bottom`+`top`, `y` = `left`+`right`, `all`; `axis=`/`axes=` mutually exclusive; no numbered axes | model §2.3 |
| Column references                | exact unique column name, else 1-based column number; `#` has no special meaning; used by `open`, `series-add`, `table hide=` | model §1.4 |

**Selectors (summary).**

| Selector   | Arity           | Meaning |
| :--------- | :-------------- | :------ |
| `view=`    | one numeric id  | Target an existing view by stable session-scoped `View id`; omit for focused view. Never moves focus; unknown/malformed id is an error. Global commands reject it. |
| `pane=`    | one numeric id  | Chart pane inside an OHLC view (`1` primary; `2` volume pane when an OHLC series sets `volume=pane` and real volume data exists). Accepted by `range`/`zoom`/`pan`/`fit`/`pin` (the selected pane's right scale; X is shared), `hline` (horizontal annotation on that pane's right scale; omitted means the target view's active pane), `clear-annotations` (pane-scoped clear), `view-style` (pane chrome and ratio) and `series-style` (pane with view series; currently only pane 1). Generic/table views reject it. |
| `axis=`    | exactly one id  | One concrete side (`bottom`, `top`, `left`, `right`) or a group (`x`, `y`, `all`) resolving to exactly one existing axis; comma list rejected. |
| `axes=`    | comma list      | One or more sides/groups; duplicates collapse to first occurrence; mutually exclusive with `axis=`. |
| `series=`  | comma list      | References to series present on the target view: view-scoped `Series id` (whole number) or exact display name; requires a graphical view. |
| `dataset=` | one ref         | `Dataset id` or unique display name; scope depends on the command (session datasets for `series-add`/`series-remove`/`table`; datasets in the target view where documented). For targeted `table`, `dataset=` initializes an `empty` view as `table` or switches a table view's dataset. `series-style` does not accept it yet (model §4.4). |

## 3. Command Catalog

`help` lists the catalog grouped by category with aligned command names and descriptions; `help <command>` renders syntax, summary, positionals, options, selectors, examples, aliases and category from `CommandSpec`. Active rows mirror the `vvv-core` catalog; *planned* and *interim* markers distinguish approved model forms from the current implementation.

Reserved but **not active** names: `counts` (3.13), `screenshot` (3.17), `reset` (4.14). `views` is not introduced. Reserved names are absent from the catalog and return an ordinary unknown-command error.

Dataset/series identity and resolution rules: [commands-model.ru.md](commands-model.ru.md) §4.

### 3.1 Data & Session

| Command          | Alias | Syntax                        | Description |
| :--------------- | :---- | :---------------------------- | :---------- |
| `open`           | `o`   | `open <path> [key=value ...]` | Open a local CSV dataset; visualize only when unambiguous or explicitly mapped. |
| `profile-save`   | `ps`  | `profile-save <name>`         | Save the active parsing profile under a name. |
| `profile-list`   | `pl`  | `profile-list`                | List saved parsing profiles. |
| `profile-delete` | `pd`  | `profile-delete <name>`       | Delete a saved parsing profile. |
| `dataset-list`   | —     | `dataset-list`                | List session datasets (`Dataset id`, display name, path, displayed flag, parsing profile). |
| `table`          | `t`   | `table [view=<id>] [dataset=<ref>] [key=value ...]` | Configure a targeted dataset table view: dataset, row numbers, column gap, hidden columns and search. |

`table` targets the focused view or `view=<id>` and never moves focus. The target must be an `empty` or `table` view: on `empty`, `dataset=` initializes a `table` view; on `table`, another `dataset=` switches the shown dataset and resets hidden columns and search (row numbers and pad stay). A graphical target (`plot`/`chart`) is rejected without mutation. Bare `table` and options without `dataset=` on an empty view are errors; positionals (`table numbers`, `table pad 2`) are rejected. Only `view=` and `dataset=` selectors are accepted. `numbers=`, `pad=`, `hide=` and `search=` configure the view's table state: `hide=` is declarative and replaces the hidden set (empty shows all); `search=` replaces the case-insensitive substring filter over visible cells (empty clears) and is independent of column visibility. State is per view in core. Dataset-only `open` creates or replaces a placed `table` view, and visual `open` never mutates existing table views. Full table-view behavior: model §5 and §7.1.

| Key       | Kind     | Values                                              | Default | Meaning |
| :-------- | :------- | :-------------------------------------------------- | :------ | :------ |
| `view`    | selector | one `View id`                                       | focused view | Target view without moving focus; must be `empty` or `table`. |
| `dataset` | selector | `Dataset id` or unique display name; empty rejected | current table dataset | On `empty`, initializes a `table` view with this dataset; on `table`, switches dataset and resets hidden columns and search. |
| `numbers` | option   | boolean                                             | `true`  | Show the 1-based original row-number gutter. |
| `pad`     | option   | integer `>= 1`                                      | `2`     | Blank character cells between columns. |
| `hide`    | option   | comma-separated column references; empty shows all  | none    | Replace the hidden-column set; columns not listed stay visible. |
| `search`  | option   | text; empty clears; quote to include spaces         | empty   | Replace the row filter with a case-insensitive substring over visible cells. |

```text
table dataset=daily hide=open numbers=false
table view=2 search="open high"
```

**`open` modes** (full rules: model §7.1)

| Mode | Trigger | Result |
| :--- | :------ | :----- |
| Dataset-only | No mapping options and no unambiguous automatic case | Parse/validate, register or reuse dataset; create or replace a placed `table` view using standard placement (`place=new` default, `place=replace`, `view=` with replace, `split=` with new) and focus it with keyboard focus on the table; no `plot`/`chart` view is created or changed (unless `place=replace` explicitly replaces one). Message: `opened <path>: dataset <id> added\|reused; table view <id> created\|replaced`. Parse/validation error is a command error, not dataset-only. |
| Strict automatic | No mapping options; exactly one numeric column with discrete row-index X, or recognized datetime column + exactly one numeric column | Datetime X and one series (or indexed X and one numeric series) are visualized; everything else (two numeric columns without time, time + several numeric columns, OHLC-like columns without `ohlc=`, ambiguous kinds/non-strict headers) is dataset-only. |
| Explicit mapping | Any mapping option (`x=`, `x-kind=`, `y=`, `ohlc=`, `volume=`, `exclude=`, `datetime-column=`) | Requires `y=` or `ohlc=`; no guessing. Parsing options may combine with auto or explicit mapping; parsing options alone use the automatic rule. |

**Profile and placement options**

| Option    | Values                           | Default | Meaning |
| :-------- | :------------------------------- | :------ | :------ |
| `profile` | saved profile name               | —       | Apply a stored profile; exclusive with inline parsing/mapping options. |
| `place`   | `new`, `replace`                 | `new`   | `new` creates a focused view; `replace` replaces the focused view or explicit `view=`. |
| `split`   | `left`, `right`, `top`, `bottom` | current `layout` side (initially `right`) | Placement side for `place=new`; requires explicit `place=new`; splits the focused view's layout cell and does not change the default side. |

**Parsing options**

| Option            | Values                                          | Default           | Meaning |
| :---------------- | :---------------------------------------------- | :---------------- | :------ |
| `delimiter`       | one character, `\t` (tab), or `space`           | auto-detect       | Field separator; `space` splits on whitespace. |
| `comment`         | one character; empty disables comments          | `#`               | Lines starting with this character are skipped. |
| `trim`            | boolean                                         | `true`            | Trim surrounding whitespace from every field. |
| `header`          | boolean                                         | `true`            | Treat the first row as column names. |
| `datetime-format` | datetime template                               | auto (ISO-8601)   | Explicit timestamp template for the datetime X source. |
| `zone`            | `UTC`/`Z`, `+HH`, `+HHMM`, `+HH:MM`, `-HH[:MM]` | `UTC`             | Zone applied when a timestamp carries no offset. |
| `epoch`           | `seconds`/`s`, `millis`/`ms`                    | — (parse as text) | Read the datetime X column as Unix epoch in this unit. |
| `number-locale`   | BCP-47 locale such as `ru-RU`; empty resets     | —                 | Decimal-separator locale for numeric cells. |
| `on-error`        | `abort`, `ignore`                               | `abort`           | Fail on the first malformed row, or skip it with a row summary. |

**Mapping options**

| Option            | Values                                                                               | Default | Meaning |
| :---------------- | :----------------------------------------------------------------------------------- | :------ | :------ |
| `datetime-column` | column reference                                                                     | auto    | Datetime source column used as X (its parsing rules stay in parsing options). |
| `x`               | column reference                                                                     | auto (first column, or row index for the single-column case) | Source column used as X. |
| `x-kind`          | `continuous-numeric`, `continuous-datetime`, `discrete-indexed`, `xy`, `categorical` | auto    | Axis kind for X; classified from data when omitted. |
| `y`               | comma-separated column references                                                    | auto (one value column) | Columns plotted as Y series; duplicates and the X column are rejected. |
| `ohlc`            | comma-separated column references, exactly four in open, high, low, close order      | —       | Parse a datetime-indexed OHLC bar series instead of Y series. |
| `volume`          | column reference                                                                     | —       | Volume column for OHLC bars; requires `ohlc=`. |
| `exclude`         | comma-separated column references                                                    | —       | Columns ignored by automatic/mapped selection. |

`ohlc=` and `y=` cannot be combined; `volume=` requires `ohlc=`; `ohlc=` requires a datetime X axis (set `datetime-column=`, `epoch=`, or `x-kind=continuous-datetime` as needed). `profile=` is exclusive with inline parsing/mapping options and stores both sections; a non-empty profile mapping counts as explicit mapping, otherwise the automatic rule applies.

With a visualization, `place=new` is the default (creates and focuses a view; root `View id` 1 when none exists); the new view type follows the mapping (`ohlc=` → `chart`, `y=`/auto → `plot`). `place=replace` replaces the focused view or explicit `view=<id>` without moving focus; `view=<id>` requires explicit `place=replace`, and `place=new` with `view=` is an error; replacement of a non-empty graphical view preserves the target view's type and rejects an incompatible mapping (`ohlc=` in a `plot` view or `y=` in a `chart` view) before any changes, while replacing an `empty` or `table` view accepts either mapping and sets the resulting type. `split=` requires explicit `place=new` and splits the focused view's layout cell without changing the default `layout` side. Replacement resets series, viewport, annotations and table state of the target view while preserving view/series style; an existing sync group stays only if the replacement data remains compatible, otherwise the view detaches with a notice in the command message (model §7.7). Visual `open` never mutates existing table views. Dataset-only `open` uses the same placement rules, creates or replaces a `table` view (resetting any replaced view's series/data/annotations/table state) and focuses it. The explicit empty graphical-view path is `view-add` → `series-add`; a table view is created by dataset-only `open` or `table dataset=<ref>` on an empty view; visualizing `open` is the same composition (model §10.1, §7.1).

Saved profiles live in `profiles.json` under the `vvv` config directory (`$VVV_CONFIG_DIR`, else `$XDG_CONFIG_HOME/vvv` or `~/.config/vvv`, `%APPDATA%\vvv` on Windows). `profile-save` requires an active profile; `profile-list` prints `no saved profiles` or the names; `profile-delete` removes the named profile and clears the active profile when it was that profile.

```text
open data/daily.csv x=time y=close
open data/btc.csv datetime-column=time epoch=seconds ohlc=2,3,4,5 volume=6
open data/day2.csv x=time y=close place=replace view=2
```

### 3.2 Viewport & Navigation

| Command | Alias | Syntax                                                  | Description |
| :------ | :---- | :------------------------------------------------------ | :---------- |
| `range` | `r`   | `range <min> <max> [axis=<id>] [pane=<id>] [view=<id>]` | Set a manual visible range on one axis. |
| `zoom`  | `z`   | `zoom <factor> [axis=<id>] [pane=<id>] [view=<id>]`     | Zoom one axis around its center (`> 1.0` zooms in, `< 1.0` zooms out). |
| `pan`   | `p`   | `pan <dx> [dy] [axis=<id>] [pane=<id>] [view=<id>]`     | Shift the viewport by logical delta `dx` and optional `dy`. |
| `fit`   | —     | `fit [axes=<list>] [pane=<id>] [view=<id>]`             | Fit the selected axes to the drawn series and return them to automatic mode. |
| `pin`   | —     | `pin [axis=<id>] [pane=<id>] [view=<id>]`               | Freeze the current visible axis range as manual without refitting. |

**Selectors**

| Selector | Values | Default | Meaning |
| :------- | :----- | :------ | :------ |
| `axis`   | `bottom`, `top`, `left`, `right`, `x`, `y`, `all` (single id or group resolving to one existing axis) | `x` for `range`/`zoom`/`pin`; `right` for `pan` Y | Single axis the value applies to. |
| `axes`   | comma-separated sides/groups `bottom`, `top`, `left`, `right`, `x`, `y`, `all` | `all` | Axes fitted by `fit`. |
| `view`   | one `View id` | focused view | Target view without moving focus. |
| `pane`   | one `Pane id` (`1` primary; `2` volume pane when available) | primary pane | OHLC pane whose right value scale is targeted; X remains the shared time axis. |

A command accepts only the selectors it documents (`range`/`zoom`/`pan`/`pin`: `axis`, `pane`, `view`; `fit`: `axes`, `pane`, `view`). With `pane=2` on OHLC, `axis=right`/`y` (or `fit axes=right`/`y`/`all`) target the volume pane's right scale; `axis=x`/`bottom` remains the shared time axis. On timestamp X, `range` accepts ISO-8601 datetimes (`YYYY-MM-DD`, `YYYY-MM-DDTHH:MM[:SS[.fff]][Z]`, optional `±HH:MM`; quote values with spaces); `pan` X accepts durations of `s`/`m`/`h`/`d`/`w` segments (`30m`, `1d5h32m`, `-2h30m`), bare numbers stay Unix seconds; Y values are always numbers. Axis modes, fit/pin behavior, auto-range margins and mouse parity: model §6.

```text
range 2024-01-02 2024-01-03 axis=bottom
pan 1d5h32m
fit axes=x,right
pin axis=right
range 0 2000000 axis=right pane=2
```

### 3.3 Logical Annotations

| Command             | Alias | Syntax                                                         | Description |
| :------------------ | :---- | :------------------------------------------------------------- | :---------- |
| `vline`             | `vl`  | `vline <x> [label=<text>] [axis=<id>] [view=<id>]`             | Place a vertical marker line at logical coordinate `x`. |
| `hline`             | `hl`  | `hline <y> [label=<text>] [axis=<id>] [pane=<id>] [view=<id>]` | Place a horizontal marker line at logical coordinate `y`. |
| `zone`              | `zn`  | `zone <x1> <x2> [label=<text>] [axis=<id>] [view=<id>]`        | Highlight a logical X interval `[x1, x2]`. |
| `clear-annotations` | `ca`  | `clear-annotations [view=<id>] [pane=<id>] [confirm=true]`     | Remove user annotations from the target view or pane (destructive). |

**Options and selectors**

| Key       | Kind | Values and rules | Default | Meaning |
| :-------- | :--- | :--------------- | :------ | :------ |
| `label`   | option (`vline`/`hline`/`zone`) | text; quote when it has spaces | none | Annotation caption shown with the marker. |
| `axis`    | selector (`vline`/`hline`/`zone`) | `vline`/`zone`: `x` or `bottom` only; `hline`: `left`, `right`, or `y` when it resolves to one axis (right on OHLC; rejected on generic) | `x` for `vline`/`zone`; `hline`: the only value axis used by visible series on a Plot view (right for mixed/empty data and always on OHLC) | Axis the annotation is anchored to. |
| `pane`    | selector (`hline`/`clear-annotations`) | `1` (primary) or `2` (volume pane when available) | active pane of the target view | Chart pane targeted by the horizontal annotation or pane-scoped clear; generic/table views reject it. |
| `view`    | selector | one `View id` | focused view | Target view; never moves focus. |
| `confirm` | option (`clear-annotations`) | `true` | — | Explicit opt-in for the destructive clear; follows the shared `confirm=true` policy (model §1.3). |

Axis anchoring, annotation rendering on OHLC and the future annotation-styling direction: model §10.3. On OHLC `vline`/`zone` draw in every pane: `vline` labels sit above the time axis under the bottom-most pane, and the `zone` label stays at the top of the primary pane. `hline` belongs to one pane — the active pane of the target view by default, or explicit `pane=` — and is drawn only there against that pane's right axis. Each `hline` keeps its own value axis; when `series-style y-axis=` empties that axis while the opposite one still has visible series, the annotations move there (`moved N annotation(s) to <axis> axis`); hiding a series does not move them, and an annotation whose axis is currently hidden is not drawn until the axis returns. Removing an annotated pane (`series-style volume=off|overlay` or a future pane close) clears that pane's annotations under the shared `confirm=true` policy. `clear-annotations pane=<id>` clears only that pane's horizontal annotations; view-wide `vline`/`zone` stay. Without `confirm=true` a GUI shows a dialog, a TTY CLI asks, and headless/script/MCP fails with an actionable hint (model §1.3).

```text
vline 42 label=Breakout
hline 1.25 label=Resistance axis=right
hline 1000 label=Volume pane=2
zone 100 200 label="Entry zone"
clear-annotations view=2 confirm=true
clear-annotations pane=2 confirm=true
```

### 3.4 Series

| Command         | Alias | Syntax | Description |
| :-------------- | :---- | :----- | :---------- |
| `series-style`  | —     | `series-style [view=<id>] [series=<list>] [pane=<id>] [key=value ...]` | Set presentation of existing series, including the OHLC volume mode. Has no alias. |
| `series-add`    | —     | `series-add [view=<id>] dataset=<id\|name> [mapping ...]` | Add series from a registered dataset without rereading the file. |
| `series-remove` | —     | `series-remove [view=<id>] series=<list> [dataset=<ref>]` | Remove existing series from the target view. |
| `series-list`   | —     | `series-list [view=<id>]` | List series on the target view, including hidden series. |

Command responsibility boundaries and style semantics: model §10.1–§10.2. The former `chart` command is removed without an alias; view chrome and series presentation are split between `view-style` (Views & Layout, §3.5) and `series-style`, and `volume=` lives on the OHLC series presentation (`series-style`), while `overlay-ratio=` is view chrome (`view-style`).

**`series-style` selectors and keys** (no positionals; requires at least one series option; rejects `axes=`, `axis=`, `axis-line=`, `grid=`, `overlay-ratio=`, `ratio=` and `dataset=`; does not add or remove series; removing an annotated pane clears its pane annotations under the shared `confirm=true` policy)

| Option / selector | Values | Default | Meaning |
| :---------------- | :----- | :------ | :------ |
| `view`            | one `View id` | focused view | Target view without moving focus. |
| `series`          | `Series id` or unique view display name; comma-separated list (Multi-target) | sole series on the view | Target of the series-level keys; requires at least one series key. |
| `pane`            | `1` (primary) or `2` (volume pane when available) | primary pane | Chart pane selector where applicable; currently only pane 1 has view series, so `pane=2` is rejected. |
| `mark`            | `line`, `area`, `scatter`, `bars`, `candles`, `ohlc-bars` (`ohlc` token synonym) | `line` (X–Y), `candles` (OHLC) | Mark kind; `candles`/`ohlc-bars` are OHLC-only. |
| `color`           | `#rrggbb` or `#up,#down`; `color=` clears both | palette | Explicit series color(s); an empty side keeps its current color. |
| `line-width`      | finite number `> 0` | `2.0` | Stroke width of lines/area edges; rejected on `scatter`; ignored by `bars`. |
| `marker-size`     | finite number `> 0` | vendor | Scatter dot diameter; `scatter` only. |
| `line-style`      | `solid`, `dashed`, `dotted` | `solid` | Dash of lines and area edges; ignored by `bars`/`scatter`. |
| `fill-alpha`      | finite number in `0.0..=1.0` | `0.25` area, `1.0` others | Opacity of fills: `area`, `bars`, `scatter`; ignored by `line`. |
| `base`            | finite number | `0` | Base line `area`/`bars` grow from; ignored when stacked and by `line`/`scatter`. |
| `step`            | boolean | `false` | Draw `line`/`area` edges as steps instead of straight segments. |
| `y-axis`          | `left`, `right` | `right` | Value axis the series is measured against (generic views). Horizontal annotations on an axis that empties follow the series to the remaining used axis. |
| `log`             | boolean | `false` | Logarithmic value axis on this series' side; rejected when any visible series on that Y side has non-positive values. |
| `stack`           | name; empty clears | overlay | Bars/area stack group; same name and mark kind add from 0. |
| `visible`         | boolean | `true` | Draw the series; `false` hides without removing it from the view. |
| `band`            | finite number `0 < band <= 1` | vendor | Bar slot fraction; unset keeps the vendor gap. |
| `volume`          | `overlay`, `pane`, `off`; `true`/`1`/`yes` → `overlay`, `false`/`0`/`no` → `off` | `overlay` | OHLC series only: draw volume as an overlay, in its own pane (`pane` requires real volume data), or hidden; independent of `mark` and stored per OHLC series (`Presentation`). Removing an annotated pane clears its horizontal annotations and requires `confirm=true`. |
| `confirm`         | `true` | — | Explicit opt-in when a `volume=` change removes a pane that holds annotations; follows the shared `confirm=true` policy (model §1.3). |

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

`XY*` is stored but has no visual effect for that mark; on OHLC the same key is rejected by mark. `y-axis`, `stack` and `band` are rejected on OHLC for every mark. `line-width` on `scatter` is rejected (`use marker-size`), and `marker-size` is rejected outside `scatter`. `histogram` is not a mark kind; derived `counts` and a distribution view are planned after 0.1.0 (tasks 3.13–3.15).

```text
series-style series=close mark=bars color=#fb4934 line-width=1.5 line-style=dashed
series-style series=1,2 mark=bars stack=total
series-style series=ohlc volume=pane
```

**`series-add`**

`series-add [view=<id>] dataset=<id|name> [x=<col>] [x-kind=<kind>] y=<col>[,<col>...]` adds plot/generic series from a registered dataset; the chart/OHLC form uses `ohlc=<o,h,l,c> [volume=<col>]`. `view=` targets an existing view without moving focus; table views reject `series-add`, `series-remove` and `series-list`. Only the registered dataset table and parsing profile are read; parsing options (`delimiter`, `header`, `trim`, `comment`, `datetime-format`, `zone`, `epoch`, `number-locale`, `on-error`, `profile`) and selectors other than `view=`/`dataset=` are rejected. On an `empty` view the first series sets the view type from the mapping (`ohlc=` → `chart`, `y=` → `plot`); a `plot` view takes `y=`, a `chart` view takes `ohlc=`, and an incompatible mapping is rejected. In 2.12 a non-empty view shows one dataset, mixing OHLC and non-OHLC is rejected, and exact duplicates are rejected atomically (model §4.5).

| Key / selector    | Kind     | Values                                                                               | Default | Meaning |
| :---------------- | :------- | :----------------------------------------------------------------------------------- | :------ | :------ |
| `view`            | selector | one `View id`                                                                        | focused view | Target view without moving focus. |
| `dataset`         | selector | `Dataset id` or unique display name among session datasets                           | — (required) | Registered dataset supplying the series. |
| `x`               | mapping  | column reference                                                                     | auto    | Source column used as X. |
| `x-kind`          | mapping  | `continuous-numeric`, `continuous-datetime`, `discrete-indexed`, `xy`, `categorical` | auto    | Axis kind for X. |
| `y`               | mapping  | comma-separated column references                                                    | —       | Generic/Plot Y series; requires the non-OHLC form. |
| `ohlc`            | mapping  | comma-separated column references, exactly four in open, high, low, close order      | —       | OHLC bars for a Chart view; requires a datetime X axis. |
| `volume`          | mapping  | column reference                                                                     | —       | Volume column for OHLC bars; requires `ohlc=`. |
| `exclude`         | mapping  | comma-separated column references                                                    | —       | Columns ignored by mapped selection. |
| `datetime-column` | mapping  | column reference                                                                     | auto    | Datetime source column used as X. |

```text
series-add dataset=1 x=x y=b
series-add view=2 dataset=daily x=time y=open,high
series-add dataset=1 ohlc=open,high,low,close volume=volume
```

**`series-remove` and `series-list`** (lifecycle rules model §4.6, invariants §10.1)

`series-remove` accepts `view=`, `series=<list>` (Multi-target) and optional `dataset=`; it removes series atomically, frees `Series id`, keeps datasets and other views, and returns a view to `empty` (clearing chart pane state) when its last series is removed. `series-list` accepts `view=` only; it is read-only and includes hidden series.

```text
series-list view=2
series-remove view=2 series=close
```

### 3.5 Views & Layout

| Command       | Alias | Syntax | Description |
| :------------ | :---- | :----- | :---------- |
| `view-add`    | —     | `view-add [split=<left\|right\|top\|bottom>]` | Add an empty univert added series chooses `plot` or `chart` (or `table dataset=` turns it into a table view); `split=` defaults to the `layout` side and splits the focused view's cell. |
| `view-focus`  | —     | `view-focus <id> [pane=<id>]` | Activate a view by id and move the structural focus path (the only command whose positional id changes focus). `pane=` requires an OHLC view and an existing pane; unknown ids fail without fallback. |
| `view-remove` | —     | `view-remove [view=<id>] [confirm=true]` | Remove a view, its series, annotations and table state; datasets and other views stay; focus falls back MRU → right → left → none. Always follows the destructive `confirm=true` policy (model §1.3). |
| `view-list`   | —     | `view-list [format=<tree\|list>]` | Read-only global view map without moving focus. `format=tree` (default) renders the layout tree with stable branch ids (`b:<id>`), split orientation/first-child ratio, leaf ids/type/dataset/series and the `(focused)` suffix; `format=list` keeps the flat layout-order lines (`id=... type=... focused=... branch=b<id>\|... dataset=... series=... position=... ratio=...`; `branch=-` for a root leaf) for CLI/scripts. Types are `empty`, `plot`, `chart` and `table` (`table` views report `series=0` and the table dataset). Returns structured `Payload::ViewList` (`views` with `branch`, `root_branch`, `layout`) and text output. |
| `layout`      | —     | `layout [split=<left\|right\|top\|bottom>]`; `layout [view=<id>] move=<left\|right\|top\|bottom> [relative-to=<anchor>]`; `layout [view=<id>] ratio=<0..1>` | Set the default placement side, move a view in the layout tree, or set a view's share in its parent split. `relative-to=` anchors are a bare view id (split that leaf), `b<id>` (wrap that branch, or its surviving sibling when the branch collapses because the moved view was its direct leaf child) or `root` (the current root branch; error on a leaf root); no aliases, and moving relative to the view's own parent/ancestor branch is allowed. In the GUI `ratio=` is clamped to the minimum view width/height and reports the adjusted value. `split=` does not re-layout existing views and cannot mix with `move=`, `ratio=` or `view=`; `place=` is rejected. |
| `view-sync`   | —     | `view-sync view=<id>[,<id>...] [axes=x] [enabled=true\|false]` | Create or clear an explicit X synchronization group. |
| `view-style`  | —     | `view-style [axes=<list>] [pane=<id>] [view=<id>] [key=value ...]` | Set view chrome: axes, axis lines, grid, overlay ratio and pane chrome/ratio. Has no alias. |
| `cursor`      | —     | `cursor [lines=<off\|cross\|horizontal\|vertical>] [labels=<bool>] [highlight=<bool>] [icon=<cross\|arrow>] [magnet=<bool>] [magnet-radius=<px>] [view=<id>]` | Set per-view cursor lines, labels, Plot hover highlight, mouse icon, magnet snapping and radius. Has no alias. |

**View types and layout tree.** A view is universal `empty` (no series, no dataset, no engine), series-derived `plot` (`Plot` engine) or `chart` (`Chart` engine), or dataset-backed `table` (dataset table view: no series, axes or engine; per-view table state in core). `table` views are created by dataset-only `open` or by `table dataset=<ref>` on an `empty` view; they participate in focus, layout, `view-list` (`type=table`) and `view-remove`, reject `series-*`, `pane=` and `view-sync`, and are removed without deleting datasets. On an `empty` view the first `series-add` sets the kind from the mapping (`y=` → `plot`, `ohlc=` → `chart`), and removing the last series returns it to `empty`. Visual `open` creates a view with the mapping-derived kind; `open place=replace` preserves a non-empty graphical view kind and rejects a mismatched mapping, while replacing an `empty` or `table` view accepts either mapping and sets the resulting kind. `series-add` must match the kind on a non-empty graphical view (`plot` — `y=`, `chart` — `ohlc=`); a `plot` view may show the close projection of an OHLC dataset through `y=`. Empty views render as an empty state until the first `series-add` or `table dataset=`, and have no panes. `view-add` always creates an `empty` view. Table views are ordinary layout-tree leaves rendered inside their cells and use the same layout commands and 1 CSS px separators as graphical views. Snapshot restoration normalizes restored views to `empty` because restored views have no series; legacy snapshots with `plot`/`chart`/`table` kinds are normalized the same way. The layout is a **binary** tree of view leaves and split nodes: every split node has exactly two children (first = `left`/`top`, second = `right`/`bottom`), `ratio` is the share of the first child (the second gets `1 - ratio`), and a stable session-scoped branch id (`b1`, `b2`, ...; rendered as `b:<id>` in tree/UI); `view_ids()` follows leaf order. Branch ids are allocated monotonically, preserved when a branch is wrapped or promoted, and never reused after collapse. There is no unary split: collapsing always promotes the surviving child, including at the root, so a single-view root is a leaf without a branch and the root branch id can change over time (not always `b1`). New views split the focused leaf cell; `layout view=<id> move=...` moves a view relative to `relative-to` (default: focused view if different, else nearest leaf neighbour). Because splits are binary, a branch anchor wraps the target branch in a new split rather than inserting another child into it; n-ary branches are deferred to task 3.21. The `relative-to=` anchor is a flat token: a bare view id (`1`, `2`, ...; splits that view leaf's cell, same-view anchor rejected), `b<id>` (wraps that branch in a new split with a new branch id while preserving the old id; if removing the moved view collapses the target branch — the moved view was its direct leaf child — the surviving sibling, leaf or branch, becomes the anchor), or `root` (the current root branch, not necessarily `b1`; an error when the root is a leaf). Moving relative to the view's own parent or ancestor branch is allowed. Case-insensitive for the `b` prefix and `root`; aliases such as `b:1`, `v:1`, `view:1`, `view1`, `v1`, `branch1`, `branch:1`, `r` are rejected. `layout [view=<id>] ratio=` sets the view's share in its parent split (root leaf rejected) in `0 < ratio < 1`. Layout moves validate atomically before mutation, do not move focus, and report `layout: moved view {v} {side} of view {anchor}` / `of branch b{id}` / `of root (branch b{id})`. Interactive separator drags edit the same ratio through the core API and clamp each side to `MIN_VIEW_WIDTH_CSS = 96` CSS px horizontally and `MIN_VIEW_HEIGHT_CSS = 24` CSS px vertically (including nested subtrees); separators reserve 1 CSS px, use the theme `separator` token (same as vendor pane separators), are not drawn twice on shared boundaries, and have a ±4 CSS px hit area. When the GUI reports the rendered layout area, `layout ratio=` uses the same core clamp and reports the adjusted ratio and requested value; headless validation checks only the numeric range. The layout tree round-trips through `FocusSnapshot` together with branch ids and the next-id counter; snapshot kinds are recorded, but restored views normalize to `empty`; legacy trees without branch ids normalize deterministically (pre-order renumbering) while preserving structure and ratios; missing or invalid layout data (structure/ratios) falls back deterministically to a linear layout.

**`view-list` output.** Empty state prints `no views`. A single-view root prints only its leaf line (`v:1 plot dataset=1:simple series=1 (focused)`), with no `layout:` header or branch line; a split root starts with `layout:` followed by a branch header `b:<id> <horizontal|vertical> ratio=<ratio>` and prints child nodes with `├── ` / `└── ` connectors and `│   ` continuation indentation. Dataset labels match the flat list (`id:name`, `id`, `<none>`); ratios use the same display as the flat list; the `(focused)` marker is appended at the end of the focused leaf. Table views print `type=table`, `dataset=<table dataset>` and `series=0` (e.g. `v:2 table dataset=1:simple series=0`). The tree shows branch ids, split orientation, first-child ratio and leaf order, which is the map for choosing `layout view=<id> move=<left|right|top|bottom> relative-to=<anchor>` anchors and neighbours. Structured `Payload::ViewList` (`ViewListReport`) carries `views` (each `ViewListEntry` has `branch: Option<BranchId>`, the immediate parent split), `root_branch: Option<BranchId>` and `layout: Option<LayoutTree>`; it is the canonical source for agents, CLI and MCP. `format=list` keeps the flat line shape, with `branch=b<id>` or `branch=-` immediately after `focused=`:

```text
layout:
b:1 horizontal ratio=0.4
├── b:2 vertical ratio=0.5
│   ├── v:1 plot dataset=1:simple series=1 (focused)
│   └── v:3 chart dataset=2:ohlc series=1
└── v:2 table dataset=1:simple series=0
```

```text
id=1 type=plot focused=false branch=b1 dataset=1:simple series=1 position=1 ratio=0.5
```

View lifecycle, list payloads and confirm rules: model §7.5 and §1.3. Synchronization is explicit: no sync group exists by default, and without one `record_engine_view_state_for` only writes the source view. `view-sync view=...` forms one complete group (detaching those views from former groups), `enabled=false` detaches them idempotently, and groups with fewer than two members dissolve. Compatibility is validated atomically before any change (model §7.7).

**`view-style` selectors and keys** (no positionals; requires at least one applicable option; rejects `series=`, `dataset=` and series keys)

| Option / selector | Values | Default | Meaning |
| :---------------- | :----- | :------ | :------ |
| `axes`            | `bottom`, `top`, `left`, `right`, `x`, `y`, `all`; comma-separated list (Multi-target) | `all` | Axis selector scoping `axis`, `axis-line` and `grid`; must accompany at least one of those three. On secondary `pane=`, only `right`, `y` or `all` are allowed. |
| `axis`            | `true`/`false`/`auto` (+ `1`/`0`, `yes`/`no`) | `auto` | Ticks and labels on the selected axes. |
| `axis-line`       | same | `auto` | Axis line only, independent of ticks, labels and grid. |
| `grid`            | same | `auto` | Grid lines on the selected axes. |
| `overlay-ratio`   | finite number `0 < h <= 1` (OHLC overlay only) | `0.25` | Fraction of visible height used by the auxiliary overlay in the primary pane (currently OHLC volume overlay). Replaces `volume-size=`; rejected on non-OHLC views. In the GUI, clamped so the overlay keeps at least 24 CSS px of the primary pane, and the command message reports the adjusted value, requested value and minimum. |
| `ratio`           | finite number `0 < h < 1` | `0.25` | Fraction of visible height used by the selected pane; requires explicit `pane=` and at least one auxiliary pane (`pane=1` sets the primary share and redistributes auxiliary panes). In the GUI, clamped so every pane stays at least 24 CSS px, and the command message reports the adjusted value. |
| `view`            | one `View id` | focused view | Target view without moving focus. |
| `pane`            | `1` (primary) or `2` (volume pane when available) | primary pane | Chart pane selector; pane 1 edits the primary chrome and ratio, pane 2 edits the auxiliary pane's right-axis chrome and ratio. Requires at least one applicable option; `overlay-ratio` with pane 2 is rejected. |

In `view-style`, `axis` is a boolean/`auto` presentation option, not an axis selector; `axes=` is its axis selector. `legend` is a reserved future `view-style` key (no values fixed yet). Axis values follow model §2.3 (`top` rejected, `left` unavailable on OHLC, `y` resolves to the right axis on OHLC and is rejected by single-axis selectors on generic views). On a secondary `pane=`, `grid` controls that pane's horizontal (price-axis) grid; the shared vertical time grid is view-level (`axes=x` on the primary pane). View chrome and pane styles are view state and are preserved by `open` replacement.

Vendor height bounds: the vendored pane layout accepts any finite positive stretch factor (`stretch = h/(1-h)`), so pane and view ratios use the open interval `0 < h < 1` (no arbitrary `0.05..=0.5` cap), while `overlay-ratio=` allows `0 < h <= 1` because the overlay is a background in the primary pane. Interactive separator drags clamp both adjacent panes to the vendor minimum `MIN_PANE_CSS = 24` CSS px. In the GUI, `view-style pane=<id> ratio=` is clamped to the same minimum using the rendered pane area height reported by the host, and `view-style overlay-ratio=` is clamped to the same minimum using the primary pane height; the command message reports the adjusted ratio, requested value and minimum. Headless command validation has no pixel size and therefore validates only the numeric range. Pane, overlay and view clamping share one core pixel-to-share helper.

```text
view-style axes=x grid=false axis-line=true
view-style axes=left axis-line=true
view-style overlay-ratio=0.35
view-style pane=2 ratio=0.25
view-style pane=1 ratio=0.7
```

**`cursor` options and selectors** (no positionals; at least one setting key is required; omitted settings preserve the view's current values; semantics are in [cursor.ru.md](cursor.ru.md))

| Key / selector  | Kind     | Values and rules | Initial per-view value | Meaning |
| :-------------- | :------- | :--------------- | :--------------------- | :------ |
| `lines`         | option   | `off`, `cross`, `horizontal`, `vertical` | `off` | Drawn crosshair line shape. |
| `labels`        | option   | `<bool>` | `false` | Show axis coordinate labels; works with `lines=off`. |
| `highlight`     | option   | `<bool>` | `true` | Plot hover highlight; explicit key rejected on `chart`. |
| `icon`          | option   | `cross`, `arrow` | `cross` | Mouse icon over the plot: `cross` = Crosshair, `arrow` = default; contextual axis/pan/drawing icons are unaffected. |
| `magnet`        | option   | `<bool>` | `false` | Snap to the nearest visible drawn element/layer within `magnet-radius`; inert while `lines=off` and `labels=false`. |
| `magnet-radius` | option   | finite number `> 0` (CSS px) | `12` | Magnet snap radius (and shared Plot point proximity radius). |
| `view`          | selector | one `View id` | focused view | Target view; never moves focus. |

`cursor` targets only `plot`/`chart` views with series; `empty` and `table` views are rejected atomically, and `cursor` or `cursor view=<id>` without a setting key is an error. Omitted settings keep the current per-view values; settings are remembered across `series-remove`/`series-add` and snapshot/restore, reset when the view becomes `table`, and preserved by visual `open place=replace` on a graphical view. The command message is `cursor: lines=<lines> labels=<bool> highlight=<bool> icon=<cross|arrow> magnet=<bool> magnet-radius=<number>`. `status [view=<id>]` read-back is deferred to 3.22.

```text
cursor lines=cross
cursor lines=cross labels=true magnet=true view=2
cursor lines=off labels=false highlight=false
cursor icon=arrow magnet-radius=16
```

**`view-sync` keys and selectors**

| Key / selector | Kind     | Values and rules | Default | Meaning |
| :------------- | :------- | :--------------- | :------ | :------ |
| `view`         | selector | comma-separated `View id`s (Multi-target, required); duplicates collapse; unknown ids rejected | — | Graphical views forming the group; never moves focus. |
| `axes`         | option   | `x` only; `left`, `right`, `y`, `all` and other values are rejected | `x` | Axes propagated within the group; value-axis sync is not supported yet. |
| `enabled`      | option   | `<bool>` (`true`/`false`, `1`/`0`, `yes`/`no`) | `true` | `true` creates/replaces the group (at least two distinct views); `false` detaches the listed views. |

Compatibility requires existing graphical views with series and a defined X domain, the same `AxisKind` and domain key kind, and a non-empty common intersection of data X ranges over the whole composition (`max(min_i) <= min(max_i)`); categorical X is rejected explicitly. Ranges come from series data, not the viewport, so pan/zoom never changes compatibility. After data/view mutations (`series-add`, `series-remove`, `open place=replace`, `view-remove`) an affected group is revalidated: an incompatible view detaches automatically with a notice in the mutation command message, a group below two members dissolves, and the remaining members stay synchronized; there is no automatic rejoin later. `status` prints `sync: <views> axes=<list>` when groups exist.

```text
view-add split=right
view-focus 2 pane=1
view-remove view=2 confirm=true
layout split=bottom
layout view=2 move=right relative-to=1
layout view=2 move=right relative-to=b1
layout view=2 move=right relative-to=root
layout view=2 ratio=0.4
view-sync view=1,2
view-sync view=1,2,3 axes=x
view-sync view=2 enabled=false
```

### 3.6 Introspection & Control

| Command  | Alias  | Syntax                                  | Description |
| :------- | :----- | :-------------------------------------- | :---------- |
| `status` | `info` | `status`                                | Report datasets, focus, axis, point count, viewport and annotations. |
| `help`   | `?`    | `help [command]`                        | List available commands or show one command in detail. |
| `quit`   | `q`    | `quit`                                  | Exit the application or terminate `stdin` batch execution. |

**`status` output.** One `field: value` per line in this order:

| Field         | Content |
| :------------ | :------ |
| `dataset`     | Dataset path of the focused view, or `<none>`. |
| `datasets`    | Registered datasets as `id=name path` entries separated by `; `, with ` displayed` appended when the dataset feeds series in the focused view or is shown in any table view; `<none>` when empty. |
| `focus`       | Full-key focus coordinates (`view:<id>`, plus `pane:<id>` when an OHLC view has several panes — showing the active pane including the primary — or for a non-primary pane), or `<none>`. |
| `axis`        | Axis kind (`continuous-numeric`, `continuous-datetime`, `discrete-indexed`, `xy`, `categorical`) of the focused view, or `<none>`. |
| `series`      | Loaded series names in mapping order; omitted when there are none. |
| `data`        | Exact domain bounds as `x [min, max] y [min, max]`; omitted when no data is loaded. |
| `points`      | Loaded point count. |
| `annotations` | Number of user annotations on the focused view. |
| `viewport`    | Current logical viewport as `x [min, max] y [min, max]`. |
| `view`        | Per-axis modes and ranges; an OHLC view prints `left n/a on OHLC`. |
| `sync`        | Active explicit sync groups as `<views> axes=<list>` entries separated by `; `; omitted when no groups exist. |

A focused table view has no series dataset, so its text `dataset` line is `<none>`; the structured `StatusReport` also carries `table_dataset`: the dataset of the focused table view, else the first table view, if any (not a text line). On a timestamp X axis, X bounds in `data`, `viewport` and `view` print as UTC ISO-8601 (`2024-01-02T03:04:05Z`); Y bounds stay numbers. `help` groups commands by category with aligned command-name/description columns; `help <command>` adds syntax, positionals, options, selectors, examples, aliases and category from `CommandSpec`. Unknown commands return `unknown command: <name>` from the core; `help <unknown>` returns an error beginning `help: unknown command`. CLI error/hint formatting and exit codes: model §8.

## 4. Terminal CLI (`vvv-app`) Contract

`vvv-app` runs the same engine. Bare `vvv` opens the GUI; every other invocation is headless: it executes commands, prints results to `stdout`, exits and never opens a window. A single command (`vvv open data/btcusd.csv`) uses fresh state per invocation; multiple commands in one state use `exec`, `-c`/`--command`, or `--stdin` (a command script, one command per line with `#` comments, stopping at the first error). `--headless` is accepted for explicitness. There is no `vvv <file>` GUI shortcut and no `--session` flag.

Path-like hints, unknown-command hints, destructive-command headless behavior, list payloads, exit codes and session-file direction are specified in [commands-model.ru.md](commands-model.ru.md) §8.

## 5. In-GUI Command Prompt (`vvv-ui`)

The command bar is the GUI presentation of the same engine: `:` opens the modal prompt, `Esc` cancels, `Enter` executes against the existing focus path and records history, and `;` outside quotes separates sequential commands (errors do not stop the line, `quit` does). Candidate popup, Level-2 detail card, availability and key handling are specified in [command-bar-ui.md](command-bar-ui.md); the shared GUI/CLI/headless contract is in [commands-model.ru.md](commands-model.ru.md) §8.

## 6. Implementation Status

Current implementation boundaries and deferred work are tracked in [ROADMAP.md](../ROADMAP.md) and [architecture.md](architecture.md); status markers in §3 identify planned and interim commands.
