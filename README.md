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

## Project map

- [`crates/`](crates/) — first-party workspace: domain core, chart layer, `egui` shell and the single binary.
- [`vendor/`](vendor/) — pinned upstream slices of the FerroChart chart/render engine; attribution is recorded in [`NOTICE`](NOTICE).
- [`docs/`](docs/) — long-form documentation:
  - [spec.md](docs/spec.md) — requirements and axis model
  - [architecture.md](docs/architecture.md) — layers, data flow and engine boundaries
  - [commands.md](docs/commands.md) — command grammar and catalog
  - [command-bar-ui.md](docs/command-bar-ui.md) — in-GUI command bar behavior
- [ROADMAP.md](ROADMAP.md) — stages, current progress and next work
- [AGENTS.md](AGENTS.md) — engineering rules for contributors and coding agents

Research notes and atomic task checklists live inside `docs/`; start with the documents above.

## Status

Early prototype in active development (**Stage 1** in [ROADMAP.md](ROADMAP.md)): Cargo workspace, unified CLI / in-GUI command surface, local CSV loading, and basic series rendering are in place.

## Acknowledgments

The name `vvv` stands for the initials of a senior colleague and creator of _Analiz_ (an internal Windows research tool), whose software and our joint work on evolving it inspired this project.

- **Chart engine:** [FerroChart](https://github.com/0x0077/ferrochart) (Apache-2.0); the vendored slice and its attribution are recorded in [NOTICE](NOTICE).
- **Interaction and visual language:** [Helix](https://github.com/helix-editor/helix) (MPL-2.0) and [Zed](https://github.com/zed-industries/zed) (GPL-3.0-or-later) are design references for the command bar, status line and typography. No source code from either project is included.
- **Fonts:** [Lilex](https://github.com/mishamyrt/Lilex) (SIL OFL 1.1), vendored in `crates/vvv-chart/assets/fonts`; the vendored JetBrains Mono subset remains the text-engine fallback.
- **Theme colours:** the current Gruvbox Dark palette is based on Zed's MIT-licensed theme; only colour values are reused, not the theme file.

## License

Licensed under the [Apache License, Version 2.0](LICENSES/Apache-2.0.txt).

Copyright 2026 Paul Bunch — see [NOTICE](NOTICE) for attribution details.
