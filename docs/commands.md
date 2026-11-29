<!--
SPDX-FileCopyrightText: 2026 Paul Bunch
SPDX-License-Identifier: Apache-2.0
-->

# vvv — Command Surface Specification

Unified text command grammar, Stage 1 command catalog, and interactive completion/hint behavior shared across the terminal CLI (`vvv-app`), the in-GUI command prompt (`vvv-ui`), and future MCP tools.

## 1. Execution Model

All user and programmatic operations go through a single command engine in `vvv-core`:

```text
Terminal CLI (args / stdin) ──┐
In-GUI Prompt (`:` / direct) ─┼──→ vvv_core::command::parse & execute ──→ CommandOutcome
MCP Adapter (Stage 4) ────────┘
```

- **Single source of truth:** `vvv-core` owns the command AST, parser, metadata registry (names, aliases, signatures, descriptions), and execution against `CoreState`. Neither `vvv-app` nor `vvv-ui` implements separate business logic.
- **Structured registry for UI & CLI:** `vvv-core` exposes a static/queryable catalog of `CommandSpec` entries (`name`, `aliases`, `syntax`, `summary`, `category`). `vvv-ui` uses this catalog to render live completion popups, and `vvv-app` uses it to render `help` output.
- **Structured outcomes:** executing a command returns `Result<CommandOutput, CommandError>` containing:
  - human-readable status message (shown in the UI status line or printed to `stdout`),
  - optional structured payload (e.g., `status` / `help` data),
  - state-change hints (e.g., viewport dirty, annotations dirty, quit requested).
- **Script / batch execution:** `vvv-core` supports executing multi-line text (`execute_script`), skipping blank lines and lines starting with `#`. Feeding a `.vvv` script or pipe into `vvv` via `stdin` runs the exact same commands deterministically.

## 2. Syntax & Lexical Rules

1. **Line-oriented grammar:**
   ```text
   <command> [positional_arg ...] [key=value ...]
   ```
2. **Case sensitivity:** command names, aliases, and option keys are ASCII case-insensitive (`OPEN` and `open` are equivalent; canonical names are lowercase). File paths and string labels preserve case.
3. **Quoting:** arguments containing whitespace may be wrapped in double quotes (`open "data/my series.csv"` or `vline 1700000000 label="Entry zone"`).
4. **Comments & whitespace:** leading/trailing whitespace is trimmed; empty lines and `# ...` comments are ignored.
5. **Logical coordinates:** all axis ranges, pan deltas, and annotation positions use **domain coordinates** (numeric X/Y values or ISO-8601 / Unix timestamps), never screen pixels.
6. **Errors:** parse and validation errors never panic; they return a descriptive `CommandError` with the expected syntax.

## 3. Stage 1 Command Catalog

The Stage 1 catalog covers the minimal prototype scenario (loading a series, navigating the viewport, managing logical annotations, inspecting state, and saving/restoring markup).

### Data & Session

| Command        | Alias | Syntax                | Description                                                                                    |
| :------------- | :---- | :-------------------- | :--------------------------------------------------------------------------------------------- |
| `open`         | `o`   | `open <path>`         | Load a local CSV dataset into `CoreState` and reset the viewport to fit the series.            |
| `save`         | `w`   | `save [path]`         | Save current annotations and session state (defaults to sidecar path next to the opened file). |
| `load-session` | —     | `load-session <path>` | Restore annotations and viewport state from a saved session file.                              |

### Viewport & Navigation

| Command | Alias | Syntax                  | Description                                                                       |
| :------ | :---- | :---------------------- | :-------------------------------------------------------------------------------- |
| `range` | `r`   | `range <x_min> <x_max>` | Set the visible horizontal domain range explicitly.                               |
| `zoom`  | `z`   | `zoom <factor>`         | Zoom horizontal viewport around its center (`> 1.0` zooms in, `< 1.0` zooms out). |
| `pan`   | `p`   | `pan <dx> [dy]`         | Shift the visible viewport by logical delta `dx` (and optional `dy`).             |
| `reset` | —     | `reset`                 | Reset viewport bounds to fit the active series (`auto-fit`).                      |

