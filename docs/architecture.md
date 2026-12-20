# vvv Architecture

High-level layer separation. Concrete details (types, file formats, APIs) are refined in Stage 1.

## Principles

- **Chart at the center.** UI grows around it as needed (progressive disclosure). Adding panels must not require rewriting the architecture.
- **The chart engine does not own history.** It receives a prepared slice/series + viewport and is responsible only for rendering and navigation.
- **Logical coordinates.** Annotations and sessions live in view axis coordinates, not pixels.
- **CLI and core before rich UI.** The command surface is available from the first prototype; GUI and MCP build on the same operations.
- **Own domain model.** Axes (continuous / discrete / X–Y), series, and annotations live in the data/math core, not in the chart library.

## Layers

```text
┌───────────────────────┐   ┌───────────────────┐   ┌─────────────────┐
│  UI shell (`vvv-ui`)  │   │  CLI (`vvv-app`)  │   │  MCP (Stage 5)  │
│  (`egui` / `eframe`)  │   │  (args / stdin)   │   │  (agent tools)  │
└──┬────────────────┬───┘   └──────────┬────────┘   └────────┬────────┘
   │↑               │                  │                     │
   ││               │ commands / state │                     │
   ││               └──────────────────┼─────────────────────┘
   ││                                  ↓
   ││   ┌─────────────────────────────────────────────────────────────┐
   ││   │  Domain Core (`vvv-core`, headless Single Source of Truth)  │
   ││   │  • Unified command parser/dispatcher                        │
   ││   │  • Input parsing (CSV → Parquet/cache)                      │
   ││   │  • Axis & series model, logical annotations & sessions      │
   ││   │  • Analysis & math (Stage 3/4: stats, similarity, rules)    │
   ││   └───────────┬──────────────────┬──────────────────────────────┘
   ││               │                  │
   ││          local files             │ borrowed slices /
   ││    (CSV / cache / sessions)      │ Arc + viewport
   ↓│                                  ↓
┌───┴──────────────────────────────────────────────────────┐
│  Chart Layer (`vvv-chart`)                               │
│  • Core-to-engine adapters, LOD/decimation, overlays     │
│  • `egui` integration (`egui_wgpu` / texture fallback)   │
└───────────────────┬──────────────────────────────────────┘
            render  │                  ↑
           commands │                  │ pan / zoom /
                    ↓                  │ hover events
┌──────────────────────────────────────┴───────────────────┐
│  Vendored Chart Engine (`vendor/ferrochart`)             │
│  • `ferrochart-plot`: numeric/log/category/date axes,    │
│    line/area/scatter/bars/heatmap, rules & labels        │
│  • `ferrochart-core`: time-indexed OHLC `Chart`, panes   │
│  • Rendering (`wgpu` GPU + `tiny-skia` CPU fallback)     │
│  • Pan / zoom / hit-test / crosshair (files-agnostic)    │
└──────────────────────────────────────────────────────────┘
```

### 1. Domain Core

Single source of truth for data, state, and domain logic.

**Data & State:**

- Loading and parsing input series
- Explicit axis model (see [spec.md](spec.md)): continuous X, discrete/indexed, X–Y, categorical
- Series as presentation (line, area, candlesticks, bars…), not separate "chart types"
- Annotations (lines, zones, markers) in logical coordinates, separate from numerical series
- Research sessions and working cache (later)

**Analysis & Math (Stage 3/4):**

- Summary statistics, automatic similarity search, and rule execution

Independent of the GUI and of any specific chart backend.

### 2. Chart Layer (`vvv-chart`) & Vendored Engine (`vendor/ferrochart`)

