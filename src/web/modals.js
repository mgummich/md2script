import { wasmLookupOffline } from "./wasm_client.js";

let _fetch = (...args) => window.fetch(...args);
export function setApiFetch(fn) {
  if (typeof fn === "function") _fetch = fn;
}

export function createPluginRegistry(getContext) {
  const plugins = new Map();
  window.Md2ScriptPlugins = {
    register(def) {
      if (def && def.id && typeof def.run === "function") {
        plugins.set(def.id, def);
        document.dispatchEvent(new CustomEvent("md2script:plugins-updated"));
      }
    },
    list() {
      return Array.from(plugins.values());
    },
    run(id) {
      const p = plugins.get(id);
      if (p) p.run(getContext());
    },
  };
  return window.Md2ScriptPlugins;
}

export function showModal(title, bodyHtml, onMount) {
  const backdrop = document.getElementById("modal-backdrop");
  const titleEl = document.getElementById("modal-title");
  const bodyEl = document.getElementById("modal-body");
  titleEl.textContent = title;
  bodyEl.innerHTML = bodyHtml;
  backdrop.classList.remove("hidden");
  if (onMount) onMount(bodyEl);
}

export function closeModal() {
  document.getElementById("modal-backdrop")?.classList.add("hidden");
}

/* 1. TRELBY 250,000+ CHARACTER NAME DATABASE */
export async function openNameDatabaseModal(onInsertName) {
  let seed = 1;
  const initialRes = await _fetch("/api/names?limit=48&seed=1");
  const initial = await initialRes.json();

  const originsOpts = ["All Origins", ...(initial.origins || [])]
    .map((o) => `<option value="${esc(o === "All Origins" ? "all" : o)}">${esc(o)}</option>`)
    .join("");

  showModal(
    `Character Name Database (${(initial.total_database_combinations || 250000).toLocaleString()}+ combinations)`,
    `
    <div class="modal-stack">
      <div class="modal-filter-row">
        <input id="ndb-q" class="input-compact" placeholder="Search name or surname..." />
        <select id="ndb-origin" class="zoom-select">${originsOpts}</select>
        <select id="ndb-gender" class="zoom-select">
          <option value="all">All Genders</option>
          <option value="F">Female</option>
          <option value="M">Male</option>
          <option value="N">Unisex</option>
        </select>
        <button id="ndb-shuffle" class="chip-btn">Shuffle ↻</button>
      </div>
      <div id="ndb-grid" class="ndb-grid"></div>
    </div>
    `,
    (body) => {
      const qEl = body.querySelector("#ndb-q");
      const oEl = body.querySelector("#ndb-origin");
      const gEl = body.querySelector("#ndb-gender");
      const grid = body.querySelector("#ndb-grid");

      const renderRows = (items) => {
        grid.innerHTML = items
          .map(
            (it) => `
          <div class="ndb-card">
            <div>
              <div class="ndb-name">${esc(it.full_name)}</div>
              <div class="ndb-meta">${esc(it.origin)} · ${esc(it.gender)}</div>
            </div>
            <div class="inline-btns">
              <button class="chip-btn" data-cue="${esc(it.first_name.toUpperCase())}">Cue</button>
              <button class="chip-btn" data-full="${esc(it.full_name.toUpperCase())}">Full</button>
            </div>
          </div>`
          )
          .join("");

        grid.querySelectorAll("[data-cue]").forEach((b) =>
          b.addEventListener("click", () => {
            onInsertName(b.dataset.cue, true);
            closeModal();
          })
        );
        grid.querySelectorAll("[data-full]").forEach((b) =>
          b.addEventListener("click", () => {
            onInsertName(b.dataset.full, false);
            closeModal();
          })
        );
      };

      const reload = async () => {
        const params = new URLSearchParams({
          q: qEl.value.trim(),
          origin: oEl.value,
          gender: gEl.value,
          limit: "48",
          seed: String(seed),
        });
        const r = await _fetch(`/api/names?${params}`);
        const d = await r.json();
        renderRows(d.results || []);
      };

      renderRows(initial.results || []);
      qEl.addEventListener("input", reload);
      oEl.addEventListener("change", reload);
      gEl.addEventListener("change", reload);
      body.querySelector("#ndb-shuffle").addEventListener("click", () => {
        seed += 1;
        reload();
      });
      qEl.focus();
    }
  );
}

/* 2. HIGHLAND PRO BUILT-IN OFFLINE /LOOKUP (DEFINITIONS, SYNONYMS, ANTONYMS & RHYMES) */
export function openLookupModal(initialWord, onInsertWord) {
  showModal(
    "/Lookup — Offline Dictionary, Action Thesaurus & Rhyme Finder",
    `
    <div class="modal-stack">
      <input id="lkp-input" class="input-compact" placeholder="Type a word (e.g. walk, look, night, angry, shine, cold)..." value="${esc(initialWord || "")}" />
      <div id="lkp-results" class="modal-stack"></div>
    </div>
    `,
    (body) => {
      const inp = body.querySelector("#lkp-input");
      const out = body.querySelector("#lkp-results");

      const queryNow = async () => {
        const q = inp.value.trim();
        if (!q) {
          out.innerHTML = `<div class="outline-empty">Enter any English word to inspect definitions, stronger action verbs, synonyms, antonyms, and rhymes offline.</div>`;
          return;
        }
        let d = await wasmLookupOffline(q);
        if (!d) {
          try {
            const res = await _fetch(`/api/lookup?q=${encodeURIComponent(q)}`);
            if (res.ok) d = await res.json();
          } catch (_) {}
        }
        if (!d) return;
        out.innerHTML = renderLookupResultHtml(d);
        out.querySelectorAll("[data-ins-word]").forEach((btn) => {
          btn.addEventListener("click", () => {
            onInsertWord(btn.dataset.insWord);
            closeModal();
          });
        });
      };

      inp.addEventListener("input", queryNow);
      queryNow();
      inp.focus();
      inp.select();
    }
  );
}

function renderLookupResultHtml(d) {
  const pillList = (arr) =>
    arr?.length
      ? `<div class="scene-cast-pills" style="gap:6px">` +
        arr
          .map(
            (w) =>
              `<button class="chip-btn" data-ins-word="${esc(w)}" title="Click to insert '${esc(w)}'">${esc(w)}</button>`
          )
          .join("") +
        `</div>`
      : `<span class="item-card-desc">None found</span>`;

  return `
    <div class="ratio-box">
      <div class="item-card-top">
        <span class="item-card-title" style="font-size:15px">${esc(d.query)}</span>
        <span class="item-card-cat">${esc(d.part_of_speech)}</span>
      </div>
      <div class="item-card-desc">${esc(d.definition || "No exact dictionary definition in core lexicon — see rhymes & completions below.")}</div>
    </div>
    <div><div class="subhead" style="margin-bottom:5px">Synonyms &amp; Stronger Choices (click to insert)</div>${pillList(d.synonyms)}</div>
    ${d.antonyms?.length ? `<div><div class="subhead" style="margin-bottom:5px">Antonyms</div>${pillList(d.antonyms)}</div>` : ""}
    <div><div class="subhead" style="margin-bottom:5px">Rhymes (${d.rhymes?.length || 0})</div>${pillList(d.rhymes)}</div>
    ${d.completions?.length ? `<div><div class="subhead" style="margin-bottom:5px">Prefix Completions</div>${pillList(d.completions)}</div>` : ""}
  `;
}

