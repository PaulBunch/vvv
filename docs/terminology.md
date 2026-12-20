# Terminology and Layout Model

Canonical vocabulary for code, docs, commands, issues and agent sessions. If an older note disagrees with this file, this file wins; update it when the model changes.

Status: hierarchy, one-tab/one-view, view-type independence, view kinds and the series model were approved in task 2.9 (2026-12-15).

Related: [architecture.md](architecture.md) · [spec.md](spec.md) · [commands.md](commands.md) · [terminology.ru.md](terminology.ru.md) (RU quick reference, non-normative) · [session-model.ru.md](session-model.ru.md) (RU, Stage 4 draft) · [focus-model.ru.md](focus-model.ru.md) (RU, approved focus model) · [tasks/stage-3.md](tasks/stage-3.md) §3.6, §3.8–3.9.

## 1. Core nouns

| Term                       | Meaning                                                                                                     | Code anchor                       | Not to be confused with                 |
| :------------------------- | :---------------------------------------------------------------------------------------------------------- | :-------------------------------- | :-------------------------------------- |
| **Dataset**                | One parsed source table plus its named series and one X source; the unit the Domain Core owns.              | `vvv_core::Dataset`               | A file, a view, or a pane.              |
| **Series**                 | One column or OHLC group of data; conceptually an X–Y pair backed by the dataset's shared X source in 0.1.0. "Series" is data, not style and not a view. | `vvv_core::Series` | A mark, a view, a pane. |
| **Primary value series**   | One Y column of the source table paired with the dataset's X source; conceptually an X–Y pair, but `Dataset` has one shared X source (per-series X columns are task 3.7). | `NamedSeries`, `Series::points` | An OHLC price series or a derived series. |
| **Primary series**         | A series loaded directly from the source table: a primary value series or a primary OHLC/price series.      | `NamedSeries`                     | A derived series or a close projection. |
| **OHLC / price series**    | A primary series with time-indexed open/high/low/close bars (optional volume).                              | `Series::bars`                    | A value series or a close projection.   |
| **Value series**           | A series of `(x, y)` points, either primary or derived.                                                     | `Series::points`                  | An OHLC price series.                   |
| **Close projection**       | The close values of an OHLC price series exposed as points. It is a projection of the same data, not a second dataset series. | `Series::points` on an OHLC series | A separately loaded value series. |
| **Volume series**          | A linked render series that reads its source OHLC series' volume. It is not an independent dataset series.  | Vendor `SeriesKind::Volume`       | A primary price series.                 |
| **Derived series / layer** | A series or layer computed from a primary series (indicator, counts, band). It is not in the source table.  | Vendor indicators, planned counts | A primary series.                       |
| **Mark**                   | How a series is drawn: `line`, `area`, `scatter`, `bars`, `candles`, `ohlc-bars`.                           | `Presentation::mark`              | A series or a view.                     |
| **Presentation**           | Per-series drawing settings (mark, colors, width, axis side, visibility, stacking, volume mode).            | `Presentation`                    | Chart style.                            |
| **Chart style**            | Per-view axis chrome, overlay height and per-pane chrome/height.                                            | `ChartStyle`, `PaneStyle`         | Per-series presentation.                |
| **ViewState**              | Per-axis mode and range for X, left Y and right Y; the canonical desired viewport.                          | `ViewState`                       | The legacy X+right `Viewport`.          |
| **Viewport**               | A legacy pair of X and right-Y bounds. Prefer `ViewState` when all axes matter.                             | `Viewport`                        | `ViewState`.                            |
| **Engine**                 | A vendored rendering and interaction engine. There are two families.                                        | `Chart` / `Plot`                  | A first-party view or renderer.         |
| **Chart engine**           | The market engine for time-indexed OHLC, volume, chart panes and drawings.                                  | `ferrochart_core::Chart`          | The generic plot engine.                |
| **Plot engine**            | The generic engine for continuous, date, numeric and categorical axes, X–Y marks and left/right value axes. | `ferrochart_plot::Plot`           | The market chart engine.                |
| **OHLC view**              | The first-party OHLC view wrapping one Chart engine. Product wording: **market view**.                      | `vvv_chart::ChartView`            | A generic view or a pane.               |
| **Generic view**           | The first-party generic view wrapping one Plot engine. Product wording: **XY view**.                        | `vvv_chart::PlotView`             | An OHLC view or a pane.                 |
| **View**                   | One rendered visualization surface inside a tab (in 0.1.0, a layout cell): an OHLC view, a generic view, a dataset table view (`table`), or a chart series table view. Graphical views wrap one engine instance with their own rectangle and viewport state; table views have no engine. | `ChartView`, `PlotView`, or `ViewKind::Table` | A chart pane, a tab, a UI panel. |
| **Dataset table view**     | A dataset-backed `table` view showing dataset rows; it has no axes, panes, series or engine, is not synchronized with a chart, and owns per-view table state in core. | `ViewKind::Table`, `TableViewState` | An OHLC/generic view or a UI panel.     |
| **Chart series table view**| A table view showing the series of a chart. It may synchronize with that chart.                             | Stage 4 draft                     | An OHLC/generic view or a UI panel.     |
| **Chart pane**             | A horizontal strip inside one OHLC view (one Chart engine). Panes share the chart's time scale; each has its own right price scale. Generic and table views have no panes. | Vendor `PaneId` | A view, a tab, a UI panel. |
| **UI panel**               | Any docked `egui` panel or window chrome: settings, command/status bar. The dataset table is a view, not a UI panel. | `vvv-ui` panels          | A chart pane, a view, or a session panel. |
| **Session panel**          | Stage 4 **UI panel** and central primary visualization container; hosts the split layout of tab groups; one by default. A specialization of UI panel, not a separate kind of object. | Draft in [session-model.ru.md](session-model.ru.md) | A chart pane or a UI panel in general. |
| **Tab group**              | A leaf container inside a session panel's split layout: a strip of tabs plus one active tab. Tab groups are siblings and are not nested inside each other; groups are arranged horizontally/vertically as a split layout; one group by default. | Stage 4 layout | A chart pane, a nested tab group, or a standalone object. |
| **Tab**                    | Selectable tab inside one tab group; shows exactly one View. A future multi-view tab (view layout inside a tab) is reserved, not in the current model. | Draft in [session-model.ru.md](session-model.ru.md) | A view or a chart pane. |
| **Session**                | Saved application state: theme, settings, layout, datasets, views, annotations.                             | Stage 4 draft (no current module) | A dataset or a view.                    |
| **Renderer**               | The unit that owns a backend and its engine views. One per view; renderers share GPU resources through `ChartGpu`. | `vvv_chart::ChartRenderer` | A view or an engine.                    |
| **Backend**                | The drawing backend: `wgpu` or the `tiny-skia` CPU fallback.                                                | `Backend`                         | An engine.                              |

