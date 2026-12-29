# Architecture & Internals

**md2script** is engineered around two strict architectural invariants:

1. **Zero-Dependency Typesetting Core**: Parsing, pagination, Knuth-Plass line breaking, TrueType binary subsetting, analytics, lexicon lookup, CRDT convergence, and ISO PDF 1.4 generation are 100% pure Rust — shared identically between the native server/CLI and the browser's `wasm32-unknown-unknown` offline engine.
2. **Plain-Text Files + ACID WAL Metadata**: Manuscripts stay human-readable `.fountain` / `.md` files on disk (editable in Vim, VS Code, or Git), while high-frequency collaborative CRDT deltas, auth sessions, shares, sprints, and metadata live in bundled WAL-mode SQLite (`.workspace/studio.db`).

---

## Dual-Target Module Architecture

```mermaid
flowchart TD
    subgraph SharedCore["Shared Pure-Rust Core (Native + wasm32-unknown-unknown)"]
        F["fountain.rs (Fountain 1.1 & Markdown AST)"]
        L["layout.rs (14 Modes · Knuth-Plass · A-Pages · Diff)"]
        P["pdf.rs (ISO PDF 1.4 Vector Writer)"]
        T["ttf_img.rs (Binary glyf/loca TTF Subsetter · PNG/JPEG)"]
        A["analytics.rs (Networks · Tempo · Matrix · AD Reports)"]
        LK["lookup.rs + names.rs (POS · Dictionary · G2P Rhymes · 250k Names)"]
        C["crdt.rs (Character-Level RGA CRDT)"]
        W["wasm_api.rs (C-ABI FFI Exports)"]

        F --> L --> P
        T --> P
        F --> A
        L --> A
        W --> F
        W --> L
        W --> P
        W --> LK
    end

    subgraph ServerOnly["Native Server & CLI (#[cfg(not(target_arch = 'wasm32'))])"]
        M["main.rs (Clap CLI)"]
        SV["server.rs (Axum HTTP / WS / SSE + RBAC)"]
        RM["room.rs (Live Room State · Epochs)"]
        WS["workspace.rs (Argon2id · Git Snapshots · 3-Way Merge)"]
        ST["store.rs (WAL SQLite Repository & CRDT Op Journal)"]
        IO["interop.rs + melter.rs (EPUB 3 · DOCX · FDX · CMap PDF Melter)"]

        M --> SV
        M --> IO
        SV --> WS --> ST
        SV --> IO
        SV --> RM --> C
    end
```

---

## Typesetting & Binary PDF 1.4 Pipeline

