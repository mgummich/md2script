# Configuration & SQLite Schema Reference

Complete reference for server flags, environment variables, `LayoutOptions` JSON fields, and the **WAL-mode SQLite** database schema (`<scripts-dir>/.workspace/studio.db`).

---

## Server Flags & Environment Variables

| CLI Flag | Environment Variable | Default | Description |
| :--- | :--- | :--- | :--- |
| `--host <HOST>` | — | `127.0.0.1` | Bind interface (`0.0.0.0` in Docker/LAN). |
| `-p, --port <PORT>` | — | `3000` | HTTP, WebSocket (`/api/ws/{id}`), and SSE (`/api/events`) port. |
| `--scripts-dir <DIR>` | — | `scripts` | Root folder for `.fountain` / `.md` manuscripts and `.workspace/`. |
| `--history-dir <DIR>` | — | per-user data folder | Git repository with the history of snapshots. Must be outside `--scripts-dir` and used for one scripts folder only. The default is `md2script/history/<id>` in `$XDG_DATA_HOME`, `%LOCALAPPDATA%`, or `~/.local/share`; the server prints it on startup. |
| `--plugins-dir <DIR>` | — | `plugins` | Directory scanned for browser `.js` plugins (auto-seeded on startup). |
| `--auth-token <TOKEN>` | `MD2SCRIPT_AUTH_TOKEN` | *unset* | Static bearer/query service token verified in constant time (`subtle::ConstantTimeEq`). |
| — | `RUST_LOG` | `info` | Standard log verbosity filter. |
| — | `MD2SCRIPT_TTF_PATH` | *unset* | Optional path to a custom `.ttf` typeface (or drop `.ttf` files into `<scripts-dir>/.workspace/fonts/`). |

---

## `LayoutOptions` JSON Schema (`/api/parse` & `/api/export/*`)

| Field | Type | Default | Description |
| :--- | :--- | :--- | :--- |
| `paper_size` | `"letter" \| "a4"` | `"letter"` | US Letter (`612 x 792 pt`, 54 lines/page) or ISO A4 (`595.28 x 841.89 pt`, 58 lines/page). |
| `script_mode` | `string` | `"screenplay"` | `screenplay`, `tv_drama`, `multicam_sitcom`, `stageplay`, `stage_musical`, `audio_drama`, `comic`, `graphic_novel`, `treatment`, `novel`, `manuscript`, `pitch_deck`, `mla_paper`, `general_markdown`. |
| `include_title_page` | `boolean` | `true` | Emit leading Title Page when title metadata entries exist. |
| `show_scene_numbers` | `boolean` | `false` | Render left and right margin scene numbers. |
| `bold_scene_headings` | `boolean` | `true` | Render scene sluglines in bold weight. |
| `auto_contd` | `boolean` | `true` | Insert `(MORE)` and `(CONT'D)` across page-split dialogue speeches. |
| `scene_continued` | `boolean` | `false` | Print `CONTINUED:` / `(CONTINUED)` across multi-page scenes. |
| `include_sections` | `boolean` | `false` | Print `# Section` headings in screenplay modes (always printed in prose/deck modes). |
| `include_synopses` | `boolean` | `false` | Print `= Synopsis` lines inline in working drafts. |
| `include_notes` | `boolean` | `false` | Print `[[inline notes]]` inside draft sheets. |
| `revision_color` | `string \| null` | `null` | `blue`, `pink`, `yellow`, `green`, `goldenrod`, `buff`, `salmon`, or `cherry`. |
| `revision_date` | `string \| null` | `null` | Optional date stamp printed in revised page headers. |
| `colored_pages` | `boolean` | `false` | Tint revised PDF sheet backgrounds with archival pastel stock RGB. |
| `changed_pages_only` | `boolean` | `false` | Filter output strictly to sheets containing `*` revisions. |
| `lock_pages` | `boolean` | `false` | Anchor page breaks against baseline draft, spilling insertions onto `1A`, `1B`... |
| `watermark` | `string \| null` | `null` | Diagonal translucent watermark text stamped across every PDF page. |
| `only_scenes` | `string[]` | `[]` | Restrict output to matching scene numbers or slugline substrings. |
| `only_character` | `string \| null` | `null` | Cherry-pick only scenes where this character speaks (Actor Sides). |
| `highlight_character` | `string \| null` | `null` | Draw translucent yellow highlighter bars behind this character's cues & lines. |
| `justify_prose` | `boolean` | `true` | Apply Knuth-Plass breaking + PDF `Tw` word-spacing justification in prose modes. |
| `hyphenate_prose` | `boolean` | `true` | Enable Liang-style English syllabic soft hyphenation in justified prose modes. |
| `custom_pages` | `CustomPdfPage[]` | `[]` | Front/back matter pages (`position: "before_script" \| "after_script"`). |

