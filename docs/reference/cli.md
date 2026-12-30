# CLI Reference

Every publishing, PDF melting, analytics, and AD breakdown capability in the web studio is also exposed through the `md2script` command-line interface for terminal workflows, Makefiles, and Git/CI pipelines.

```text
Usage: md2script [COMMAND]

Commands:
  serve    Launch the self-hosted screenplay studio web server (default)
  export   Export a Fountain / Markdown screenplay to PDF, EPUB, DOCX, FDX, HTML, RTF, TXT, or TextBundle
  melt     Melt a screenplay PDF, Word (.docx), Final Draft (.fdx), Fade In (.fadein), Celtx (.celtx), or TXT into Fountain 1.1
  report   Generate AD Breakdown Reports (scene, location, character, dialogue) in PDF, CSV, or JSON
  inspect  Parse a Fountain / Markdown file and output its outline, stats, and analytics as JSON
```

---

## `md2script serve`

Running `md2script` with no arguments defaults to `md2script serve`.

| Flag | Default | Description |
| :--- | :--- | :--- |
| `--host <HOST>` | `127.0.0.1` | Bind interface (`0.0.0.0` inside Docker or LAN). |
| `-p, --port <PORT>` | `3000` | HTTP & WebSocket listen port. |
| `--scripts-dir <DIR>` | `scripts` | Directory holding `.fountain` / `.md` manuscripts and `.workspace/studio.db`. |
| `--plugins-dir <DIR>` | `plugins` | Directory holding browser `.js` plugins. |
| `--history-dir <DIR>` | per-user data folder | Git history of snapshots. Must be outside `--scripts-dir`. |
| `--auth-token <TOKEN>` | `$MD2SCRIPT_AUTH_TOKEN` | Optional static bearer/query token overriding `MD2SCRIPT_AUTH_TOKEN`. |

```bash
md2script serve --host 0.0.0.0 --port 8080 --scripts-dir /srv/screenplays
```

---

## `md2script export`

Compile a Fountain or Markdown file into any supported publishing format.

| Flag | Default | Description |
| :--- | :--- | :--- |
| `<INPUT>` | *(required)* | Input `.fountain` or `.md` manuscript path. |
| `-o, --output <PATH>` | `<slug>.<ext>` | Destination file path. |
| `-f, --format <FMT>` | `pdf` | `pdf`, `epub`, `docx`, `fdx`, `html`, `rtf`, `txt`, or `textbundle`. |
| `--paper <SIZE>` | `letter` | `letter` (`8.5" x 11"`) or `a4` (`210mm x 297mm`). |
| `--mode <MODE>` | `screenplay` | `screenplay`, `tv-drama`, `multicam-sitcom`, `stageplay`, `stage-musical`, `audio-drama`, `comic`, `graphic-novel`, `treatment`, `novel`, `manuscript`, `pitch-deck`, `mla-paper`, `general-markdown`. |
| `--scene-numbers` | `false` | Print left and right margin scene numbers. |
| `--scene-continued` | `false` | Print `CONTINUED:` / `(CONTINUED)` across scene page breaks. |
| `--no-title-page` | `false` | Omit the title page even when title metadata exists. |
| `--no-contd` | `false` | Disable automatic `(MORE)` and `(CONT'D)` dialogue continuation markers. |
| `--no-justify-prose` | `false` | Use ragged-right alignment instead of full justification in prose/novel modes. |
| `--watermark <TEXT>` | *none* | Stamp diagonal watermark text across every PDF page. |
| `--compare <PATH>` | *none* | Baseline `.fountain` file for right-margin `*` revision stars and A-page locking. |
| `--lock-pages` | `false` | Lock baseline page boundaries against `--compare`, spilling insertions onto `1A`, `1B`... |
| `--revision-color <COLOR>` | *none* | `blue`, `pink`, `yellow`, `green`, `goldenrod`, `buff`, `salmon`, or `cherry`. |
| `--colored-pages` | `false` | Tint revised PDF sheet backgrounds with the `--revision-color` stock tint. |
| `--changed-pages-only` | `false` | Output only pages containing revisions (`*`). |
| `--highlight-character <NAME>` | *none* | Highlight all cues and lines spoken by `<NAME>` in yellow. |
| `--only-character <NAME>` | *none* | Cherry-pick only scenes featuring `<NAME>` (Actor Sides). |

### Production Export Examples

```bash
# 1. Locked Blue Revision shooting script PDF with tinted pages & watermark
md2script export episode-101.fountain \
  -o episode-101-blue.pdf \
  --mode tv-drama \
  --scene-numbers \
  --scene-continued \
  --compare white-draft.fountain \
  --lock-pages \
  --revision-color blue \
  --colored-pages \
  --watermark "EXEC TABLE READ"

# 2. Actor Sides packet for NADIA (only Nadia's scenes, highlighted in yellow)
md2script export episode-101.fountain \
  -o nadia-sides.pdf \
  --scene-numbers \
  --only-character NADIA \
  --highlight-character NADIA

# 3. Typeset a Markdown novel into an A4 justified galley PDF and an EPUB 3 e-book
md2script export book.md --mode novel --paper a4 -o book-galley.pdf
md2script export book.md --format epub -o book.epub
```

---

## `md2script melt`

Convert an existing screenplay PDF, Word `.docx`, Final Draft `.fdx`, Fade In `.fadein`, Celtx `.celtx`, Adobe Story `.astx`, or indented `.txt` back into clean, editable Fountain 1.1:

```bash
md2script melt archival-pilot.pdf -o archival-pilot.fountain
md2script melt studio-notes.docx -o studio-notes.fountain
```

---

## `md2script report`

Generate Assistant Director (AD) & Line Producer breakdown reports in vector `pdf`, spreadsheet `csv`, or machine-readable `json`:

| Flag | Default | Options |
| :--- | :--- | :--- |
| `-k, --kind <KIND>` | `scene` | `scene`, `location`, `character`, `dialogue` |
| `-f, --format <FMT>` | `pdf` | `pdf`, `csv`, `json` |
| `--character <NAME>` | *all* | Filter the `dialogue` report to a single speaking character |
| `-o, --output <PATH>` | `<kind>-report.<fmt>` | Output path |

```bash
md2script report scripts/the-glass-horizon.fountain --kind location --format csv -o locations.csv
md2script report scripts/the-glass-horizon.fountain --kind character --format pdf -o cast-breakdown.pdf
```

---

## `md2script inspect`

Emit the parsed Title Page, hierarchical Outline (`1/8th` lengths, page numbers, cast per scene), WGA Stats, Co-Scene Network, Script Pulse Tempo, and Writer Lints as pretty-printed JSON to `stdout`:

```bash
md2script inspect scripts/the-glass-horizon.fountain | jq '.stats'
```