/* 3. HIGHLAND PRO VISUAL TITLE PAGE BUILDER & CUSTOM PDF PAGES */
export function openTitlePageBuilderModal(ctx) {
  const existing = parseTitleBlockFromFountain(ctx.content);
  let customPages = JSON.parse(JSON.stringify(ctx.customPages || []));

  showModal(
    "Title Page Builder & Custom PDF Pages",
    `
    <div class="modal-stack">
      <div class="subhead">Industry Title Page Metadata</div>
      <div class="tp-form-grid">
        <label class="popover-row"><span>Title</span><input id="tp-title" class="input-compact" style="width:210px" value="${esc(existing.title)}" /></label>
        <label class="popover-row"><span>Subtitle / Episode</span><input id="tp-sub" class="input-compact" style="width:210px" value="${esc(existing.subtitle)}" /></label>
        <label class="popover-row">
          <span>Credit</span>
          <select id="tp-credit" class="zoom-select" style="width:210px">
            ${["Written by", "Created by", "Screenplay by", "Teleplay by", "Story by", "A Novel by"]
              .map((c) => `<option value="${c}" ${existing.credit === c ? "selected" : ""}>${c}</option>`)
              .join("")}
          </select>
        </label>
        <label class="popover-row"><span>Author(s)</span><input id="tp-author" class="input-compact" style="width:210px" value="${esc(existing.author)}" /></label>
        <label class="popover-row"><span>Source / Based on</span><input id="tp-source" class="input-compact" style="width:210px" value="${esc(existing.source)}" /></label>
        <label class="popover-row"><span>Draft Date</span><input id="tp-date" class="input-compact" style="width:210px" value="${esc(existing.draft_date)}" /></label>
      </div>
      <label class="popover-row">
        <span>Contact / Rep Info</span>
        <textarea id="tp-contact" class="input-compact" rows="2" style="width:72%">${esc(existing.contact)}</textarea>
      </label>
      <div class="inline-btns">
        <label class="popover-check"><input type="checkbox" id="tp-bold" ${existing.bold ? "checked" : ""}/><span>Bold Title</span></label>
        <label class="popover-check"><input type="checkbox" id="tp-under" ${existing.underline ? "checked" : ""}/><span>Underline Title</span></label>
      </div>

      <hr class="popover-hr" />
      <div class="item-card-top">
        <span class="subhead">Custom Front &amp; Back Matter PDF Pages (${customPages.length})</span>
        <div class="inline-btns">
          <button class="chip-btn" id="cp-add-blank">+ Preface Page</button>
          <button class="chip-btn" id="cp-add-cast">+ Cast List Page</button>
          <button class="chip-btn" id="cp-add-lookbook">+ Lookbook Page</button>
        </div>
      </div>
      <div id="cp-list" class="card-list" style="max-height:190px;overflow:auto"></div>

      <div style="display:flex;justify-content:flex-end;gap:8px;margin-top:4px">
        <button class="btn btn-subtle" id="tp-cancel">Cancel</button>
        <button class="btn btn-primary" id="tp-save">Apply Title &amp; Custom Pages</button>
      </div>
    </div>
    `,
    (body) => {
      const listEl = body.querySelector("#cp-list");

      const drawCustomPages = () => {
        if (!customPages.length) {
          listEl.innerHTML = `<div class="item-card-desc">No extra custom pages attached. Add a Preface, Cast List, or Lookbook page above to print inside your PDF.</div>`;
          return;
        }
        listEl.innerHTML = customPages
          .map(
            (cp, idx) => `
          <div class="ratio-box">
            <div class="modal-filter-row">
              <input class="input-compact cp-title" data-idx="${idx}" value="${esc(cp.title)}" placeholder="Page Heading" />
              <select class="zoom-select cp-pos" data-idx="${idx}">
                <option value="before_script" ${cp.position === "before_script" ? "selected" : ""}>Front Matter (after Title)</option>
                <option value="after_script" ${cp.position !== "before_script" ? "selected" : ""}>Back Matter (end of PDF)</option>
              </select>
              <button class="del-script-btn cp-del" data-idx="${idx}">✕</button>
            </div>
            <textarea class="input-compact cp-body" data-idx="${idx}" rows="3">${esc(cp.content)}</textarea>
          </div>`
          )
          .join("");

        listEl.querySelectorAll(".cp-title").forEach((el) =>
          el.addEventListener("input", () => (customPages[Number(el.dataset.idx)].title = el.value))
        );
        listEl.querySelectorAll(".cp-pos").forEach((el) =>
          el.addEventListener("change", () => (customPages[Number(el.dataset.idx)].position = el.value))
        );
        listEl.querySelectorAll(".cp-body").forEach((el) =>
          el.addEventListener("input", () => (customPages[Number(el.dataset.idx)].content = el.value))
        );
        listEl.querySelectorAll(".cp-del").forEach((el) =>
          el.addEventListener("click", () => {
            customPages.splice(Number(el.dataset.idx), 1);
            drawCustomPages();
          })
        );
      };

      drawCustomPages();

      body.querySelector("#cp-add-blank").addEventListener("click", () => {
        customPages.push({
          id: `cp-${Date.now()}`,
          title: "Preface",
          position: "before_script",
          content: "Write an epigraph, director's statement, or setting note here.",
        });
        drawCustomPages();
      });

      body.querySelector("#cp-add-cast").addEventListener("click", () => {
        const castLines = (ctx.characters || [])
          .map((c) => `**${c.name}** — ${c.scenes} scene(s), ${c.cues} dialogue cue(s)`)
          .join("\n\n");
        customPages.push({
          id: `cp-${Date.now()}`,
          title: "Cast of Characters",
          position: "before_script",
          content: castLines || "**PROTAGONIST** — Lead role.",
        });
        drawCustomPages();
      });

      body.querySelector("#cp-add-lookbook").addEventListener("click", () => {
        const keepMd = (ctx.lookbookMd || "").trim();
        customPages.push({
          id: `cp-${Date.now()}`,
          title: "Series Bible & Lookbook",
          position: "after_script",
          content: keepMd || "Visual tone and worldbuilding notes.",
        });
        drawCustomPages();
      });

      body.querySelector("#tp-cancel").addEventListener("click", closeModal);
      body.querySelector("#tp-save").addEventListener("click", () => {
        let titleVal = body.querySelector("#tp-title").value.trim() || "UNTITLED";
        const bold = body.querySelector("#tp-bold").checked;
        const under = body.querySelector("#tp-under").checked;
        if (bold) titleVal = `**${titleVal}**`;
        if (under) titleVal = `_${titleVal}_`;

        const sub = body.querySelector("#tp-sub").value.trim();
        const credit = body.querySelector("#tp-credit").value;
        const author = body.querySelector("#tp-author").value.trim();
        const source = body.querySelector("#tp-source").value.trim();
        const date = body.querySelector("#tp-date").value.trim();
        const contact = body.querySelector("#tp-contact").value.trim();

        let header = `Title:\n    ${titleVal}\n`;
        if (sub) header += `    ${sub}\n`;
        if (credit) header += `Credit: ${credit}\n`;
        if (author) header += `Author: ${author}\n`;
        if (source) header += `Source: ${source}\n`;
        if (date) header += `Draft date: ${date}\n`;
        if (contact) {
          header += `Contact:\n`;
          for (const ln of contact.split("\n")) {
            if (ln.trim()) header += `    ${ln.trim()}\n`;
          }
        }
        header += `\n`;

        const updatedFountain = header + existing.bodyWithoutTitle.replace(/^\n+/, "");
        ctx.onApply(updatedFountain, customPages);
        closeModal();
      });
    }
  );
}

