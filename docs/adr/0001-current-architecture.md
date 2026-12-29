# ADR-0001: Pure-Rust Shared WASM Core with Plain-Text Manuscripts and WAL SQLite CRDT Journal

- **Status**: Accepted
- **Date**: 2026-12-28

## Context

Screenwriting and book-publishing studios require deterministic WGA/typeset pagination, offline reliability during travel, Git/editor-friendly plain-text files, and sub-millisecond multi-writer collaboration without requiring external TeX distributions, headless browsers, or external database servers.

## Decision

1. **Shared Pure-Rust Core (`parser`, `rendering`, `craft`, `collab`)**: Implement Fountain 1.1 parsing, 14-mode Knuth-Plass pagination, binary `glyf`/`loca` TrueType subsetting, ISO PDF 1.4 generation, analytics, POS/lexicon lookup, and character-level RGA CRDT in pure Rust compiled to both native binaries and `wasm32-unknown-unknown` (`src/web/engine.wasm`).
2. **Hybrid Plain-Text + Bundled WAL SQLite Persistence (`studio`)**: Store manuscripts as human-readable `.fountain` / `.md` files on disk while persisting structured metadata, Argon2id accounts/sessions, share links, snapshots, and an append-only CRDT operation journal (`crdt_op_log` + `crdt_checkpoints`) inside bundled WAL-mode SQLite (`.workspace/studio.db`).
3. **Zero-Build Vanilla ES Module Frontend (`src/web/`)**: Ship native ES Modules embedded directly into the Rust binary via `include_str!` / `include_bytes!` for single-binary self-hosting.

## Consequences

- **Positive**: Single static binary deployment; identical offline WASM and server pagination/PDF output; zero per-keystroke full-manuscript disk rewrites; automatic 3-way crash reconciliation with external Vim/VS Code/Git edits.
- **Trade-offs**: In-memory WebSocket room fan-out targets single-node writers' rooms; core crates (`parser`, `rendering`, `craft`, `collab`) must avoid OS/network syscalls to preserve `wasm32` compatibility.
