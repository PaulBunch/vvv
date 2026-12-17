# vvv

A general-purpose, local-first tool for visualizing and exploring large 2D numerical datasets.

Supports mathematical, time-series, harmonic, statistical, log, and market data.
The primary practical context at the current stage is historical market data research and trading system verification, though the tool is not limited to market data.

## Goal

- Visualize large volumes of numerical data with responsive performance
- Manually search for and annotate patterns
- Automatically find similar occurrences across available history
- Run manual and automated rule/system verification on history with visual feedback
- Compute statistics and save research sessions
- Compare numerical series against external images (screenshot-overlay)
- Expose full tool operability to both humans and LLM agents via MCP

Priority is to build on existing open-source components (such as the chart engine) where justified, while keeping full control over the data model and UX.

## Principles

- **Clarity and accuracy over decoration:** prioritize exact data representation and low-latency interaction.
- **Chart at the center:** minimal progressive UI (`egui`) that grows around the chart only as needed.
- **Data first:** render and inspect raw series reliably before adding complex transformations.
- **Extensible geometry:** treat market candlesticks as an important special case within a general axis and series model.
- **Command-driven & agent-ready:** core operations share a unified command surface across terminal CLI, an in-GUI command prompt, and future MCP—never locked inside GUI-only workflows.

## Usage

Bare `vvv` opens the GUI. Every other invocation is headless: it runs commands, prints results to `stdout`, exits, and never opens a window.

```sh
# Launch the GUI
vvv

# Headless: load the CSV, print the result, and exit (no window)
vvv open data/sample.csv

# Headless: run several commands in order
vvv exec "open data/sample.csv" "range 0 100" "status"

# Headless: run a command script from stdin
vvv --stdin < script.vvv
```

A `script.vvv` is a plain command script (one command per line, with `#` comments allowed), not a saved session. Open a dataset in the GUI with `:open <path>`; there is no `vvv <file>` shortcut. `vvv --help` restates the rule, and `vvv help [command]` lists the DSL commands; a path-like first argument points back to the GUI `:open` flow.

## Project map

- [`crates/`](crates/) — first-party workspace: domain core, chart layer, `egui` shell and the single binary.
- [`vendor/`](vendor/) — pinned upstream slices of the FerroChart chart/render engine; attribution is recorded in [`NOTICE`](NOTICE).
- [`docs/`](docs/) — long-form documentation:
  - [spec.md](docs/spec.md) — requirements and axis model
  - [architecture.md](docs/architecture.md) — layers, data flow and engine boundaries
  - [commands.md](docs/commands.md) — command grammar and catalog
  - [command-bar-ui.md](docs/command-bar-ui.md) — in-GUI command bar behavior
  - [ui-style.md](docs/ui-style.md) — UI principles and style tokens
- [ROADMAP.md](ROADMAP.md) — stages, current progress and next work
- [AGENTS.md](AGENTS.md) — engineering rules for contributors and coding agents

Research notes and atomic task checklists live inside `docs/`; start with the documents above.

## Status

Stage 1 is complete; Stage 2 (data and verification) is in progress for the 0.1.0 scope — see [ROADMAP.md](ROADMAP.md). The current prototype provides a single binary with a headless command CLI and an `egui` GUI, local CSV loading with explicit numeric, date/time and categorical axes, mapping profiles and a session dataset registry, line and OHLC rendering with pan/zoom, navigation and large-series decimation, typed logical annotations, a dataset table, focus and command addressing with flat selectors, and an in-GUI `:` command bar backed by the same command catalog as the CLI.

## Acknowledgments

The name `vvv` stands for the initials of a senior colleague and creator of _Analiz_ (an internal Windows research tool), whose software and our joint work on evolving it inspired this project.

- **Chart engine:** [FerroChart](https://github.com/0x0077/ferrochart) (Apache-2.0); the vendored slice and its attribution are recorded in [NOTICE](NOTICE).
- **Interaction and visual language:** [Helix](https://github.com/helix-editor/helix) (MPL-2.0) and [Zed](https://github.com/zed-industries/zed) (GPL-3.0-or-later) are design references for the command bar, status line and typography. No source code from either project is included.
- **Fonts:** [Lilex](https://github.com/mishamyrt/Lilex) (SIL OFL 1.1), vendored in `crates/vvv-chart/assets/fonts`; the vendored JetBrains Mono subset remains the text-engine fallback.
- **Icons:** small functional icons are redrawn from [Lucide](https://lucide.dev) (ISC) references used by Zed; the geometry is re-authored with `egui::Painter` and no SVG files are shipped — see [NOTICE](NOTICE).
- **Theme colours:** the current Gruvbox Dark palette is based on Zed's MIT-licensed theme; only colour values are reused, not the theme file.

## License

Licensed under the [Apache License, Version 2.0](LICENSES/Apache-2.0.txt).

Copyright 2026 Paul Bunch — see [NOTICE](NOTICE) for attribution details.
