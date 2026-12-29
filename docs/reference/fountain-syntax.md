# Fountain 1.1 & Markdown Syntax

**md2script** implements the complete **Fountain 1.1** plain-text screenplay specification alongside publishing and studio metadata extensions for Corkboard colors, subplot swimlanes, margin reviews, prose chapters, and embedded raster images.

---

## Title Page Metadata

A Title Page block sits at the very top of your file as `Key: Value` pairs (single-line or 4-space indented multi-line blocks), separated from the script body by one blank line:

```text
Title:
    _**THE GLASS HORIZON**_
    _Episode 101: "Dead Reckoning"_
Credit: Written by
Author: Nadia Chen
Source: Based on the novella by M. Vance
Draft date: Blue Revision — December 2026
Contact:
     Horizon Pictures
     Stage 4, Culver City
Copyright: (c) 2026 Horizon Pictures
```

!!! note "Visual Title Page Builder"
    You can also edit all Title Page keys visually — and attach custom Front/Back Matter PDF pages (Cast List, Act Title Cards, Glossary, Lookbook pages) — via **Command Palette (`Cmd/Ctrl+K`) -> Title Page & Custom Pages Builder**.

---

## Scene Headings (Sluglines)

Any line preceded by a blank line starting with `INT.`, `EXT.`, `EST.`, `INT./EXT.`, `INT/EXT`, or `I/E` (case-insensitive) is parsed as a Scene Heading.

- **Forced Scene Heading**: Prefix any line with a single leading period (`.SNIPER SCOPE`) when it does not begin with `INT.`/`EXT.`. (Three dots `...silence` remains normal Action.)
- **Explicit Scene Numbers**: Wrap custom numbers in `#...#` at the end of the heading:

```text
INT. LISTENING POST - NIGHT #12A#

.MONTAGE - HARBOR AT DAWN #13#
```

- **Omitted Scenes**: Placing `OMITTED` as a scene body or `/* OMITTED */` marks the scene omitted in production numbering and corkboard badges.

---

## Action & Centered Text

Regular paragraphs separated by blank lines become **Action** (or full-justified book paragraphs in `Novel` / `Manuscript` / `Treatment` modes).

- **Forced Action (`!`)**: Prefix a line with `!` to force uppercase text to remain Action instead of being interpreted as a Character cue:
  ```text
  !FADE IN ON THE RADAR SCREEN
  ```
- **Centered Text (`> ... <`)**: Wrap a line with `>` and `<` to center title cards, chyrons, or act headers on the page:
  ```text
  > THREE HOURS EARLIER <
  ```
- **Preserved Whitespace**: Explicit blank lines and leading indentation inside action blocks are preserved.

---

## Character Cues, Parentheticals & Dialogue

An uppercase line preceded by a blank line and followed immediately by a non-blank line becomes a **Character Cue**:

```text
NADIA (V.O.)
(into headset, hushed)
Telemetry dropped forty seconds ago.
  
Hold your bearing.
```

- **Character Extensions**: `(V.O.)`, `(O.S.)`, `(O.C.)`, `(CONT'D)`, `(PRE-LAP)`, or `(FILTERED)` on the cue line are parsed as extensions so `NADIA` and `NADIA (V.O.)` unify automatically in Cast Analytics, Actor Sides, and Global Character Rename.
- **Forced Character (`@`)**: Prefix mixed-case names with `@` (e.g., `@McCLANE` or `@de VRIES`).
- **Blank Line Inside Dialogue**: A line containing **two spaces** (`"  "`) continues a single speech block across a visual paragraph gap without ending dialogue mode.

---

## Dual Dialogue (`^`)

Append a caret `^` to the second character cue to set two speeches side-by-side in two columns on the PDF and preview sheet:

```text
NADIA
Cut the main breaker!

MARCUS ^
It's welded shut—I can't reach it!
```

---

## Transitions & Page Breaks

- **Standard Transitions**: Uppercase lines preceded and followed by blank lines ending in `TO:` (e.g., `CUT TO:`, `SMASH CUT TO:`, `DISSOLVE TO:`).
- **Forced Transition (`>`)**: Prefix any line with `>` (without a trailing `<`):
  ```text
  > FADE TO BLACK.
  ```
- **Explicit Page Break (`===`)**: Three or more equals signs on their own line force a hard page break.

---

## Sections, Synopses & Lyrics

| Syntax | Element | Behavior |
| :--- | :--- | :--- |
| `# Act I` .. `###### Beat` | **Section Heading** | Builds the hierarchical Outline Tree, Corkboard act groups, Timeline act bars, and PDF Bookmarks. Printed in prose/deck/markdown modes; non-printing structural markers in standard screenplay modes. |
| `= Elena discovers the cipher.` | **Synopsis** | Populates index card synopses on the Corkboard and Outline tooltips. |
| `~Row, row, row your boat` | **Lyric** | Typeset in italics at dialogue/lyric column margins for musicals and song cues. |

---

## Inline Emphasis & Escaping

Fountain inline styles nest cleanly and can be escaped with a backslash `\`:

- `*italic*` -> *italic*
- `**bold**` -> **bold**
- `***bold italic***` -> ***bold italic***
- `_underline_` -> <u>underline</u>
- `\*literal asterisks\*` -> `*literal asterisks*`

---

## Studio Metadata Notes, Tags, Reviews & Boneyard

Square-bracket notes `[[...]]` are stripped from printed dialogue/action while powering studio organization:

```text
INT. ARCHIVE VAULT - NIGHT
= Marcus decodes the glass cylinder.
[[color: blue]]
[[storyline: Mystery]]
[[review: Trim opening description by 4 lines before table read]]
[[Check prop dimensions with art department]]
```

- **`[[color: amber|blue|emerald|rose|violet|cyan|#hex]]`** — Colors the scene's Corkboard index card top border and Timeline segment.
- **`[[storyline: A-Plot]]`** — Assigns the scene to a filterable Corkboard plot tag and dedicated **Timeline Swimlane** (multiple storylines per scene are supported).
- **`[[review: ...]]`** — Surfaces inline review items directly inside the right-hand **Reviews** sidebar tab alongside anchored margin threads.
- **Boneyard (`/* ... */`)** — Multi-line omitted blocks completely ignored by pagination and PDF output.

---

## Embedded Raster Images (`PNG` / `JPEG`)

Embed storyboards, pitch-deck slides, comic panels, or novel illustrations using standard Markdown image syntax on its own line:

```markdown
![Storyboard Frame 12 — Airlock Breach](/api/assets/3f9a12bc-airlock.png)
```

- Upload images via the **Lookbook / Assets** uploader (stored under `.workspace/assets/`) or reference relative image files inside `--scripts-dir`.
- Our pure-Rust image decoder (`src/ttf_img.rs`) parses PNG (`RGB`, `RGBA`, `Gray`, `GrayAlpha` with separate `/SMask` soft-alpha channels) and baseline/progressive JPEG headers directly into ISO PDF 1.4 `/XObject /Image` streams — scaled proportionally to page margins with automatic page-break overflow protection.
