# Vendored FerroChart

Upstream: [github.com/0x0077/ferrochart](https://github.com/0x0077/ferrochart)

- Version: 0.6.0 (released 2026-11-24, see the upstream `CHANGELOG.md`)
- Commit: `cea36cb233e313d5ebb94c7fb0bd69393b6f69bb`
- Snapshot date: 2026-11-24

The snapshot was taken from the upstream `main` tree at version 0.6.0. The upstream archive carried no Git metadata, so the exact commit SHA is left as a placeholder.

## Vendored crates

- `crates/ferrochart-core`
- `crates/ferrochart-text`
- `crates/ferrochart-render-cpu`
- `crates/ferrochart-render-wgpu`

## Modifications

Library source files (`src/`) are unmodified from upstream.

Non-library directories and files (tests, benches, examples, golden images, and proptest regressions) along with their `dev-dependencies` were removed because this workspace builds only the library crates.

Crate `Cargo.toml` manifests are built against the parent `vvv` workspace (which defines shared workspace metadata and lints; note that the parent `[workspace.package]` sets `version = "0.1.0"`, whereas upstream `CHANGELOG.md` records release `0.6.0`). The upstream homepage is set explicitly in each vendored manifest because the `vvv` workspace does not define one.

The bundled JetBrains Mono subset under `crates/ferrochart-text/assets/fonts` is retained and embedded via `include_bytes!` in `src/lib.rs`.

Licenses: Apache-2.0 for the vendored library sources, except for the fonts under `crates/ferrochart-text/assets/fonts` under SIL Open Font License 1.1 (see `assets/fonts/OFL.txt`).
