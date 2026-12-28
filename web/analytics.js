const GROUP_COLORS = {
  Female: "#f472b6",
  Male: "#5cc8ff",
  "Non-Binary": "#b794f4",
  Lead: "#e5a93c",
  Supporting: "#4fd195",
  Unspecified: "#7a859e",
};

const GROUP_OPTIONS = ["Unspecified", "Female", "Male", "Non-Binary", "Lead", "Supporting"];

export function renderAnalyticsDashboard(container, laidOut, analytics, callbacks) {
  if (!container || !laidOut || !analytics) return;
  const st = laidOut.stats;
  const totalW = Math.max(1, st.word_count);
  const dialPct = Math.round((st.dialogue_words / totalW) * 100);
  const actPct = 100 - dialPct;

  container.innerHTML = `
    <div class="an-dashboard">
      <div class="an-top-bar">
        <div>
          <h2>Screenplay Analytics &amp; Production Reports</h2>
          <p class="an-sub">Visualizing dialogue networks, page tempo, set budgets, representation, and AD breakdowns.</p>
        </div>
        <div class="an-report-btns">
          <span class="cast-quick-label">AD Reports:</span>
          <button class="chip-btn" data-rep="scene" data-fmt="pdf">Scene PDF</button>
          <button class="chip-btn" data-rep="scene" data-fmt="csv">Scene CSV</button>
          <button class="chip-btn" data-rep="location" data-fmt="pdf">Location PDF</button>
          <button class="chip-btn" data-rep="location" data-fmt="csv">Location CSV</button>
          <button class="chip-btn" data-rep="character" data-fmt="pdf">Cast PDF</button>
          <button class="chip-btn" data-rep="character" data-fmt="csv">Cast CSV</button>
          <button class="chip-btn" data-rep="dialogue" data-fmt="pdf">Dialogue PDF</button>
        </div>
      </div>

      <div class="an-kpi-row">
        <div class="metric-card"><div class="metric-val">${st.page_count}</div><div class="metric-lbl">Pages (~${st.estimated_minutes} min)</div></div>
        <div class="metric-card"><div class="metric-val">${st.scene_count}</div><div class="metric-lbl">Scenes (${st.int_scenes} INT / ${st.ext_scenes} EXT)</div></div>
        <div class="metric-card"><div class="metric-val">${actPct}% / ${dialPct}%</div><div class="metric-lbl">Action vs. Dialogue</div></div>
        <div class="metric-card"><div class="metric-val">${analytics.locations.length}</div><div class="metric-lbl">Unique Locations (${analytics.locations.filter(l => l.single_use).length} 1-off)</div></div>
        <div class="metric-card"><div class="metric-val">${analytics.writer_lints.length}</div><div class="metric-lbl">Pacing &amp; Style Lints</div></div>
      </div>

      <div class="an-two-col">
        <section class="an-panel">
          <div class="an-panel-head">
            <h3>Who Talks With Whom (Co-Scene Network)</h3>
            <span class="page-pill">${analytics.network_nodes.length} speakers · ${analytics.network_edges.length} links</span>
          </div>
          <div class="an-svg-wrap">${buildNetworkSvg(analytics.network_nodes, analytics.network_edges)}</div>
        </section>

        <section class="an-panel">
          <div class="an-panel-head">
            <h3>Script Pulse (Tempo) &amp; Page Balance</h3>
            <span class="page-pill">Action (cyan) · Dialogue (amber) · Pulse line</span>
          </div>
          <div class="an-svg-wrap">${buildPulseAndBalanceSvg(analytics.page_balance)}</div>
        </section>
      </div>

      <div class="an-two-col">
        <section class="an-panel">
          <div class="an-panel-head">
            <h3>Representation &amp; Cast Tagging</h3>
            <span class="page-pill">Assign gender/role tags to analyze dialogue share</span>
          </div>
          ${buildRepresentationHtml(analytics.representation, analytics.network_nodes)}
        </section>

        <section class="an-panel">
          <div class="an-panel-head">
            <h3>Location Distribution &amp; Typo Check</h3>
            <span class="page-pill">${analytics.locations.length} sets</span>
          </div>
          ${buildLocationsHtml(analytics.locations, analytics.location_warnings)}
        </section>
      </div>

      <section class="an-panel">
        <div class="an-panel-head">
          <h3>Character × Scene Presence Matrix</h3>
          <span class="page-pill">Click any cell to jump to scene</span>
        </div>
        ${buildPresenceMatrixHtml(analytics.matrix_scenes, analytics.character_matrix)}
      </section>

      <section class="an-panel">
        <div class="an-panel-head">
          <h3>Readability, Cliché &amp; Pacing Diagnostics</h3>
          <span class="page-pill">${analytics.writer_lints.length} item(s)</span>
        </div>
        ${buildLintsHtml(analytics.writer_lints)}
      </section>
    </div>
  `;

  // Wire report downloads
  container.querySelectorAll("[data-rep]").forEach((btn) => {
    btn.addEventListener("click", () => {
      callbacks.onDownloadReport(btn.dataset.rep, btn.dataset.fmt);
    });
  });

  // Wire line jumps
  container.querySelectorAll("[data-jump-line]").forEach((el) => {
    el.addEventListener("click", () => {
      callbacks.onJump(Number(el.dataset.jumpLine), Number(el.dataset.jumpPage || 0));
    });
  });

  // Wire character group tagging
  container.querySelectorAll(".char-group-select").forEach((sel) => {
    sel.addEventListener("change", () => {
      callbacks.onSetCharacterGroup(sel.dataset.char, sel.value);
    });
  });
}

