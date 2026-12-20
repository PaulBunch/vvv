# Stage 4 — Research and Systems

Execution breakdown of Stage 4 tasks in [ROADMAP.md](../../ROADMAP.md). Status source: [ROADMAP.md](../../ROADMAP.md). Session/panel/tab/view hierarchy draft: [docs/session-model.ru.md](../session-model.ru.md) (RU).

Conventions: every task must keep `cargo check`, `cargo test`, and `cargo clippy --workspace --all-targets -- -D warnings` green. Tests are part of the task.

## 4.1 Annotation UX

Goal: improve creating, editing, styling, and storing annotations.

Contract:

- Evaluate a transient near-cursor tool palette for creating/editing annotations (radial wheel vs. compact ortholinear grid; Concepts-style movable wheel as a touch reference — see [docs/annotation-ux.md](../annotation-ux.md)).
- Support user-defined annotation styles (the default style is defined in Stage 1).
- Review the annotation storage format, including open standards where applicable.

Constraints:

- Apply annotations incrementally (`apply_annotations`) only when annotation counts justify it.

## 4.2 Adaptive annotation label collision resolution

Goal: keep annotation labels from overlapping.

Contract:

- Keep rule/zone/text labels from overlapping inside the plot, especially labels along the horizontal axis (stack them along Y).

Constraints:

- Stage 1 places labels inside the plot but does not resolve collisions; this task starts when annotation density makes it visible.

## 4.3 Manual zone annotation and historical similarity search

Goal: manually annotate zones/setups and search history for similar fragments.

Contract:

- Reuse typed anchors and, where applicable, `Plot` rules/labels or `Chart` drawing tools instead of new markup primitives.

## 4.4 Simple rules with trigger visualization

Goal: run simple rules over a series with visible triggers.

Contract:

- Run simple rules over a series with trigger visualization.

Constraints:

- Evaluate vendoring `ferrochart-indicators` when technical indicators are actually needed.

## 4.5 Layer ordering (z-order)

Goal: control draw order for datasets and annotations.

Contract:

- Control which series/annotation draws on top.
- `Plot` draws marks in add order, so add a z-index (or reorder marks/rules) — first-party, possibly a small `ferrochart-plot` patch.

Constraints:

- The rich layer model (`LayerId`/`LayerPlugin`/`LayerPosition`) lives only in `ferrochart-core::Chart`, not the generic `Plot`.
- The vendor also accumulates stacks in mark order, so a plain z-reorder changes stack floors too: decide whether one shared `order=` drives both draw and stack, or a separate `stack-order=` is needed (with a narrow patch that sorts stack members) so toggling `stack` or `visible` does not disturb the layering of many series.

## 4.6 Basic statistics over selections and annotations

Goal: compute basic statistics over selected ranges and annotations.

Contract:

- Use `ferrochart_plot::compute` (histogram, KDE, quantiles) where it fits and first-party math for domain-specific metrics.

## 4.7 Histogram binning strategies

Goal: provide automatic binning for derived histogram layers.

Contract:

- Default to the Freedman–Diaconis rule (bin width `2 * IQR * n^(-1/3)`) with an explicit `bins=<n>` still overriding.
- Define fallbacks for small `n` or zero IQR (Sturges/Scott or a fixed count) and expose `bins=auto`.

Constraints:

- The vendored `Plot` only renders bins (`Bins::Count`/`Bins::Width`) and has no automatic strategy, so the rule and its command grammar are first-party.

Depends on: Stage 3 derived counts tasks (3.13–3.14) and the distribution view (3.15).

## 4.8 Windowed value-axis auto range for Plot (`auto-window`)

Goal: make Plot auto Y fit only the visible X range.

Contract:

- Make Plot's auto Y fit only the points inside the current X viewport, like the time-series `Chart` price scale, which already does this by default.
- Reuse the core viewport-windowed rule; for `Plot`, compute extents over the visible X slice with a sorted/LOD lookup for large series.

Constraints:

- Windowed is the only auto-Y mode; do not add a second whole-series auto mode (manual stays the explicit alternative).

Depends on: the per-axis auto/manual view model.

## 4.9 Heatmap (2D density) mark

Goal: add a 2D density mark when a real use case appears.

Contract:

