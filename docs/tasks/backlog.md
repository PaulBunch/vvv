# Engineering Backlog and Beyond the Near Horizon

Deferred items from [ROADMAP.md](../../ROADMAP.md). Status source: [ROADMAP.md](../../ROADMAP.md).

## Engineering Backlog (Far Horizon)

### EB1 Rename `ChartRenderer`

- Rename `ChartRenderer` to `FrameRenderer`/`ChartBackend` when the financial `Chart` path lands, so the name does not imply only `Chart`.

### EB2 Restore pedantic Clippy

- Restore `pedantic = { level = "warn", priority = -1 }` in the root `Cargo.toml` and fix the remaining Clippy warnings once the foundation stabilizes.

### EB3 Crate publishing metadata

- Add descriptions, readmes and publishing metadata to first-party crates before any crates.io publication.

### EB4 Conditional command chaining

- Conditional command chaining (`&&`/`||`) only if rule or automation workflows need it; `|`/`&` require a stream/job model and are not planned.

## Beyond the Near Horizon

### FH1 Live broker connections

- Live broker connections and order execution.

### FH2 Cloud and multi-user mode

- Cloud, multi-user mode.

### FH3 Full strategy DSL

- Full strategy DSL.

### FH4 Exotic chart types

- Exotic chart types (polar, stem/needle, etc.) without real demand.

### FH5 Log visualization research

- Log visualization research: a separate `binjr-log-research` spike on `indexes/parser`, `capture/`, `FacetEntry`/`FacetPillsContainer` and n-gram indexing (`logIndexNGramSize` etc. in `UserPreferences`); do not port the n-gram/Lucene index (same reasoning as the CSV index).
