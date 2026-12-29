# Getting Started

You can run **md2script** either as a self-hosted web studio (`md2script serve`) or as a standalone command-line compiler (`md2script export`, `melt`, `report`, `inspect`).

---

## Quick Launch Options

=== "Docker Compose (Recommended for Self-Hosting)"

    ```bash
    git clone https://github.com/morenogummich/md2script.git
    cd md2script
    docker compose up -d --build
    ```

    Open **`http://127.0.0.1:3000`** in your browser. Manuscripts persist as plain-text `.fountain` / `.md` files in `./scripts/`, workspace metadata & CRDT journals persist in `./scripts/.workspace/studio.db`, and custom JavaScript plugins load from `./plugins/`.

=== "Build from Source (Rust)"

    Requires **Rust 1.85+** (Edition 2024). Bundled SQLite compiles automatically via `cc` with zero external database installation.

    ```bash
    git clone https://github.com/morenogummich/md2script.git
    cd md2script

    # Launch the studio on http://127.0.0.1:3000
    cargo run --release
    ```

=== "Headless CLI Only"

    Compile a `.fountain` or `.md` manuscript straight to a Hollywood screenplay PDF without starting the web server:

    ```bash
    cargo run --release -- export scripts/the-glass-horizon.fountain -o the-glass-horizon.pdf
    ```

---

## Rebuilding the Offline WebAssembly Engine

The repository includes a precompiled `web/engine.wasm` binary so standard `cargo build` works immediately without installing the WASM target.

If you modify shared core crates (`src/fountain.rs`, `src/layout.rs`, `src/pdf.rs`, `src/analytics.rs`, `src/lookup.rs`, `src/ttf_img.rs`, `src/crdt.rs`, or `src/wasm_api.rs`), rebuild `web/engine.wasm` before building your release binary:

```bash
rustup target add wasm32-unknown-unknown
cargo build --target wasm32-unknown-unknown --release --lib
cp target/wasm32-unknown-unknown/release/md2script.wasm web/engine.wasm
```

!!! tip "Offline PWA Fallback"
    Once loaded in a browser, the Service Worker (`web/sw.js`) caches the studio shell and `engine.wasm`. Even if your server goes unreachable on a flight or train, live pagination, `/Lookup` dictionary/thesaurus/rhyme queries, and vector `%PDF-1.4` exports continue running locally inside WebAssembly while CRDT edits queue for automatic merge upon reconnection.

---

## Your First 5 Minutes in the Studio

1. **Open the Starter Script**: Launching `md2script` seeds `scripts/the-glass-horizon.fountain` automatically if `scripts/` is empty.
2. **Write & Navigate**:
   - Type `INT. ` or `EXT. ` at the start of a line to trigger location autocomplete from existing sets in your script.
   - Type an uppercase character name (or press :material-keyboard: `Tab` / `Enter` on an autocomplete suggestion) to start a dialogue cue.
   - Click any line on the right-hand **60-FPS Virtualized Page Preview** to jump the editor cursor directly to that exact source line.
3. **Open the Command Palette**:
   - Press `Cmd+K` (`Ctrl+K` on Windows/Linux) — or type `/` at column 0 of an empty line — to launch the Command Palette.
   - Type any English word directly in the palette (e.g., `shimmer`) for instant offline definitions, action synonyms, and phonetic rhymes.
4. **Explore Visual Views**:
   - Switch the top toolbar between **Split**, **Editor**, **Preview**, **Overview** (bird's-eye page grid), **Corkboard** (2D drag-and-drop scene cards), and **Analytics** (dialogue networks, Script Pulse tempo, set counts, and AD reports).
   - Toggle **Timeline** in the top bar to dock the proportional pacing ruler and subplot swimlanes along the bottom edge.
5. **Create a Production Snapshot & Export PDF**:
   - Click **Revisions** in the top bar to save a Git-backed draft checkpoint (e.g., *Blue Revision*) and activate live `*` revision stars or **Side-by-Side Visual Diff**.
   - Press `Cmd+E` (`Ctrl+E`) or open **Export** to download an ISO PDF 1.4 shooting script, EPUB 3 e-book, Word `.docx`, or Final Draft `.fdx`.

---

## Workspace Directory Layout

```text
md2script/
├── scripts/                      # Mounted manuscript workspace (--scripts-dir)
│   ├── the-glass-horizon.fountain
│   ├── .git/                     # Auto-initialized local Git repo for draft snapshots
│   └── .workspace/
│       ├── studio.db             # WAL-mode SQLite store (users, sessions, shares, sprints, meta, snapshots, CRDT journal)
│       └── assets/               # Uploaded PNG/JPEG images for Lookbooks & PDF embedding
├── plugins/                      # Browser JS plugins (--plugins-dir)
│   ├── dialogue-isolator.js
│   ├── save-the-cat-beats.js
│   └── table-read-tts.js
├── src/                          # Pure-Rust core & Axum server
├── web/                          # Zero-dependency ES Module studio & engine.wasm
└── docs/                         # MkDocs documentation source
```
