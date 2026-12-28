# md2script — Open-Source Self-Hosted Screenwriting & Publishing Suite

Complete plain-text **Fountain 1.1 & Markdown** screenwriting studio, visual corkboard, bird's-eye page grid, analytics engine, CMap PDF melter, AD report generator, EPUB 3 / DOCX publisher, and ISO vector PDF renderer built in pure Rust.

## Feature Highlights

- **Universal Formats, EPUB/DOCX & CMap PDF Melter** — Strict Fountain 1.1 (`.fountain`, `.md`), bi-directional Final Draft XML (`.fdx`), Word OpenXML (`.docx` import & export), **EPUB 3 E-Book** (`.epub`), **PDF Melter** (`PDF → editable Fountain` with `/ToUnicode` CMap decoding & `pdftotext` OCR fallback), `.fadein`, `.celtx`, `.astx`, `.txt`, `.html`, `.rtf`, and `.textbundle` / `.highland` archives.
- **14 Publishing Formats, Subsetted TrueType Unicode & Knuth-Plass Typography** — *Screenplay, 1-Hour TV Drama, Multi-Cam Sitcom, Stageplay, Stage Musical, Audio Drama, Comic Book, Graphic Novel, Treatment, Novel Galley, Literary Manuscript (2×), Pitch Deck, MLA Academic Paper,* and *General Markdown* across `Courier`, `Times-Roman`, and `Helvetica` AFM typography, family/weight-matched **binary-subsetted TrueType `/Type0` `/Identity-H` Unicode fonts** (`glyf`/`loca` subsetter shrinking PDFs by ~95%), **Knuth-Plass optimal paragraph line breaking**, syllabic soft hyphenation, widow/orphan page-break prevention, embedded PNG/JPEG `/XObject` raster images, full left-right `Tw` book justification, and visual Title Page & Custom Front/Back Matter PDF Pages.
- **Virtualized 60-FPS Studio, Offline Rust-to-WASM Engine & Writers' Tools** — Windowed 60-FPS virtualized page preview for 400+ page manuscripts, compiled **Rust-to-WebAssembly (`engine.wasm`) offline PWA engine** (parsing, paginating, `/Lookup`, and exporting `%PDF-1.4` 100% offline), side-by-side & word-level **Visual Draft Diff**, screenplay-scoped **Find & Replace** (`Dialogue`, `Action`, `Scene Headings`, `Characters`, `Notes`, `Everywhere` + Regex), custom **Undo/Redo**, background **Autosave** & crash-recovery drafts, predictive autocomplete, Typewriter & Focus modes, **Custom Theme Builder**, context-sensitive **Grammar POS Highlight**, offline **`/Lookup` dictionary, action thesaurus & phonetic G2P rhyme engine**, **The Shelf** scratchpad, **250,000+ Multicultural Character Name Database**, AST-safe **Global Character Rename**, and Writing Sprints.
- **Visual Structure, Overview Grid & Pacing** — Drag-and-drop `# Act` / `INT./EXT.` Structure Tree, bird's-eye **Overview Page Grid** with colored character arc bars, 2D drag-and-drop **Index Card Corkboard**, and dockable **Proportional Pacing Timeline** with subplot swimlanes.
- **Production Shooting Scripts & True Locked A-Pages** — **Git-backed Draft Checkpoints**, Live Compare with right-margin `*` revision stars, true per-page **Locked `A`-Pages** (`1 → 1A → 2` preserving baseline page anchors), Industry Color Revisions (*Blue, Pink, Yellow, Green, Goldenrod, Buff, Salmon, Cherry* headers & tinted pages), `CONTINUED:` headers, `OMITTED` scenes, diagonal & batch-recipient **Watermarked PDF ZIPs**, and yellow-highlighted **Actor Sides / Scene Cherry-Pick**.
- **Analytics & AD Breakdown Reports** — *Who Talks With Whom* co-scene network SVG, *Script Pulse* tempo curve, per-page Action/Dialogue balance histogram, Location distribution & typo detector, Character × Scene presence matrix, Representation shares, readability lints, and printable **PDF / CSV / JSON AD Reports** (*Scene, Location, Character, Dialogue*).
- **Self-Hosted Writers' Room, WAL SQLite & Argon2id Security** — Single static Rust binary backed by **WAL-mode SQLite** (`.workspace/studio.db` with automatic legacy JSON migration), multi-project folders & **Series Bible / Lookbooks**, real-time **character-level RGA CRDT delta co-editing** with **append-only WAL operation journaling & instant crash recovery**, live colored remote collaborator cursors & review threads, **Argon2id multi-user accounts** (`admin` / `editor` / `viewer`) with **persistent expiring sessions**, public read-only **`/share/{token}` table-read links** with optional expiration & Argon2id passcodes, **SSE external file watcher**, **JS Plugin System** (`./plugins/`), offline **WASM PWA**, and Docker Compose.

## Quick Start

```bash
# Launch the self-hosted web studio on http://127.0.0.1:3000
cargo run

# Export a colored, locked-page, watermarked, actor-highlighted shooting script PDF
cargo run -- export scripts/the-glass-horizon.fountain \
  -o shooting-script.pdf \
  --scene-numbers \
  --compare baseline.fountain \
  --lock-pages \
  --revision-color blue \
  --colored-pages \
  --watermark "TABLE READ" \
  --highlight-character NADIA

# Export EPUB 3 or Word (.docx)
cargo run -- export scripts/the-glass-horizon.fountain --format epub -o horizon.epub
cargo run -- export scripts/the-glass-horizon.fountain --format docx -o horizon.docx

# Melt an existing screenplay PDF, Word .docx, or Final Draft .fdx back into editable Fountain
cargo run -- melt shooting-script.pdf -o melted.fountain

# Generate Assistant Director breakdown reports (scene | location | character | dialogue)
cargo run -- report scripts/the-glass-horizon.fountain --kind scene --format pdf -o scene-breakdown.pdf

# Self-host with Docker Compose
docker compose up -d --build
```