function parseTitleBlockFromFountain(src) {
  const lines = src.replace(/\r\n/g, "\n").split("\n");
  let i = 0;
  while (i < lines.length && lines[i].trim() === "") i++;
  const res = {
    title: "UNTITLED",
    subtitle: "",
    credit: "Written by",
    author: "",
    source: "",
    draft_date: "",
    contact: "",
    bold: true,
    underline: true,
    bodyWithoutTitle: src,
  };
  if (i >= lines.length || !/^[A-Za-z][A-Za-z0-9 _-]{0,25}:/.test(lines[i]) || /^FADE IN:/i.test(lines[i].trim())) {
    return res;
  }

  const kv = {};
  let curKey = null;
  while (i < lines.length && lines[i].trim() !== "") {
    const raw = lines[i];
    if ((raw.startsWith("   ") || raw.startsWith("\t")) && curKey) {
      kv[curKey].push(raw.trim());
    } else {
      const c = raw.indexOf(":");
      if (c > 0) {
        curKey = raw.slice(0, c).trim().toLowerCase();
        kv[curKey] = kv[curKey] || [];
        const rest = raw.slice(c + 1).trim();
        if (rest) kv[curKey].push(rest);
      } else {
        break;
      }
    }
    i++;
  }

  res.bodyWithoutTitle = lines.slice(i + 1).join("\n");
  if (kv.title?.length) {
    const rawT = kv.title[0];
    res.bold = rawT.includes("**");
    res.underline = rawT.includes("_");
    res.title = rawT.replace(/[*_]/g, "");
    res.subtitle = kv.title.slice(1).join(" ").replace(/[*_]/g, "");
  }
  if (kv.credit?.length) res.credit = kv.credit.join(" ");
  if (kv.author?.length || kv.authors?.length) res.author = (kv.author || kv.authors).join(", ");
  if (kv.source?.length) res.source = kv.source.join(" ");
  if (kv["draft date"]?.length) res.draft_date = kv["draft date"].join(" ");
  if (kv.contact?.length) res.contact = kv.contact.join("\n");
  return res;
}

/* 4. HIGHLAND PRO CUSTOM THEME BUILDER */
export function openThemeBuilderModal(ctx) {
  const cs = getComputedStyle(document.documentElement);
  const readVar = (v, fb) => cs.getPropertyValue(v).trim() || fb;

  const vars = [
    ["--bg-app", "Editor Background", readVar("--bg-app", "#0f1115")],
    ["--bg-surface", "Sidebar & Chrome", readVar("--bg-surface", "#161920")],
    ["--bg-elevated", "Cards & Controls", readVar("--bg-elevated", "#1e222c")],
    ["--text-main", "Primary Text", readVar("--text-main", "#e8ecf4")],
    ["--accent", "Accent & Cues", readVar("--accent", "#e5a93c")],
    ["--cyan", "Scene Headings", readVar("--cyan", "#5cc8ff")],
    ["--paper-bg", "Preview Paper Sheet", readVar("--paper-bg", "#fcfbf7")],
    ["--paper-ink", "Preview Paper Ink", readVar("--paper-ink", "#141413")],
  ];

  const savedThemes = ctx.customThemes || [];

  showModal(
    "Custom Theme Builder & Sharing",
    `
    <div class="modal-stack">
      <div class="modal-filter-row">
        <input id="th-name" class="input-compact" placeholder="Theme Name (e.g. Midnight Amber)" value="My Studio Theme" />
        <button id="th-save" class="btn btn-primary">Save Theme</button>
        <button id="th-export" class="chip-btn">Export .json</button>
        <label class="chip-btn file-label">Import .json<input type="file" id="th-import" accept=".json" hidden /></label>
      </div>

      <div class="tp-form-grid">
        ${vars
          .map(
            ([v, label, val]) => `
          <label class="popover-row">
            <span>${esc(label)}</span>
            <input type="color" data-css-var="${v}" value="${toHex6(val)}" />
          </label>`
          )
          .join("")}
      </div>

      ${
        savedThemes.length
          ? `<div class="subhead">Saved Custom Themes</div>
             <div class="scene-cast-pills" id="th-saved-list">
               ${savedThemes.map((t, i) => `<button class="chip-btn" data-apply-th="${i}">${esc(t.name)}</button>`).join("")}
             </div>`
          : ""
      }

      <div style="display:flex;justify-content:space-between">
        <button id="th-reset" class="btn btn-subtle">Reset Preset Theme</button>
        <button id="th-done" class="btn btn-secondary">Done</button>
      </div>
    </div>
    `,
    (body) => {
      const collectPalette = () => {
        const colors = {};
        body.querySelectorAll("[data-css-var]").forEach((inp) => {
          colors[inp.dataset.cssVar] = inp.value;
        });
        return {
          name: body.querySelector("#th-name").value.trim() || "Custom Theme",
          colors,
        };
      };

      body.querySelectorAll("[data-css-var]").forEach((inp) => {
        inp.addEventListener("input", () => {
          document.documentElement.style.setProperty(inp.dataset.cssVar, inp.value);
        });
      });

      body.querySelectorAll("[data-apply-th]").forEach((btn) => {
        btn.addEventListener("click", () => {
          const th = savedThemes[Number(btn.dataset.applyTh)];
          if (th) {
            ctx.applyCustomTheme(th);
            closeModal();
          }
        });
      });

      body.querySelector("#th-save").addEventListener("click", () => {
        const th = collectPalette();
        ctx.onSaveCustomTheme(th);
        closeModal();
      });

      body.querySelector("#th-export").addEventListener("click", () => {
        const th = collectPalette();
        const blob = new Blob([JSON.stringify(th, null, 2)], { type: "application/json" });
        const a = document.createElement("a");
        a.href = URL.createObjectURL(blob);
        a.download = `${th.name.toLowerCase().replace(/[^a-z0-9]+/g, "-")}.theme.json`;
        a.click();
      });

      body.querySelector("#th-import").addEventListener("change", async (e) => {
        const f = e.target.files?.[0];
        if (!f) return;
        try {
          const th = JSON.parse(await f.text());
          if (th && th.colors) {
            ctx.onSaveCustomTheme(th);
            closeModal();
          }
        } catch (_) {}
      });

      body.querySelector("#th-reset").addEventListener("click", () => {
        ctx.clearCustomThemeVars();
        closeModal();
      });
      body.querySelector("#th-done").addEventListener("click", closeModal);
    }
  );
}

function toHex6(val) {
  if (/^#[0-9a-fA-F]{6}$/.test(val)) return val;
  return "#161920";
}

/* 5. AST-SAFE GLOBAL CHARACTER RENAME */
export function openRenameCharacterModal(characters, currentContent, onRenamed) {
  const charOpts = (characters || [])
    .map((c) => `<option value="${esc(c.name)}">${esc(c.name)} (${c.cues} cues)</option>`)
    .join("");

  showModal(
    "Global Character Rename (AST-Safe Refactor)",
    `
    <div class="modal-stack">
      <label class="popover-row">
        <span>Existing Character</span>
        ${charOpts ? `<select id="ren-old-sel" class="zoom-select">${charOpts}</select>` : `<input id="ren-old-inp" class="input-compact" placeholder="OLD NAME" />`}
      </label>
      <label class="popover-row">
        <span>New Character Name</span>
        <input id="ren-new" class="input-compact" style="width:220px" placeholder="e.g. CLARA or McCLANE" />
      </label>
      <p class="item-card-desc">Updates all character dialogue cues, extensions, dual-dialogue pairs, and whole-word prose mentions.</p>
      <div style="display:flex;justify-content:flex-end;gap:8px">
        <button class="btn btn-subtle" id="ren-cancel">Cancel</button>
        <button class="btn btn-primary" id="ren-apply">Rename Everywhere</button>
      </div>
    </div>
    `,
    (body) => {
      body.querySelector("#ren-cancel").addEventListener("click", closeModal);
      body.querySelector("#ren-apply").addEventListener("click", async () => {
        const oldName =
          body.querySelector("#ren-old-sel")?.value ||
          body.querySelector("#ren-old-inp")?.value ||
          "";
        const newName = body.querySelector("#ren-new").value.trim();
        if (!oldName || !newName) return;

        const res = await _fetch("/api/refactor/rename-character", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ content: currentContent, old_name: oldName, new_name: newName }),
        });
        const data = await res.json();
        closeModal();
        onRenamed(data.content, data.replacements, oldName, newName);
      });
      body.querySelector("#ren-new").focus();
    }
  );
}