### Logical Annotations

| Command             | Alias | Syntax                          | Description                                               |
| :------------------ | :---- | :------------------------------ | :-------------------------------------------------------- |
| `vline`             | `vl`  | `vline <x> [label=<text>]`      | Place a vertical marker line at logical coordinate `x`.   |
| `hline`             | `hl`  | `hline <y> [label=<text>]`      | Place a horizontal marker line at logical coordinate `y`. |
| `zone`              | `zn`  | `zone <x1> <x2> [label=<text>]` | Highlight a logical X interval `[x1, x2]`.                |
| `clear-annotations` | `ca`  | `clear-annotations`             | Remove all user annotations from the active state.        |

### Introspection & Control

| Command  | Alias  | Syntax           | Description                                                                                |
| :------- | :----- | :--------------- | :----------------------------------------------------------------------------------------- |
| `status` | `info` | `status`         | Report active dataset path, axis kind, point count, viewport bounds, and annotation count. |
| `help`   | `?`    | `help [command]` | List available commands or show detailed syntax for a single command.                      |
| `quit`   | `q`    | `quit`           | Exit the application (or terminate `stdin` batch execution).                               |

## 4. Terminal CLI (`vvv-app`) Contract

- **Direct command execution:**
  ```sh
  vvv open data/btcusd.csv
  vvv exec "open data/btcusd.csv" "range 100 500" "status"
  ```
- **Batch / pipe via `stdin`:**
  ```sh
  vvv --stdin << 'EOF'
  open data/sample.csv
  vline 42 label="Breakout"
  save data/sample.session.json
  status
  EOF
  ```
- **Exit codes:** `0` when all commands succeed; non-zero on parse/execution failure (printing the error message to `stderr`).

## 5. In-GUI Command Prompt & Key Hints (`vvv-ui`)

To keep the interface unobtrusive while avoiding memorization overhead, `vvv-ui` follows two UX patterns inspired by Helix and keyboard-driven CAD tools:

1. **Modal Command Bar (`:`):**
   - Pressing `:` when the chart has focus opens the bottom command prompt (and optional direct-typing mode can route printable characters into the prompt when configured).
   - `Esc` cancels and closes the prompt without modifying state; `Enter` executes the line and records it in session command history (`Up` / `Down` cycles history).
2. **Live Command Completion Popup:**
   - As the user types after `:`, a compact completion list appears directly above the command bar, filtered against `vvv_core::command::catalog()` by prefix first, then substring match across canonical names and aliases.
   - Each row displays: **`<name>`** (`<alias>`), **`<syntax>`**, and a one-line description.
   - `Tab` (or `Ctrl+N` / `Ctrl+P`) cycles candidates and completes the command verb + trailing space; argument hints remain visible in the status line while typing arguments.
3. **Contextual Key Hints (Helix-style):**
   - A lightweight footer bar shows only high-frequency context bindings (e.g., `:` command, `+`/`-` zoom, `0` reset, `?` help).
   - Pressing `?` (or a modal leader prefix) opens a compact, non-blocking overlay listing active keyboard shortcuts and common commands, dismissed automatically on the next action or `Esc`.

## 6. Stage 1 Implementation Boundaries

For Stage 1 Task 4 (_Unified command surface_), keep the scope tight:

- Implement the command AST, parser, static catalog, and `CoreState::execute` / `execute_script` in `vvv-core` with unit tests covering valid commands, aliases, quoted arguments, comments, and error cases.
- Wire CLI argument and `--stdin` batch execution in `vvv-app` with headless integration tests.
- Provide the prompt state/filtering helper (or minimal `egui` command-bar widget) in `vvv-ui` backed by the `vvv-core` catalog, without building full side panels yet.
- File I/O in `open` / `save` may use lightweight state/stub hooks if Stage 1 Task 6 (CSV loader) is not yet implemented, keeping the command signatures stable.
