# Publishing Formats & Production Workflows

Beyond classic Hollywood screenplays, **md2script** includes a full book/script typesetting engine (`src/layout.rs`, `src/pdf.rs`, `src/ttf_img.rs`) and a production revision suite built for active film, television, stage, audio, comic, and literary workflows.

---

## The 14 Publishing Formats

Every format supports both **US Letter (`8.5" x 11"`)** and **ISO A4 (`210mm x 297mm`)** paper geometries:

| Mode (`--mode` / `script_mode`) | Primary Font Family | Typography & Pagination Rules |
| :--- | :--- | :--- |
| **`screenplay`** | `Courier` (`12pt`, `10 CPI`) | Standard WGA feature film margins (`1.5"` left, `1.0"` right/top/bottom), `~55` lines/page (`1 page ≈ 1 min`), `(MORE)` / `(CONT'D)` dialogue splitting. |
| **`tv-drama`** | `Courier` (`12pt`) | 1-Hour TV Drama format where `# Act I`..`# Act V` / `# Teaser` / `# Tag` headings center bold & underlined and start a fresh act page. |
| **`multicam-sitcom`** | `Courier` (`12pt`) | Multi-camera broadcast tape format: double-spaced dialogue speeches, ALL-CAPS action directions, underlined scene headers. |
| **`stageplay`** | `Courier` (`12pt`) | Dramatists Guild theatrical stage format: centered act/scene headers and parenthetical stage business blocks. |
| **`stage-musical`** | `Courier` (`12pt`) | Theatrical musical book & lyrics format: distinct `~LYRIC` vocal blocks and musical number headers. |
| **`audio-drama`** | `Courier` (`12pt`) | Podcast / radio drama layout with numbered cue clarity for `SFX`, `MUSIC`, and voice booth direction. |
| **`comic`** | `Courier` (`12pt`) | Single-issue comic script where `# Page N` sections enforce physical page breaks and panel callouts stand out cleanly. |
| **`graphic-novel`** | `Courier` (`12pt`) | Long-form graphic novel script with chapter/page hierarchies and embedded reference panel images. |
| **`treatment`** | `Helvetica` (`11pt`) | Proportional narrative treatment with Knuth-Plass line breaking and full left-right justification. |
| **`novel`** | `Times-Roman` (`12pt`) | Trade book galley: `# Chapter` drop spacing, first-line paragraph indentation, syllabic hyphenation, widow/orphan prevention, and PDF `Tw` word-spacing justification. |
| **`manuscript`** | `Courier` (`12pt`, `2x`) | Standard double-spaced (`24pt` leading) literary submission manuscript with running headers. |
| **`pitch-deck`** | `Helvetica` (`11pt`) | Clean sans-serif show bible & pitch presentation sheets with large `# Slide` headers and embedded lookbook visuals. |
| **`mla-paper`** | `Times-Roman` (`12pt`, `2x`) | Double-spaced academic paper geometry (`1"` margins all around) with clean heading hierarchy. |
| **`general-markdown`** | `Helvetica` (`11pt`) | Modern sans-serif technical / production document layout with H1–H6 scale and inline formatting. |

---

## Knuth-Plass Line Breaking & TrueType Subsetting

### Optimal Paragraph Typesetting
In proportional prose modes (`novel`, `treatment`, `mla-paper`, `general-markdown`), paragraphs are broken using **Donald Knuth & Michael Plass's dynamic-programming line-breaking algorithm**:

- Minimizes cubic badness $\sum (\text{stretch/shrink ratio})^3$ across the entire paragraph rather than greedy per-line wrapping, eliminating loose "rivers" of whitespace.
- Applies **Liang-style English syllabic soft hyphenation** (`U+00AD` / `-` at optimal break points) when full justification (`justify_prose: true`) would otherwise over-stretch inter-word spaces.
- Enforces **Widow & Orphan Control**, keeping single opening or closing lines of a paragraph from stranding across page boundaries and keeping `# Headings` attached to their following paragraph.

### Binary `glyf`/`loca` TrueType `/Type0` Unicode Subsetting
- Pure ASCII pages use zero-overhead PDF Base-14 Type1 fonts (`Courier`, `Times-Roman`, `Helvetica` across Regular, Bold, Italic, and Bold-Italic).
- Whenever non-ASCII glyphs appear (accented Latin, Cyrillic, Greek, Hebrew, Arabic, CJK, typographic quotes/em-dashes), `src/ttf_img.rs` locates the matching system TrueType face across **12 family x weight/italic slots**, parses its `cmap`, `head`, `hhea`, `hmtx`, `maxp`, `loca`, and `glyf` tables (recursively resolving composite glyph components), and builds a **minimal binary subsetted TTF** embedded as `/Subtype /Type0` with `/Encoding /Identity-H` and an exact `/ToUnicode` CMap so copy-paste and screen readers work seamlessly while shrinking PDF output by **~95%** (`~416 KB -> ~19 KB`).