### Series model

- **Series is data.** It is not drawing style, not a mark and not a view.
- **Primary value series** is one Y column of the source table paired with the dataset's X source. Conceptually it is an X–Y pair, but a `Dataset` usually has one shared X source; per-series X columns belong to task 3.7. There is no separate "X–Y pair" entity beyond series and dataset.
- **Primary OHLC / price series** is an OHLC group (open/high/low/close, optional volume) with timestamp X; its bars live in `Series::bars`.
- **Close projection** is the close values of the same OHLC series shown as value points for generic or close marks. It is a projection of that series, not a second dataset series.
- **Volume series** is a linked render series that reads the volume of its OHLC series; it is not an independent dataset series.
- **Derived series / layer** is computed from a primary series (indicator, counts, band). It is absent from the source table and from `Dataset.series`; counts and derived layers live outside `Dataset.series`. Do not confuse it with a primary series.
- **File → dataset → series; views show series.** A file is parsed into a Dataset, which owns its series. A graphical view shows resolved series (dataset + series + presentation), not datasets; each series remembers its source dataset. The same series may appear in several views with different presentation or viewport. Series from (or derived from) different datasets in one graphical view (3.11) and per-series X (3.7) extend this without introducing a new entity; a dataset table view is the only view that shows dataset rows directly.

## 2. Engine and view names

Use the qualified name when "chart" would be ambiguous. "Chart" alone is overloaded: it can mean the product, the market engine, or a first-party view.

