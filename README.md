# md2script

[![License: MIT](https://img.shields.io/badge/License-MIT-amber.svg)](LICENSE)
[![Rust 2024](https://img.shields.io/badge/Rust-Edition%202024-orange.svg)](Cargo.toml)
[![Fountain 1.1](https://img.shields.io/badge/Fountain-1.1-blue.svg)](docs/reference/fountain-syntax.md)
[![Offline WASM PWA](https://img.shields.io/badge/WASM-Offline%20PWA-emerald.svg)](docs/explanation/architecture.md)

**md2script** turns plain-text Fountain 1.1 and Markdown manuscripts into WGA-accurate Hollywood shooting scripts, typeset books, EPUB 3 / DOCX packages, and real-time collaborative writers' rooms from a single self-hosted Rust binary.

---

## Install & Launch

```bash
# Option A: Build and launch the Web Studio from source (http://127.0.0.1:3000)
cargo run --release

# Option B: Self-host with Docker Compose
docker compose up -d --build
```

---

## Minimal Working Example

Export a Fountain screenplay to a scene-numbered, watermarked ISO PDF 1.4 from the CLI — or embed `md2script` as a Rust library (see [`examples/compile_screenplay.rs`](examples/compile_screenplay.rs)):

```rust
use md2script::fountain::parse_fountain;
use md2script::layout::{LayoutOptions, layout_script};
use md2script::pdf::render_pdf_with_assets;

let doc = parse_fountain("INT. DOME - NIGHT\n\nNADIA\nSignal locked.\n");
let laid_out = layout_script(&doc, LayoutOptions::default());
let pdf_bytes = render_pdf_with_assets(&laid_out, None);
assert!(pdf_bytes.starts_with(b"%PDF-1.4\n"));
```

```bash
cargo run --release -- export examples/the-glass-horizon.fountain \
  -o shooting-script.pdf --scene-numbers --watermark "TABLE READ"
```

---

## Key Differentiators

- **14 Publishing Formats & Knuth-Plass Vector PDF Engine**: Typesets *Screenplay, 1-Hour TV Drama, Multi-Cam Sitcom, Stageplay, Musical, Audio Drama, Comic, Graphic Novel, Treatment, Novel, Manuscript (2x), Pitch Deck, MLA Paper,* and *Markdown* with Knuth-Plass line breaking, binary `glyf`/`loca` TrueType `/Type0` Unicode subsetting (~95% smaller PDFs), locked `A`-pages (`1 -> 1A -> 2`), 8 WGA revision colors, and Actor Sides.
- **Universal Interop & CMap PDF Melter**: Round-trips `.fountain`, `.md`, `.fdx` (Final Draft), `.docx`, `.epub` (EPUB 3.0), `.fadein`, `.celtx`, `.astx`, `.html`, `.rtf`, 10-CPI `.txt`, `.textbundle` / `.highland`, and melts existing screenplay `.pdf` files back into editable Fountain via `/ToUnicode` CMap decoding.
- **Visual Outlining, Analytics & Offline Craft Tools**: Virtualized 60-FPS preview, 2D Index Card Corkboard, Bird's-Eye Overview Page Grid, Proportional Timeline swimlanes, Co-Scene dialogue networks, AD Breakdown Reports (PDF/CSV/JSON), context-sensitive POS grammar highlighting, offline `/Lookup` lexicon & G2P rhymes, and a 250,000+ multicultural character name engine.
- **Real-Time RGA CRDT Writers' Room & Offline WASM PWA**: Character-level RGA CRDT WebSocket co-editing backed by an append-only **WAL-mode SQLite** operation journal (`.workspace/studio.db`) with instant 3-way crash recovery, Argon2id RBAC (`admin` / `editor` / `viewer`), passcode/expiring `/share/{token}` links, and an embedded `wasm32` engine that runs 100% offline.

---

## Documentation & Examples

- **[Documentation Hub (`docs/index.md`)](docs/index.md)** · **[AI Context TOC (`docs/llms.txt`)](docs/llms.txt)** · Preview locally with `make docs-serve` (`pip install -r docs/requirements.txt`)
- **Tutorials**: [Getting Started in 5 Minutes](docs/tutorials/getting-started.md)
- **Guides**: [Studio Workspace & Views](docs/guides/studio-workspace.md) · [14 Publishing Formats & Production Revisions](docs/guides/publishing-and-production.md) · [Self-Hosting, TLS & SQLite Backups](docs/guides/self-hosting.md) · [Writing Studio Plugins](docs/guides/writing-plugins.md) · [Troubleshooting](docs/guides/troubleshooting.md)
- **Reference**: [Fountain 1.1 & Markdown Syntax](docs/reference/fountain-syntax.md) · [CLI Reference](docs/reference/cli.md) · [REST, WebSocket & JS Plugin SDK](docs/reference/api-and-plugins.md) · [Configuration & SQLite Schema](docs/reference/configuration-and-storage.md)
- **Explanation & ADRs**: [Architecture & Internals](docs/explanation/architecture.md) · [ADR-0001: Current Architecture](docs/adr/0001-current-architecture.md)
- **Runnable Examples**: [`examples/compile_screenplay.rs`](examples/compile_screenplay.rs) · [`examples/the-glass-horizon.fountain`](examples/the-glass-horizon.fountain)

---

## Contributing & License

Contributions are welcome — see [`.github/CONTRIBUTING.md`](.github/CONTRIBUTING.md) (`make setup && make check`) and [`.github/SECURITY.md`](.github/SECURITY.md). Released under the [MIT License](LICENSE).
