<!--
SPDX-FileCopyrightText: 2026 Paul Bunch
SPDX-License-Identifier: Apache-2.0
-->

# vvv — In-GUI Command Bar UI/UX Specification

Stage 1 design for the modal command prompt inside `vvv-ui`.  
This document defines presentation, interaction, and layout behaviour only.  
Parsing, catalog metadata (`CommandSpec`), execution, and structured outcomes remain the responsibility of `vvv-core` (see [commands.md](commands.md)).

## 1. Goals & Constraints

- Chart remains the visual centre. The command bar must not permanently occupy significant chart area or force layout resize of the chart on activation.
- Progressive disclosure: idle state is minimal; active state appears only on explicit demand.
- Keyboard-first, consistent with the unified command surface (CLI + GUI + future MCP).
- Single activation key (`:`). All other keys stay available for chart navigation and other bindings.
- No permanent widgets, buttons, or expandable panels on Stage 1.
- Implementation target: `egui` / `eframe`. Popups use temporary overlay (`egui::Area` or equivalent) so that chart size and LOD state stay stable.

## 2. Layout & Layers

```text
┌──────────────────────────────────────────────────────────────┐
│                                                              │
│                     Chart (CentralPanel)                     │
│                                                              │
│                                                              │
│              ┌─ Level-2 hint card (overlay) ──┐              │
│              │                                │              │
│              └────────────────────────────────┘              │
│              ┌─ Level-1 candidates (overlay) ─┐              │
│              │  multi-column grid             │              │
│              └────────────────────────────────┘              │
├──────────────────────────────────────────────────────────────┤
│  Status bar  /  Command line (bottom panel)                  │
└──────────────────────────────────────────────────────────────┘
```

- **Bottom panel** (`egui::TopBottomPanel::bottom` or equivalent): permanently present, a `30 px` content row under a `1 px` top separator (`31 px` panel). Hosts either the status bar (idle) or the command input line (active). The height is identical in both modes; the chart never jumps. Idle fills the panel with `bg.chrome`; command mode fills it with `bg.canvas` and uses `text.primary`, so active editing sits on the same plane as the chart while the idle bar reads as inert chrome.
- **Level-1 candidates**: a temporary overlay drawn above the bottom panel, **full window width**, with no gap to the command line. It never participates in the main layout flow. Activating or resizing it must not change the chart’s allocated size or trigger a full series re-slice / LOD recalculation.
- **Level-2 detail card**: a temporary overlay directly above Level-1 (or above the command line when Level-1 is empty), left-aligned, width-limited to `min(54em, window width)`. Zero gap to the layer below.
- Overlays are dismissed on `Esc`, successful command execution, or loss of focus according to the rules below.

## 3. States

### 3.1 Idle (default)

- Bottom panel shows a compact status bar: `text.meta` (`12 px` monospace), `12 px` horizontal inset (the same inset as the Level-1 text), content vertically centered in the `30 px` fill (Zed measures its status bar at `30 px` of fill with `4 + 22 + 4` inside, plus its own `1 px` divider).
- **Left side:** dataset **basename** (no full path; `no dataset` when empty), then a `24 px` gap and the last human-readable message from `CommandOutput` / `CommandError` (or blank). Path-carrying messages keep only the basename (`opened series.csv`). Errors use `danger`; other messages use `text.secondary`.
- **Right side:** compact focus coordinates nearest the right edge (`v:1`; additional `pl:`, `g:`, `p:` only when needed for addressing, with numeric ids), then compact statistics, monospace and right-aligned: total point count (`400 pts`) and annotation count when non-zero (`3 ann`). X/Y ranges stay on the axes; the full selector path, ranges and annotation list remain in the `Ctrl+C` clipboard text.
- Key-binding hints are **not** shown in the status bar. Users who want a reminder press `?` (or run `help`).
- The message truncates before it can push the statistics or focus coordinates away; the right cluster never moves on hover or live updates.
- No completion UI is visible.
- Chart has full focus for pan/zoom and other direct interaction.

### 3.2 Active (command mode)

Entered exclusively by pressing `:`.