| Concept        | Product wording            | Code wording             | Used for                                                        |
| :------------- | :------------------------- | :----------------------- | :-------------------------------------------------------------- |
| Market engine  | OHLC engine, market engine | `ferrochart_core::Chart` | Time-indexed OHLC, volume, chart panes, financial drawings      |
| Generic engine | generic engine, XY engine  | `ferrochart_plot::Plot`  | Continuous/date/categorical X, X–Y marks, left/right value axes |
| OHLC view      | OHLC view, market view     | `ChartView`              | One Chart engine instance                                       |
| Generic view   | generic view, XY view      | `PlotView`               | One Plot engine instance                                        |
| Render unit    | —                          | `ChartRenderer`          | Backend plus the Plot/Chart engine views for one view           |

The product phrase "the chart" may mean the whole chart surface in the window. When a sentence needs precision, say **OHLC view**, **generic view** or **chart pane** instead of "chart" or "panel".

Table views do not wrap an engine; they are first-party `egui` surfaces rendered inside their layout cell (in Stage 4, inside a tab). A tab selects one view; the view type determines whether it has chart panes and whether it can synchronize with a chart. In 0.1.0 the view kinds are `empty` (universal view with no series or dataset), `plot` (generic/Plot view), `chart` (OHLC/Chart view) and `table` (dataset table view with no axes, panes or series). The first series added to an empty view chooses `plot` or `chart`, and removing the last series returns it to `empty`; `table` is created by dataset-only `open` or by targeted `table dataset=` on an `empty` view, and closed by `view-close` without deleting datasets. View type is independent of dataset type: a generic/Plot view may show series from an OHLC dataset (for example a close projection or a price histogram). Graphical views display series, not datasets.

## 3. Chart pane vs View vs Tab vs Tab group vs panels

| Term              | Scope                            | Contains                               | Axes                         | Own viewport          | Series from other dataset | Status                   |
| :---------------- | :------------------------------- | :------------------------------------- | :--------------------------- | :-------------------- | :------------------------ | :----------------------- |
| **Chart pane** | Inside one OHLC view | Series and derived layers of that same chart | Shares the chart's time scale; own right price scale; no left axis | No independent viewport; time panning is shared, each pane's price scale is independent | No | Volume pane now (2.12); indicators later |
| **View**          | Inside one tab                   | One visualization surface: empty view, OHLC view, generic view, dataset table (`table`), or chart series table | Own full axes for graphical views; none for empty/table views | Yes for graphical views, synchronized with peers | Future: series keep source dataset (3.11); 0.1.0 graphical views share one dataset | Layout tree, `empty`/`plot`/`chart`/`table` kinds and X sync now; chart series table view Stage 4 |
| **Tab**           | Inside one tab group (Stage 4)   | Exactly one view                       | Delegated to the view        | Delegated to the view | Via its view              | Stage 4                  |
| **Tab group**     | Inside a session panel (Stage 4) | A strip of tabs and one active tab     | None                         | None                  | Via its tabs' views       | Stage 4                  |
| **UI panel**      | Window edge                      | Settings, command/status chrome        | None                         | None                  | No                        | Settings 3.20; table is a view |
| **Session panel** | Inside a session (Stage 4)       | One or more tab groups in a split layout; one group by default | None | None                  | Via its tabs' views       | Stage 4                  |

The **primary pane** (pane id 1) is the first (top) pane of an OHLC view; **secondary panes** (pane id 2 and below) follow below it. Price series live in the primary pane; volume and future indicator panes are secondary.

**Session panel is a UI panel.** Session panels are window chrome whose content is one or more **tab groups**. A **split layout** arranges tab groups horizontally or vertically inside a session panel; "split" is a layout mode, not an entity. A **chart pane** is not a UI panel: it is an engine layout unit inside one OHLC view.

**One tab, one view.** A **tab** shows exactly one **view**; the view determines the visualization and its behavior. An OHLC or generic chart view wraps one engine and may own chart panes; table views do not. A dataset table view is not synchronized with a chart, while a chart series table view may be; synchronization belongs to the view type, not to the tab. Opening several views means several tabs in one or more tab groups, not several views in one tab. A future multi-view tab (a view layout inside a tab) is reserved in the model but not introduced now; binjr-style multi-view tabs are deferred and remain an open question, because they would add another layout layer on top of tab groups and chart panes and complicate focus and command addressing.

**View type is independent of dataset type.** An OHLC dataset does not force an OHLC view (Chart engine): a generic/Plot view may show series from an OHLC dataset (for example a close projection or a price histogram). The view type determines the engine, whether chart panes exist and the synchronization behavior; the dataset is only the data source. Graphical views display series, not datasets; each series keeps its source dataset. In 0.1.0 graphical views usually share one dataset; series from different datasets in one graphical view belong to 3.11.

