const CARD_COLORS = ["none", "amber", "blue", "emerald", "rose", "violet", "cyan"];

const COLOR_HEX = {
  amber: "#e5a93c",
  yellow: "#f6d365",
  blue: "#5cc8ff",
  cyan: "#38bdf8",
  emerald: "#4fd195",
  green: "#4fd195",
  rose: "#f57e82",
  red: "#f57e82",
  pink: "#f472b6",
  violet: "#b794f4",
  purple: "#b794f4",
};

export function resolveTagColor(name) {
  if (!name) return null;
  const k = name.trim().toLowerCase();
  if (k.startsWith("#")) return k;
  return COLOR_HEX[k] || "#e5a93c";
}

export function formatEighthsJs(e) {
  if (!e || e <= 0) return "0";
  const p = Math.floor(e / 8);
  const r = e % 8;
  if (p === 0) return `${r}/8`;
  if (r === 0) return `${p}`;
  return `${p} ${r}/8`;
}

export function flattenGroupsForCorkboard(outline) {
  const groups = [];
  let looseScenes = [];

  function collectScenesDeep(node, bucket) {
    if (node.kind === "scene") {
      bucket.push(node);
    } else if (node.children?.length) {
      for (const ch of node.children) collectScenesDeep(ch, bucket);
    }
  }

  for (const root of outline || []) {
    if (root.kind === "section") {
      if (looseScenes.length) {
        groups.push({ title: "Opening / Unassigned", line: looseScenes[0].line, eighths: looseScenes.reduce((a, b) => a + (b.eighths || 0), 0), scenes: looseScenes });
        looseScenes = [];
      }
      const scenes = [];
      collectScenesDeep(root, scenes);
      groups.push({
        title: root.title,
        synopsis: (root.synopses || []).join(" "),
        line: root.line,
        eighths: root.eighths || 0,
        scenes,
      });
    } else if (root.kind === "scene") {
      looseScenes.push(root);
    }
  }

  if (looseScenes.length) {
    groups.push({
      title: groups.length ? "Trailing Scenes" : "All Scenes",
      line: looseScenes[0].line,
      eighths: looseScenes.reduce((a, b) => a + (b.eighths || 0), 0),
      scenes: looseScenes,
    });
  }

  return groups;
}

