# Repository Guidelines

## Project Structure

The API and GPUI editor share one Rust 2024 workspace and a root `Cargo.lock`. Use `-p` to select a crate.

- `packages/api_rs/src/modules/` contains Poem endpoints and domain logic. Diesel migrations live in `packages/api_rs/migrations/`. See `docs/geospatial-api-spec.md` for the API contract.
- `packages/gpui/crates/catlas-core/` owns the editing graph, history, validation, and `features.json`. Keep it independent of rendering.
- `packages/gpui/crates/catlas-map/` handles projection, spatial queries, and map rendering. World X increases rightward and Z increases downward.
- `packages/gpui/crates/catlas-app/` handles the browser UI, authentication, and API calls. Web entry points and fonts live in `packages/gpui/web/`.

## Setup and Development

Run commands from the repository root. On Apple Silicon, enter `nix develop`. See `packages/gpui/README.md` for the matching Rust, Wasm target, and wasm-bindgen versions. Run `vp install` after pulling changes. Use Vite+ for package management and `vpx` for one-off tools.

- **API** — Create a local `.env` from `.env.example`. Run `vp run db:up` for PostGIS and Jaeger, then `vp run db:migrate` and `cargo run -p catlas-api`. Regenerate `packages/api_rs/src/schema.rs` with `vp run db:schema` after schema changes.
- **Editor** — Run `vp run gpui:dev` for optimized Wasm or `vp run gpui:debug` for debug builds. Restart after Rust changes. Both commands overwrite `packages/gpui/web/pkg/`. Open `/sample?tiles=catlast` to try the map without the API.
- **Production** — Run `vp run gpui:build` to generate `packages/gpui/dist/`.

## Style and Testing

Use rustfmt with four-space indentation, `snake_case` functions and modules, and `UpperCamelCase` types. Run `cargo fmt --all -- --check` and `cargo clippy --workspace --all-targets --locked -- -D warnings`. Target only the editor crates for Wasm checks. Use two spaces for JavaScript and run `vp check` for formatting and linting. `vp test` runs Vitest, which currently has no test files.

- **Workspace** — Run `cargo test --workspace --all-targets --locked` for host tests.
- **API** — Add endpoint tests in `packages/api_rs/src/modules/tests.rs`. Run ignored database tests serially against a disposable PostGIS database using `TEST_DATABASE_URL`.
- **Editor** — Add behavior tests in each crate’s `tests/` directory. Run `vp run gpui:test`. For browser changes, build first, install Chromium with `vp exec playwright install chromium`, then run `vp run gpui:e2e`.

## Commits and Pull Requests

Use short imperative subjects such as `Add inspector panel to GPUI editor`. Describe the behavior change, link relevant issues, list checks run, and include screenshots for visible changes.