### View kinds and synchronization

| View kind                   | Product wording             | Engine                     | Chart panes | Own axes/viewport        | Synchronization                                                  |
| :-------------------------- | :-------------------------- | :------------------------- | :---------- | :----------------------- | :--------------------------------------------------------------- |
| **Empty view**              | empty view / universal view | None until first series    | No          | No axes                  | None; the first series chooses the `plot` or `chart` kind        |
| **OHLC view**               | OHLC view / market view     | `ChartView` (Chart engine) | Yes         | Own `ViewState`          | Synchronizes with other views through the core `ViewState`; shows OHLC price series, close projection or linked volume |
| **Generic view**            | generic view / XY view      | `PlotView` (Plot engine)   | No          | Own axes and `ViewState` | Synchronizes through the core `ViewState`; shows value series, close projection or derived content |
| **Dataset table view**      | dataset table view          | None (first-party `egui`)  | No          | No axes                  | Not synchronized with a chart viewport; shows dataset rows       |
| **Chart series table view** | chart series table view     | None (first-party `egui`)  | No          | No axes                  | May synchronize with a chart (Stage 4, 4.11); shows chart series |

**Why this matters:** "panel" alone is ambiguous across three different objects. Say **chart pane**, **UI panel** or **session panel**, never bare "panel"; for tab arrangement say **tab group** or **split layout**.

### Focus and addressing terms

| Term                  | Meaning | Not to be confused with |
| :-------------------- | :------ | :---------------------- |
| **Focus path**        | The single active branch `Session panel → Tab group → Tab → View → [Chart pane]`, stored in core/session state; the default target for commands without selectors and the structural focus shown in the status/command bar. | Keyboard focus; a UI widget handle. |
| **Keyboard focus**    | Transient ownership of keyboard input (chart canvas, table, command bar, picker/search field). It may move to a modal or command bar without changing the focus path. | The focus path. |
| **Focus coordinates** | Compact display tokens of the focus path using one/two-letter keys and colon (`pl:<id>`, `g:<id>`, `v:<id>`, optional `p:<id>`); only necessary levels are shown, all values are numeric ids, and command selectors keep the full `key=value` form. Derived targets (`dataset`, `series`, `axis`) are resolved inside the focused view, not focus levels. | Command path syntax. |
| **View id**           | A stable session-scoped numeric identifier assigned when a View is created (`1`, `2`, ...), persisted in the session, unaffected by reorder/move and never reused within the session. The View id is the value of the single `view=` selector. The display title is separate and may duplicate; no separate tab-level or generic target key is introduced. | Tab order/index; a file name; alternate addressing keys. |
| **Layout branch id**  | A stable session-scoped numeric identifier of a layout split node (`b1`, `b2`, ...), allocated monotonically when the branch is created, preserved when a branch is wrapped or promoted, and never reused after collapse within the session. Tree and UI display it as `b:<id>`, command `relative-to=` anchors use `b<id>`; the `root` anchor means the current root branch (not necessarily `b1`). A single-view root is a leaf with no branch, so the root branch id can change over time. While the command line is active, each view badge shows only its immediate parent branch (`b:<id> v:<id>`), never the ancestor chain. | View id; chart pane id; tab index. |

Focus is an explicit visible target with one authoritative path per session; a container remembers its active child so returning restores it. Hover and wheel scrolling never change the focus path. See [focus-model.ru.md](focus-model.ru.md) for the approved transitions, fallback, persistence and Zed findings.

## 4. Why a pane is not a view

A pane and a view are different because they belong to different levels of the model:

- **One engine vs several engines.** All panes live inside one Chart engine. A graphical view wraps a separate engine instance with its own renderer and input state; table views have no engine.
- **Structural time sharing vs explicit synchronization.** Panes share the chart's single time scale by construction. Graphical views have independent viewports and must be synchronized explicitly through the core `ViewState`.
- **Series context.** A pane can only host series of its own chart (price, volume, future indicators). A graphical view shows resolved series; each series remembers its source dataset, and future series from different datasets may share a graphical view (3.11).
- **Layout ownership.** Pane heights and separators belong to the engine; a view rectangle belongs to its tab (in 0.1.0, before tabs, the window arranges views in a binary layout tree of split nodes with two children each, orientation, ratio and stable branch ids `b:<id>` that are never reused; separators are 1 CSS px using the theme `separator` token).
- **Identity.** A pane has no session identity of its own. A view is the unit that owns series references, viewport and annotations in the session hierarchy; a tab owns only the view it displays.
- **Drawing and undo.** Chart panes participate in the chart's drawing and undo context. Core annotations are a first-party overlay; they do not turn a pane into a view.
- **UI level vs engine level.** UI panels, session panels and tab groups arrange window chrome; a split layout arranges tab groups. Chart panes arrange one engine's internal plot area. They look similar on screen but belong to different layers.

**Synchronization note.** Separate graphical views synchronize explicitly through the core `ViewState`: there is no sync by default, and `view-sync view=...` forms explicit groups of compatible graphical views (same X domain kind, non-empty common data X intersection). Within a group X is synchronized; value axes stay independent. The view whose live engine state is recorded is the source, peers are not read back, and there is no echo. `SyncScope { x, left, right }` is stored on the group as the extension point for future selective axis sync (value axes are not supported yet). Vendor `SyncGroup` is not used.

Calling a view a "panel" or a tab a "view" hides all of this and invites wrong assumptions about independent data, axes and synchronization.

## 5. Geometry

Current 0.1.0 window (before tabs):

```text
Window
├── UI panel (settings, command/status)   docked to an edge
└── View area
    ├── View 1 (own rectangle, own axes and time axis)
    │   └── OHLC chart (one Chart engine)
    │       ├── Pane 1 (primary, right price scale)
    │       └── Pane 2 (secondary, below, own right price scale)
    ├── View 2 (own rectangle, own axes)
    │   └── Generic chart (one Plot engine)
    ├── View 3 (layout cell, no engine)
    │   └── Dataset table view (`table`, first-party `egui`)
    └── ...
```

Stage 4 hierarchy:

```text
Session
├── Datasets (file → dataset → series; shared by views; each series keeps its source dataset)
└── Session panel (UI panel; primary visualization container; one by default)
    └── Tab groups (one or more; horizontal or vertical split layout; one by default)
        ├── Tab group (tab strip + one active tab)
        │   └── Tab (selectable tab; shows one View)
        │       └── View (surface: OHLC view, generic view, dataset table view, or chart series table view)
        │           ├── Graphical views: resolved series (each remembers its source dataset) + presentation + annotations
        │           ├── Table views: dataset rows (dataset table view) or chart series (chart series table view)
        │           └── Chart panes (OHLC view only; stacked; shared time, own right scale)
        └── Tab group ...
```

| Container         | Where it sits           | Arrangement                                                                     | Shared                     | Independent             |
| :---------------- | :---------------------- | :------------------------------------------------------------------------------ | :------------------------- | :---------------------- |
| **Chart pane**    | Inside one OHLC view    | Stacked top to bottom, appended below; no horizontal panes, no reordering       | One time scale, interaction and drawing context | Right price scale, stretch factor (draggable separator) |
| **View**          | Inside one tab (Stage 4); window content area in 0.1.0 | One view per tab; in 0.1.0 the window arranges views in a binary layout tree of split nodes (two children each) with orientation and ratio (default new view to the right) | Core `ViewState` when synchronized | Rectangle, full axes and gutters, engine, series references (each keeps its source dataset) |
| **Tab**           | Tab group (Stage 4)     | Selectable tab; shows one view                                                  | Nothing at the chart level | The view it contains    |
| **Tab group**     | Session panel (Stage 4) | Tab strip and one active tab; groups are arranged by the session panel's split layout | Session panel        | Its tabs and active tab |
| **UI panel**      | Window edge             | Docked left/right/top/bottom and resizable                                      | Window                     | Its own content         |
| **Session panel** | Session (Stage 4)       | A UI panel that hosts one or more tab groups in a split layout (one by default) | Session                    | Its tab groups          |

