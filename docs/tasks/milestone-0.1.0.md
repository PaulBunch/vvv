# Milestone 0.1.0 — first public release

Release gate split out of [stage-2.md](stage-2.md); status source: [ROADMAP.md](../../ROADMAP.md). Post-0.1.0 tasks: [stage-3.md](stage-3.md).

Cut the first public release after tasks 2.1–2.14 are accepted (including the research/approval tasks 2.8–2.11.1, 2.11.2–2.11.3 focus core and command alignment, 2.7 Chart/Plot parity, 2.12 multiple series/panes/sync, 2.13 cursor settings and 2.14 simple picker), before the Stage 3 tasks. This is a release gate, not a feature task: it does not add scope beyond 2.1–2.14.

**In 0.1.0**

- 2.1–2.6: binjr research decisions, reusable CSV parsing profiles, explicit X/Y series mapping, a read-only data table, chart types and presentation (configured via commands), candlesticks with volume.
- 2.7: Chart/Plot parity for OHLC.
- 2.8–2.11.1: documentation/decision tasks with no production code changes — 2.8 Helix research note, 2.9 approved terminology/hierarchy, 2.10 focus model and interaction targets, and 2.11.1 command/addressing model draft.
- 2.11.2–2.11.3: focus core implementation (single focus path, numeric view ids, `view=` resolution, transitions/fallback, persistence, coordinates) and alignment of current commands/catalog/parser/UI/CLI/docs/tests with the approved model.
- 2.12: multiple series, panes, axes and synchronized views.
- 2.13: cursor/crosshair settings (lines off and labels false by default, explicit magnet and radius; icon and Plot highlight independent).
- 2.14: simple reusable picker for interactive selection of files, datasets, series and views (not a persistent tree); every action has a command equivalent.
- Stage 1 capabilities: headless CLI and GUI, pan/zoom/hit-testing/keyboard navigation, typed logical annotations, dataset registry/table and focus/command addressing with flat selectors.

Task 2.5 is accepted when presentation, axis and grid can be controlled **via commands** (a GUI settings panel is not required).

**Not in 0.1.0** (post-release, [stage-3.md](stage-3.md)): `columns` (3.1), semantic X validation (3.2), command-bar/status polish (3.3), data composition (3.4), columnar cache (3.5), FerroChart convergence study (3.6), per-series X columns (3.7), multiple price series on OHLC (3.8), percentage/indexed scales on OHLC (3.9) and Generic Plot (3.10), series from multiple datasets in one view (3.11), chart legend (3.12), derived counts and distribution view (3.13–3.15), range clamp (3.16), image export (3.17), screenshot-overlay (3.18), theme system (3.19), chart settings panel (3.20), status output scopes (3.22), and UI panels/tabs (Stage 4 session model).

**Release checklist**

- [ ] Scope: 2.1–2.14 acceptance criteria pass, including 2.7 parity, 2.11 focus/command alignment, 2.12 series/panes/sync, 2.13 cursor/crosshair settings and 2.14 simple picker; no release-blocking bugs remain.
- [ ] End-to-end smoke: open a profile-based CSV, remap columns, switch presentation, render candles + volume, annotate on both line and OHLC views, open multiple series/panes, verify focus/command addressing and the dataset table; repeat the supported paths through the headless CLI.
- [ ] Version/tag: workspace version `0.1.0` (already set), `vvv --version` reports it, `Cargo.lock` is committed, and an annotated `v0.1.0` tag is created on `main`.
- [ ] Release notes: user-facing summary, known limitations (including any deferred Chart capability such as a left value axis or independent `axis-line`) and compatibility notes; add `CHANGELOG.md` or use the GitHub release notes for 0.1.0.
- [ ] Docs: update `README.md`, `docs/spec.md`, `docs/architecture.md` and `docs/commands.md`; keep `ROADMAP.md`, `docs/tasks/stage-2.md` and this file in sync.
- [ ] CI (currently absent): add a GitHub Actions workflow on Linux with `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` and a release build; cache Cargo; keep GPU tests on the CPU fallback where no adapter is available.
- [ ] Binary packaging: build `vvv-app`, attach archives (`.tar.gz` on Linux/macOS, `.zip` on Windows) with SHA-256 checksums to the GitHub Release.
- [ ] Organization: create the `0.1.0` milestone and issue labels, decide the release owner, and release from `main`; a `CONTRIBUTING.md` and issue templates are optional for 0.1.0.

**Open questions**

- Target platform matrix: propose Linux x86_64 and Windows x86_64 as tier 1, macOS arm64/x86_64 as tier 2 or source-build only; decide before the first artifact build.
- Code signing/notarization: Windows Authenticode and macOS notarization need accounts and cost; 0.1.0 can ship unsigned if that is acceptable.
- Distribution: GitHub Releases only; crates.io publication stays deferred until the first-party crates have metadata and a stable API.
- Release cadence and support: 0.x may change session/command formats; state the compatibility policy in the release notes.
- MSRV: advertise Rust 1.95 or keep the current workspace requirement as build-from-source guidance.
- CI depth: whether tag builds alone produce artifacts or every `main` push also runs the release profile.