- **`vvv-chart` (first-party):** bridges `vvv-core` and the rendering engine. Owns domain-to-render adapters, the `Plot`/`Chart` view objects, domain overlays (annotations, trade markers, indicators, screenshot layer), and the GPU offscreen target plus the RGBA fallback. `vvv-ui` installs the `egui_wgpu` paint callback on the shared device or uploads the RGBA texture for the CPU backend.
- **`vendor/ferrochart` (vendored slice: core + text + both renderers + plot):**
  - `ferrochart-plot` — `Plot` for generic 2D charts: continuous numeric X, continuous date X, logarithmic X/Y, categorical X/Y, X–Y scatter, lines, areas, bars, histograms/heatmaps, rules (vertical/horizontal lines and bands) and labels. Built-in pan/zoom, axis scaling, hit-testing, crosshair and per-pixel-column line decimation.
  - `ferrochart-core` — `Chart` for time-indexed financial series (candlesticks, OHLC bars, volume, transforms, indicators, bands, price lines, markers, drawings), panes, sync groups and chart state.
  - `ferrochart-text`, `ferrochart-render-cpu`, `ferrochart-render-wgpu` — text, CPU (`tiny-skia`) and GPU (`wgpu`) `Frame` renderers.
  - All of it accepts prepared data + a viewport; knows nothing about files, parsing profiles, sessions, commands, or MCP.

The split follows the axis model in [spec.md](spec.md): use `Plot` for continuous numeric/date, X–Y and categorical charts; use `Chart` for the discrete, bar-indexed market axis with OHLC/volume and financial drawing tools.

Contract with the core: pass prepared columns once (avoid rebuilding mark data per frame), change only the viewport through `Plot::set_view` / `Chart::time_scale` / `handle_input`, and return navigation, hover and click events to the core/shell. One `Plot` or `Chart` stays alive per renderer so layer caches and internal LOD state remain valid. Each graphical view owns one `ChartRenderer` (holding one `PlotView` and one `ChartView`); table views have no `ChartRenderer` or engine, so engine reuse applies only to `plot`/`chart` views. Multiple renderers share GPU resources through the public `ChartGpu`, so adding views does not duplicate device-side setup.

