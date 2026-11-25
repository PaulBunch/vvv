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
│  UI shell (`vvv-ui`)  │   │  CLI (`vvv-app`)  │   │  MCP (Stage 4)  │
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
   ││   │  • Analysis & math (Stage 2/3: stats, similarity, rules)    │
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
│  • Rendering (`wgpu` GPU + `tiny-skia` CPU fallback)     │
│  • Pan / zoom / navigation events (stateless wrt files)  │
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

**Analysis & Math (Stage 2/3):**

- Summary statistics, automatic similarity search, and rule execution

Independent of the GUI and of any specific chart backend.

### 2. Chart Layer (`vvv-chart`) & Vendored Engine (`vendor/ferrochart`)

- **`vvv-chart` (first-party):** bridges `vvv-core` and the rendering engine. Owns domain-to-render adapters, viewport-width LOD/decimation (critical for keeping the `tiny-skia` CPU fallback responsive on hundreds of thousands of points), domain overlays (annotations, trade markers, indicators), and the `egui` rendering boundary (`egui_wgpu` `PaintCallback` or RGBA texture upload for CPU fallback).
- **`vendor/ferrochart` (narrow vendored slice: core + render):**
  - Accepts prepared data + current viewport
  - Low-level series rendering, pan/zoom, GPU (`wgpu`) + CPU fallback (`tiny-skia`)
  - Knows nothing about files, parsing profiles, sessions, commands, or MCP

Contract with the core: pass borrowed slices or shared immutable buffers (`Arc`) + viewport range (avoiding per-frame allocations/cloning on pan/zoom) → render and return navigation events to the core/shell.

### 3. UI Shell

Separate layer (tentatively `egui`).

- Application window
- Progressive UI: chart + minimal controls first; panels, tabs, and inspectors appear as needed
- Does not own the data model — only displays core state and dispatches commands

The architecture must allow adding UI without rewriting the data or chart layers.

### 4. Command Surface (Terminal CLI & In-GUI Prompt)

From the first prototype, all operations are driven by a unified text command grammar in `vvv-core`:

- **Terminal CLI (`vvv-app`):** standard CLI arguments and stdin/pipe mode for scripting, reproducibility, and headless execution.
- **In-GUI Command Line (`vvv-ui`):** modal command bar inside the chart window (triggered by `:` as in Helix or direct typing as in SolidCraft and OpenCADStudio) that dispatches into the exact same core command parser.
- **MCP (Stage 4):** thin wrapper over the same operations.

### 5. MCP (Stage 4)

A thin wrapper over the same set of core/CLI operations, not separate business logic.

## Data Flow (Minimal Scenario)

1. CLI or UI → "open CSV"
2. Domain core parses input → series + axis model
3. Core passes slice (or full series) + viewport to the chart engine
4. Chart renders; pan/zoom events flow back to the core/shell
5. Annotations are written in logical coordinates and saved separately from CSV

## Deliberately Deferred

- Concrete working cache and session file formats
- API details of the vendored FerroChart slice
- Streaming disk reads on pan (start with "series in RAM + LOD")
- Image/screenshot overlay layer positioning and rendering

## Related Documents

- [spec.md](spec.md) — requirements and axis model
- [tech-choice.ru.md](tech-choice.ru.md) — chart layer choice and boundaries (RU)
- [../ROADMAP.md](../ROADMAP.md) — stages