/* 6. PRODUCTION REVISIONS, GIT SNAPSHOTS, LIVE COMPARE & BATCH WATERMARKING */
export async function openProductionModal(ctx) {
  const res = await _fetch(`/api/scripts/${encodeURIComponent(ctx.scriptId)}/snapshots`);
  const snapshots = res.ok ? await res.json() : [];

  const renderSnapRows = (snaps) =>
    snaps.length
      ? snaps
          .map(
            (s) => `
        <div class="item-card">
          <div class="item-card-top">
            <span class="item-card-title">${esc(s.label)} ${s.revision_color ? `<span class="item-card-cat">${esc(s.revision_color.toUpperCase())}</span>` : ""}</span>
            <span class="page-pill">${s.git_commit ? `git:${esc(s.git_commit)}` : ""} · ${new Date(s.created_at).toLocaleString()}</span>
          </div>
          <div class="inline-btns" style="margin-top:4px">
            <button class="chip-btn" data-compare="${esc(s.id)}">${ctx.compareSnapshotId === s.id ? "✓ Comparing (*)" : "Compare (* stars)"}</button>
            <button class="chip-btn" data-diff="${esc(s.id)}">Side-by-Side Diff</button>
            <button class="chip-btn" data-restore="${esc(s.id)}">Restore Draft</button>
          </div>
        </div>`
          )
          .join("")
      : `<div class="outline-empty" style="padding:12px">No checkpoints yet. Commit a draft checkpoint above to track revision <code>*</code> stars!</div>`;

  showModal(
    "Production Revisions, Git Checkpoints & Batch Watermarks",
    `
    <div class="modal-stack">
      <div class="ratio-box">
        <div class="subhead">Create Git-Backed Draft Checkpoint</div>
        <div class="modal-filter-row">
          <input id="snap-label" class="input-compact" placeholder="e.g. Table Read Draft / Blue Rev" value="Table Read Draft" />
          <select id="snap-color" class="zoom-select">
            <option value="">White (First Draft)</option>
            <option value="blue">Blue Rev</option>
            <option value="pink">Pink Rev</option>
            <option value="yellow">Yellow Rev</option>
            <option value="green">Green Rev</option>
            <option value="goldenrod">Goldenrod Rev</option>
            <option value="buff">Buff Rev</option>
            <option value="salmon">Salmon Rev</option>
            <option value="cherry">Cherry Rev</option>
          </select>
          <button id="snap-create" class="btn btn-primary">Commit Snapshot</button>
        </div>
      </div>

      <div style="display:flex;justify-content:space-between;align-items:center">
        <span class="subhead">Saved Snapshots &amp; Live Revision Compare</span>
        ${ctx.compareSnapshotId ? `<button id="snap-clear-cmp" class="chip-btn">Clear Live Compare</button>` : ""}
      </div>
      <div id="snap-list" class="card-list" style="max-height:200px;overflow:auto">${renderSnapRows(snapshots)}</div>

      <div class="ratio-box">
        <div class="subhead">Batch Cast/Crew Watermarked PDF ZIP</div>
        <textarea id="batch-recipients" class="input-compact" rows="3" placeholder="Enter one recipient per line (e.g. Clara Moreau&#10;Director Copy)"></textarea>
        <div style="display:flex;justify-content:flex-end">
          <button id="batch-export-btn" class="btn btn-secondary">Download Watermarked ZIP</button>
        </div>
      </div>
    </div>
    `,
    (body) => {
      body.querySelectorAll("[data-compare]").forEach((btn) =>
        btn.addEventListener("click", () => {
          ctx.onSetCompareSnapshot(btn.dataset.compare);
          closeModal();
        })
      );
      body.querySelectorAll("[data-diff]").forEach((btn) =>
        btn.addEventListener("click", async () => {
          const r = await _fetch(`/api/scripts/${encodeURIComponent(ctx.scriptId)}/snapshots/${encodeURIComponent(btn.dataset.diff)}`);
          if (r.ok) {
            const snap = await r.json();
            openVisualDiffModal(snap.label, snap.content, ctx.content, ctx.onJumpToLine);
          }
        })
      );
      body.querySelectorAll("[data-restore]").forEach((btn) =>
        btn.addEventListener("click", async () => {
          const r = await _fetch(`/api/scripts/${encodeURIComponent(ctx.scriptId)}/snapshots/${encodeURIComponent(btn.dataset.restore)}`);
          if (r.ok) {
            const snap = await r.json();
            ctx.onRestoreContent(snap.content, snap.label);
            closeModal();
          }
        })
      );

      body.querySelector("#snap-clear-cmp")?.addEventListener("click", () => {
        ctx.onSetCompareSnapshot(null);
        closeModal();
      });

      body.querySelector("#snap-create").addEventListener("click", async () => {
        const label = body.querySelector("#snap-label").value.trim() || "Checkpoint";
        const revision_color = body.querySelector("#snap-color").value || null;
        const r = await _fetch(`/api/scripts/${encodeURIComponent(ctx.scriptId)}/snapshots`, {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ label, revision_color, content: ctx.content }),
        });
        if (r.ok) {
          const created = await r.json();
          ctx.onSetCompareSnapshot(created.id, revision_color);
          closeModal();
        }
      });

      body.querySelector("#batch-export-btn").addEventListener("click", async () => {
        const recipients = body
          .querySelector("#batch-recipients")
          .value.split("\n")
          .map((s) => s.trim())
          .filter(Boolean);
        if (!recipients.length) return;
        await ctx.onExportBatchWatermarks(recipients);
        closeModal();
      });
    }
  );
}

/* 7. ACTOR SIDES & CHERRY-PICK MODAL */
export function openSidesModal(characters, currentOpts, onApplySides) {
  const charOpts = [`<option value="">All Characters</option>`]
    .concat(
      (characters || []).map(
        (c) => `<option value="${esc(c.name)}">${esc(c.name)} (${c.cues} cues)</option>`
      )
    )
    .join("");

  showModal(
    "Actor Sides & Cherry-Pick Scene Exporter",
    `
    <div class="modal-stack">
      <label class="popover-row">
        <span>Highlight Actor Dialogue (Yellow Marker)</span>
        <select id="sides-hl" class="zoom-select">${charOpts}</select>
      </label>
      <label class="popover-row">
        <span>Filter to Scenes With Character</span>
        <select id="sides-only-char" class="zoom-select">${charOpts}</select>
      </label>
      <label class="popover-row">
        <span>Cherry-Pick Scene #s (comma-separated)</span>
        <input id="sides-scenes" class="input-compact" style="width:185px" placeholder="e.g. 1, 3, 12A" value="${esc((currentOpts.only_scenes || []).join(", "))}" />
      </label>
      <div style="display:flex;justify-content:space-between;margin-top:6px">
        <button id="sides-reset" class="btn btn-subtle">Reset Full Script</button>
        <div class="inline-btns">
          <button id="sides-preview" class="btn btn-secondary">Apply to Live Preview</button>
          <button id="sides-pdf" class="btn btn-primary">Download Sides PDF</button>
        </div>
      </div>
    </div>
    `,
    (body) => {
      const hlSel = body.querySelector("#sides-hl");
      const ocSel = body.querySelector("#sides-only-char");
      hlSel.value = currentOpts.highlight_character || "";
      ocSel.value = currentOpts.only_character || "";

      const readVals = () => ({
        highlight_character: hlSel.value || null,
        only_character: ocSel.value || null,
        only_scenes: body
          .querySelector("#sides-scenes")
          .value.split(",")
          .map((s) => s.trim())
          .filter(Boolean),
      });

      body.querySelector("#sides-reset").addEventListener("click", () => {
        onApplySides({ highlight_character: null, only_character: null, only_scenes: [] }, false);
        closeModal();
      });
      body.querySelector("#sides-preview").addEventListener("click", () => {
        onApplySides(readVals(), false);
        closeModal();
      });
      body.querySelector("#sides-pdf").addEventListener("click", () => {
        onApplySides(readVals(), true);
        closeModal();
      });
    }
  );
}

