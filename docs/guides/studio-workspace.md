# Studio Workspace & Views

The **md2script** web application (`http://127.0.0.1:3000`) combines a distraction-free Fountain editor with visual outlining, live WGA/book pagination, deep script analytics, and real-time multi-writer collaboration.

---

## Workspace Layout Modes

Switch views instantaneously from the top navigation bar:

1. **Split View** — Synchronized plain-text Fountain editor on the left and live paginated paper preview on the right.
2. **Editor Only** — Full-width manuscript canvas with optional **Focus Mode** (dims inactive paragraphs) and **Typewriter Scrolling** (keeps the active cursor line vertically centered).
3. **Preview Only** — Full-screen paginated reading desk (`65%` to `125%` zoom).
4. **Overview (Bird's-Eye Page Grid)** — Simultaneous miniature SVG rendering of every sheet in your draft (`Compact`, `Medium`, `Large`) with toggles for *Slugs*, *Action*, *Dialogue*, and *Revisions (`*`)*, plus one-click **Character Arc Highlighting** across the entire script.
5. **Corkboard** — 2D drag-and-drop scene index cards grouped by `# Act` sections. Edit `=` synopses inline on any card, cycle card color tags, filter by storyline/color, add `+ Plot` subplot tags, or drag cards to reorder the underlying `.fountain` source lines AST-safely.
6. **Analytics** — Interactive production & dramaturgy dashboard with downloadable AD reports.
7. **Timeline Dock** — Toggleable bottom bar showing a proportional `1/8th`-page ruler (`25%`, `Midpoint`, `75%`), Act blocks, color-coded scene widths, and up to 5 parallel **Storyline Swimlanes**.

---

## Virtualized 60-FPS Page Preview

Feature screenplays (`120 pages`) and novels (`400+ pages`) stay fluid at 60 FPS:

- `web/app.js` computes exact scaled sheet heights upfront and mounts DOM nodes **only for pages intersecting the scroll viewport** (plus a 2-page overscan buffer).
- Clicking any rendered text run on a page jumps the editor cursor directly to its originating Fountain line.

---

## Writing & Craft Tools

### Command Palette & Instant `/Lookup`
- Press `Cmd+K` / `Ctrl+K` — or press `/` on an empty line — to open the Command Palette.
- Execute slash commands (`/pdf`, `/corkboard`, `/overview`, `/analytics`, `/names`, `/rename`, `/revisions`, `/sides`, `/sprints`, `/theme`, `/title`, `/share`) **or** type any word to query the embedded offline **Lexicon Engine**:
  - Concise part-of-speech definitions
  - High-impact screenwriting action-verb & adjective thesaurus clusters
  - Grapheme-to-Phoneme (G2P) **phonetic rhyme generator** for musicals, poetry, and punchy dialogue

### Context-Sensitive POS Grammar Highlighter
Select a Grammar Mode in the editor sub-toolbar to highlight parts of speech directly over your live manuscript while disambiguating English noun/verb homographs (*watch*, *light*, *cut*, *run*, *sound*) from surrounding determiners, modals, and prepositions:

- **Style Check** — Flags `-ly` adverbs and weak auxiliary/linking verbs (*seem*, *feel*, *was*, *start to*) so action lines stay active and cinematic.
- **Verbs & Adjectives** — Audits sensory vs. kinetic density.
- **All POS** — Color-codes nouns, verbs, adjectives, adverbs, and weak verbs simultaneously with live word counts.

### Screenplay-Scoped Find & Replace
Press `Cmd+F` (`Ctrl+F`) or `Cmd+H` (`Ctrl+H`) to search and replace restricted to a specific screenplay element role:

- `Everywhere`
- `Dialogue Only`
- `Action Only`
- `Scene Headings`
- `Characters`
- `Notes [[...]]`
- Optional **Case-Sensitive (`Aa`)** and **Regular Expression (`.*`)** toggles.

### 250,000+ Multicultural Character Name Database & Global Rename
- **Character Names (`Names` button)**: Search or randomize across 250,000+ combinatoric first + surname pairings spanning 16 cultural origins (*English, Spanish, French, German, Italian, Nordic, Slavic, Japanese, Chinese, Korean, Arabic, Hindi, West African, Greek, Irish, Hebrew*) and gender filters, inserting either inline or as a formatted dialogue cue.
- **AST-Safe Global Character Rename (`Rename` button)**: Renames a speaking character across every dialogue cue (preserving `(V.O.)` / `(CONT'D)` extensions) *and* word-bounded action mentions without corrupting substrings inside unrelated words or boneyard blocks.

---

## Sidebar Panels

| Tab | Purpose |
| :--- | :--- |
| **Structure** | Filterable `# Act` and `INT./EXT.` tree showing scene numbers, `1/8th` page lengths (`2 3/8`), speaking cast pills, note counts, and drag-and-drop scene reordering. |
| **Library** | Multi-project script browser (grouped by Project folder & `S01E01` episode code), 14 one-click starter templates, and interactive Fountain 1.1 snippet inserts. |
| **Lookbook** | Markdown **Series Bible & Visual Lookbook** saved per script/project with drag-and-drop PNG/JPEG asset upload (`/api/assets/{filename}`). |
| **Shelf** | Scratchpad for **Cut Scenes**, **Dialogue Snippets**, **Research Notes**, and checkable **Rewrite Todos** — insertable back at the cursor with one click and portable inside `.textbundle` archives. |
| **Reviews** | Real-time Writers' Room margin comment threads anchored to source line numbers alongside inline `[[review: ...]]` markers. |

---

## Keyboard Shortcuts

| Shortcut (macOS / Win & Linux) | Action |
| :--- | :--- |
| `Cmd+K` / `Ctrl+K` (or `/` on empty line) | Open Command Palette & live `/Lookup` word tool |
| `Cmd+S` / `Ctrl+S` | Save manuscript to workspace |
| `Cmd+E` / `Ctrl+E` | Export & download vector PDF |
| `Cmd+F` / `Ctrl+F` | Open screenplay-scoped Find bar |
| `Cmd+H` / `Ctrl+H` | Open screenplay-scoped Find & Replace bar |
| `Cmd+Z` / `Ctrl+Z` | Undo |
| `Cmd+Shift+Z` / `Ctrl+Y` | Redo |
| `Cmd+B` / `Ctrl+B` | Wrap selection in `**bold**` |
| `Cmd+I` / `Ctrl+I` | Wrap selection in `*italic*` |
| `Cmd+U` / `Ctrl+U` | Wrap selection in `_underline_` |
| `Tab` or `Enter` (in autocomplete) | Accept predicted character cue or scene location |
| `Escape` | Close active modal, popover, or autocomplete menu |
