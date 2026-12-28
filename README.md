# md2script — Open-Source Self-Hosted Screenwriting & Publishing Suite

[![License: MIT](https://img.shields.io/badge/License-MIT-amber.svg)](LICENSE)
[![Rust 2024](https://img.shields.io/badge/Rust-Edition%202024-orange.svg)](Cargo.toml)
[![Fountain 1.1](https://img.shields.io/badge/Fountain-1.1-blue.svg)](docs/fountain-syntax.md)
[![Offline WASM PWA](https://img.shields.io/badge/WASM-Offline%20PWA-emerald.svg)](docs/architecture.md)

Complete plain-text **Fountain 1.1 & Markdown** screenwriting studio, visual index-card corkboard, bird's-eye page grid, analytics engine, CMap PDF melter, AD breakdown report generator, EPUB 3 / DOCX publisher, and ISO PDF 1.4 vector renderer built in pure Rust.

---

## Architecture at a Glance

```mermaid
flowchart LR
    subgraph Browser["Web Studio & Offline PWA"]
        UI["Editor · Corkboard · Overview · Timeline · Analytics"]
        CRDT["RGA CRDT & Offline Queue"]
        WASM["Compiled Rust Engine (engine.wasm)"]
        UI <--> CRDT
        UI <--> WASM
    end

    subgraph Backend["Single Static Rust Binary (md2script)"]
        API["Axum HTTP / WebSocket / SSE"]
        TYPESET["Fountain AST -> Knuth-Plass Layout -> ISO PDF 1.4"]
        IO["EPUB 3 · DOCX · FDX · CMap PDF Melter · AD Reports"]
        DB["WAL-Mode SQLite (.workspace/studio.db)"]
        FILES["Plain-Text Scripts (./scripts/*.fountain, *.md)"]

        API --> TYPESET
        API --> IO
        API <--> DB
        API <--> FILES
    end

    CRDT <-->|"WS /api/ws/{id} + REST"| API
```

---

## Feature Highlights

- **Universal Formats, EPUB/DOCX & CMap PDF Melter** — Strict Fountain 1.1 (`.fountain`, `.md`), bi-directional Final Draft XML (`.fdx`), Word OpenXML (`.docx` import & export), **EPUB 3.0 E-Book** (`.epub`), **PDF Melter** (`PDF -> editable Fountain` with `/ToUnicode` CMap stream decoding & `pdftotext` fallback), `.fadein`, `.celtx`, `.astx`, `.txt`, `.html`, `.rtf`, and `.textbundle` / `.highland` archives.
- **14 Publishing Formats, Subsetted TrueType Unicode & Knuth-Plass Typography** — *Screenplay, 1-Hour TV Drama, Multi-Cam Sitcom, Stageplay, Stage Musical, Audio Drama, Comic Book, Graphic Novel, Treatment, Novel Galley, Literary Manuscript (2x), Pitch Deck, MLA Academic Paper,* and *General Markdown* across `Courier`, `Times-Roman`, and `Helvetica` AFM metrics, **binary-subsetted TrueType `/Type0` `/Identity-H` Unicode fonts** (~95% smaller PDFs), **Knuth-Plass optimal line breaking**, syllabic soft hyphenation, widow/orphan control, embedded PNG/JPEG `/XObject` images, full `Tw` book justification, and visual Title Page & Custom Front/Back Matter PDF Pages.
- **Virtualized 60-FPS Studio, Offline Rust-to-WASM Engine & Craft Tools** — Windowed 60-FPS virtualized page preview for 400+ page manuscripts, compiled **Rust-to-WebAssembly (`engine.wasm`) offline PWA engine**, side-by-side & word-level **Visual Draft Diff**, screenplay-scoped **Find & Replace** (`Dialogue`, `Action`, `Scene Headings`, `Characters`, `Notes`, `Everywhere` + Regex), context-sensitive **POS Grammar Highlighter**, offline **`/Lookup` dictionary, action thesaurus & phonetic G2P rhyme engine**, **The Shelf** scratchpad, **250,000+ Multicultural Character Name Database**, AST-safe **Global Character Rename**, Custom Theme Builder, and Writing Sprints.
- **Visual Structure, Overview Grid & Pacing** — Drag-and-drop `# Act` / `INT./EXT.` Structure Tree, bird's-eye **Overview Page Grid** with colored character arc bars, 2D drag-and-drop **Index Card Corkboard**, and dockable **Proportional Pacing Timeline** with subplot swimlanes.
- **Production Shooting Scripts & True Locked A-Pages** — **Git-backed Draft Checkpoints**, Live Compare with right-margin `*` revision stars, true per-page **Locked `A`-Pages** (`1 -> 1A -> 2` preserving baseline page anchors), 8 WGA Color Revisions (*Blue, Pink, Yellow, Green, Goldenrod, Buff, Salmon, Cherry* headers & tinted pages), `CONTINUED:` headers, `OMITTED` scenes, diagonal & batch-recipient **Watermarked PDF ZIPs**, and yellow-highlighted **Actor Sides**.
- **Analytics & AD Breakdown Reports** — *Who Talks With Whom* co-scene network SVG, *Script Pulse* tempo curve, per-page Action/Dialogue balance histogram, Location distribution & typo detector, Character x Scene presence matrix, Representation shares, readability lints, and printable **PDF / CSV / JSON AD Reports** (*Scene, Location, Character, Dialogue*).
- **Self-Hosted Writers' Room, WAL SQLite & Argon2id Security** — Single static Rust binary backed by **WAL-mode SQLite** (`.workspace/studio.db` with automatic legacy JSON migration), multi-project folders & **Series Bible / Lookbooks**, real-time **character-level RGA CRDT delta co-editing** with **append-only WAL operation journaling & instant crash recovery**, live collaborator cursors & review threads, **Argon2id multi-user RBAC** (`admin` / `editor` / `viewer`) with **persistent expiring sessions**, public read-only **`/share/{token}` table-read links** with optional expiration & Argon2id passcodes, **SSE external file watcher**, **JS Plugin System** (`./plugins/`), and Docker Compose.

---

## Quick Start

```bash
# 1. Launch the self-hosted web studio on http://127.0.0.1:3000
cargo run --release

# 2. Export a colored, locked-page, watermarked, actor-highlighted shooting script PDF
cargo run --release -- export scripts/the-glass-horizon.fountain \
  -o shooting-script.pdf \
  --scene-numbers \
  --compare baseline.fountain \
  --lock-pages \
  --revision-color blue \
  --colored-pages \
  --watermark "TABLE READ" \
  --highlight-character NADIA

# 3. Export EPUB 3 or Word (.docx)
cargo run --release -- export scripts/the-glass-horizon.fountain --format epub -o horizon.epub
cargo run --release -- export scripts/the-glass-horizon.fountain --format docx -o horizon.docx

# 4. Melt an existing screenplay PDF, Word .docx, or Final Draft .fdx back into editable Fountain
cargo run --release -- melt shooting-script.pdf -o melted.fountain

# 5. Generate Assistant Director breakdown reports (scene | location | character | dialogue)
cargo run --release -- report scripts/the-glass-horizon.fountain --kind scene --format pdf -o scene-breakdown.pdf

# 6. Self-host with Docker Compose
docker compose up -d --build
```

---

## Server Configuration

| Flag / Env Var | Default | Description |
| :--- | :--- | :--- |
| `--host <HOST>` | `127.0.0.1` | Bind address (`0.0.0.0` in Docker). |
| `-p, --port <PORT>` | `3000` | HTTP, WebSocket, and SSE port. |
| `--scripts-dir <DIR>` | `scripts` | Manuscript directory (stores `.fountain`/`.md`, `.git/`, and `.workspace/studio.db`). |
| `--plugins-dir <DIR>` | `plugins` | Directory scanned for browser `.js` plugins. |
| `--auth-token` / `MD2SCRIPT_AUTH_TOKEN` | *unset* | Optional static bearer/query token (in addition to Argon2id user accounts). |

---

## Documentation (MkDocs)

Full multi-chapter documentation lives in [`docs/`](docs/index.md) and builds with **Material for MkDocs**:

```bash
pip install mkdocs-material
mkdocs serve
# Browse http://127.0.0.1:8000
```

| Chapter | Topics Covered |
| :--- | :--- |
| **[Getting Started](docs/getting-started.md)** | Docker Compose, source & WASM builds, 5-minute tour, workspace directory layout |
| **[Fountain 1.1 & Markdown Syntax](docs/fountain-syntax.md)** | Title pages, forced slugs/cues/action, dual dialogue, corkboard colors, storylines, images |
| **[Studio Workspace & Views](docs/studio-guide.md)** | Split/Overview/Corkboard/Timeline/Analytics views, POS grammar, `/Lookup`, scoped Find, shortcuts |
| **[Publishing Formats & Production](docs/publishing-and-production.md)** | All 14 modes, Knuth-Plass, TTF subsetting, locked `A`-pages, revision colors, sides, PDF Melter |
| **[CLI Reference](docs/cli-reference.md)** | Complete flags & production examples for `serve`, `export`, `melt`, `report`, and `inspect` |
| **[Self-Hosting & Security](docs/self-hosting.md)** | Caddy/Nginx WebSocket TLS configs, Argon2id RBAC, `/share/{token}` links, hot SQLite WAL backups |
| **[Architecture & Internals](docs/architecture.md)** | Native vs. WASM split, ISO PDF 1.4 subsetter internals, RGA CRDT & WAL crash-recovery sequence |
| **[REST, WebSocket & Plugin API](docs/api-and-plugins.md)** | Full HTTP endpoint catalog, `/api/ws/{id}` CRDT messages, and `window.Md2ScriptPlugins` SDK |

---

## Contributing, Security & License

- **Contributing**: See [CONTRIBUTING.md](CONTRIBUTING.md) for local setup, WASM rebuilds, and CI quality gates.
- **Security**: See [SECURITY.md](SECURITY.md) for responsible disclosure and self-hosting hardening.
- **Changelog**: See [CHANGELOG.md](CHANGELOG.md) for release history.
- **License**: Released under the [MIT License](LICENSE).