/* 8. WRITING SPRINTS & DAILY GOAL CHECK-INS */
export async function openSprintsModal(ctx) {
  const res = await _fetch("/api/sprints");
  const tracker = res.ok
    ? await res.json()
    : { daily_word_goal: 1000, daily_page_goal: 5, sessions: [] };

  const today = new Date().toISOString().slice(0, 10);
  const todayWords = (tracker.sessions || [])
    .filter((s) => s.date === today && s.words_delta > 0)
    .reduce((sum, s) => sum + s.words_delta, 0);
  const pct = Math.min(100, Math.round((todayWords / Math.max(1, tracker.daily_word_goal)) * 100));

  const recentHtml = (tracker.sessions || [])
    .slice(-8)
    .reverse()
    .map(
      (s) => `
      <div class="cast-row">
        <span><strong>${esc(s.script_id)}</strong> · ${s.duration_minutes}m</span>
        <span class="page-pill">${s.words_delta >= 0 ? "+" : ""}${s.words_delta}w · ${esc(s.date)}</span>
      </div>`
    )
    .join("");

  showModal(
    "Writing Sprints & Daily Goal Check-ins",
    `
    <div class="modal-stack">
      <div class="ratio-box">
        <div class="ratio-labels">
          <span>Today's Sprint Progress: <strong>${todayWords}</strong> / ${tracker.daily_word_goal} words</span>
          <span>${pct}%</span>
        </div>
        <div class="ratio-bar"><div class="ratio-fill-b" style="width:${pct}%"></div></div>
      </div>

      <div class="modal-filter-row">
        <button class="btn btn-primary" data-sprint-min="15">Start 15m Sprint</button>
        <button class="btn btn-primary" data-sprint-min="25">Start 25m Pomodoro</button>
        <button class="btn btn-secondary" data-sprint-min="45">Start 45m Deep Dive</button>
        ${ctx.sprintActive ? `<button class="btn btn-subtle" id="sprint-stop">Finish Now</button>` : ""}
      </div>

      <div class="modal-filter-row">
        <label class="popover-row" style="gap:8px">
          <span>Daily Word Goal</span>
          <input id="goal-words" type="number" class="input-compact" style="width:100px" value="${tracker.daily_word_goal}" />
        </label>
        <button id="goal-save" class="chip-btn">Save Goal</button>
      </div>

      <div class="subhead">Recent Check-ins</div>
      <div class="card-list" style="max-height:190px;overflow:auto">${recentHtml || `<div class="outline-empty">Complete a sprint to log your writing streak.</div>`}</div>
    </div>
    `,
    (body) => {
      body.querySelectorAll("[data-sprint-min]").forEach((btn) =>
        btn.addEventListener("click", () => {
          ctx.onStartSprint(Number(btn.dataset.sprintMin));
          closeModal();
        })
      );
      body.querySelector("#sprint-stop")?.addEventListener("click", () => {
        ctx.onStopSprint();
        closeModal();
      });
      body.querySelector("#goal-save").addEventListener("click", async () => {
        const wg = Number(body.querySelector("#goal-words").value) || 1000;
        await _fetch("/api/sprints", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({
            script_id: ctx.scriptId,
            duration_minutes: 0,
            words_delta: 0,
            total_words: ctx.currentWords,
            daily_word_goal: wg,
          }),
        });
        ctx.toast(`Daily goal updated to ${wg} words`);
      });
    }
  );
}

