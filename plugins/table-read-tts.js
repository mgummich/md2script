// Built-in Plugin: Browser Table Read (Speech Synthesis)
window.Md2ScriptPlugins.register({
  id: "table-read-tts",
  name: "Table Read Aloud (TTS)",
  description: "Speaks screenplay action and dialogue aloud from your current cursor line.",
  run(ctx) {
    if (!("speechSynthesis" in window)) {
      ctx.toast("Web Speech API not supported in this browser.");
      return;
    }
    if (window.speechSynthesis.speaking) {
      window.speechSynthesis.cancel();
      ctx.toast("Stopped Table Read.");
      return;
    }
    const startLine = ctx.activeLine || 1;
    const lines = ctx.getContent().split("\n").slice(startLine - 1, startLine + 45);
    const cleaned = lines.filter(l => !l.trim().startsWith("[[") && !l.trim().startsWith("=")).join(" ");
    const utter = new SpeechSynthesisUtterance(cleaned);
    utter.rate = 1.02;
    window.speechSynthesis.speak(utter);
    ctx.toast(`Table Read started from line ${startLine} (run plugin again to stop)`);
  }
});