function buildNetworkSvg(nodes, edges) {
  const top = nodes.slice(0, 14);
  if (!top.length) {
    return `<div class="outline-empty">Add character dialogue to generate the interaction graph.</div>`;
  }
  const w = 440;
  const h = 285;
  const cx = w / 2;
  const cy = h / 2;
  const radius = Math.min(cx, cy) - 44;
  const maxWords = Math.max(1, ...top.map((n) => n.words));
  const maxEdge = Math.max(1, ...edges.map((e) => e.shared_scenes));

  const pos = {};
  top.forEach((n, idx) => {
    const angle = (idx / top.length) * Math.PI * 2 - Math.PI / 2;
    pos[n.id] = {
      x: cx + Math.cos(angle) * radius,
      y: cy + Math.sin(angle) * radius,
      node: n,
    };
  });

  const edgeLines = edges
    .filter((e) => pos[e.source] && pos[e.target])
    .map((e) => {
      const a = pos[e.source];
      const b = pos[e.target];
      const sw = (1.2 + (e.shared_scenes / maxEdge) * 4.5).toFixed(1);
      const op = (0.22 + (e.shared_scenes / maxEdge) * 0.6).toFixed(2);
      return `<line x1="${a.x.toFixed(1)}" y1="${a.y.toFixed(1)}" x2="${b.x.toFixed(1)}" y2="${b.y.toFixed(1)}" stroke="#e5a93c" stroke-width="${sw}" stroke-opacity="${op}">
        <title>${esc(e.source)} ↔ ${esc(e.target)}: ${e.shared_scenes} shared scene(s)</title>
      </line>`;
    })
    .join("");

  const nodeCircles = top
    .map((n) => {
      const p = pos[n.id];
      const r = (6 + (n.words / maxWords) * 12).toFixed(1);
      const col = GROUP_COLORS[n.group] || "#e5a93c";
      const anchor = p.x < cx - 10 ? "end" : p.x > cx + 10 ? "start" : "middle";
      const lx = p.x < cx - 10 ? p.x - Number(r) - 5 : p.x > cx + 10 ? p.x + Number(r) + 5 : p.x;
      const ly = p.y < cy - 55 ? p.y - Number(r) - 5 : p.y + 4;
      return `
        <g class="net-node">
          <circle cx="${p.x.toFixed(1)}" cy="${p.y.toFixed(1)}" r="${r}" fill="${col}" stroke="#0f1115" stroke-width="2">
            <title>${esc(n.id)} (${esc(n.group)}): ${n.words} words, ${n.cues} cues, ${n.scenes} scenes</title>
          </circle>
          <text x="${lx.toFixed(1)}" y="${ly.toFixed(1)}" text-anchor="${anchor}" fill="#e8ecf4" font-size="10" font-family="monospace">${esc(n.id.slice(0, 14))}</text>
        </g>`;
    })
    .join("");

  return `<svg viewBox="0 0 ${w} ${h}" class="an-svg">${edgeLines}${nodeCircles}</svg>`;
}

