# md2script

**md2script** is a self-hosted, open-source **Fountain 1.1 & Markdown screenwriting studio, visual outlining workspace, production revision manager, CMap PDF melter, and multi-format publishing engine** written in pure Rust with a zero-dependency WebAssembly-accelerated web client.

It compiles into a **single static binary** backed by **WAL-mode SQLite** (`.workspace/studio.db`) — delivering real-time collaborative writers' rooms, offline PWA operation via `engine.wasm`, and deterministic WGA/Hollywood vector PDF typesetting without external TeX, headless Chrome, or cloud lock-in.

---

## System Overview

```mermaid
flowchart LR
    subgraph Client["Browser Studio & Offline PWA"]
        UI["Editor · Corkboard · Overview · Timeline · Analytics"]
        CRDT_JS["RGA CRDT Client & Offline Op Queue"]
        WASM["Compiled Rust Engine (engine.wasm)"]
        UI <--> CRDT_JS
        UI <--> WASM
    end

    subgraph Server["md2script Rust Server & CLI"]
        AXUM["Axum HTTP / WebSocket / SSE Router"]
        CORE["Fountain 1.1 AST -> Knuth-Plass Layout -> ISO PDF 1.4"]
        INTEROP["EPUB 3 · DOCX · FDX · CMap PDF Melter · AD Reports"]
        STORE["WAL-Mode SQLite (.workspace/studio.db)"]
        FS["Plain-Text Manuscripts (./scripts/*.fountain, *.md)"]

        AXUM --> CORE
        AXUM --> INTEROP
        AXUM <--> STORE
        AXUM <--> FS
    end

    CRDT_JS <-->|"WS /api/ws/{id} + REST"| AXUM
```

---

## Core Capability Matrix

| Domain | Capabilities |
| :--- | :--- |
| **Plain-Text Authoring** | Strict **Fountain 1.1** & Markdown, predictive character/slugline autocomplete, context-sensitive **POS Grammar Highlighter**, offline **`/Lookup` dictionary, action thesaurus & phonetic G2P rhyme engine**, **250,000+ multicultural character name database**, AST-safe **Global Character Rename**, and screenplay-scoped **Find & Replace**. |
| **Visual Structure & Pacing** | Drag-and-drop `# Act` / `INT./EXT.` Structure Tree, 2D **Index Card Corkboard** with color & storyline filters, **Bird's-Eye Overview Page Grid** with character arc highlighting, and dockable **Proportional Pacing Timeline** with subplot swimlanes. |
| **14 Publishing Formats** | *Screenplay, 1-Hour TV Drama, Multi-Cam Sitcom, Stageplay, Stage Musical, Audio Drama, Comic Book, Graphic Novel, Treatment, Novel Galley, Literary Manuscript (2x), Pitch Deck, MLA Academic Paper,* and *General Markdown* on US Letter or A4. |
| **Typography & Vector PDF** | **Knuth-Plass optimal line breaking**, syllabic soft hyphenation, widow/orphan control, `(MORE)` / `(CONT'D)` dialogue pagination, embedded AFM metrics (`Courier`, `Times`, `Helvetica`), **binary-subsetted TrueType `/Type0` `/Identity-H` Unicode fonts** (~95% smaller PDFs), embedded PNG/JPEG `/XObject` images, and custom front/back matter pages. |
| **Production Revisions** | Git-backed draft snapshots, **Side-by-Side & Word-Level Visual Draft Diff**, right-margin `*` revision stars, **True Locked `A`-Pages** (`1 -> 1A -> 2`), 8 WGA revision colors & tinted sheets, `CONTINUED:` headers, `OMITTED` scenes, **Actor Sides**, and diagonal / **Batch-Recipient Watermarked PDF ZIPs**. |
| **Universal Interop & Melter** | Import & export `.fountain`, `.md`, `.fdx` (Final Draft), `.docx` (Word OpenXML), `.epub` (EPUB 3.0), `.html`, `.rtf`, 10-CPI `.txt`, `.textbundle` / `.highland`, `.fadein`, `.celtx`, `.astx`, plus **PDF Melter** (`PDF -> editable Fountain` via `/ToUnicode` CMap stream decoding & `pdftotext` fallback). |
| **Analytics & AD Breakdowns** | Co-scene dialogue network SVG, Script Pulse tempo curve, action/dialogue page balance histogram, location distribution & typo detector, Character x Scene presence matrix, representation shares, readability lints, and **PDF / CSV / JSON AD Breakdown Reports**. |
| **Writers' Room & Security** | **Character-level RGA CRDT** WebSocket co-editing, **WAL-mode SQLite** append-only CRDT op journaling & instant 3-way crash recovery, live collaborator cursors, anchored margin review threads, **Argon2id RBAC** (`admin` / `editor` / `viewer`), persistent expiring sessions, and passcode/expiring **`/share/{token}`** table-read links. |

---

## Documentation Map

- **[Getting Started](getting-started.md)** — Install from source or Docker, launch the web studio on `http://127.0.0.1:3000`, and export your first shooting script.
- **[Fountain 1.1 & Markdown Syntax](fountain-syntax.md)** — Complete syntax guide including title pages, forced elements, dual dialogue, corkboard tags, boneyard comments, and embedded images.
- **[Studio Workspace & Views](studio-guide.md)** — Tour every studio panel, writing tool, offline WASM mode, and keyboard shortcut.
- **[Publishing Formats & Production](publishing-and-production.md)** — Master the 14 layout modes, TrueType Unicode subsetting, locked `A`-pages, revision colors, actor sides, and PDF Melter.
- **[CLI Reference](cli-reference.md)** — Automate exports, PDF melting, AD breakdown reports, and JSON AST inspections from terminals or CI pipelines.
- **[Self-Hosting & Security](self-hosting.md)** — Deploy behind Caddy/Nginx TLS, configure Argon2id accounts & share links, and back up `.workspace/studio.db`.
- **[Architecture & Internals](architecture.md)** — Deep dive into the Rust/WASM module split, Knuth-Plass layout, PDF 1.4 binary subsetting, and RGA CRDT WAL recovery.
- **[REST, WebSocket & Plugin API](api-and-plugins.md)** — Integrate against the HTTP endpoints, real-time CRDT WebSocket protocol, and `window.Md2ScriptPlugins` JavaScript SDK.
