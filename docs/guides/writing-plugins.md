# Writing Studio Plugins

**md2script** includes a zero-build browser JavaScript Plugin SDK (`./plugins/*.js`) that lets you add custom dramaturgy calculators, dialogue polishers, breakdown exporters, and table-read tools directly to the Studio toolbar.

---

## How Plugin Discovery Works

1. On startup, `md2script serve` scans `--plugins-dir` (default `./plugins/`) and seeds three built-in reference plugins if missing:
   - `save-the-cat-beats.js` — Proportional 15-beat structural pacing calculator.
   - `dialogue-isolator.js` — Back-to-back single-character dialogue voice reviewer with click-to-jump cards.
   - `table-read-tts.js` — Browser Web Speech API table-read aloud from the active cursor line.
2. The Studio frontend fetches `GET /api/plugins` and loads each `/plugins/<filename>.js` script, populating the **Plugins** top-bar popover dynamically whenever `window.Md2ScriptPlugins.register(...)` fires.

---

## Step-by-Step Tutorial: Writing a Scene Length & Monologue Auditor

Create `plugins/monologue-auditor.js`:

```javascript
window.Md2ScriptPlugins.register({
  id: "monologue-auditor",
  name: "Long Monologue & Dense Scene Finder",
  description: "Lists speeches over 45 words and scenes over 3 pages for pacing trims.",
  run(ctx) {
    const laid = ctx.laidOut;
    if (!laid) {
      ctx.toast("Wait for manuscript pagination to finish.");
      return;
    }

    // 1. Scan paginated runs for long unbroken character speeches
    const longSpeeches = [];
    for (const pg of laid.pages || []) {
      let speaker = null;
      let speechWords = 0;
      let startLine = 1;

      const flush = () => {
        if (speaker && speechWords >= 45) {
          longSpeeches.push({ speaker, words: speechWords, page: pg.page_number, line: startLine });
        }
        speechWords = 0;
      };

      for (const run of pg.runs || []) {
        const text = (run.spans || []).map((s) => s.text).join("").trim();
        if (run.role.includes("character")) {
          flush();
          speaker = text.split("(")[0].trim();
          startLine = run.source_line || 1;
        } else if (run.role.includes("dialogue")) {
          speechWords += text.split(/\s+/).filter(Boolean).length;
        } else if (!run.role.includes("parenthetical")) {
          flush();
          speaker = null;
        }
      }
      flush();
    }

    if (!longSpeeches.length) {
      ctx.toast("Crisp pacing — no speeches over 45 words found!");
      return;
    }

    // 2. Render interactive Studio cards using built-in theme CSS variables
    const rowsHtml = longSpeeches
      .map(
        (item) => `
        <div class="item-card" data-jump="${item.line}" style="cursor:pointer">
          <div class="item-card-top">
            <strong>${ctx.escapeHtml(item.speaker)}</strong>
            <span class="page-pill">${item.words} words · p.${item.page} · Ln ${item.line}</span>
          </div>
        </div>`
      )
      .join("");

    ctx.showModal(
      `Monologue Audit (${longSpeeches.length} speeches >= 45 words)`,
      `<div style="display:flex;flex-direction:column;gap:8px;max-height:55vh;overflow:auto">${rowsHtml}</div>`,
      (bodyEl) => {
        bodyEl.querySelectorAll("[data-jump]").forEach((card) => {
          card.addEventListener("click", () => {
            ctx.closeModal();
            ctx.jumpToLine(Number(card.dataset.jump));
          });
        });
      }
    );
  },
});
```

Reload the browser and click **Plugins -> Long Monologue & Dense Scene Finder**!

---

## Studio CSS Variables Available to Plugins

Reuse the Studio's theme variables inside `ctx.showModal(...)` so your plugin UI adapts automatically across all built-in and custom user themes:

| CSS Variable | Purpose |
| :--- | :--- |
| `var(--bg-app)`, `var(--bg-panel)`, `var(--bg-hover)` | Surface backgrounds |
| `var(--text-main)`, `var(--text-dim)` | Primary & muted foreground text |
| `var(--border)`, `var(--border-strong)` | Card & control borders |
| `var(--accent)`, `var(--emerald)`, `var(--rose)` | Highlight & badge colors |
| `var(--font-editor)`, `var(--font-script)` | UI monospace & screenplay Courier font stacks |

---

## Security Best Practices for Plugin Authors

!!! warning "Always Escape Manuscript Strings"
    Manuscript lines, character cues, and scene headings come from user-edited or imported files. Always wrap dynamic strings in **`ctx.escapeHtml(str)`** when building HTML strings for `ctx.showModal(...)`.
