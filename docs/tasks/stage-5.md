# Stage 5 — MCP and Extension

Execution breakdown of Stage 5 tasks in [ROADMAP.md](../../ROADMAP.md). Status source: [ROADMAP.md](../../ROADMAP.md).

Conventions: every task must keep `cargo check`, `cargo test`, and `cargo clippy --workspace --all-targets -- -D warnings` green. Tests are part of the task.

## 5.1 Command/script schema versioning and migration

Goal: make scripts and automation inputs versioned and migratable.

Contract:

- Give scripts and automation input an explicit schema version.
- Record breaking command/alias changes in a migration table and auto-migrate older input (or fail with an actionable upgrade hint) before parsing.
- Cover renames such as `reset` → `fit`, moved options, and removed aliases.
- Add fixtures for each migration and document the current schema alongside [docs/commands.md](../commands.md).

## 5.2 MCP

Goal: expose the command surface through MCP.

Contract:

- Expose the existing `vvv-core` command catalog, parser and structured payloads as MCP tools; no separate business logic.

## 5.3 Single-instance command pipe / IPC

Goal: feed commands into the running GUI.

Contract:

- Feed commands into the running GUI, layered over the same command engine.

Constraints:

- Only if it remains distinct from MCP.

## 5.4 Refine cache and annotation file formats

Goal: refine formats from real usage.

Contract:

- Refine cache and annotation file formats based on real usage.

## 5.5 Optional scripting layer

Goal: provide a scripting layer if needed.

Contract:

- Optional scripting layer.

Constraints:

- Not a blocker for early stages.