- Bottom panel switches to a single-line command input in `text.ui` (`13 px` monospace) on a `24 px` line, vertically centered in the same `30 px` fill so its baseline matches the status line. The input has no frame; the bar switches to `bg.canvas` with `text.primary` and supplies the top `1 px` separator.
- The prefix `:` is rendered inside the command input area as a non-deletable prompt glyph (pressing `Backspace` on an empty command buffer never deletes `:`). The underlying command draft buffer stores only the typed command text without `:`.
- `:` and the editable text share one color and one baseline. `:` occupies exactly one monospace cell, and the first typed character starts in the next cell, so `:open` reads as one word. The cell starts at the same `12 px` inset as the first Level-1 text column; the two insets are one token.
- Focus moves to the input field.
- Level-1 candidate popup appears immediately above the bottom panel, touching it with **zero gap** (initially showing the most relevant / frequent commands from the catalog).
- The Level-2 card stays closed when the prompt opens; it appears only after `Tab` / `Shift+Tab` cycling or an exact typed command/alias (see §5).
- Ghost text shows the untyped suffix of the best canonical-name candidate; it is display-only until accepted with `Right` (see §4.3).
- The right-side focus coordinates stay visible at the right edge in the same compact token form while the command line uses the remaining width; the bottom panel height is stable.
- While the command line is active, every view shows a small ID badge in its top-right corner with its immediate parent layout branch: `b:<id> v:<id>` (never the full ancestor chain); a multi-pane chart view shows one `b:<id> v:<id> p:<pane>` badge per pane. A single root leaf has no branch prefix (`v:<id>` or `v:<id> p:<pane>`). Badges are display-only, do not intercept pointer input, and disappear when the command line closes.

### 3.3 Exit from active mode

- `Esc` — cancel, discard current input, return to idle. No command is executed.
- `Enter` — attempt to parse and execute the current line. On success or handled error the mode ends and the status bar shows the outcome message. On pure parse error the mode may stay open with the error shown, or close; prefer closing and showing the error in the status bar for Stage 1 simplicity.
- A line may contain several commands separated by `;` outside quotes. They run in order and each outcome is shown in the status bar; errors do not stop the line, while `quit` does. `&&`/`||` are deferred and `&`/`|` need a job/stream model.
- Successful execution of `quit` terminates the application (or the batch context).

## 4. Level-1 Candidate Popup

### 4.1 Appearance

- Multi-column grid of candidates, **always full window width**, flush against the command bar (zero gap).
- Each cell / entry shows **only the canonical command name** in `text.ui` (`13 px` monospace). Aliases are not displayed in Level-1 (they remain available for typing and are shown in the Level-2 card).
- No signatures, descriptions, hotkey labels, or other secondary information inside the Level-1 grid. Additional information belongs exclusively to the Level-2 card. This keeps visual noise low and keeps the user’s attention on the chart and the task.
- Row height is `24 px` (line ratio `1.85`, between Helix `20/15` and Zed `33/14`) with `4 px` vertical padding above and below the rows; at most **10 rows** are visible, so the popup is at most `248 px` high.
- Columns are equal width and fill the window without a partial column. With `MAX = 320 px`:
  `columns = max(1, ceil(width / MAX))`; `column_width = width / columns`.
  Examples: `959 px → 3 × 320`, `1568 px → 5 × 314`, `1920 px → 6 × 320`, `2560 px → 8 × 320`.
  `240 px` is the comfortable minimum; it is relaxed only in the narrow band just above a column boundary (no partial column, no over-wide column).
- Each cell has a `12 px` left text inset (Zed-like); the column pitch is the only inter-column spacing, so there is no separate gutter.
- Candidates fill the grid column-major: top-to-bottom within a column, then the next column. `Tab` / `Shift+Tab` follow the same visual order.
- **Nothing is highlighted** when the prompt opens or while the user types. The first highlight appears only after explicit list navigation (`Tab` / `Shift+Tab` / `Ctrl+N` / `Ctrl+P`), and any text edit clears it again.
- The highlighted candidate gets an inverted filled plate sized to the command text (Helix-style rectangle), with the single accent radius from `docs/ui-style.md` and no border or left bar: fill `bg.card`, text `card.text`. Other candidates are `text.primary`. Unavailable commands stay visible in `text.disabled`; when selected, their plate uses `selection.fill` and `text.muted`.
- Level-1 height is independent from Level-2: at most 10 rows (`248 px` including vertical padding) are visible; opening the Level-2 card never moves, shrinks or clips the Level-1 grid. When the filtered catalog needs more than 10 rows per column, the grid shows a window of columns: `Tab` past the bottom of the last visible column scrolls exactly one column to the right and selects the top of the newly visible column; `Shift+Tab` mirrors the order.

### 4.2 Filtering & Ordering