Panes are **always stacked**. In 0.1.0 the window arranges **views** in a **binary** layout tree: every split node has exactly two children (first = `left`/`top`, second = `right`/`bottom`) and carries a ratio of the first child plus a stable session-scoped branch id (`b:<id>`, never reused after collapse); `split=left|right|top|bottom` is the placement direction for a new view (`left`/`right` horizontal, `top`/`bottom` vertical) and `layout split=` sets the default side; split nodes are separated by a 1 CSS px theme separator with a ±4 CSS px hit area. `layout view=<id> move=... relative-to=` anchors to a bare view id (split that leaf), `b<id>` (wrap that branch, or its surviving sibling if the branch collapses), or `root` (the current root branch); a single-view root has no branch. Because splits are binary, branch anchors wrap the target branch rather than inserting another child into it; n-ary branches are deferred to task 3.21. In Stage 4 horizontal or vertical arrangement of tabs belongs to **tab groups** (split layout). These are not pane properties. There is no left/right pane placement in the market chart.

An editor-style **split pane** is a tab-group split, not a chart pane. When discussing window layout, say **tab group** or **split layout**; never call it a chart pane.

## 6. What can be opened where

| Content                                | OHLC primary pane                     | OHLC secondary pane | Generic view              | Separate view           |
| :------------------------------------- | :------------------------------------ | :------------------ | :------------------------ | :---------------------- |
| Primary OHLC price series              | Yes; one now, several with 3.8        | No                  | Close projection only     | Yes, as an OHLC view    |
| Primary value series from the table    | No in 0.1.0                           | No                  | Yes                       | Yes, as a generic view  |
| Volume                                 | Overlay or its own pane (2.12)        | Yes (2.12)          | Not applicable            | Not applicable          |
| Close projection                       | Yes, as a line/area/scatter/bars mark | No                  | Yes, as a value series    | Yes                     |
| Indicator derived from a source series | Later                                 | Later               | Not planned in 0.1.0      | —                       |
| Counts / derived layers                | No                                    | No                  | Post-0.1.0 derived counts (3.13–3.14) | Distribution view in Stage 3 (3.15) |
| Series from another dataset            | Future (3.11)                         | Future (3.11)       | Future (3.11)             | Currently separate view; one graphical view in 3.11 |

Rules:

- A pane never owns or displays a dataset directly; it shows series of its own chart view (each series keeps its source dataset). A dataset table view is the only view that shows dataset rows directly.
- Volume is linked to an OHLC source, not loaded as a standalone primary series.
- Indicators and counts are derived content; they are not edited in the table.
- 0.1.0 graphical views share one dataset; series from different datasets in one graphical view belong to 3.11.
- View type is independent of dataset type: a generic/Plot view may show series from an OHLC dataset (for example a price histogram or close projection); an OHLC dataset does not force the Chart engine. The view kind decides engine, panes and synchronization; the dataset is only the data source for series. An `empty` view has no series, engine or panes until its first series resolves it to `plot` or `chart`.
- A tab always shows one view; the view type decides whether it has chart panes and whether it can synchronize with a chart. Pane placement in this table applies only to OHLC views; empty, generic and table views have no chart panes.
- A **dataset table view** (`table`) shows dataset rows and is not synchronized with chart viewports; a **chart series table view** shows a chart's series and may synchronize with it. This is a property of the view type, not of the tab.

## 7. Axes and scales

| Capability                 | OHLC primary pane                                        | OHLC secondary pane             | Generic view     |
| :------------------------- | :------------------------------------------------------- | :------------------------------ | :--------------- |
| Time / X axis              | Shared by all panes                                      | Shared                          | Own per view     |
| Left value axis            | Not available                                            | Not available                   | Yes              |
| Right value axis           | Yes                                                      | Yes, its own scale              | Yes              |
| Logarithmic value scale    | Right scale                                              | Its own right scale             | Per side         |
| Percentage / indexed scale | 3.9 (vendor-native)                                      | Not applicable (volume)         | Planned 3.10     |
| Manual X range             | Shared; panning any pane moves time                      | Shared                          | Per view/axis    |
| Manual Y range             | Right scale                                              | Own right scale (`pane=2`)      | Left/right       |
| `fit`                      | X + right                                                | Shared X + own right (`pane=2`) | Per axis         |
| Core annotations           | `vline`/`zone` across panes; `hline` on its target pane; `zone` label on the primary pane; `vline` labels above the bottom-most pane | `vline`/`zone`; `hline` on its target pane | Rules and labels |

The market chart has only a right price scale. Multiple price series (3.8) share that one right scale; each pane keeps its own scale. The generic view has a full X + left/right Y axis model.

## 8. Capability matrix (current state)

