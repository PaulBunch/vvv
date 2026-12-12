# vvv — Specification

## Purpose

A general-purpose, local-first tool for visualizing and exploring large 2D numerical datasets.

Supported data types include (without limitation):

- mathematical series
- time-series
- harmonic data
- statistical distributions
- log data
- market data (OHLC, volume, and derived series)

The primary practical context at the current stage is historical market data research and trading rule/system verification, though the tool is not limited to market data.

Existing open-source components (such as the chart rendering engine) may be adapted as building blocks while keeping full control over the domain model, CLI, and UX.

## Context

The project is developed as a standalone open-source tool. Near-term scenarios prioritize large local series (including market OHLC and derived data) and historical rule verification; the same mechanisms must also serve non-market 2D data.

Typical input sources:

- CSV and tabular files
- columnar formats (Parquet and similar) and exports from exchange or other APIs prepared outside `vvv` (later stages)

## Functional Requirements

### Visualization

1. Display large volumes of 2D data (tens to hundreds of thousands of points or bars) with responsive performance.
2. Zoom, pan, and synchronize multiple panels and views.
3. Support financial representations (OHLC / candlesticks, volume) as a special case on a shared axis model, rather than the sole chart geometry.
4. Overlay user-defined markers, zones, lines, and annotations.
5. **Screenshot-overlay:** an image underlay (e.g., a screenshot of an external chart) behind a numerical series—scaled to axis ranges and anchored to reference coordinates for visual data verification.
6. Support multiple scales and timeframes (for time-series).
7. Export and save views (including screenshots) and research sessions.

### Axis Model and Chart Types

The goal is to establish an extensible model **before** implementation so that market candlesticks do not become the hidden "only" core geometry, while avoiding time spent on rare chart types in the first pass.

#### Axes

The domain core must distinguish the role of the horizontal axis rather than treating everything as a bare set of points:

- **Continuous X** — real-valued or time axis preserving intervals (gaps take space). Suitable for mathematical series, uniform samples, and logs on a true time scale.
- **Discrete / indexed X** — equal-width slots `0…N-1` onto which domain keys/labels (timestamps, categories) map. Typical market candlestick mode: weekend and overnight gaps are compressed so bar steps remain uniform. Annotations on discrete axes must anchor to the underlying domain key (e.g., timestamp) rather than raw slot indices so prepending historical data does not shift existing markup.
- **Two continuous axes (X–Y)** — points or curves without a mandatory time order (functional relationships, phase plots, scatter).
- **Categorical X** — named bars without a numeric metric on the axis (comparative bar charts).

Polar and more exotic coordinate systems can be kept in mind as future extensions, but should not be implemented until a concrete use case appears.

The vertical axis is continuous (linear) by default; linear and logarithmic scaling are permitted on both axes (log Y alone is sufficient for v1 as a desirable extension, not a blocker).

#### Series and Presentation

Separate from the axis type, each series defines _how_ it is drawn:

- line, markers, line with markers
- area fill under line
- bars (derived counts and a separate distribution view are planned, see [ROADMAP.md](../ROADMAP.md))
- OHLC / candlesticks; volume as a linked series on the same or a separate panel

Styling (color, stroke width, opacity, stacking of multiple series) is a series property, not separate "chart types" in a menu.

In this model, a candlestick chart is a **special case of a discrete X axis** with a composite glyph (`open–high–low–close`) per slot, rather than a special geometry around which the entire application is built.

#### Implementation Priority

The focus is on immediate research tasks (series, distributions, market data), not a full catalog of spreadsheet charts.

| Priority  | What                                              | Why                                              |
| --------- | ------------------------------------------------- | ------------------------------------------------ |
| **1**     | Line / markers / area on a Cartesian plane        | Math, time-series, and log data                  |
| **1**     | Scatter (X–Y)                                     | Statistical relationships, arbitrary 2D datasets |
| **1**     | Bars (derived counts and distribution views are follow-ups) | Frequencies, bins, category comparisons |
| **2**     | OHLC / candlesticks and volume                    | Market special case on the same infrastructure   |
| **3**     | Multiple series, panel sync, log-scale            | Research ergonomics without changing the model   |
| **later** | Polar, stacked presentation charts, niche presets | Only when real demand appears                    |

Stage 1 must already rest on the explicit axis model (`continuous`, `discrete`, `X–Y`), even if the UI initially exposes only two or three views. That way, timeframe switching, annotations in logical domain coordinates, and subsequent chart types will not require rewriting the core.