- Needs first-party 2D binning plus `ferrochart-plot` `Cells` color-scale/cell-size shaping.

Constraints:

- Deferred from 2.5; land when a real 2D-density use case appears.

## 4.10 Per-series value scaling `y = k*y + b`

Goal: compare series with different magnitudes or units on one axis.

Contract:

- Add `y-scale=<k>` and `y-offset=<b>` keys and apply them first-party before `MarkData` (the vendor has no per-series linear transform).
- Keep logical annotations in the raw domain (or document scaling them explicitly).

Constraints:

- Decide the interaction with log axes, stacking, derived counts and a shared `y_axis`.

## 4.11 Cross-widget synchronization

Goal: synchronize the chart viewport with the series table.

Contract:

- Chart viewport ↔ **series** table, not the raw-dataset table: one chart can show series from several datasets, so sync the resolved chart series.
- Filter table rows to the X range in view; add a per-series X column to the table and range-filter it numerically (not by string).

Constraints:

- Useful for log analysis (cumulative `delta_t` histogram + message table).
- Gated on the panel/tab sync model.

## 4.12 Data-table polish

Deferred from the Stage 2 data table (now a `table` view).

Goal: polish the data-table interactions and scrollbars.

Contract:

- Highlight search matches inside cells.
- Add a tooltip on the search clear button.
- Tune the table scrollbar look and position.
- Pin the body's vertical scrollbar when the columns scroll horizontally (it currently travels with the wide content).

## 4.13 Research-session lifecycle and format

Goal: define and implement portable research sessions.

Contract:

- Define the session → panel → tab → view → dataset/annotation hierarchy in the docs.
- Add a top-level `vvv <session-file>` GUI entry point (no dataset/session flags; extension TBD).
- Bind a session to its dataset (path + fingerprint), allow rebinding a moved file, warn on mismatch, prompt to save unsaved annotations/viewport on exit, and make cross-dataset application an explicit compatibility-checked action.
- Use `ChartState` (`serde` feature) where it fits, otherwise a first-party format with typed anchors.
- Prefer a versioned JSON session (`*.vvv.json`) for MCP/automation, with TOML only if hand-editing becomes the primary scenario.
- Embed each dataset's parsing profile in the session so reopening re-parses identically (see [docs/binjr-research.ru.md](../binjr-research.ru.md) §7.1).

Constraints:

- The provisional Stage 1 line-based session serialization module was removed before this task and is available in git history at commit `7e05940` if useful for recovery.

## 4.14 Hard `reset` and destructive-command confirmation

Goal: provide a scoped reset and safe destructive actions.

Contract:

- Reserve `reset` for a settings reset to the profile/defaults, separate from `fit`.
- Add a shared `confirm=true` policy for destructive commands: a GUI/TTY prompt when omitted, while non-interactive/agent input fails with an actionable hint.

Constraints:

- Keep the dataset and parsing profile; reset presentation, chart style, viewport and table UI; clear annotations only with an explicit opt-in.

Depends on: `fit` and the per-axis view model; not part of Stage 2.

## 4.15 Panels and tabs UI

Goal: implement the session → panels → tabs → views hierarchy in `egui`.

Contract:

- Implement the hierarchy in `egui` (tab bar, split panels, tab move/fullscreen), driven by core session state and the command surface.

Constraints:

- This is the explicit home for UI tabs; they are not part of 0.1.0.
- Here `table` and `layout` move from global to targeted: table views take `view=`/`dataset=`/`series=`, split layout takes `panel=`/`group=`.

## 4.16 Dataset/series tree panel

Goal: provide a persistent navigation tree of open datasets and series.

Contract:

- Persistent binjr-style navigation tree of open datasets and their series inside the session panel (not a picker).
- Shows open datasets with source/profile provenance and their series, lets the user add a chosen series to the current view (including drag-and-drop) or open it in a new view, and drives the same command/core API with explicit selectors; no separate business logic.
- Derived UI state comes from core session state; import/rebind/close remain explicit commands.

Depends on: 3.11 (series from multiple datasets), 4.15 (panels/tabs UI), 2.14 (picker) and 2.10/2.11 (focus/addressing).

Coordinates with: 3.4/3.11; references [docs/session-model.ru.md](../session-model.ru.md) and [docs/binjr-research.ru.md](../binjr-research.ru.md).
