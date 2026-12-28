const CHAR_PALETTE = [
  "#f472b6",
  "#5cc8ff",
  "#4fd195",
  "#e5a93c",
  "#b794f4",
  "#fb7185",
  "#38bdf8",
  "#a3e635",
  "#facc15",
  "#2dd4bf",
];

const state = {
  cardSize: 168,
  showSlugs: true,
  showAction: true,
  showDialogue: true,
  showRevisions: true,
  selectedCharacters: new Set(),
};

export function renderOverviewGrid(container, laidOut, callbacks) {
  if (!container || !laidOut) return;
  const pages = laidOut.pages || [];
  const characters = (laidOut.stats?.characters || []).slice(0, 10);
  const charColorMap = {};
  characters.forEach((c, idx) => {
    charColorMap[c.name] = CHAR_PALETTE[idx % CHAR_PALETTE.length];
  });

  const charChipsHtml = characters
    .map((c) => {
      const col = charColorMap[c.name];
      const on = state.selectedCharacters.has(c.name);
      return `<button
        class="ov-char-chip${on ? " active" : ""}"
        data-ov-char="${esc(c.name)}"
        style="--chip-col:${col};${on ? `background:${col};color:#101216;border-color:${col}` : `border-color:${col};color:${col}`}"
      >${esc(c.name)} (${c.cues})</button>`;
    })
    .join("");

  const pagesHtml = pages
    .map((pg, idx) => buildMiniPageSvgCard(pg, idx, charColorMap))
    .join("");

  container.innerHTML = `
    <div class="cork-header">
      <div class="cork-header-left">
        <h3>Overview — Bird's-Eye Page Grid</h3>
        <span class="preview-badge">${pages.length} total sheets</span>
      </div>
      <div class="cork-controls">
        <label class="popover-check"><input type="checkbox" id="ov-slugs" ${state.showSlugs ? "checked" : ""}/><span>Slugs</span></label>
        <label class="popover-check"><input type="checkbox" id="ov-action" ${state.showAction ? "checked" : ""}/><span>Action</span></label>
        <label class="popover-check"><input type="checkbox" id="ov-dialogue" ${state.showDialogue ? "checked" : ""}/><span>Dialogue</span></label>
        <label class="popover-check"><input type="checkbox" id="ov-rev" ${state.showRevisions ? "checked" : ""}/><span>Revisions (*)</span></label>
        <select id="ov-size" class="zoom-select">
          <option value="132" ${state.cardSize === 132 ? "selected" : ""}>Compact</option>
          <option value="168" ${state.cardSize === 168 ? "selected" : ""}>Medium</option>
          <option value="220" ${state.cardSize === 220 ? "selected" : ""}>Large</option>
        </select>
      </div>
    </div>

    ${
      characters.length
        ? `<div class="ov-char-bar">
            <span class="cast-quick-label">Highlight character arc across pages:</span>
            ${charChipsHtml}
            ${state.selectedCharacters.size ? `<button class="chip-btn" id="ov-clear-chars">Clear</button>` : ""}
          </div>`
        : ""
    }

    <div class="ov-grid" style="--ov-card-w:${state.cardSize}px">
      ${pagesHtml}
    </div>
  `;

  // Wire controls
  const rerender = () => renderOverviewGrid(container, laidOut, callbacks);
  container.querySelector("#ov-slugs")?.addEventListener("change", (e) => {
    state.showSlugs = e.target.checked;
    rerender();
  });
  container.querySelector("#ov-action")?.addEventListener("change", (e) => {
    state.showAction = e.target.checked;
    rerender();
  });
  container.querySelector("#ov-dialogue")?.addEventListener("change", (e) => {
    state.showDialogue = e.target.checked;
    rerender();
  });
  container.querySelector("#ov-rev")?.addEventListener("change", (e) => {
    state.showRevisions = e.target.checked;
    rerender();
  });
  container.querySelector("#ov-size")?.addEventListener("change", (e) => {
    state.cardSize = Number(e.target.value) || 168;
    rerender();
  });

  container.querySelectorAll("[data-ov-char]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const name = btn.dataset.ovChar;
      if (state.selectedCharacters.has(name)) state.selectedCharacters.delete(name);
      else state.selectedCharacters.add(name);
      rerender();
    });
  });

  container.querySelector("#ov-clear-chars")?.addEventListener("click", () => {
    state.selectedCharacters.clear();
    rerender();
  });

  container.querySelectorAll(".ov-page-card").forEach((card) => {
    card.addEventListener("click", (e) => {
      const bar = e.target.closest("[data-line]");
      if (bar && Number(bar.dataset.line) > 0) {
        callbacks.onJump(Number(bar.dataset.line), Number(card.dataset.pageNum || 1));
      } else {
        const firstLine = Number(card.dataset.firstLine || 1);
        callbacks.onJump(firstLine, Number(card.dataset.pageNum || 1));
      }
    });
  });
}

function buildMiniPageSvgCard(pg, idx, charColorMap) {
  const w = pg.width_pt || 612;
  const h = pg.height_pt || 792;
  const filteringChars = state.selectedCharacters.size > 0;
  let firstSourceLine = 1;

  const rects = [];
  for (const run of pg.runs || []) {
    if (!firstSourceLine || firstSourceLine === 1) {
      if (run.source_line) firstSourceLine = run.source_line;
    }
    const charLen = (run.spans || []).reduce((s, sp) => s + (sp.text?.length || 0), 0);
    if (!charLen) continue;
    const barW = Math.min(w - run.x_pt - 36, Math.max(12, charLen * 7.0));
    const barY = Math.max(16, run.y_pt - 8);

    let fill = "#7a8291";
    let opacity = filteringChars ? 0.16 : 0.65;
    let barH = 5.5;

    if (run.role === "revision_star") {
      if (!state.showRevisions) continue;
      fill = "#f57e82";
      opacity = 1;
      barH = 7;
    } else if (run.role === "scene_heading" || run.role === "section") {
      if (!state.showSlugs) continue;
      fill = "#38bdf8";
      opacity = filteringChars ? 0.4 : 0.95;
      barH = 7.5;
    } else if (run.role.includes("character") || run.role.includes("dialogue") || run.role.includes("parenthetical")) {
      const spk = run.speaker || "";
      if (filteringChars && state.selectedCharacters.has(spk)) {
        fill = charColorMap[spk] || "#e5a93c";
        opacity = 1.0;
        barH = 7.2;
      } else {
        if (!state.showDialogue) continue;
        fill = "#d99b26";
      }
    } else if (run.role === "transition") {
      fill = "#a78bfa";
    } else {
      if (!state.showAction) continue;
      fill = "#64748b";
    }

    if (run.revised && state.showRevisions && !filteringChars) {
      fill = "#f43f5e";
      opacity = 0.95;
    }

    const lineAttr = run.source_line ? ` data-line="${run.source_line}"` : "";
    rects.push(
      `<rect x="${run.x_pt.toFixed(1)}" y="${barY.toFixed(1)}" width="${barW.toFixed(1)}" height="${barH}" rx="2" fill="${fill}" fill-opacity="${opacity}"${lineAttr}/>`
    );
  }

  const label = pg.is_title_page
    ? "Title"
    : pg.is_custom_page
    ? `Custom (${pg.display_number})`
    : `Page ${pg.display_number || pg.page_number}`;

  return `
    <div class="ov-page-card" data-page-idx="${idx}" data-page-num="${pg.page_number}" data-first-line="${firstSourceLine}">
      <div class="ov-sheet${pg.paper_tint ? ` tint-${pg.paper_tint}` : ""}">
        <svg viewBox="0 0 ${w} ${h}" class="ov-svg">${rects.join("")}</svg>
      </div>
      <div class="ov-page-footer">
        <span>${esc(label)}</span>
        ${pg.has_revisions ? `<span class="note-mini-pill">* REV</span>` : ""}
      </div>
    </div>
  `;
}

function esc(s) {
  return String(s || "")
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");
}