function buildPulseAndBalanceSvg(points) {
  if (!points.length) {
    return `<div class="outline-empty">No body pages yet.</div>`;
  }
  const w = 460;
  const h = 285;
  const padL = 28;
  const padR = 14;
  const padT = 18;
  const padB = 28;
  const plotW = w - padL - padR;
  const plotH = h - padT - padB;
  const barW = Math.max(4, Math.min(26, plotW / points.length - 3));
  const step = plotW / Math.max(1, points.length);

  let bars = "";
  const pulseCoords = [];

  points.forEach((pt, idx) => {
    const x = padL + idx * step + (step - barW) / 2;
    const maxLines = 54;
    const actH = Math.min(plotH, (pt.action_lines / maxLines) * plotH);
    const dialH = Math.min(plotH - actH, (pt.dialogue_lines / maxLines) * plotH);
    const yAct = padT + plotH - actH;
    const yDial = yAct - dialH;

    bars += `
      <g data-jump-line="1" data-jump-page="${pt.page}" style="cursor:pointer">
        <rect x="${x.toFixed(1)}" y="${yAct.toFixed(1)}" width="${barW.toFixed(1)}" height="${actH.toFixed(1)}" fill="#5cc8ff" fill-opacity="0.72">
          <title>Page ${pt.page}: ${pt.action_lines} action lines, ${pt.dialogue_lines} dialogue lines, Tempo ${pt.tempo_score}</title>
        </rect>
        <rect x="${x.toFixed(1)}" y="${yDial.toFixed(1)}" width="${barW.toFixed(1)}" height="${dialH.toFixed(1)}" fill="#e5a93c" fill-opacity="0.82">
          <title>Page ${pt.page}: ${pt.dialogue_lines} dialogue lines, ${pt.white_space_pct}% whitespace</title>
        </rect>
      </g>`;

    const px = x + barW / 2;
    const py = padT + plotH - (pt.tempo_score / 100) * plotH;
    pulseCoords.push(`${px.toFixed(1)},${py.toFixed(1)}`);
  });

  const polyline =
    pulseCoords.length > 1
      ? `<polyline fill="none" stroke="#f472b6" stroke-width="2.2" points="${pulseCoords.join(" ")}" />`
      : "";

  return `
    <svg viewBox="0 0 ${w} ${h}" class="an-svg">
      <line x1="${padL}" y1="${padT + plotH}" x2="${w - padR}" y2="${padT + plotH}" stroke="#2a303d" />
      ${bars}
      ${polyline}
      <text x="${padL}" y="${h - 8}" fill="#939db2" font-size="10">Page 1</text>
      <text x="${w - padR}" y="${h - 8}" text-anchor="end" fill="#939db2" font-size="10">Page ${points[points.length - 1].page}</text>
    </svg>`;
}

function buildRepresentationHtml(rep, nodes) {
  const barSegs = rep
    .map((r) => {
      const col = GROUP_COLORS[r.group] || "#7a859e";
      return `<div style="width:${Math.max(2, r.word_pct)}%;background:${col}" title="${esc(r.group)}: ${r.word_pct}% (${r.words} words)"></div>`;
    })
    .join("");

  const legend = rep
    .map((r) => {
      const col = GROUP_COLORS[r.group] || "#7a859e";
      return `<span class="rep-chip"><i style="background:${col}"></i>${esc(r.group)}: <strong>${r.word_pct}%</strong> (${r.character_count})</span>`;
    })
    .join("");

  const rows = nodes
    .slice(0, 20)
    .map(
      (n) => `
      <div class="rep-char-row">
        <span class="cast-name">${esc(n.id)} <small style="color:var(--text-dim)">(${n.words}w)</small></span>
        <select class="zoom-select char-group-select" data-char="${esc(n.id)}">
          ${GROUP_OPTIONS.map((opt) => `<option value="${opt}" ${n.group === opt ? "selected" : ""}>${opt}</option>`).join("")}
        </select>
      </div>`
    )
    .join("");

  return `
    <div class="ratio-bar" style="height:10px;margin-bottom:8px">${barSegs}</div>
    <div class="rep-legend">${legend}</div>
    <div class="rep-char-list">${rows || `<div class="outline-empty">No characters yet.</div>`}</div>
  `;
}