export function renderCorkboard(container, laidOut, callbacks) {
  if (!container) return;
  const groups = flattenGroupsForCorkboard(laidOut?.outline || []);
  const allScenes = groups.flatMap((g) => g.scenes);

  // Collect distinct storylines
  const storylines = Array.from(
    new Set(allScenes.flatMap((s) => s.storylines || []))
  ).sort();

  const activeStoryFilter = container.dataset.storyFilter || "all";
  const activeColorFilter = container.dataset.colorFilter || "all";

  let html = `
    <div class="cork-header">
      <div class="cork-header-left">
        <h3>Index Card Corkboard</h3>
        <span class="preview-badge">${allScenes.length} scenes · ${formatEighthsJs(allScenes.reduce((a, s) => a + (s.eighths || 0), 0))} pgs</span>
      </div>
      <div class="cork-controls">
        <select id="cork-story-filter" class="zoom-select">
          <option value="all">All Storylines (${storylines.length})</option>
          ${storylines.map((st) => `<option value="${esc(st)}" ${activeStoryFilter === st ? "selected" : ""}>Plot: ${esc(st)}</option>`).join("")}
        </select>
        <select id="cork-color-filter" class="zoom-select">
          <option value="all">All Colors</option>
          ${CARD_COLORS.filter((c) => c !== "none").map((c) => `<option value="${c}" ${activeColorFilter === c ? "selected" : ""}>Color: ${c}</option>`).join("")}
        </select>
        <button class="chip-btn" id="cork-add-scene">+ Add Scene Card</button>
      </div>
    </div>
    <div class="cork-groups">
  `;

  if (!allScenes.length) {
    html += `<div class="outline-empty">No scenes yet. Click <strong>+ Add Scene Card</strong> or write an <code>INT. / EXT.</code> scene slug to populate the corkboard.</div>`;
  }

  for (const grp of groups) {
    const visibleScenes = grp.scenes.filter((s) => {
      if (activeStoryFilter !== "all" && !(s.storylines || []).includes(activeStoryFilter)) return false;
      if (activeColorFilter !== "all" && (s.color || "none") !== activeColorFilter) return false;
      return true;
    });
    if (!visibleScenes.length && (activeStoryFilter !== "all" || activeColorFilter !== "all")) {
      continue;
    }

    html += `
      <section class="cork-act-section">
        <div class="cork-act-bar" data-jump="${grp.line}">
          <div>
            <span class="cork-act-title">${esc(grp.title)}</span>
            ${grp.synopsis ? `<span class="cork-act-syn"> — ${esc(grp.synopsis)}</span>` : ""}
          </div>
          <span class="page-pill">${visibleScenes.length} scn · ${formatEighthsJs(grp.eighths)} pgs</span>
        </div>
        <div class="cork-grid">
          ${visibleScenes.map((scn) => renderSceneCardHtml(scn)).join("")}
        </div>
      </section>
    `;
  }

  html += `</div>`;
  container.innerHTML = html;

  // Wire filters & Add Card
  container.querySelector("#cork-story-filter")?.addEventListener("change", (e) => {
    container.dataset.storyFilter = e.target.value;
    renderCorkboard(container, laidOut, callbacks);
  });
  container.querySelector("#cork-color-filter")?.addEventListener("change", (e) => {
    container.dataset.colorFilter = e.target.value;
    renderCorkboard(container, laidOut, callbacks);
  });
  container.querySelector("#cork-add-scene")?.addEventListener("click", () => {
    callbacks.onAppendScene();
  });

  container.querySelectorAll(".cork-act-bar[data-jump]").forEach((bar) => {
    bar.addEventListener("click", () => callbacks.onJump(Number(bar.dataset.jump)));
  });

  // Wire card interactions: click jump, inline synopsis edit, color cycle, storyline tag, and drag-and-drop reorder
  let draggedScene = null;

  container.querySelectorAll(".index-card").forEach((card) => {
    const line = Number(card.dataset.line);
    const endLine = Number(card.dataset.endLine);

    card.addEventListener("dragstart", (e) => {
      draggedScene = { line, endLine, title: card.dataset.title };
      card.classList.add("dragging");
      e.dataTransfer.effectAllowed = "move";
    });

    card.addEventListener("dragend", () => {
      card.classList.remove("dragging");
      container.querySelectorAll(".index-card.drop-target").forEach((el) => el.classList.remove("drop-target"));
    });

    card.addEventListener("dragover", (e) => {
      e.preventDefault();
      if (draggedScene && draggedScene.line !== line) {
        card.classList.add("drop-target");
      }
    });

    card.addEventListener("dragleave", () => {
      card.classList.remove("drop-target");
    });

    card.addEventListener("drop", (e) => {
      e.preventDefault();
      card.classList.remove("drop-target");
      if (draggedScene && draggedScene.line !== line) {
        callbacks.onMoveSceneBlock(draggedScene.line, draggedScene.endLine, line);
      }
    });

    card.querySelector(".card-slug")?.addEventListener("click", () => {
      callbacks.onJump(line);
    });

    card.querySelector(".card-color-dot")?.addEventListener("click", (e) => {
      e.stopPropagation();
      const cur = card.dataset.color || "none";
      const next = CARD_COLORS[(CARD_COLORS.indexOf(cur) + 1) % CARD_COLORS.length];
      callbacks.onSetSceneTag(line, endLine, "color", next === "none" ? null : next);
    });

    card.querySelector(".card-add-plot")?.addEventListener("click", (e) => {
      e.stopPropagation();
      const plot = window.prompt("Storyline / subplot tag (e.g. A-Plot, Mystery, Romance):");
      if (plot && plot.trim()) {
        callbacks.onSetSceneTag(line, endLine, "storyline", plot.trim());
      }
    });

    const synEl = card.querySelector(".card-synopsis-input");
    if (synEl) {
      synEl.addEventListener("change", () => {
        callbacks.onUpdateSynopsis(line, endLine, synEl.value.trim());
      });
      synEl.addEventListener("click", (e) => e.stopPropagation());
    }
  });
}

function renderSceneCardHtml(scn) {
  const colorHex = resolveTagColor(scn.color);
  const locKey = (scn.location_type || "OTHER").replace("/", "");
  const synText = (scn.synopses || []).join(" ");
  const plots = (scn.storylines || [])
    .map((p) => `<span class="plot-pill">${esc(p)}</span>`)
    .join("");
  const cast = (scn.characters || [])
    .slice(0, 4)
    .map((c) => `<span class="cast-mini-pill">${esc(c)}</span>`)
    .join("");

  return `
    <article
      class="index-card${scn.omitted ? " card-omitted" : ""}"
      draggable="true"
      data-line="${scn.line}"
      data-end-line="${scn.end_line}"
      data-title="${esc(scn.title)}"
      data-color="${esc(scn.color || "none")}"
      style="border-top: 3px solid ${colorHex || "var(--border-strong)"}"
    >
      <div class="card-top">
        <div class="scene-badges">
          <span class="loc-pill loc-${esc(locKey)}">${esc(scn.location_type || "SCN")}</span>
          <span class="scene-num-tag">#${esc(scn.scene_number || "?")}</span>
          ${scn.omitted ? `<span class="note-mini-pill">OMITTED</span>` : ""}
        </div>
        <div class="node-right-controls">
          <span class="page-pill">${formatEighthsJs(scn.eighths)} · p.${scn.page}</span>
          <button class="card-color-dot" title="Cycle card color tag" style="background:${colorHex || "var(--bg-hover)"}"></button>
        </div>
      </div>

      <div class="card-slug" title="Click to jump to line ${scn.line}">${esc(scn.title)}</div>

      <textarea
        class="card-synopsis-input"
        rows="3"
        placeholder="Click to write = scene synopsis..."
      >${esc(synText)}</textarea>

      <div class="card-footer">
        <div class="scene-cast-pills">
          ${plots}
          <button class="card-add-plot" title="Tag storyline / subplot">+ Plot</button>
        </div>
        <div class="scene-cast-pills">${cast}</div>
      </div>
    </article>
  `;
}

function esc(s) {
  return String(s || "")
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");
}