/* 9. INLINE /LOOKUP + COMMAND PALETTE (type any word to trigger live offline dictionary/synonyms/rhymes!) */
export function openCommandPalette(actions) {
  const cmds = [
    { id: "search", label: "/search — Workspace-Wide Full-Text Search Across Scripts & Bibles (Cmd/Ctrl+Shift+F)", run: actions.openWorkspaceSearch },
    { id: "lookup", label: "/lookup — Offline Dictionary, Action Synonyms & Rhyme Finder", run: () => actions.openLookup("") },
    { id: "find", label: "/find — Screenplay-Scoped Find & Replace (Dialogue, Action, Slugs)", run: actions.openFindBar },
    { id: "share", label: "/share — Read-Only Table Read Share Links & Multi-User Accounts", run: actions.openUsersAndShares },
    { id: "title", label: "/title — Visual Title Page Builder & Custom PDF Pages", run: actions.openTitleBuilder },
    { id: "overview", label: "/overview — Bird's-Eye Multi-Column Page Grid & Character Arcs", run: () => actions.switchView("overview") },
    { id: "theme", label: "/theme — Custom Theme Builder & JSON Theme Sharing", run: actions.openThemeBuilder },
    { id: "names", label: "/name — Search 250,000+ Character Name Database", run: actions.openNames },
    { id: "rename", label: "/rename — Global AST Character Rename", run: actions.openRename },
    { id: "revisions", label: "/revisions — Git Checkpoints, Live Compare (*) & Batch Watermarks", run: actions.openProduction },
    { id: "sides", label: "/sides — Actor Sides, Character Highlight & Scene Cherry-Pick", run: actions.openSides },
    { id: "sprint", label: "/sprint — Writing Sprints & Daily Word Goal Check-ins", run: actions.openSprints },
    { id: "corkboard", label: "/corkboard — Switch to Visual Index Card Corkboard", run: () => actions.switchView("corkboard") },
    { id: "analytics", label: "/analytics — Open Graphs, Matrix & AD Breakdown Reports", run: () => actions.switchView("analytics") },
    { id: "lookbook", label: "/lookbook — Open Series Bible & Image Moodboard", run: () => actions.switchView("lookbook") },
    { id: "melt", label: "/melt — Melt Screenplay PDF or Import FDX / FadeIn / Celtx", run: actions.triggerImport },
    { id: "ollama", label: "/ollama — Ask Local Self-Hosted Ollama (127.0.0.1:11434)", run: actions.askLocalOllama },
  ];

  showModal(
    "/Lookup & Studio Command Palette",
    `
    <div class="modal-stack">
      <input id="cmd-filter" class="input-compact" placeholder="Type a word (e.g. walk, night) for instant /Lookup, or filter /commands..." />
      <div id="cmd-inline-lookup"></div>
      <div id="cmd-list" class="card-list" style="max-height:42vh;overflow:auto"></div>
    </div>
    `,
    (body) => {
      const inp = body.querySelector("#cmd-filter");
      const list = body.querySelector("#cmd-list");
      const inlineBox = body.querySelector("#cmd-inline-lookup");

      const draw = async () => {
        const rawQ = inp.value.trim();
        const q = rawQ.toLowerCase();
        const hits = cmds.filter((c) => !q || c.label.toLowerCase().includes(q));
        list.innerHTML = hits
          .map(
            (c) => `<div class="item-card" data-cmd="${c.id}"><span class="item-card-title">${esc(c.label)}</span></div>`
          )
          .join("");
        list.querySelectorAll("[data-cmd]").forEach((el) =>
          el.addEventListener("click", () => {
            const found = cmds.find((c) => c.id === el.dataset.cmd);
            closeModal();
            if (found) found.run();
          })
        );

        // Live inline word lookup whenever user types a word
        const cleanWord = rawQ.replace(/^\//, "").trim();
        if (cleanWord.length >= 2 && /^[a-zA-Z]+$/.test(cleanWord)) {
          let d = await wasmLookupOffline(cleanWord);
          if (!d) {
            try {
              const r = await _fetch(`/api/lookup?q=${encodeURIComponent(cleanWord)}`);
              if (r.ok) d = await r.json();
            } catch (_) {}
          }
          if (d && (d.definition || d.synonyms?.length || d.rhymes?.length)) {
            inlineBox.innerHTML = renderLookupResultHtml(d);
            inlineBox.querySelectorAll("[data-ins-word]").forEach((btn) =>
              btn.addEventListener("click", () => {
                actions.insertWord(btn.dataset.insWord);
                closeModal();
              })
            );
            return;
          }
        }
        inlineBox.innerHTML = "";
      };

      inp.addEventListener("input", draw);
      inp.addEventListener("keydown", (e) => {
        if (e.key === "Enter") {
          const firstCmd = list.querySelector("[data-cmd]");
          if (firstCmd) firstCmd.click();
        }
      });
      draw();
      inp.focus();
    }
  );
}

export function openWorkspaceSearchModal(onNavigateHit) {
  showModal(
    "Workspace-Wide Full-Text Search (SQLite FTS5)",
    `
    <div class="modal-stack">
      <input id="ws-fts-input" class="input-compact" placeholder="Search dialogue, characters, props, lookbooks, or shelf notes across all scripts..." />
      <div id="ws-fts-results" class="card-list" style="max-height:50vh;overflow:auto">
        <div class="outline-empty">Type to search every manuscript, series bible, and shelf snippet in your workspace.</div>
      </div>
    </div>
    `,
    (body) => {
      const inp = body.querySelector("#ws-fts-input");
      const box = body.querySelector("#ws-fts-results");
      let timer = null;

      const runQuery = async () => {
        const q = inp.value.trim();
        if (!q) {
          box.innerHTML = `<div class="outline-empty">Type to search every manuscript, series bible, and shelf snippet in your workspace.</div>`;
          return;
        }
        try {
          const r = await _fetch(`/api/search?q=${encodeURIComponent(q)}&limit=40`);
          if (!r.ok) return;
          const data = await r.json();
          const hits = data.results || [];
          if (!hits.length) {
            box.innerHTML = `<div class="outline-empty">No matches for "${esc(q)}".</div>`;
            return;
          }
          box.innerHTML = hits
            .map(
              (h, idx) => `
              <div class="item-card" data-hit-idx="${idx}" style="cursor:pointer">
                <div style="display:flex;justify-content:space-between;align-items:center;gap:8px">
                  <span class="item-card-title">${esc(h.title)} <span style="opacity:0.65;font-weight:400">(${esc(h.project)})</span></span>
                  <span class="page-pill">${esc(h.kind)}${h.kind === "script" ? ` · Ln ${h.line}` : ""}</span>
                </div>
                <div class="item-card-desc" style="margin-top:4px;font-family:var(--font-editor)">${esc(h.snippet)}</div>
              </div>`
            )
            .join("");
          box.querySelectorAll("[data-hit-idx]").forEach((el) =>
            el.addEventListener("click", () => {
              const chosen = hits[Number(el.dataset.hitIdx)];
              closeModal();
              if (chosen && onNavigateHit) onNavigateHit(chosen);
            })
          );
        } catch (_) {}
      };

      inp.addEventListener("input", () => {
        clearTimeout(timer);
        timer = setTimeout(runQuery, 90);
      });
      inp.focus();
    }
  );
}

/* 10. AUTH LOGIN MODAL (Multi-User Accounts or Studio Token) */
export function openLoginModal(onAuthenticated) {
  showModal(
    "Sign In to md2script Studio",
    `
    <div class="modal-stack">
      <p class="item-card-desc">Authentication is active on this workspace. Sign in with your user account or enter the studio access token.</p>
      <label class="popover-row">
        <span>Username</span>
        <input id="auth-user" class="input-compact" style="width:220px" placeholder="admin (leave blank for token)" />
      </label>
      <label class="popover-row">
        <span>Password / Access Token</span>
        <input id="auth-pass" type="password" class="input-compact" style="width:220px" placeholder="••••••••" />
      </label>
      <div id="auth-err" class="item-card-desc" style="color:#ff6b6b"></div>
      <div style="display:flex;justify-content:flex-end;gap:8px">
        <button id="auth-submit" class="btn btn-primary">Sign In</button>
      </div>
    </div>
    `,
    (body) => {
      const uEl = body.querySelector("#auth-user");
      const pEl = body.querySelector("#auth-pass");
      const errEl = body.querySelector("#auth-err");

      const submit = async () => {
        const username = uEl.value.trim();
        const password = pEl.value.trim();
        if (!password) return;
        const payload = username ? { username, password } : { token: password, username: "", password };
        const r = await window.fetch("/api/auth/login", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify(payload),
        });
        if (!r.ok) {
          errEl.textContent = "Invalid username, password, or studio token.";
          return;
        }
        const data = await r.json();
        closeModal();
        if (onAuthenticated) onAuthenticated(data);
      };

      body.querySelector("#auth-submit").addEventListener("click", submit);
      pEl.addEventListener("keydown", (e) => {
        if (e.key === "Enter") submit();
      });
      uEl.focus();
    }
  );
}