1. **Lexical & Structural Pass (`src/fountain.rs`)**:
   - Normalizes line endings, extracts Title Page key-values, strips `/* boneyard */` spans, harvests `[[color: ...]]` / `[[storyline: ...]]` / `[[review: ...]]` metadata onto structural nodes, pairs `^` dual dialogue blocks, and tokenizes nested inline emphasis (`***`, `**`, `*`, `_`, `\`).
2. **Pagination & Knuth-Plass Pass (`src/layout.rs`)**:
   - Selects geometry (`LayoutGeometry`) for the active `ScriptMode` and `PaperSize`.
   - Applies Knuth-Plass dynamic programming + Liang syllabic soft hyphenation in proportional prose modes and strict 10-CPI character column wrapping in screenplay modes.
   - Prevents orphaned scene headings and prose widows/orphans, splits multi-page speeches with `(MORE)` / `(CONT'D)`, computes `1/8th`-page scene durations, and assigns Locked `A`-Page numbers (`1 -> 1A -> 2`) when anchored against a baseline draft.
3. **Font Subsetting & Vector Stream Emission (`src/pdf.rs`, `src/ttf_img.rs`)**:
   - Scans laid-out runs per style (`Regular`, `Bold`, `Italic`, `BoldItalic` across `Courier`, `Times`, `Helvetica`).
   - Pure WinAnsi runs emit compact Base-14 `/Type1` operators (`BT`, `Tf`, `Td`, `Tw`, `Tj`).
   - Unicode runs invoke `ttf_img::build_subset_ttf_for_style`, rewriting `glyf`, `loca`, `hmtx`, `hhea`, `maxp`, and `head` tables to include only `.notdef` plus the exact glyph IDs used in the document (including recursive composite glyph dependencies), wrapped in `/Type0` + `/CIDFontType2` + `/ToUnicode` CMap objects with deterministic byte-offset `xref` tables and hierarchical `/Outlines` bookmarks.

---

## Character-Level RGA CRDT & WAL Crash-Recovery Protocol

### Replicated Growable Array (`src/crdt.rs` & `web/crdt_client.js`)
Both Rust and the browser JS client implement an identical pre-order causal-tree **RGA CRDT**:

- Every character carries a globally totally ordered Lamport `OpId { clock: u64, site: String }` and tree `depth: u32`.
- Concurrent insertions after the same parent `OpId` sort deterministically by descending `OpId` while keeping each sibling's causal subtree contiguous — guaranteeing strong eventual convergence even when peers edit the **exact same word concurrently** or deliver operations **out of order** after offline airplane-mode editing.

### Epochs, Acknowledgements & Saving (`src/studio/room.rs` & `RoomSync`)
- **Epochs**: A bulk paste rebuilds the document with new character ids, which starts a new epoch. Each edit names its epoch. The room keeps the last few old documents and rebases late edits from them onto the current text; clients further behind rejoin and merge by text.
- **Acknowledgements**: Each edit is answered with one message naming the sender's connection. Once nothing is outstanding, the browser remembers the text as the common base for a 3-way merge after a disconnect.
- **One order for everything**: `persist_lock` is held from changing a script until the change is journaled, written, and broadcast. While a room is live, its text is the truth: saves write the room's text, and a file changed by another program is merged into the room.

### Append-Only SQLite Journaling & 3-Way Crash Reconciliation (`src/store.rs`)

```mermaid
sequenceDiagram
    participant Peer as Writer Browser (CrdtClientDoc)
    participant Room as Axum WS Room (RoomState)
    participant WAL as SQLite WAL (.workspace/studio.db)
    participant Disk as Manuscript (pilot.fountain)

    Peer->>Room: WS crdt_ops (delta batch)
    Room->>Room: crdt.apply_ops() -> revision + 1
    Room->>WAL: INSERT INTO crdt_op_log (ops_json)
    Note over WAL: Auto-compacts into crdt_checkpoints at 256 ops
    Room-->>Peer: Broadcast crdt_ops to room peers

    alt Clean Idle Disconnect (remaining_peers == 0)
        Room->>Disk: Flush final manuscript text
        Room->>WAL: Compact tombstoneless CrdtDoc + TRUNCATE crdt_op_log
    else Sudden Process Crash & Restart
        Peer->>Room: GET /api/scripts/pilot or WS reconnect
        Room->>WAL: Replay crdt_checkpoints + crdt_op_log
        Room->>Disk: Compare disk_sha256 (3-way merge if external Vim/Git edit also occurred)
        Room->>Disk: Persist reconciled manuscript & reset unflushed = 0
    end
```

- **Zero Write Amplification**: Typing 1 character appends ~80 bytes to `crdt_op_log` in SQLite WAL rather than rewriting a 300 KB manuscript file on every keystroke.
- **Zero-Allocation Read Fast Path**: Normal HTTP `GET` requests check `EXISTS(SELECT 1 FROM crdt_op_log ...)` via a single B-tree index probe without deserializing CRDT JSON unless uncompacted crash operations exist.
- **External Editor Harmony**: Because `crdt_checkpoints` records `disk_sha256` and `base_content`, external edits made in Neovim, VS Code, or `git pull` while the room is idle re-seed the CRDT cleanly — and if *both* uncompacted crash operations and external disk edits occurred simultaneously, `three_way_merge_lines` merges both without dropping either side's non-overlapping work.