---

## Production Shooting Script Workflows

```mermaid
flowchart LR
    BASE["Baseline Snapshot (White Draft)"] --> DIFF["Line & Anchor Diff Engine"]
    EDIT["Current Revised Script"] --> DIFF
    DIFF --> STARS["Right-Margin '*' Stars"]
    DIFF --> APAGES["Locked A-Pages (1 -> 1A -> 2)"]
    DIFF --> VDIFF["Side-by-Side Word Diff UI"]
    STARS --> PDF["Colored / Watermarked Shooting PDF"]
    APAGES --> PDF
```

### 1. Git-Backed Draft Checkpoints & Visual Diff
- Creating a snapshot in **Revisions** stores an immutable record in `.workspace/studio.db` *and* commits the scripts folder to a [Git history kept outside it](self-hosting.md#git-history-of-snapshots).
- Click **Visual Diff** on any snapshot to inspect a **Side-by-Side & Word-Level Split Diff** jumping directly to any changed scene line.

### 2. Right-Margin `*` Stars & Industry Revision Colors
- Comparing against a baseline draft (`--compare` on CLI or selecting a Compare Snapshot in the Studio) places `*` revision markers in the right margin on every modified or inserted line.
- Choose any of the **8 WGA standard revision colors**: `blue`, `pink`, `yellow`, `green`, `goldenrod`, `buff`, `salmon`, or `cherry`.
- Enable **Tinted Pages (`--colored-pages`)** to tint revised PDF sheets with archival pastel paper stock colors, and **Changed Pages Only (`--changed-pages-only`)** to print revision packets containing only updated sheets.

### 3. True Locked `A`-Pages (`--lock-pages`)
Once a shooting script is locked for scheduling, inserting 20 new lines on Page 1 must **never** shift Page 2's scenes onto Page 3:

- `compute_locked_page_anchors` maps unchanged scenes/lines back to their baseline page numbers.
- Overflowing insertions on Page `N` automatically spill onto **`NA`, `NB`, `NC`...** (`1 -> 1A -> 2`) while Page `N+1` resumes at its exact locked baseline anchor!

### 4. Actor Sides & Batch Recipient Watermarking
- **Actor Sides (`Sides` modal / `--highlight-character` & `--only-character`)**: Filter output strictly to scenes where a chosen character speaks (cherry-pickable) and highlight all of that actor's cues and dialogue in bright translucent yellow highlighter bars on the vector PDF.
- **Diagonal & Batch ZIP Watermarks**: Stamp a diagonal translucent watermark across every page (`--watermark "NADIA CHEN"`), or paste a list of 20 cast/exec names in **Revisions -> Batch Watermarked PDFs** (`POST /api/export/watermark-batch`) to download a single `.zip` containing an individually watermarked PDF per recipient.

---

## Universal Import, CMap PDF Melter & Multi-Format Export

| Format | Extension | Import / Melt | Export | Notes |
| :--- | :--- | :---: | :---: | :--- |
| **Fountain 1.1 / Markdown** | `.fountain`, `.md` | Yes | Yes | Native lossless studio format |
| **ISO Vector PDF 1.4** | `.pdf` | **Yes (PDF Melter)** | **Yes** | Melter decodes `/FlateDecode` streams, `/ToUnicode` `bfchar`/`bfrange` CMaps, and X/Y indentation columns (with `pdftotext -layout` fallback) back into editable Fountain |
| **EPUB 3.0 E-Book** | `.epub` | — | **Yes** | Validated OPF 3.0 package, NCX/XHTML `nav` TOC, screenplay & prose CSS for Apple Books / Kindle / Kobo |
| **Microsoft Word OpenXML** | `.docx` | **Yes** | **Yes** | Named paragraph styles (`Scene Heading`, `Action`, `Character`, `Parenthetical`, `Dialogue`, `Transition`) |
| **Final Draft XML** | `.fdx` | **Yes** | **Yes** | Preserves scene numbers, dual dialogue, title page, inline emphasis, and `[[ScriptNote]]` blocks |
| **TextBundle / Highland** | `.textbundle`, `.highland` | **Yes** | **Yes** | Portable ZIP bundle preserving `text.fountain`, `info.json`, and **The Shelf** (`shelf.json`) |
| **Fade In / Celtx / Adobe Story** | `.fadein`, `.celtx`, `.astx` | **Yes** | — | Extracts OSF XML / Celtx HTML paragraphs into clean Fountain 1.1 |
| **Standalone HTML5** | `.html` | — | **Yes** | Print-ready CSS-positioned sheet replica |
| **Rich Text Format** | `.rtf` | — | **Yes** | 12pt Courier New with exact WGA twip margins |
| **10-CPI Formatted Text** | `.txt` | **Yes** | **Yes** | Indented column-accurate plain text & heuristic indented-TXT importer |