### Pattern Research and Discovery

1. Manual visual search and markup of patterns, shapes, and zones.
2. Once a pattern is identified, automatically find and collect similar occurrences across available history.
3. Filter and segment data by conditions, periods, and other criteria.

### Statistics and Analysis

1. Compute and visualize basic summary statistics (normalization, means, deviations, distributions, period segmentation) without manual calculation in external spreadsheets.
2. Derived counts and other distribution views.
3. Extensible metrics (eventually via optional scripts).

### Trading System Verification

1. Manual verification of trading rules and systems on available history.
2. Automated verification (running rules and conditions over history) with visual feedback.

### Data Handling

1. Load data from common formats (CSV, and later Parquet and similar).
2. Flexible parsing of raw or non-standard CSVs: configurable date-time rules (including templates/regex) with savable, reusable profiles and partial format auto-detection. UX should be noticeably smoother than `binjr`.
3. Local persistence (files or an embedded lightweight database) for working cache, annotations, and research sessions.
4. Incremental data updates without full reloads.

### Interface & Control Surfaces

1. **Unified command surface (Terminal CLI & In-GUI Prompt):** core operations (loading data, changing views, managing annotations, querying statistics) are driven by a single command engine available from the first prototype both via **terminal CLI** (arguments/stdin for scripting and headless execution) and via an **in-GUI modal command line** opened with `:` (single activation key; direct typing is a possible future setting). The grammar, Stage 1 command catalog, and completion behavior are specified in [commands.md](commands.md).
2. **Progressive UI:** minimal sufficient GUI (`egui`) centered on the chart and command prompt, growing around the chart as panels and inspectors are needed. Command bar layout, overlays, and key handling are specified in [command-bar-ui.md](command-bar-ui.md).
3. **Cross-platform:** Linux and Windows at minimum.

### LLM Integration (MCP)

1. Expose core and CLI operations via Model Context Protocol (MCP) in later stages so both humans and LLM agents can operate the tool.
2. Programmatic control over loading data, navigation, annotation, similarity search, and statistics retrieval without GUI-only bottlenecks.

## Non-Functional Requirements

- **Performance:** responsive interaction on large datasets (tens to hundreds of thousands of points/bars, including 10–20+ years of daily data and multi-year intraday data).
- **Openness & Deployment:** permissive open-source stack (`Apache-2.0`), local-first execution, single-binary or minimal-dependency deployment without external cloud services.
- **Reproducibility:** deterministic CLI/MCP execution and self-contained research session files.

## Out of Scope (Current Stage)

- Live trading, broker connections, and order execution.
- Multi-user mode and cloud storage.
- Full strategy DSLs on the level of Pine Script.
- Scripting layer (e.g., optional Python bindings for custom analysis) — deferred past Stage 1; Python is excluded as a UI stack.

## Acceptance Criteria

### Full Scope Criteria

The completed tool must enable a user or LLM agent to:

1. Load and explore large numerical datasets locally with low-latency interaction.
2. Search for patterns visually and annotate series in logical domain coordinates.
3. Automatically find similar occurrences across history from a marked reference pattern.
4. Run manual and automated verification of rules or trading systems on historical data with visual feedback.
5. Compute basic summary statistics directly within the tool.
6. Persist and restore complete research sessions (views, annotations, and state).
7. Overlay an external screenshot and align it with a numerical series.
8. Operate core workflows programmatically via CLI and MCP.

When evaluating or adapting open-source components (such as the chart engine), priority goes to open-source licensing, local execution, performance on large series, and clean programmatic extensibility.

### Minimal Acceptance Scenario (Stage 1 Prototype)

The baseline working scenario required before adding pattern search, screenshot-overlay, or MCP:

1. Open a local CSV file containing tens to hundreds of thousands of points or bars (via terminal CLI arguments or the in-GUI `:` command prompt).
2. Render it as a line or candlesticks (depending on columns) on top of the explicit axis model defined in this document.
3. Pan and zoom smoothly without noticeable frame drops at the target volume.
4. Create simple annotations (a line or zone) via command prompt or direct chart interaction, anchored to logical domain coordinates (e.g., `x` value or timestamp, not pixels).
5. Save the annotations/session and restore them accurately upon reopening the same series.

Screenshot-overlay, Parquet cache, automatic similarity search, and MCP belong to subsequent stages and do not block this baseline milestone.
