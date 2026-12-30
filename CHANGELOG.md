# Changelog

All notable changes to **md2script** are documented in this file.
Format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [Unreleased]

### Fixed
- **Lost scripts**: Importing, templates, and new scripts always create their own file and never overwrite one. Offline edits can no longer land in another script. Non-Latin titles keep their letters, and files with any name in the scripts folder can be opened.
- **Lost co-writing edits**: Autosave stores the shared text instead of one browser's copy. Edits in flight during a bulk paste are rebased. The editor reconnects by itself and merges offline work. Files changed by other programs are merged into open rooms.
- **Lost comments and notes**: Metadata edits by several writers are merged, and peers are notified after saving.
- **Undo** survives autosave.
- **Uptime**: An expired session no longer blocks the server, and a malformed `disposition` no longer panics.
- Uploaded images load while login is on. Watermarked batches accept repeated and non-Latin recipient names.

### Security
- Unreadable user databases answer `503` instead of opening the API. The last admin cannot be removed.
- Limits on password, token, and passcode guesses cannot be bypassed with `X-Forwarded-For` or the share page.
- WebSockets from other origins are refused, unknown messages are not relayed, uploaded SVGs are sandboxed, and archive imports have a size limit.
- `docker-compose.yml` publishes the port on `127.0.0.1` only.
- Snapshots no longer run Git inside the scripts folder, where planted settings or hooks could run commands as the server.

### Changed
- The WebSocket protocol has epochs and acknowledgements; see the [API reference](docs/reference/api-and-plugins.md). Reload open tabs after upgrading.
- Deleting a script asks for confirmation.
- The Git history of snapshots moved out of the scripts folder to `--history-dir` (Docker: volume `/data/history`). Existing commits are copied; `scripts/.git` stays as it is. See the [self-hosting guide](docs/guides/self-hosting.md#git-history-of-snapshots).
- `create_snapshot` takes the history folder as its second argument.

### Removed
- Unused library functions: `load_persisted_sessions`, `load_share_links`, `create_share_link`, `resolve_share_link`, `load_script_project_summaries`, `save_sprints`, and `CrdtDoc::materialize_nodes`.

## [0.1.0] - 2026-12-28

### Added
- **Fountain 1.1 & Markdown Parser (`src/fountain.rs`)**: Full title page metadata, forced elements (`.slug`, `!action`, `@CHARACTER`, `> transition`, `> centered <`, `~lyrics`), dual dialogue (`^`), `#` sections, `=` synopses, `[[notes]]`, `[[color: ...]]`, `[[storyline: ...]]`, `[[review: ...]]`, `/* boneyard */`, nested inline emphasis, Markdown images, and AST-safe global character rename.
- **14 Publishing Modes & Knuth-Plass Layout Engine (`src/layout.rs`)**: Screenplay, 1-Hour TV Drama, Multi-Cam Sitcom, Stageplay, Stage Musical, Audio Drama, Comic Book, Graphic Novel, Treatment, Novel Galley, Literary Manuscript (2x), Pitch Deck, MLA Academic Paper, and General Markdown with Knuth-Plass optimal line breaking, syllabic soft hyphenation, widow/orphan control, `(MORE)` / `(CONT'D)` dialogue splitting, `*` revision stars, and true locked `A`-pages (`1 -> 1A -> 2`).
- **Pure-Rust ISO PDF 1.4 Vector Renderer & Binary TTF Subsetter (`src/pdf.rs`, `src/ttf_img.rs`)**: Embedded AFM metrics (`Courier`, `Times`, `Helvetica`), binary `glyf`/`loca` TrueType `/Type0` `/Identity-H` Unicode font subsetting (~95% size reduction), PNG/JPEG `/XObject` embedding, hierarchical PDF outlines, industry colored revision headers/pages, actor sides highlighting, and diagonal/batch ZIP watermarks.
- **Universal Interop & CMap PDF Melter (`src/interop.rs`, `src/melter.rs`)**: Import and export across `.fountain`, `.md`, `.pdf` (`/ToUnicode` CMap stream melter + `pdftotext` fallback), `.fdx` (Final Draft), `.docx` (Word OpenXML), `.epub` (EPUB 3.0), `.fadein`, `.celtx`, `.astx`, `.html`, `.rtf`, 10-CPI `.txt`, and `.textbundle` / `.highland`.
- **Analytics, Lexicon & Character Name Engine (`src/analytics.rs`, `src/lookup.rs`, `src/names.rs`)**: Co-scene dialogue network, Script Pulse tempo curve, action/dialogue page histogram, duplicate set typo warnings, Character x Scene presence matrix, representation breakdown, PDF/CSV/JSON AD breakdown reports, context-sensitive POS grammar highlighter, offline `/Lookup` dictionary/thesaurus/phonetic G2P rhyme engine, and 250,000+ multicultural name generator.
- **Web Studio, Offline WASM Engine & Real-Time CRDT Sync (`web/`, `src/wasm_api.rs`, `src/crdt.rs`)**: Virtualized 60-FPS page preview, Index Card Corkboard, Bird's-Eye Overview Grid, Proportional Pacing Timeline, Side-by-Side Visual Draft Diff, custom Theme Builder, Writing Sprints, JS Plugin SDK (`./plugins/`), compiled `wasm32-unknown-unknown` offline PWA engine (`web/engine.wasm`), and character-level RGA CRDT WebSocket co-editing with live peer cursors.
- **WAL-Mode SQLite Store, CRDT Journal & Argon2id Security (`src/store.rs`, `src/workspace.rs`, `src/server.rs`)**: Bundled WAL-mode SQLite persistence (`.workspace/studio.db`) with automatic zero-downtime legacy JSON migration, append-only CRDT operation journaling & 3-way crash recovery, Argon2id multi-user RBAC (`admin` / `editor` / `viewer`), persistent expiring sessions, and optional passcode/expiring `/share/{token}` table-read links.
