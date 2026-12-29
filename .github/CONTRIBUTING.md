# Contributing to md2script

Thank you for contributing to **md2script**!

## Quick Local Setup (3 Commands)

```bash
make setup
make check
make dev
```

`make dev` launches the Web Studio on `http://127.0.0.1:3000` with live reload from `src/web/`.

## Additional Targets & Prerequisites

- **Rust** (`1.88+` stable, Edition 2024) with `rustfmt`, `clippy`, and `wasm32-unknown-unknown` (`make setup`).
- **Node.js** (`22+` — syntax-checks and tests `src/web/*.js`; no npm packages needed).
- **Python 3** + `pip install -r docs/requirements.txt` (optional — `make docs-serve`).

## Common Make Targets

| Command | Description |
| :--- | :--- |
| `make setup` | Install `rustfmt`, `clippy`, and `wasm32-unknown-unknown` target |
| `make dev` | Run local Web Studio on `http://127.0.0.1:3000` |
| `make fmt` | Auto-format all Rust crates and examples |
| `make lint` | Check `rustfmt`, zero-warning Clippy (`-D warnings`), and JS syntax |
| `make test` | Run unit tests, integration tests, and doctests |
| `make test-web` | Run the Node tests for the browser's live sync (part of `make test`) |
| `make test-browser` | Drive the editor in a real Chrome (set `CHROME=` if it is not found) |
| `make check` | Full local CI gate (`lint` + `test`) |
| `make wasm` | Rebuild offline WASM engine into `src/web/engine.wasm` |
| `make build` | Build locked release binary (`target/release/md2script`) |
| `make docs-serve` | Live-preview the Material for MkDocs site on `http://127.0.0.1:8000` |
| `make docs-build` | Build static documentation site strictly into `site/` |
| `make docs-check` | Verify doctests, `examples/`, CLI `--help` flag parity, and Markdown links |

## Architecture & Coding Conventions

- **Domain Modules & WASM Boundary**: Shared core domains (`src/parser/`, `src/rendering/`, `src/craft/`, `src/collab/`) compile to both native targets and `wasm32-unknown-unknown` and must remain free of OS/network crates. Native server & interop domains (`src/interop/`, `src/studio/`) are gated behind `#[cfg(not(target_arch = "wasm32"))]` in `src/lib.rs`.
- **Internal Boundaries**: Raw SQLite helpers in `src/studio/store.rs` (`db_*`) and PDF melter internals (`src/interop/melter.rs`) are `pub(crate)`. Execute blocking DB/Argon2id work inside `studio::store::with_db`.
- **Zero-Dependency Vanilla Frontend**: `src/web/` uses native ES Modules embedded at compile time via `include_str!` / `include_bytes!`. Run `make wasm` before `make build` whenever shared core modules change.
- **Commit Messages**: Follow Conventional Commits (`feat:`, `fix:`, `refactor:`, `docs:`, `ci:`, `test:`).
