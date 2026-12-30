# AGENTS.md — AI Coding Agent Context

## Quick Commands

```bash
# Install rustfmt, clippy, and wasm32-unknown-unknown target
make setup

# Run full CI quality gate (rustfmt --check + clippy -D warnings + JS syntax + unit & E2E tests)
make check

# Run a single Rust unit or integration test by name
cargo test wal_sqlite_migration_concurrency_and_crdt_crash_recovery_end_to_end

# Test the browser's live sync, and the editor in a real Chrome
make test-web
make test-browser

# Rebuild embedded offline WASM engine (required when shared core modules change)
make wasm

# Verify doctests, runnable examples/, MkDocs nav, and Markdown links
make docs-check
```

## Stack & Key Dependencies

- **Language / Runtime**: Rust Edition 2024 (`1.88+` stable), compiled natively + `wasm32-unknown-unknown` (`src/web/engine.wasm`), Vanilla ES Modules frontend (zero JS bundler).
- **HTTP / WebSocket / SSE**: `axum 0.8` (`ws`), `tokio 1` (multi-thread), `tower 0.5` (dev tests).
- **Persistence & Auth**: `rusqlite 0.32` (`bundled` SQLite in WAL mode at `<scripts-dir>/.workspace/studio.db`), `argon2 0.5` (RFC 9106 Argon2id), `subtle 2` (constant-time token/legacy hash comparison).
- **Publishing & Compression**: Pure-Rust ISO PDF 1.4 + binary `glyf`/`loca` TrueType subsetter, `flate2 1`, `quick-xml 0.43` (`.fdx`, `.docx`, `.epub`), `zip 2.6`.

## Domain Architecture Map

See [docs/explanation/architecture.md](docs/explanation/architecture.md) and [docs/adr/0001-current-architecture.md](docs/adr/0001-current-architecture.md) for full data-flow diagrams.

- `src/main.rs` -> thin CLI entrypoint delegating to `src/studio/cli.rs`.
- `src/lib.rs` -> narrow public crate API + top-level backward-compatible module re-exports.
- **Shared Pure-Rust Core (compiles to BOTH native and `wasm32-unknown-unknown`)**:
  - `src/parser/` (`fountain.rs`, `templates.rs`): Fountain 1.1 & Markdown AST parser, inline spans, character rename, starter templates.
  - `src/rendering/` (`layout.rs`, `pdf.rs`, `ttf_img.rs`): 14 publishing modes, Knuth-Plass line breaking, locked `A`-pages, binary TTF subsetter, PNG/JPEG decoder, ISO PDF 1.4 writer.
  - `src/craft/` (`analytics.rs`, `lookup.rs`, `names.rs`): Co-scene networks, tempo pulse, AD reports, `O(1)` bitmask POS disambiguator, dictionary/thesaurus/G2P rhymes, 250k name DB.
  - `src/collab/` (`crdt.rs`, `wasm_api.rs`): Character-level RGA CRDT sequence (`O(N+M)` causal-chain splice) and `extern "C"` WASM FFI exports.
- **Native Server & Interop (`#[cfg(not(target_arch = "wasm32"))]`)**:
  - `src/interop/` (`formats.rs`, `melter.rs` [`pub(crate)`]): EPUB 3, DOCX, FDX, HTML, RTF, 10-CPI TXT, TextBundle, and internal `/ToUnicode` CMap PDF Melter.
  - `src/studio/` (`server.rs`, `room.rs` [live room state and merge rules, no I/O], `history.rs` [Git history of snapshots], `workspace.rs`, `store.rs` [`pub(crate)` `db_*` SQL helpers], `cli.rs`): Axum routes, RBAC middleware, CRDT WebSocket rooms, Git snapshots, and WAL SQLite repository.
  - `src/web/`: Embedded SPA modules (`app.js`, `modals.js`, `corkboard.js`, `timeline.js`, `analytics.js`, `overview.js`, `crdt_client.js`, `wasm_client.js`, `sw.js`, `engine.wasm`).
- `tests/integration.rs`: Black-box end-to-end HTTP, PDF, Unicode subsetting, CRDT WAL crash-recovery, and security regression tests.
- `tests/regressions.rs`: One black-box test per fixed bug (data loss, auth, uptime). `tests/common/`: shared HTTP/WebSocket helpers.
- `tests/web/`: `room_sync.test.mjs` (Node unit tests for `RoomSync`) and `browser_smoke.mjs` (real Chrome, no dependencies).
- `examples/`: Runnable library usage examples (`compile_screenplay.rs`) and sample Fountain manuscript (`the-glass-horizon.fountain`).

## Operational Rules

### ALWAYS
- Run `make wasm` whenever modifying `src/parser/`, `src/rendering/`, `src/craft/`, or `src/collab/` so `src/web/engine.wasm` stays synchronized with the embedded binary.
- Execute SQLite queries and Argon2id hashing inside `studio::store::with_db` (`spawn_blocking`) so Tokio async worker threads never stall.
- Hold `AppState::persist_lock` (taken before `rooms`) while changing script text or metadata; functions ending in `_locked` expect the caller to hold it.
- Escape untrusted user strings in HTML/XML (`escape_html_or_xml` in Rust, `escapeHtml` in JS) and validate CSS color strings (`sanitize_hex_color`).
- Pass `make check` and `make docs-check` with zero Clippy warnings (`-D warnings`) before finishing.

### ASK FIRST
- Adding any new external crate to `Cargo.toml` (especially uncached or non-WASM-compatible crates in `[dependencies]`).
- Changing default pagination margins, line-per-page geometry, or font assignments in `src/rendering/layout.rs`.
- Modifying SQLite table schemas in `src/studio/store.rs` (requires bumping `SCHEMA_VERSION` and adding a migration path).

### NEVER
- Run `git` in or on a repository inside the scripts folder, or use `git add` in `history.rs`: both load settings that others may have planted.
- Import `tokio`, `std::fs`, `rusqlite`, or OS/network crates inside `parser`, `rendering` (outside `#[cfg(not(target_arch = "wasm32"))]`), `craft`, or `collab` — doing so breaks `wasm32-unknown-unknown`.
- Expose `studio::store::db_*` raw SQL helpers outside the crate or bypass canonicalized path checks in `load_workspace_image`.
- Commit `target/`, `site/`, `.workspace/studio.db*`, or unescaped user HTML.