/* 11. READ-ONLY SHARE LINKS & MULTI-USER ACCOUNTS (ADMIN / EDITOR / VIEWER) */
export async function openUsersAndSharesModal(ctx) {
  const [sharesRes, usersRes, statusRes] = await Promise.all([
    _fetch(`/api/scripts/${encodeURIComponent(ctx.scriptId)}/shares`),
    _fetch("/api/auth/users"),
    _fetch("/api/auth/status"),
  ]);
  let shares = sharesRes.ok ? await sharesRes.json() : [];
  let users = usersRes.ok ? await usersRes.json() : [];
  const status = statusRes.ok ? await statusRes.json() : { username: "local", role: "admin" };

  showModal(
    "Read-Only Share Links & Workspace Users",
    `
    <div class="modal-stack">
      <div class="ratio-box">
        <div class="item-card-top">
          <span class="subhead">Active Session: <strong>${esc(status.username || "local")}</strong> (${esc(status.role || "admin")})</span>
          ${ctx.hasStoredToken ? `<button id="usr-logout" class="chip-btn">Sign Out</button>` : ""}
        </div>
        <div class="item-card-desc">Create read-only table-read URLs for <strong>${esc(ctx.scriptId)}</strong> or configure multi-user workspace accounts.</div>
      </div>

      <div class="subhead">Read-Only Table Read Share Links (Expiring &amp; Passcode-Protected)</div>
      <div class="modal-filter-row">
        <input id="shr-label" class="input-compact" placeholder="Link label (e.g. Cast Table Read)" value="Table Read Share" style="width:155px" />
        <select id="shr-ttl" class="zoom-select" title="Link Expiration">
          <option value="0" selected>Never Expires</option>
          <option value="24">Expires in 24h</option>
          <option value="168">Expires in 7d</option>
          <option value="720">Expires in 30d</option>
        </select>
        <input id="shr-pass" type="password" class="input-compact" placeholder="Optional passcode" style="width:125px" />
        <button id="shr-create" class="btn btn-primary">+ Create</button>
      </div>
      <div id="shr-list" class="card-list" style="max-height:150px;overflow:auto"></div>

      <hr class="popover-hr" />
      <div class="subhead">Multi-User Accounts (Argon2id + Persistent Expiring Sessions)</div>
      <div class="modal-filter-row">
        <input id="usr-name" class="input-compact" placeholder="Username" style="width:120px" />
        <input id="usr-pass" type="password" class="input-compact" placeholder="Password (4+ chars)" style="width:140px" />
        <select id="usr-role" class="zoom-select">
          <option value="admin">Admin</option>
          <option value="editor" selected>Editor</option>
          <option value="viewer">Viewer (Read-Only)</option>
        </select>
        <button id="usr-add" class="btn btn-secondary">Add / Update</button>
      </div>
      <div id="usr-list" class="card-list" style="max-height:150px;overflow:auto"></div>
    </div>
    `,
    (body) => {
      const shrList = body.querySelector("#shr-list");
      const usrList = body.querySelector("#usr-list");

      const drawShares = () => {
        if (!shares.length) {
          shrList.innerHTML = `<div class="item-card-desc">No share links yet. Save your script and click <strong>+ Create Share Link</strong>.</div>`;
          return;
        }
        shrList.innerHTML = shares
          .map((s) => {
            const url = `${location.origin}/share/${s.token}`;
            const expBadge = s.expires_unix
              ? `<span class="page-pill">⏱ ${new Date(s.expires_unix * 1000).toLocaleDateString()}</span>`
              : "";
            const passBadge = s.has_passcode ? `<span class="item-card-cat">🔒 Passcode</span>` : "";
            return `
            <div class="item-card">
              <div class="item-card-top">
                <span class="item-card-title">${esc(s.label)} ${passBadge} ${expBadge}</span>
                <div class="inline-btns">
                  <button class="chip-btn" data-copy-url="${esc(url)}">Copy URL</button>
                  <a class="chip-btn" href="${esc(url)}" target="_blank" rel="noopener" style="text-decoration:none">Open</a>
                  <button class="del-script-btn" data-del-shr="${esc(s.token)}">✕</button>
                </div>
              </div>
              <div class="item-card-desc" style="font-family:var(--font-editor)">${esc(url)}</div>
            </div>`;
          })
          .join("");

        shrList.querySelectorAll("[data-copy-url]").forEach((b) =>
          b.addEventListener("click", () => {
            navigator.clipboard?.writeText(b.dataset.copyUrl);
            ctx.toast("Copied read-only share URL");
          })
        );
        shrList.querySelectorAll("[data-del-shr]").forEach((b) =>
          b.addEventListener("click", async () => {
            await _fetch(`/api/shares/${encodeURIComponent(b.dataset.delShr)}`, { method: "DELETE" });
            shares = shares.filter((x) => x.token !== b.dataset.delShr);
            drawShares();
          })
        );
      };

      const drawUsers = () => {
        if (!users.length) {
          usrList.innerHTML = `<div class="item-card-desc">Open local mode (no accounts created yet). Adding the first account enables multi-user login (first user becomes Admin).</div>`;
          return;
        }
        usrList.innerHTML = users
          .map(
            (u) => `
          <div class="cast-row">
            <span><strong>${esc(u.username)}</strong> <span class="item-card-cat">${esc(u.role)}</span></span>
            <button class="del-script-btn" data-del-usr="${esc(u.username)}">✕</button>
          </div>`
          )
          .join("");
        usrList.querySelectorAll("[data-del-usr]").forEach((b) =>
          b.addEventListener("click", async () => {
            const r = await _fetch(`/api/auth/users/${encodeURIComponent(b.dataset.delUsr)}`, { method: "DELETE" });
            if (r.ok) {
              users = users.filter((x) => x.username !== b.dataset.delUsr);
              drawUsers();
            }
          })
        );
      };

      drawShares();
      drawUsers();

      body.querySelector("#shr-create").addEventListener("click", async () => {
        await ctx.ensureSaved();
        const label = body.querySelector("#shr-label").value.trim() || "Table Read Share";
        const ttlHours = Number(body.querySelector("#shr-ttl").value) || 0;
        const passcode = body.querySelector("#shr-pass").value.trim();
        const r = await _fetch(`/api/scripts/${encodeURIComponent(ctx.scriptId)}/shares`, {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({
            label,
            ttl_hours: ttlHours > 0 ? ttlHours : null,
            passcode: passcode || null,
          }),
        });
        if (r.ok) {
          const created = await r.json();
          shares.unshift(created);
          body.querySelector("#shr-pass").value = "";
          drawShares();
          ctx.toast("Created read-only share link");
        } else {
          ctx.toast("Could not create share link (check permissions)");
        }
      });

      body.querySelector("#usr-add").addEventListener("click", async () => {
        const username = body.querySelector("#usr-name").value.trim();
        const password = body.querySelector("#usr-pass").value;
        const role = body.querySelector("#usr-role").value;
        if (!username || password.length < 4) {
          ctx.toast("Enter a username and a 4+ character password");
          return;
        }
        const wasEmpty = users.length === 0;
        const r = await _fetch("/api/auth/users", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ username, password, role }),
        });
        if (!r.ok) {
          ctx.toast("Failed to save user (Admin role required)");
          return;
        }
        const saved = await r.json();
        users = users.filter((u) => u.username.toLowerCase() !== saved.username.toLowerCase());
        users.push(saved);
        body.querySelector("#usr-name").value = "";
        body.querySelector("#usr-pass").value = "";
        drawUsers();
        ctx.toast(`Saved ${saved.role} account '${saved.username}'`);
        if (wasEmpty) {
          const loginRes = await window.fetch("/api/auth/login", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({ username: saved.username, password }),
          });
          if (loginRes.ok) {
            ctx.onAuthenticated(await loginRes.json());
          }
        }
      });

      body.querySelector("#usr-logout")?.addEventListener("click", async () => {
        await _fetch("/api/auth/logout", { method: "POST" });
        ctx.onLogout();
        closeModal();
      });
    }
  );
}

/* 12. SIDE-BY-SIDE & WORD-LEVEL VISUAL DRAFT DIFF */
export function openVisualDiffModal(baseLabel, baseText, currentText, onJumpToLine) {
  const rows = computeSplitDiffRows(baseText || "", currentText || "");
  const added = rows.filter((r) => r.kind === "add").length;
  const removed = rows.filter((r) => r.kind === "del").length;
  const modified = rows.filter((r) => r.kind === "mod").length;
  let onlyChanges = true;

  showModal(
    `Visual Draft Diff — ${baseLabel} vs. Current Draft`,
    `
    <div class="modal-stack diff-modal-wrap">
      <div class="diff-summary-bar">
        <div>
          <strong style="color:#77eba3">+${added} added</strong> ·
          <strong style="color:#ff8585">−${removed} removed</strong> ·
          <strong style="color:#e5a93c">~${modified} modified lines</strong>
        </div>
        <div class="inline-btns">
          <label class="popover-check"><input type="checkbox" id="diff-only-chg" checked /><span>Changed Hunks Only (±2 context)</span></label>
        </div>
      </div>
      <div id="diff-container" class="diff-scroll"></div>
    </div>
    `,
    (body) => {
      const box = body.querySelector("#diff-container");
      const cb = body.querySelector("#diff-only-chg");

      const draw = () => {
        const keep = new Array(rows.length).fill(!onlyChanges);
        if (onlyChanges) {
          for (let i = 0; i < rows.length; i++) {
            if (rows[i].kind !== "eq") {
              for (let k = Math.max(0, i - 2); k <= Math.min(rows.length - 1, i + 2); k++) {
                keep[k] = true;
              }
            }
          }
        }
        const visible = [];
        let skipped = false;
        for (let i = 0; i < rows.length; i++) {
          if (!keep[i]) {
            skipped = true;
            continue;
          }
          if (skipped && visible.length) {
            visible.push(`<div class="diff-row-split"><div class="diff-cell"><span class="diff-ln">···</span></div><div class="diff-cell"><span class="diff-ln">···</span></div></div>`);
          }
          skipped = false;
          const r = rows[i];
          const leftCls = r.kind === "del" ? " diff-del" : r.kind === "mod" ? " diff-mod" : "";
          const rightCls = r.kind === "add" ? " diff-add" : r.kind === "mod" ? " diff-mod" : "";
          const jumpAttr = r.newLn ? ` data-jump-ln="${r.newLn}" title="Click to jump to Ln ${r.newLn}"` : "";
          visible.push(`
            <div class="diff-row-split">
              <div class="diff-cell${leftCls}"><span class="diff-ln">${r.oldLn || ""}</span><span>${r.leftHtml}</span></div>
              <div class="diff-cell${rightCls}"${jumpAttr}><span class="diff-ln">${r.newLn || ""}</span><span>${r.rightHtml}</span></div>
            </div>`);
        }
        box.innerHTML = visible.length
          ? visible.join("")
          : `<div class="outline-empty" style="padding:20px">Drafts are identical — zero line differences.</div>`;

        box.querySelectorAll("[data-jump-ln]").forEach((cell) =>
          cell.addEventListener("click", () => {
            const ln = Number(cell.dataset.jumpLn);
            closeModal();
            if (onJumpToLine && ln) onJumpToLine(ln);
          })
        );
      };

      cb.addEventListener("change", () => {
        onlyChanges = cb.checked;
        draw();
      });
      draw();
    }
  );
}