- As the user types after `:`, the list is filtered.
- Matching priority (first match wins for ranking):
  1. Prefix match on canonical name
  2. Prefix match on any alias
  3. Substring / fuzzy match on name or alias
- Empty filter (just `:`) shows a short list of high-frequency or catalog-order commands.
- Unavailable commands (see §6) remain visible but are visually dimmed.

### 4.3 Navigation inside Level-1 (Helix-style)

| Input                | Action                                                                                                                                    |
| -------------------- | ----------------------------------------------------------------------------------------------------------------------------------------- |
| `Tab`                | Select next candidate, **immediately substitute** its canonical name into the input line, and move the caret to the end. Popup stays open. |
| `Shift+Tab`          | Select previous candidate, substitute its name the same way, and move the caret to the end.                                              |
| `Ctrl+N` / `Ctrl+P`  | Same as Tab / Shift+Tab (optional convenience).                                                                                           |
| `Right`              | When ghost text is visible and the caret is at the end, accept it: complete the typed verb to the canonical command name and leave the caret at the end. Otherwise it is a normal caret move. |
| `↑` / `↓`            | Walk session history (previous / next command from the current session). Candidate selection is driven by `Tab` / `Shift+Tab` (or `Ctrl+N` / `Ctrl+P`). |
| Printable characters | Append to the input and re-filter. After a Tab substitution the user can simply type a space and continue with arguments.                 |
| `Enter`              | Execute the current line as-is (no extra “accept candidate” step).                                                                        |

There is **no** intermediate “accept candidate” action that must be confirmed with Space or Enter before arguments can be typed.  
Tab already places the command name in the input; the user continues typing (space + arguments) or presses Enter to run.  
When the command token is complete, Level-1 may optionally begin showing argument / sub-command hints for that command; this is a future refinement and not required for Stage 1.

## 5. Level-2 Detail Card

- Appears above the Level-1 popup (or directly above the command line if Level-1 is empty/hidden), with **zero gap**.
- Shown only when:
  - the user cycles candidates with `Tab` / `Shift+Tab` (including the first cycle that substitutes a name), or
  - the typed verb exactly matches a canonical command name or alias.
  It is **not** shown merely because the prompt opened, because the input is empty, or because a partial prefix highlights a candidate.
- Width: `min(54em, window width)`, left-aligned; at the `13 px` font this is at most `702 px`. On a narrower window the card shrinks with the window. Level-1 remains full width behind it.
- Layout: `12 px` padding on all sides, `20 px` line height. All text uses the same `13 px` monospace as the command line and Level-1; all Level-2 lines use one `card.text` color, and only the unavailable reason uses `card.danger`. Summary, args and aliases wrap inside the card at the `20 px` line rhythm, with no extra gap between blocks.
- Height: the card reserves seven lines (`164 px` including padding) and scrolls vertically only when the wrapped text needs an eighth line; normal catalog entries never reach the cap.
- Surface: the calmer light `bg.card` with one `card.text` color for every line; the unavailable reason uses `card.danger`. The card draws one top `separator` and, only when the window is wider than the card, one right `separator`; no full frame, no bottom or left line.
- Content (single command only, in order), generated from the highlighted `CommandSpec` metadata:
  - Catalog description: the first line of the command summary, without a command-name or category header. Option, positional and selector details stay in `help <command>` (and later the dedicated `HelpReport` view), so a long option summary never grows the card past its line reserve; `help` renders its detail from the same `CommandSpec` fields.
  - `Args:` with the signature minus the command name, including options inline (e.g. `Args: <x> [label=<text>]`); omitted when the command takes no arguments.
  - `Aliases:` when the command has any.
  - `Unavailable:` with the short reason from `CommandSpec::unavailable_reason(&CoreState)` (for example `No annotations to clear` for `clear-annotations`, `No active profile` for `profile-save`) when the command cannot succeed now.
- Visually distinct from the Level-1 grid by the light `bg.card` surface, not by a full outline or a different type scale.
- Disappears when no command is matched or highlighted, and when the user edits the text after a Tab cycle unless the new text is an exact command/alias.

## 6. Command Availability

