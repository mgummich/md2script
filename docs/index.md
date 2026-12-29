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

## Documentation Map (Diátaxis)

<div class="grid cards" markdown>

-   :material-rocket-launch:{ .lg .middle } **Getting Started**

    ---

    Launch via Docker Compose or Cargo, rebuild the offline `engine.wasm` bundle, and export your first shooting script in 5 minutes.

    [:octicons-arrow-right-24: Tutorial](tutorials/getting-started.md)

-   :material-movie-open-edit:{ .lg .middle } **Studio Workspace & Views**

    ---

    Master Split/Overview/Corkboard/Timeline/Analytics views, POS grammar highlighting, `/Lookup` lexicon & rhymes, and shortcuts.

    [:octicons-arrow-right-24: Studio Guide](guides/studio-workspace.md)

-   :material-book-open-page-variant:{ .lg .middle } **14 Publishing Formats & Production**

    ---

    Typeset scripts and books with Knuth-Plass breaking, binary TTF subsetting, locked `A`-pages, WGA revision colors, Actor Sides, and PDF Melter.

    [:octicons-arrow-right-24: Production Guide](guides/publishing-and-production.md)

-   :material-shield-lock:{ .lg .middle } **Self-Hosting & Security**

    ---

    Deploy behind Caddy/Nginx TLS + WebSockets, configure Argon2id RBAC (`admin`/`editor`/`viewer`), `/share/{token}` links, and hot SQLite backups.

    [:octicons-arrow-right-24: Self-Hosting Guide](guides/self-hosting.md)

-   :material-puzzle:{ .lg .middle } **Plugins & Troubleshooting**

    ---

    Author custom browser plugins with `window.Md2ScriptPlugins` and resolve WASM, container font, or reverse-proxy issues.

    [:octicons-arrow-right-24: Writing Plugins](guides/writing-plugins.md) · [:octicons-arrow-right-24: Troubleshooting](guides/troubleshooting.md)

-   :material-code-braces:{ .lg .middle } **Reference & Internals**

    ---

    Complete Fountain 1.1 specification, CLI flags, HTTP/WebSocket CRDT API, WAL SQLite ER schema, and dual Rust/WASM architecture.

    [:octicons-arrow-right-24: Fountain 1.1](reference/fountain-syntax.md) · [:octicons-arrow-right-24: CLI](reference/cli.md) · [:octicons-arrow-right-24: API](reference/api-and-plugins.md) · [:octicons-arrow-right-24: SQLite Schema](reference/configuration-and-storage.md) · [:octicons-arrow-right-24: Architecture](explanation/architecture.md)

</div>

Also available: **[ADR-0001: Current Architecture](adr/0001-current-architecture.md)** and **[LLM Context Index (`llms.txt`)](llms.txt)**.