---

## WAL-Mode SQLite Schema (`.workspace/studio.db`)

`src/studio/store.rs` initializes `.workspace/studio.db` with `PRAGMA journal_mode = WAL`, `PRAGMA synchronous = NORMAL`, `PRAGMA foreign_keys = ON`, `PRAGMA busy_timeout = 5000`, and `PRAGMA user_version = 3` (automatically migrating `v1` and `v2` databases in place, including the `workspace_fts` SQLite FTS5 full-text search index and `fts_doc_map` rowid directory).

```mermaid
erDiagram
    users {
        TEXT username PK "COLLATE NOCASE"
        TEXT salt
        TEXT password_hash "RFC 9106 Argon2id PHC"
        TEXT role "admin | editor | viewer"
        TEXT created_at
    }
    sessions {
        TEXT token PK "sess_<uuid>"
        TEXT username "Indexed (COLLATE NOCASE)"
        TEXT role
        INTEGER created_unix
        INTEGER expires_unix "Indexed"
    }
    share_links {
        TEXT token PK
        TEXT script_id "Indexed"
        TEXT label
        TEXT created_by
        TEXT created_at
        INTEGER expires_unix
        TEXT passcode_hash "Optional Argon2id PHC"
    }
    script_meta {
        TEXT slug PK
        TEXT project "Indexed"
        TEXT episode_code
        TEXT meta_json "Shelf, Lookbook, Reviews, Themes, CustomPages"
        TEXT updated_at
        TEXT title "Cached listing title (v2)"
        INTEGER size_bytes "Cached manuscript bytes (v2)"
        INTEGER mtime_ns "Cached file mtime_ns (v2)"
    }
    snapshots {
        TEXT script_id PK
        TEXT id PK
        TEXT label
        TEXT revision_color
        TEXT created_at
        TEXT git_commit
        TEXT content
        INTEGER size_bytes
    }
    sprint_config {
        INTEGER id PK "Singleton (id = 1)"
        INTEGER daily_word_goal
        INTEGER daily_page_goal
    }
    sprint_entries {
        INTEGER seq PK
        TEXT id UK
        TEXT date "Indexed"
        TEXT script_id
        INTEGER duration_minutes
        INTEGER words_delta
        INTEGER total_words
        TEXT created_at
    }
    crdt_checkpoints {
        TEXT script_id PK
        INTEGER revision
        TEXT disk_sha256
        TEXT base_content
        TEXT crdt_json
        INTEGER unflushed "1 when mid-session auto-compacted"
        INTEGER updated_unix
    }
    crdt_op_log {
        INTEGER seq PK
        TEXT script_id "Indexed (script_id, seq)"
        INTEGER revision
        TEXT sender
        INTEGER op_count
        TEXT ops_json "Vec<CrdtOp> delta batch"
        INTEGER created_unix
    }

    users ||--o{ sessions : "authenticates"
    script_meta ||--o{ share_links : "shares"
    script_meta ||--o{ snapshots : "checkpoints"
    crdt_checkpoints ||--o{ crdt_op_log : "journals"
```