Status values: **now** = implemented today; **0.1.0** = planned for the release (2.12); **post** = planned after 0.1.0 (Stage 3 tasks, e.g. 3.8–3.15); **later** = Stage 4 or later.

| Capability                                           | OHLC view (Chart)                                         | Generic view (Plot)              | Status / notes                   |
| :--------------------------------------------------- | :-------------------------------------------------------- | :------------------------------- | :------------------------------- |
| Primary data                                         | One OHLC price series                                     | One or more value series         | OHLC multiple series: post 3.8   |
| Mark kinds                                           | Candles, OHLC bars, close line/area/scatter/bars          | Line, area, scatter, bars        | Both now                         |
| Volume                                               | Overlay, separate pane or off (`series-style volume=`; ratios `view-style overlay-ratio=`/`ratio=`) | Not applicable | Now      |
| Value axes                                           | Right only                                                | Left and right                   | OHLC left axis stays unavailable |
| Multiple marks with independent Y                    | No (one price series now)                                 | Yes                              | OHLC multiple series: post 3.8   |
| Chart panes                                          | Volume pane now; indicator panes later                    | No pane concept                  | Now                              |
| Shared time across panes                             | Yes, structurally                                         | Not applicable                   | No `SyncGroup` inside one Chart  |
| Separate synchronized views                          | Yes: explicit `view-sync` X sync through core `ViewState` | Yes: explicit `view-sync` X sync | Value axes independent; no echo  |
| View split layout (layout tree with ratios)          | Yes: split tree with stable branch ids (`b:<id>`), draggable 1px separators, `layout split=` default side | Yes | Now           |
| Series visibility                                    | Command now; legend later (3.12)                          | Command now; legend later (3.12) |                                  |
| Annotations                                          | Core overlay; pane-spanning in 0.1.0                      | Rules and labels                 |                                  |
| Drawings and undo                                    | Engine drawings (not core annotations)                    | No drawings                      |                                  |
| Crosshair modes                                      | Engine has modes; product mode later                      | Boolean now; modes later         | Pre-release crosshair task       |
| Percentage/indexed price scale                       | No                                                        | No                               | Post 3.9 (Chart); Generic 3.10   |
| Series from another dataset in the same view         | Future (3.11)                                             | Future (3.11)                    | 0.1.0 graphical views share one dataset; each series keeps its source dataset |
| Vendor patch for the 0.1.0 scope                     | Not needed                                                | Not needed                       | 3.8/3.9 also expect no patch     |

## 9. Why one feature can require two vendor changes (3.6)

The vendored slice contains two engines that overlap conceptually but share no abstraction: axes and scales, input and gestures, layout and padding, hit-testing, theme and frame, rules and labels. A capability that lives **inside** an engine (input math, axis layout, scale modes, hit-testing) must be added to both engines if both need it. First-party code can only compose above the public API; it cannot make one engine's internal behavior apply to the other.

Examples in our slice:

| Concept                  | OHLC engine               | Generic engine                     |
| :----------------------- | :------------------------ | :--------------------------------- |
| Axis chrome              | `Appearance`              | `AxisOptions`                      |
| Keyboard navigation      | Engine interaction        | Narrow Plot patch in Stage 1       |
| Crosshair                | `CrosshairMode` / style   | Boolean toggle; modes need a patch |
| Layers and z-order       | `LayerPlugin` / `LayerId` | Mark add order only                |
| Panes                    | Native                    | Not available                      |
| Left value axis          | Not available             | Native                             |
| Percentage/indexed scale | Native                    | Not available                      |
| Bar/dot border fields    | Some candle options       | Needs a narrow patch (3.20)        |

This is why task **3.6** studies convergence. Until then:

- prefer first-party code when the engine API already exposes the capability;
- when the capability is engine-level and both engines need it, budget two changes or write an explicit documented limitation;
- never mirror core annotations into vendor drawings: core annotations remain the single source of truth.

## 10. Commands vs model terms

Command names are lowercase; model types are capitalized in prose. Keep the mapping explicit when writing docs, help text or issues.

