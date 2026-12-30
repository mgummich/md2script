import { formatEighthsJs, resolveTagColor, walkOutline } from "./corkboard.js";
import { escapeHtml as esc } from "./modals.js";

export function renderTimeline(container, laidOut, activeLine, onJump) {
  if (!container) return;
  const scenes = [];
  const acts = [];

  walkOutline(laidOut?.outline, (n) => {
    if (n.kind === "section" && n.depth === 1) acts.push(n);
    if (n.kind === "scene" && !n.omitted) scenes.push(n);
  });

  if (!scenes.length) {
    container.innerHTML = `<div class="timeline-empty">Add scenes to visualize proportional pacing &amp; storyline tracks.</div>`;
    return;
  }

  const totalEighths = Math.max(
    1,
    scenes.reduce((sum, s) => sum + Math.max(1, s.eighths || 1), 0)
  );
  const totalPages = Math.max(1, laidOut?.stats?.page_count || 1);

  const storylines = Array.from(
    new Set(scenes.flatMap((s) => s.storylines || []))
  ).slice(0, 5);

  const actBlocksHtml = acts.length
    ? `<div class="tl-act-row">` +
      acts
        .map((a) => {
          const w = Math.max(2, ((a.eighths || 1) / totalEighths) * 100);
          return `<div class="tl-act-seg" style="width:${w.toFixed(2)}%" data-line="${a.line}" title="${esc(a.title)} (${formatEighthsJs(a.eighths)} pgs)">${esc(a.title)}</div>`;
        })
        .join("") +
      `</div>`
    : "";

  const sceneBlocksHtml = scenes
    .map((s) => {
      const w = ((Math.max(1, s.eighths || 1)) / totalEighths) * 100;
      const isCurrent = activeLine >= s.line && activeLine <= s.end_line;
      const bg =
        resolveTagColor(s.color) ||
        (s.location_type === "EXT"
          ? "#38b27e"
          : s.location_type === "INT"
          ? "#4aa8e0"
          : "#9f7aea");
      const tip = `#${s.scene_number || "?"} ${s.title} (${formatEighthsJs(s.eighths)} pg · p.${s.page})`;
      return `<div
        class="tl-scene-seg${isCurrent ? " active" : ""}"
        style="width:${w.toFixed(3)}%; --seg-color:${bg}"
        data-line="${s.line}"
        data-end-line="${s.end_line}"
        data-page="${s.page}"
        title="${esc(tip)}"
      ><span>${esc(s.scene_number || "")}</span></div>`;
    })
    .join("");

  const swimlanesHtml = storylines
    .map((plot, pIdx) => {
      const hue = ["#e5a93c", "#f472b6", "#4fd195", "#5cc8ff", "#b794f4"][pIdx % 5];
      const segs = scenes
        .map((s) => {
          const w = ((Math.max(1, s.eighths || 1)) / totalEighths) * 100;
          const hit = (s.storylines || []).includes(plot);
          return `<div class="tl-plot-cell${hit ? " hit" : ""}" style="width:${w.toFixed(3)}%;${hit ? `background:${hue}` : ""}" data-line="${s.line}" title="${esc(plot)} — ${esc(s.title)}"></div>`;
        })
        .join("");
      return `
        <div class="tl-swimlane">
          <span class="tl-lane-label" title="${esc(plot)}">${esc(plot)}</span>
          <div class="tl-lane-track">${segs}</div>
        </div>
      `;
    })
    .join("");

  container.innerHTML = `
    <div class="tl-ruler">
      <span>p.1</span>
      <span>25% (p.${Math.max(1, Math.round(totalPages * 0.25))})</span>
      <span>Midpoint (p.${Math.max(1, Math.round(totalPages * 0.5))})</span>
      <span>75% (p.${Math.max(1, Math.round(totalPages * 0.75))})</span>
      <span>p.${totalPages}</span>
    </div>
    ${actBlocksHtml}
    <div class="tl-scene-row">${sceneBlocksHtml}</div>
    ${swimlanesHtml}
  `;

  container.querySelectorAll("[data-line]").forEach((el) => {
    el.addEventListener("click", () => {
      onJump(Number(el.dataset.line), Number(el.dataset.page || 0));
    });
  });
}

export function syncTimelineActiveLine(container, activeLine) {
  if (!container) return;
  const segs = container.querySelectorAll(".tl-scene-seg[data-line][data-end-line]");
  for (let i = 0; i < segs.length; i++) {
    const seg = segs[i];
    const start = Number(seg.dataset.line);
    const end = Number(seg.dataset.endLine);
    seg.classList.toggle("active", activeLine >= start && activeLine <= end);
  }
}
