# Contributing to md2script

Thank you for contributing to **md2script**! Follow the workflow below to build, test, and document changes cleanly.

## Prerequisites

- **Rust** (`1.85+`, Edition 2024) with `rustfmt`, `clippy`, and the `wasm32-unknown-unknown` target:
  ```bash
  rustup component add rustfmt clippy
  rustup target add wasm32-unknown-unknown
  ```
- **Node.js** (`18+`, optional — used for `node --check` syntax validation of `web/*.js` and `plugins/*.js`).
- **Python 3** + **Material for MkDocs** (optional — for previewing the documentation site):
  ```bash
  pip install mkdocs-material
  ```

## Local Development Workflow

1. **Run the Web Studio locally**:
   ```bash
   cargo run -- serve --host 127.0.0.1 --port 3000
   ```
   When running from the repository root, `src/server.rs` serves live files from `./web/` directly so frontend edits to `web/*.js` and `web/styles.css` appear on browser refresh without recompiling Rust.

2. **Rebuild the Offline WASM Engine** (required whenever shared core modules — `fountain.rs`, `layout.rs`, `analytics.rs`, `lookup.rs`, `names.rs`, `pdf.rs`, `ttf_img.rs`, `crdt.rs`, or `wasm_api.rs` — change):
   ```bash
   cargo build --target wasm32-unknown-unknown --release --lib
   cp target/wasm32-unknown-unknown/release/md2script.wasm web/engine.wasm
   ```
   Note: `src/server.rs` embeds `web/*` and `web/engine.wasm` at compile time via `include_str!` / `include_bytes!` for single-binary distribution, so rebuild `web/engine.wasm` *before* compiling the final release binary.

3. **Preview Documentation Locally**:
   ```bash
   mkdocs serve
   # Open http://127.0.0.1:8000
   ```

## Quality Gate Checklist (Required Before Opening a PR)

Every pull request runs through `.github/workflows/ci.yml`. Verify locally:

```bash
# 1. Formatting
cargo fmt --all -- --check

# 2. Strict zero-warning Clippy across library, binary, and integration tests
cargo clippy --all-targets -- -D warnings

# 3. Unit and end-to-end integration tests
cargo test --all-targets

# 4. Frontend JavaScript syntax validation
for f in web/*.js plugins/*.js; do node --check "$f"; done

# 5. Strict MkDocs build check (if docs changed)
mkdocs build --strict
```

## Architecture & Coding Conventions

- **Keep WASM boundary clean**: Server-only modules (`interop`, `melter`, `server`, `store`, `workspace`) are gated with `#[cfg(not(target_arch = "wasm32"))]` in `src/lib.rs`. Core parsing, pagination, subsetting, PDF generation, CRDT, and dictionary modules must remain pure Rust without OS/network dependencies.
- **Database & Blocking Work**: All SQLite queries (`src/store.rs`) and CPU-heavy Argon2id operations run on Tokio's blocking pool via `store::with_db` so async reactor threads never block.
- **Zero-Dependency Vanilla Frontend**: `web/` uses native ES Modules without bundler lock-in. Reuse shared helpers (`escapeHtml` in `web/modals.js`, `walkOutline` in `web/corkboard.js`).
- **Commit Messages**: Follow Conventional Commits (`feat:`, `fix:`, `refactor:`, `docs:`, `ci:`, `test:`).