**Multiple views and panes (2.12).** One `Plot` hosts several marks/series with independent left/right axes and per-series visibility. One OHLC `ChartView` draws volume as an overlay, in a separate pane, or off; a volume pane shares the chart time scale and has its own right price scale and per-pane axis chrome. Core annotations render in every pane (`vline`/`zone`), `hline` and its label belong to one target pane (the view's active pane by default or an explicit `pane=`), `zone` labels stay at the top of the primary pane, and `vline` labels sit above the time axis under the bottom-most pane. Both first-party view types keep their breathing room inside the engine: `Chart` uses `Appearance::padding` and `Plot` reuses the same core `Padding` type, so view surfaces fill their layout cells and engine-drawn pane separators reach the view edges. Separate graphical views synchronize explicitly through the core `ViewState` (not the vendor `SyncGroup`): no sync exists by default, and `view-sync view=...` forms explicit groups of compatible graphical views (same X `AxisKind`, non-empty common data X intersection). Within a group the source view's live engine state propagates its enabled axes; peers are never read back, so there is no echo or feedback loop, and value axes stay independent (only X is supported now, with `SyncScope { x, left, right }` kept extensible). Data mutations revalidate affected groups and detach an incompatible view with a notice. Views carry a stored type: universal `empty` until the first series resolves it to `plot` or `chart` from the mapping, removal of the last series returns it to `empty`, and `table` is a dataset-backed dataset table view (restored snapshots normalize to `empty`); panes exist only on `chart` views. Table views have no series, axes or panes; their table rows are dataset-owned, while per-view table state (dataset, hidden columns, search, row numbers, pad) lives in core. Dataset-only `open` creates/replaces and focuses a placed `table` view, targeted `table dataset=` initializes an `empty` view as `table`, `view-remove` removes it while datasets survive, and visual `open` never mutates existing table views. The UI arranges views in a binary layout tree of split nodes (each with two children, orientation, ratio and a stable session-scoped branch id, allocated monotonically, rendered as `b:<id>`, never reused after collapse; `layout view=... move=... relative-to=` anchors to a view leaf id, a `b<id>` branch, or `root` for the current root branch, wrapping the branch or its surviving sibling when it collapses), paints 1 CSS px `separator`-token dividers with ±4 CSS px drag hit areas (`MIN_VIEW_WIDTH_CSS = 96` px / `MIN_VIEW_HEIGHT_CSS = 24` px clamp shared with pane ratios), and routes input to the view under the cursor/focus. Table views are rendered inside their layout cell with first-party `egui` using per-view UI caches; clicking a table view activates focus and moves keyboard focus to the table, and chart input clears table focus.

**Presentation state.** `vvv-core` owns the view-level `ChartStyle` and each series' `Presentation`; core setters bump a monotonic `presentation_revision`. The chart layer compares `(data_revision, presentation_revision)` and, when either changed, re-applies axis and mark options once, rebuilding mark data only for a new `data_revision` (and replacing a mark at the same index when its kind switches). `ChartView` follows the same split: a new `data_revision` replaces the OHLC columns, while a presentation-only revision updates `SeriesOptions` (color, `visible`) and `Appearance` (`price_axis`, `time_axis`, `grid`). Pan/zoom still changes only the viewport and never re-enters the data path.

Annotations are a first-party `LayerPlugin` overlay on the market `Chart` (all panes for `vline`/`zone`; `vline` labels above the bottom-most pane's time axis; `zone` labels atop the primary pane; `hline` in its target pane) as well as plot rules on `Plot`; both read the core `Annotation` model in logical coordinates, so pan/zoom and prepends need no data rebuild.

Host decision: the UI host is `egui`/`eframe`; `ferrochart-winit` is deliberately not vendored. Rationale and the `egui` vs `winit` comparison: [ferrochart-audit.ru.md](ferrochart-audit.ru.md) (RU).

### 3. UI Shell

`egui`/`eframe` (decided after the FerroChart audit, see [ferrochart-audit.ru.md](ferrochart-audit.ru.md) (RU)).

- Application window
- Progressive UI: chart + minimal controls first; panels, inspectors and dialogs appear as needed (the dataset table is a `table` view in the layout)
- Converts `egui` input into engine `InputEvent`s and applies `InputResult::cursor`; does not compute pan/zoom/viewport itself
- Does not own the data model — only displays core state and dispatches commands

The architecture must allow adding UI without rewriting the data or chart layers.

### 4. Command Surface (Terminal CLI & In-GUI Prompt)

From the first prototype, all operations are driven by a unified text command grammar in `vvv-core`:

- **Terminal CLI (`vvv-app`):** standard CLI arguments and stdin/pipe mode for scripting and reproducible headless execution; bare `vvv` is the only GUI entry point and every other invocation is headless.
- **In-GUI Command Line (`vvv-ui`):** modal command bar inside the chart window (triggered by `:` as in Helix or direct typing as in SolidCraft and OpenCADStudio) that dispatches into the exact same core command parser.
- **MCP (Stage 5):** thin wrapper over the same operations.

### 5. MCP (Stage 5)

A thin wrapper over the same set of core/CLI operations, not separate business logic.

## Data Flow (Minimal Scenario)

1. CLI or UI → "open CSV"
2. Domain core parses input → series + axis model
3. Core passes slice (or full series) + viewport to the chart engine
4. Chart renders; pan/zoom events flow back to the core/shell
5. Annotations are written in logical coordinates and saved separately from CSV

## Deliberately Deferred

- Concrete working cache and session file formats
- Screenshot-overlay rendering: the engine has no image-underlay draw command; the layer will be first-party (`vvv-chart`) or composed in `egui`, anchored via `Plot::value_to_px` / `px_to_value`
- Streaming disk reads on pan (start with "series in RAM + LOD")
- Value-axis synchronization (`view-sync axes=` currently accepts only `x`), categorical sync intersection rules, and persisted sync groups/configurations
- Cross-dataset series on one view (task 3.11); indicator panes (beyond volume)
- A left value axis on the market `Chart`: the vendor exposes only the right price scale, so OHLC commands reject `axis=left` and `fit axes=left` until that becomes vendor work

## Related Documents

- [spec.md](spec.md) — requirements and axis model
- [terminology.md](terminology.md) — canonical pane/view/tab and engine vocabulary
- [ferrochart-audit.ru.md](ferrochart-audit.ru.md) — upstream crate audit and UI host decision (RU)
- [tech-choice.ru.md](tech-choice.ru.md) — chart layer choice and boundaries (RU)
- [../ROADMAP.md](../ROADMAP.md) — stages
