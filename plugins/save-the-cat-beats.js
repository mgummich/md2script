// Built-in Plugin: Structural 15-Beat Pacing Calculator
window.Md2ScriptPlugins.register({
  id: "save-the-cat-beats",
  name: "15-Beat Structure Pacing Check",
  description: "Maps your current page count onto classic feature/pilot structural beats.",
  run(ctx) {
    const pages = Math.max(1, ctx.laidOut?.stats?.page_count || 110);
    const scale = (p) => Math.max(1, Math.round((p / 110) * pages));
    const beats = [
      ["Opening Image", scale(1)],
      ["Theme Stated", scale(5)],
      ["Catalyst", scale(12)],
      ["Debate", scale(18)],
      ["Break Into Act II", scale(25)],
      ["B-Story", scale(30)],
      ["Fun & Games", scale(40)],
      ["Midpoint", scale(55)],
      ["Bad Guys Close In", scale(68)],
      ["All Is Lost", scale(75)],
      ["Dark Night of the Soul", scale(80)],
      ["Break Into Act III", scale(85)],
      ["Finale", scale(98)],
      ["Final Image", pages],
    ];
    const html = `<div style="display:grid;gap:6px">` +
      beats.map(([name, pg]) =>
        `<div style="display:flex;justify-content:space-between;padding:6px 9px;background:var(--bg-app);border:1px solid var(--border);border-radius:5px">
          <strong>${name}</strong><span style="font-family:var(--font-editor);color:var(--accent)">Target p. ${pg}</span>
        </div>`
      ).join("") + `</div>`;
    ctx.showModal(`15-Beat Calculator (${pages} pg draft)`, html);
  }
});
