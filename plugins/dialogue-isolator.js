// Built-in Plugin: Character Dialogue Voice Isolator (Beat Dialogue Editor style)
window.Md2ScriptPlugins.register({
  id: "dialogue-isolator",
  name: "Character Dialogue Isolator",
  description: "Review all lines spoken by a single character back-to-back to polish voice consistency.",
  run(ctx) {
    const chars = ctx.laidOut?.stats?.characters || [];
    if (!chars.length) {
      ctx.toast("No character dialogue cues found yet.");
      return;
    }
    const runs = [];
    for (const pg of (ctx.laidOut?.pages || [])) {
      let currentSpeaker = null;
      for (const r of pg.runs) {
        const txt = r.spans.map(s => s.text).join("");
        if (r.role.includes("character")) {
          currentSpeaker = txt.split("(")[0].trim().toUpperCase();
        } else if (r.role.includes("dialogue") && currentSpeaker) {
          runs.push({ speaker: currentSpeaker, text: txt, line: r.source_line, page: pg.page_number });
        }
      }
    }
    const options = chars.map(c => `<option value="${c.name}">${c.name} (${c.cues} cues)</option>`).join("");
    const html = `
      <div style="display:flex;flex-direction:column;gap:10px">
        <select id="plug-dial-select" class="input-compact">${options}</select>
        <div id="plug-dial-list" style="max-height:52vh;overflow:auto;display:flex;flex-direction:column;gap:6px"></div>
      </div>`;
    ctx.showModal("Character Dialogue Isolator", html);
    const renderFor = (who) => {
      const box = document.getElementById("plug-dial-list");
      const filtered = runs.filter(r => r.speaker === who);
      box.innerHTML = filtered.map(r =>
        `<div class="item-card" data-jump="${r.line || 1}">
          <div class="item-card-top"><span style="color:var(--accent);font-family:var(--font-editor)">p.${r.page} · Ln ${r.line || "?"}</span></div>
          <div style="font-family:var(--font-script);font-size:12.5px">${ctx.escapeHtml(r.text)}</div>
        </div>`
      ).join("");
      box.querySelectorAll("[data-jump]").forEach(el => {
        el.addEventListener("click", () => {
          ctx.closeModal();
          ctx.jumpToLine(Number(el.dataset.jump));
        });
      });
    };
    const sel = document.getElementById("plug-dial-select");
    sel.addEventListener("change", () => renderFor(sel.value));
    renderFor(chars[0].name);
  }
});