function computeSplitDiffRows(oldText, newText) {
  const a = oldText.replace(/\r\n/g, "\n").split("\n");
  const b = newText.replace(/\r\n/g, "\n").split("\n");
  const n = a.length;
  const m = b.length;

  let pre = 0;
  while (pre < n && pre < m && a[pre] === b[pre]) pre++;
  let suf = 0;
  while (pre + suf < n && pre + suf < m && a[n - 1 - suf] === b[m - 1 - suf]) suf++;

  const rows = [];
  for (let i = 0; i < pre; i++) {
    const h = esc(a[i]);
    rows.push({ kind: "eq", oldLn: i + 1, newLn: i + 1, leftHtml: h, rightHtml: h });
  }

  const sa = a.slice(pre, n - suf);
  const sb = b.slice(pre, m - suf);
  const la = sa.length;
  const lb = sb.length;

  if (la > 0 || lb > 0) {
    // Bounded LCS over middle window
    const ops = [];
    if (la * lb <= 400_000) {
      const stride = lb + 1;
      const dp = new Uint32Array((la + 1) * stride);
      for (let i = la - 1; i >= 0; i--) {
        for (let j = lb - 1; j >= 0; j--) {
          dp[i * stride + j] =
            sa[i] === sb[j]
              ? dp[(i + 1) * stride + j + 1] + 1
              : Math.max(dp[(i + 1) * stride + j], dp[i * stride + j + 1]);
        }
      }
      let i = 0;
      let j = 0;
      while (i < la || j < lb) {
        if (i < la && j < lb && sa[i] === sb[j]) {
          ops.push({ t: "eq", oi: pre + i + 1, ni: pre + j + 1, ot: sa[i], nt: sb[j] });
          i++;
          j++;
        } else if (i < la && (j >= lb || dp[(i + 1) * stride + j] >= dp[i * stride + j + 1])) {
          ops.push({ t: "del", oi: pre + i + 1, ot: sa[i] });
          i++;
        } else {
          ops.push({ t: "add", ni: pre + j + 1, nt: sb[j] });
          j++;
        }
      }
    } else {
      const maxL = Math.max(la, lb);
      for (let k = 0; k < maxL; k++) {
        if (k < la) ops.push({ t: "del", oi: pre + k + 1, ot: sa[k] });
        if (k < lb) ops.push({ t: "add", ni: pre + k + 1, nt: sb[k] });
      }
    }

    // Pair adjacent del + add hunks into side-by-side word-diffed 'mod' rows
    let idx = 0;
    while (idx < ops.length) {
      if (ops[idx].t === "eq") {
        const h = esc(ops[idx].ot);
        rows.push({ kind: "eq", oldLn: ops[idx].oi, newLn: ops[idx].ni, leftHtml: h, rightHtml: h });
        idx++;
        continue;
      }
      const dels = [];
      const adds = [];
      while (idx < ops.length && ops[idx].t === "del") dels.push(ops[idx++]);
      while (idx < ops.length && ops[idx].t === "add") adds.push(ops[idx++]);
      const pairCount = Math.max(dels.length, adds.length);
      for (let p = 0; p < pairCount; p++) {
        const d = dels[p];
        const ad = adds[p];
        if (d && ad) {
          const [lh, rh] = diffWordsPairHtml(d.ot, ad.nt);
          rows.push({ kind: "mod", oldLn: d.oi, newLn: ad.ni, leftHtml: lh, rightHtml: rh });
        } else if (d) {
          rows.push({ kind: "del", oldLn: d.oi, newLn: null, leftHtml: `<del class="diff-w-del">${esc(d.ot)}</del>`, rightHtml: "" });
        } else if (ad) {
          rows.push({ kind: "add", oldLn: null, newLn: ad.ni, leftHtml: "", rightHtml: `<ins class="diff-w-add">${esc(ad.nt)}</ins>` });
        }
      }
    }
  }

  for (let i = 0; i < suf; i++) {
    const oi = n - suf + i + 1;
    const ni = m - suf + i + 1;
    const h = esc(a[n - suf + i]);
    rows.push({ kind: "eq", oldLn: oi, newLn: ni, leftHtml: h, rightHtml: h });
  }
  return rows;
}

function diffWordsPairHtml(oldLine, newLine) {
  const tokA = oldLine.split(/(\s+)/);
  const tokB = newLine.split(/(\s+)/);
  const la = tokA.length;
  const lb = tokB.length;
  if (la * lb > 25000) {
    return [`<del class="diff-w-del">${esc(oldLine)}</del>`, `<ins class="diff-w-add">${esc(newLine)}</ins>`];
  }
  const stride = lb + 1;
  const dp = new Uint16Array((la + 1) * stride);
  for (let i = la - 1; i >= 0; i--) {
    for (let j = lb - 1; j >= 0; j--) {
      dp[i * stride + j] =
        tokA[i] === tokB[j]
          ? dp[(i + 1) * stride + j + 1] + 1
          : Math.max(dp[(i + 1) * stride + j], dp[i * stride + j + 1]);
    }
  }
  let left = "";
  let right = "";
  let i = 0;
  let j = 0;
  while (i < la || j < lb) {
    if (i < la && j < lb && tokA[i] === tokB[j]) {
      const e = esc(tokA[i]);
      left += e;
      right += e;
      i++;
      j++;
    } else if (i < la && (j >= lb || dp[(i + 1) * stride + j] >= dp[i * stride + j + 1])) {
      left += /^\s+$/.test(tokA[i]) ? esc(tokA[i]) : `<del class="diff-w-del">${esc(tokA[i])}</del>`;
      i++;
    } else {
      right += /^\s+$/.test(tokB[j]) ? esc(tokB[j]) : `<ins class="diff-w-add">${esc(tokB[j])}</ins>`;
      j++;
    }
  }
  return [left, right];
}

const HTML_ESCAPE_TEST_RE = /[&<>"]/;
const HTML_ESCAPE_GLOBAL_RE = /[&<>"]/g;
const HTML_ESCAPE_MAP = { "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" };

export function escapeHtml(s) {
  const str = String(s || "");
  return HTML_ESCAPE_TEST_RE.test(str)
    ? str.replace(HTML_ESCAPE_GLOBAL_RE, (ch) => HTML_ESCAPE_MAP[ch])
    : str;
}

const esc = escapeHtml;