- Availability is declared in `CommandSpec` (`Availability::Always`, `NeedsAnnotations`, `NeedsProfile`) and exposed as `CommandSpec::unavailable_reason(&CoreState)`; the UI does not keep a second availability table. For example, `clear-annotations` is unavailable with `No annotations to clear` when the focused view has no annotations, and `profile-save` is unavailable with `No active profile` before an `open` has set a profile.
- Unavailable commands:
  - Stay visible in Level-1 in `text.disabled`; when selected, the inverted plate uses `text.muted` instead of `text.primary`.
  - Can still be selected and typed.
  - Level-2 card explains why the command cannot succeed right now.
  - Execution still goes through the normal parser; `vvv-core` returns a clear `CommandError`. The UI simply surfaces that error in the status bar.
- No hard blocking of selection. Discoverability and consistent behaviour are preferred over silent removal.

## 7. Session History

- Only command lines typed in the current GUI session are remembered.
- `↑` / `↓` on an empty or near-empty input walk this history and paste the previous line into the input field.
- History is not persisted across application restarts on Stage 1.
- Output / response log is **not** part of the command bar UI on Stage 1.

### Optional later command: `log` / `history`

A future catalog entry such as `log` or `history` may dump recent command outcomes (or the session command list) into the normal status / output channel.  
Benefits:

- Zero extra widgets in the Stage 1 UI.
- Same command works from GUI, CLI, and later MCP.
- Can be bound to a key or button later if real usage demands it.

This remains out of scope for the initial command-bar implementation.

## 8. Keybinding Summary (GUI)

| Key                 | Context          | Action                                             |
| ------------------- | ---------------- | -------------------------------------------------- |
| `:`                 | Idle             | Enter command mode                                 |
| `Esc`               | Active           | Cancel and return to idle                          |
| `Enter`             | Active           | Execute current line                               |
| `Tab` / `Shift+Tab` | Active + popup   | Cycle candidates and substitute name into input    |
| `Ctrl+N` / `Ctrl+P` | Active + popup   | Same as Tab / Shift+Tab                            |
| `Right`             | Active + ghost   | Accept ghost completion and keep the caret at end  |
| `↑` / `↓`           | Active           | Walk session history                               |
| `?`                 | Idle (or Active) | Show help / key reference (via command or overlay) |

Chart navigation bindings (`+`, `-`, `0`, arrows, mouse, etc.) are inactive or lower priority while the command input has focus.

## 9. Integration Notes for `vvv-ui`

- Command bar state (input buffer without `:`, optional selected candidate index, history, active flag, and the Level-2 visibility flag) lives in the UI layer (`CommandPrompt`), and the leading `:` is rendered inside the input field/line area without being part of the editable command string or removable via `Backspace`.
- `CommandPrompt::selected_index` returns `None` until the user navigates the list; `CommandPrompt::highlighted` can still resolve an exact typed name/alias for the Level-2 card without selecting a row.
- `CommandPrompt::highlighted` returns a command only when the Level-2 card is allowed: a `Tab`/`Shift+Tab` cycle is active, or the typed verb exactly matches a name/alias. Plain text edits reset the cycle flag; an exact match still opens the card.
- Filtering and candidate ranking use the static/queryable catalog exposed by `vvv-core` (`CommandSpec` list); Level-2 uses `CommandSpec` summary, syntax, aliases and `unavailable_reason(&CoreState)`, and `help` renders its detail from the same metadata.
- On `Enter`, the UI passes the raw line to `CoreState::execute_sequence` / `CoreState::execute` (the shared command engine) and displays the returned human-readable message in the status bar. Opening the prompt changes only transient keyboard focus, not the structural focus path; commands without selectors run against the existing focus path.
- Popups are pure view; they must not own domain state.
- Keep the bottom panel height stable between idle and active modes to avoid any residual layout jump.
- Right-side status content is derived from `CoreState` / viewport (ranges, point counts, etc.) and must be cheap to update.

## 10. Stage 1 Non-Goals

- Persistent or expandable response log / mini-terminal.
- Mouse-driven buttons, drag handles, or MCP shortcuts inside the command bar.
- Direct typing activation (any letter opens the bar) — reserved for a possible future setting.
- Multi-line input.
- Persistent command history across runs.
- Fancy animations.
- Key-binding cheatsheet permanently visible in the status bar (use `?` / `help` instead).

## 11. Relationship to Other Documents

- Command grammar, catalog, and execution model: [commands.md](commands.md)
- Overall layering and data flow: [architecture.md](architecture.md)
- Functional requirements: [spec.md](spec.md)
- Roadmap placement: “Application window (`egui` shell, progressive disclosure around the central chart)”

This UI/UX specification is intentionally narrow so that the first prototype can ship a clean, non-distracting command experience that matches the rest of the project’s progressive-disclosure philosophy.