function buildLocationsHtml(locations, warnings) {
  const warnHtml = warnings.length
    ? `<div class="loc-warn-box">` +
      warnings
        .map(
          (w) =>
            `<div class="loc-warn-item" data-jump-line="${w.line_b}">⚠ Possible duplicate set slug: <strong>${esc(w.loc_a)}</strong> vs <strong>${esc(w.loc_b)}</strong> (Ln ${w.line_b})</div>`
        )
        .join("") +
      `</div>`
    : "";

  const maxE = Math.max(1, ...locations.map((l) => l.total_eighths));
  const rows = locations
    .map((l) => {
      const pct = Math.max(4, Math.round((l.total_eighths / maxE) * 100));
      return `
        <div class="loc-stat-row" data-jump-line="${l.first_line}">
          <div class="loc-stat-top">
            <span><span class="loc-pill loc-${esc(l.env.replace("/", ""))}">${esc(l.env)}</span> <strong>${esc(l.location)}</strong></span>
            <span class="page-pill">${l.scene_count} scn · ${esc(l.formatted_eighths)} pg ${l.single_use ? `<span class="note-mini-pill">1-OFF</span>` : ""}</span>
          </div>
          <div class="ratio-bar" style="height:5px"><div style="width:${pct}%;background:${l.single_use ? "#939db2" : "var(--emerald)"}"></div></div>
        </div>`;
    })
    .join("");

  return `${warnHtml}<div class="rep-char-list">${rows || `<div class="outline-empty">No scene locations yet.</div>`}</div>`;
}

function buildPresenceMatrixHtml(scenes, rows) {
  if (!scenes.length || !rows.length) {
    return `<div class="outline-empty">Add scenes and speaking characters to view the presence heatmap.</div>`;
  }
  const headCells = scenes
    .map(
      (s) =>
        `<th data-jump-line="${s.line}" data-jump-page="${s.page}" title="${esc(s.title)}">#${esc(s.number)}</th>`
    )
    .join("");

  const bodyRows = rows
    .map((r) => {
      const col = GROUP_COLORS[r.group] || "#e5a93c";
      const cells = r.presence
        .map((hit, idx) => {
          const sc = scenes[idx];
          return `<td data-jump-line="${sc.line}" data-jump-page="${sc.page}" title="${esc(r.character)} in #${esc(sc.number)} ${esc(sc.title)}">
            ${hit ? `<span class="matrix-dot" style="background:${col}"></span>` : ""}
          </td>`;
        })
        .join("");
      return `<tr><td class="matrix-char">${esc(r.character)}</td>${cells}</tr>`;
    })
    .join("");

  return `<div class="matrix-scroll"><table class="matrix-table"><thead><tr><th>Cast \\ Scn</th>${headCells}</tr></thead><tbody>${bodyRows}</tbody></table></div>`;
}

function buildLintsHtml(lints) {
  if (!lints.length) {
    return `<div class="outline-empty" style="padding:12px">Clean pacing — no dense action blocks or style warnings detected.</div>`;
  }
  return (
    `<div class="card-list">` +
    lints
      .map(
        (l) => `
      <div class="item-card" data-jump-line="${l.line}">
        <div class="item-card-top">
          <span class="item-card-cat">${esc(l.kind.toUpperCase())}</span>
          <span class="page-pill">Ln ${l.line}</span>
        </div>
        <div class="item-card-desc">${esc(l.message)}</div>
      </div>`
      )
      .join("") +
    `</div>`
  );
}

function esc(s) {
  return String(s || "")
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");
}