| Command         | What it manages                                               | Model term                   | Notes                                                                               |
| :-------------- | :------------------------------------------------------------ | :--------------------------- | :---------------------------------------------------------------------------------- |
| `open`          | Load a source table into a dataset                            | dataset                      | Not a view. Dataset-only when mapping is ambiguous creates/replaces and focuses a `table` view; explicit mapping or a documented unambiguous case creates/replaces a `plot`/`chart` view. Visual `open` never mutates existing table views. |
| `range`, `zoom`, `pan`, `fit`, `pin` | Axis ranges, fitting and manual pinning  | axis range, `ViewState`      | Apply to the target axis; `fit` refits and returns to automatic, `pin` freezes the urrent visible range as manual. |
| `layout`        | Layout tree of views with stable branch ids (`b:<id>`): `split=` sets the default placement side; `move=`/`relative-to=` moves a view relative to a view id, `b<id>` or `root`; `ratio=` sets its parent split share; becomes targeted for tab-group split layout in 4.15 | view, layout branch, tab group | Named `layout` from the start so it survives the introduction of tabs; not a chart pane. |
| `view-open`, `view-focus`, `view-close`, `view-list` | View lifecycle, structural focus and view introspection | view, focus path | `view-open` creates an empty universal view; `view-close` is destructive (`confirm=true`); `view-list` is read-only and defaults to the layout tree (`format=list` prints the flat list). |
| `view-style`    | Chrome of the target graphical view: axes, grid, overlay ratio, auxiliary pane ratio | chart style, chart pane | `overlay-ratio=` sets the overlay share; `pane=<id> ratio=` sets an auxiliary pane's share; axes/grid/ratio are per-pane where applicable. |
| `series-style`  | Presentation of existing series on the target view (both engines), including `volume=overlay\|pane\|off` | presentation | Does not add or remove series; `volume=` is stored per OHLC series (`Presentation`). |
| `table`         | Targeted dataset table view and its per-view table state      | dataset table view, `table`  | Targets focused or `view=<id>` `empty`/`table` view; `dataset=` initializes an empty view or switches a table view's dataset; never moves focus; bare `table` is an error; not a chart pane or UI panel. |
| `vline`, `hline`, `zone`, `clear-annotations` | Logical annotations             | annotation                   | Anchored to the domain, not pixels.                                                 |
| `status`        | A state report                                                | status                       | Reports datasets, focus coordinates and the per-axis `ViewState`.                   |
| `profile-save`, `profile-list`, `profile-delete` | Parsing profiles             | parsing profile              | Not a dataset.                                                                      |
| `help`, `quit`  | Control                                                       | —                            | —                                                                                   |

Sessions are Stage 4 work (task 4.13); there are no session commands in the current catalog. There is no separate axis-mode command: `fit` returns axes to automatic and refits, while `pin` freezes the current visible range as manual.

## 11. Naming rules for docs, commits, issues and agents

- Say **chart pane** (or **pane** only in context) for a horizontal strip inside one OHLC view; generic and table views have no panes.
- Say **view** for one visualization surface inside a tab: **OHLC view**, **generic view**, **dataset table view** (`table`) or **chart series table view**. Use **split view** or **side-by-side views** for views arranged by `layout`. The dataset table is a view, not a panel.
- Say **tab** for the Stage 4 selectable element inside one tab group; one tab shows exactly one view. Do not describe a multi-view tab as current behavior; it is a reserved future extension, and binjr-style multi-view tabs are deferred (open question).
- Do not infer view type from dataset type: an OHLC dataset may be displayed in a generic view.
- Say **tab group** for a strip of tabs plus one active tab inside a session panel. A session panel hosts one or more tab groups; **split layout** is only how groups are arranged horizontally or vertically.
- Say **UI panel** for any `egui` docked panel and **session panel** for the primary visualization UI panel that hosts tab groups. Never bare "panel".
- Say **OHLC view** / **market view** and **generic view** / **XY view** when "chart" would be ambiguous.
- **Series** is data; **mark** is drawing style; **presentation** is per-series style; **chart style** is per-view chrome.
- Distinguish **primary**, **close projection**, **linked volume** and **derived** content. Do not call an indicator or a count a primary series.
- **Synchronized views** means separate engine instances. Panes are structurally time-aligned, not synchronized.
- **Engine** is the vendored `Chart`/`Plot`; **view** is the first-party `ChartView`/`PlotView`; **renderer** is `ChartRenderer` and its backend.
- **Focus** means the structural **focus path** unless explicitly qualified as **keyboard focus**; say **focus coordinates** for its displayed compact colon-token form (`v:1`, etc.).
