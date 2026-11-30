<!--
SPDX-FileCopyrightText: 2026 Paul Bunch
SPDX-License-Identifier: Apache-2.0
-->

# vvv — In-GUI Command Bar UI/UX Specification

Stage 1 design for the modal command prompt inside `vvv-ui`.  
This document defines presentation, interaction, and layout behaviour only.  
Parsing, catalog, execution, and structured outcomes remain the responsibility of `vvv-core` (see [commands.md](commands.md)).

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

- **Bottom panel** (`egui::TopBottomPanel::bottom` or equivalent): permanently present, thin. Hosts either the status bar (idle) or the command input line (active).
- **Level-1 candidates** and **Level-2 detail card**: temporary overlays drawn above the chart (`egui::Area` anchored to the bottom edge). They never participate in the main layout flow. Activating or resizing them must not change the chart’s allocated size or trigger a full series re-slice / LOD recalculation.
- Overlays are dismissed on `Esc`, successful command execution, or loss of focus according to the rules below.

## 3. States

### 3.1 Idle (default)

- Bottom panel shows a compact status bar.
- **Left side:** last human-readable message from `CommandOutput` / `CommandError` (or empty).
- **Right side:** live chart / viewport context (not key hints). Typical contents (exact set to be refined by usefulness):
  - full data range on X and Y (domain coordinates),
  - current visible viewport range on X (and Y if relevant),
  - total point / bar count,
  - number of points currently in the visible slice,
  - annotation count when non-zero.
- Key-binding hints are **not** shown in the status bar. Users who want a reminder press `?` (or run `help`).
- No completion UI is visible.
- Chart has full focus for pan/zoom and other direct interaction.

### 3.2 Active (command mode)

Entered exclusively by pressing `:`.

- Bottom panel switches to a single-line command input.
- The prefix `:` is rendered inside the command input area as a non-deletable prompt glyph (pressing `Backspace` on an empty command buffer never deletes `:`). The underlying command draft buffer stores only the typed command text without `:`.
- Focus moves to the input field.
- Level-1 candidate popup appears immediately above the bottom panel (initially showing the most relevant / frequent commands from the catalog).
- The right-side chart context may stay visible or be temporarily replaced by the command line; prefer keeping the bottom panel height stable.

### 3.3 Exit from active mode

- `Esc` — cancel, discard current input, return to idle. No command is executed.
- `Enter` — attempt to parse and execute the current line. On success or handled error the mode ends and the status bar shows the outcome message. On pure parse error the mode may stay open with the error shown, or close; prefer closing and showing the error in the status bar for Stage 1 simplicity.
- Successful execution of `quit` terminates the application (or the batch context).

## 4. Level-1 Candidate Popup

### 4.1 Appearance

- Multi-column grid of candidates.
- Each cell / entry shows **only the canonical command name**. Aliases are not displayed in Level-1 (they remain available for typing and are shown in the Level-2 card).
- No signatures, descriptions, hotkey labels, or other secondary information inside the Level-1 grid. Additional information belongs exclusively to the Level-2 card. This keeps visual noise low and keeps the user’s attention on the chart and the task.
- Maximum height roughly 8–10 text rows (implementation may clamp by available space above the bottom panel).
- Width: by default matches the window or a comfortable fraction of it. An optional setting may later limit maximum width or centre the popup on ultra-wide displays; this is not required for Stage 1.
- Columns are computed from available width so that entries remain readable.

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
| `Tab`                | Select next candidate and **immediately substitute** its canonical name into the input line (replacing the current command token). Popup stays open. |
| `Shift+Tab`          | Select previous candidate and substitute its name the same way.                                                                           |
| `Ctrl+N` / `Ctrl+P`  | Same as Tab / Shift+Tab (optional convenience).                                                                                           |
| `↑` / `↓`            | Walk session history (previous / next command from the current session). Candidate selection is driven by `Tab` / `Shift+Tab` (or `Ctrl+N` / `Ctrl+P`). |
| Printable characters | Append to the input and re-filter. After a Tab substitution the user can simply type a space and continue with arguments.                 |
| `Enter`              | Execute the current line as-is (no extra “accept candidate” step).                                                                        |

There is **no** intermediate “accept candidate” action that must be confirmed with Space or Enter before arguments can be typed.  
Tab already places the command name in the input; the user continues typing (space + arguments) or presses Enter to run.  
When the command token is complete, Level-1 may optionally begin showing argument / sub-command hints for that command; this is a future refinement and not required for Stage 1.

## 5. Level-2 Detail Card

- Appears above the Level-1 popup (or directly above the command line if Level-1 is empty/hidden).
- Shown when:
  - the text in the input exactly matches a command name or alias, or
  - a candidate is highlighted / has been substituted via Tab navigation.
- Content (single command only):
  - Full summary / description
  - Aliases
  - Syntax / signature
  - Available options / flags (e.g. `label=<text>`)
  - If the command is currently unavailable: a short reason (e.g. “No dataset loaded”, “No annotations to clear”)
- Visually distinct from the Level-1 grid (different background, border, or typography) so the two layers remain readable.
- Disappears when no command is matched or highlighted.

## 6. Command Availability

- The catalog may mark a command as temporarily unavailable given `CoreState` (no open dataset, empty annotation list, etc.).
- Unavailable commands:
  - Stay visible in Level-1 but are dimmed / muted.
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
| `↑` / `↓`           | Active           | Walk session history                               |
| `?`                 | Idle (or Active) | Show help / key reference (via command or overlay) |

Chart navigation bindings (`+`, `-`, `0`, arrows, mouse, etc.) are inactive or lower priority while the command input has focus.

## 9. Integration Notes for `vvv-ui`

- Command bar state (input buffer without `:`, selected candidate index, history, active flag) lives in the UI layer (`CommandPrompt`), and the leading `:` is rendered inside the input field/line area without being part of the editable command string or removable via `Backspace`.
- Filtering and candidate ranking use the static/queryable catalog exposed by `vvv-core` (`CommandSpec` list).
- On `Enter`, the UI passes the raw line to `CoreState::execute` (or the shared command engine) and displays the returned human-readable message in the status bar.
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
