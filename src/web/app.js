import { renderCorkboard, formatEighthsJs, resolveTagColor, walkOutline } from "./corkboard.js";
import { renderTimeline, syncTimelineActiveLine } from "./timeline.js";
import { renderAnalyticsDashboard } from "./analytics.js";
import { renderOverviewGrid } from "./overview.js";
import { RoomSync } from "./crdt_client.js";
import { preloadWasmEngine, wasmParseOffline, wasmRenderPdfOffline } from "./wasm_client.js";
import {
  escapeHtml,
  setApiFetch,
  createPluginRegistry,
  showModal,
  closeModal,
  openNameDatabaseModal,
  openLookupModal,
  openTitlePageBuilderModal,
  openThemeBuilderModal,
  openRenameCharacterModal,
  openProductionModal,
  openSidesModal,
  openSprintsModal,
  openCommandPalette,
  openWorkspaceSearchModal,
  openLoginModal,
  openUsersAndSharesModal,
} from "./modals.js";

const FOUNTAIN_GUIDE_ITEMS = [
  {
    title: "Title Page Metadata",
    snippet: "Title:\n    _**UNTITLED PROJECT**_\nCredit: Written by\nAuthor: Your Name\nDraft date: First Draft\n\n",
    code: "Title:\n    _**PROJECT TITLE**_\nCredit: Written by\nAuthor: Jane Doe",
  },
  {
    title: "Acts, Synopses, Colors & Storylines",
    snippet: "\n# Act II\n= Protagonist enters the unknown.\n[[color: amber]]\n[[storyline: A-Plot]]\n",
    code: "# Act I\n= Scene or act synopsis\n[[color: blue]] [[storyline: Mystery]]",
  },
  {
    title: "Scene Slugs, Numbers & OMITTED",
    snippet: "\nINT. OBSERVATORY DOME - NIGHT #12#\n\n",
    code: "INT. COFFEE SHOP - DAY #12A#\n.FORCED HEADING\nOMITTED",
  },
  {
    title: "Character, Parenthetical & Dual (^)",
    snippet: "\nELENA\n(quietly)\nCut the power!\n\nTOMAS ^\nIt's locked!\n",
    code: "ELENA\n(whispering)\nSpeech.\n\n@McCLANE ^\nDual column!",
  },
  {
    title: "Reviews, Notes & Boneyard",
    snippet: " [[review: Check pacing here]] ",
    code: "[[Writer note]]\n[[review: Table read comment]]\n/* Cut boneyard */",
  },
];

/** The server only accepts hex colors. */
const PEER_COLORS = ["#ff6b6b", "#ffa94d", "#ffd43b", "#69db7c", "#38d9a9", "#4dabf7", "#9775fa", "#f783ac"];

const state = {
  currentId: "the-glass-horizon",
  /** The editor text has no file yet, so the first save creates one. */
  isNew: true,
  dirty: false,
  layoutView: "studio",
  showTimeline: false,
  laidOut: null,
  analytics: null,
  grammar: null,
  grammarMode: "off",
  meta: {
    project: "Feature Films",
    shelf: [],
    lookbook_md: "# Project Lookbook & Bible\n\nWrite series rules, tone notes, and upload moodboard images.\n",
    character_groups: {},
    review_threads: [],
    custom_pages: [],
    custom_themes: [],
  },
  /** Metadata as last seen on the server; edits are merged relative to it. */
  metaBase: null,
  metaDirty: false,
  compareSnapshotId: null,
  sidesFilter: {
    highlight_character: null,
    only_character: null,
    only_scenes: [],
  },
  templates: [],
  savedScripts: [],
  activeLine: 1,
  zoomMode: "0.95",
  parseTimer: null,
  parseSeq: 0,
  metaSaveTimer: null,
  autosaveTimer: null,
  crashStashTimer: null,
  lastOutlineKey: "",
  lastTimelineKey: "",
  hlCache: {
    lines: [],
    roles: [],
    innerByLine: [],
    fullHtmls: [],
    classes: [],
    styles: [],
    revKey: "",
    peerKey: "",
    grammarMode: "off",
  },
  // Auth
  authToken: localStorage.getItem("md2script-auth-token") || "",
  authUser: localStorage.getItem("md2script-auth-user") || "",
  authRole: localStorage.getItem("md2script-auth-role") || "admin",
  loginPromptOpen: false,
  // Undo / Redo Stack
  undoStack: [],
  redoStack: [],
  lastTypingSnapMs: 0,
  // Outline Drag & Drop
  draggingOutlineNode: null,
  // Find & Replace
  findMatches: [],
  findIndex: -1,
  // Autocomplete
  acItems: [],
  acIndex: 0,
  acReplaceRange: null,
  // Writing Sprint
  sprintTimer: null,
  sprintEndMs: 0,
  sprintDurationMin: 0,
  sprintStartWords: 0,
  // WebSocket Co-Editing (Character-Level RGA CRDT + 3-Way Merge + Remote Cursors)
  room: null,
  openRequest: 0,
  clientId: Math.random().toString(36).slice(2, 10),
  peerColor: PEER_COLORS[Math.floor(Math.random() * PEER_COLORS.length)],
  peerCursors: [],
  cursorBroadcastTimer: null,
  // Virtualized 60-FPS Page Preview Window
  virtualPreview: {
    laid: null,
    scale: 0.95,
    wmText: "",
    shells: [],
    mounted: new Set(),
    rafPending: false,
  },
};

const els = {
  workspace: document.getElementById("workspace"),
  timelineDock: document.getElementById("timeline-dock"),
  projectInput: document.getElementById("project-name-input"),
  slugInput: document.getElementById("script-slug-input"),
  saveStatus: document.getElementById("save-status"),
  collabPill: document.getElementById("collab-pill"),
  sprintPill: document.getElementById("btn-sprint-pill"),
  editorStage: document.getElementById("editor-stage"),
  editor: document.getElementById("editor-textarea"),
  backdrop: document.getElementById("editor-backdrop"),
  acPopup: document.getElementById("autocomplete-popup"),
  outlineTree: document.getElementById("outline-tree"),
  outlineFilter: document.getElementById("outline-filter"),
  shelfList: document.getElementById("shelf-list"),
  reviewsList: document.getElementById("reviews-list"),
  savedList: document.getElementById("saved-scripts-list"),
  templatesList: document.getElementById("templates-list"),
  guideList: document.getElementById("guide-list"),
  previewScroll: document.getElementById("preview-scroll"),
  previewPages: document.getElementById("preview-pages"),
  previewPageIndicator: document.getElementById("preview-page-indicator"),
  sidesActivePill: document.getElementById("sides-active-pill"),
  zoomSelect: document.getElementById("zoom-select"),
  cursorPos: document.getElementById("cursor-pos"),
  activeSceneLabel: document.getElementById("active-scene-label"),
  compareBadge: document.getElementById("compare-badge"),
  quickMetrics: document.getElementById("quick-metrics"),
  engineLatency: document.getElementById("engine-latency"),
  castQuickbar: document.getElementById("cast-quickbar"),
  grammarBar: document.getElementById("grammar-bar"),
  recoveryBar: document.getElementById("recovery-bar"),
  findBar: document.getElementById("find-replace-bar"),
  findInput: document.getElementById("find-input"),
  replaceInput: document.getElementById("replace-input"),
  findScope: document.getElementById("find-scope"),
  findCase: document.getElementById("find-case"),
  findRegex: document.getElementById("find-regex"),
  findCount: document.getElementById("find-count"),
  paneOverview: document.getElementById("pane-overview"),
  paneCorkboard: document.getElementById("pane-corkboard"),
  paneAnalytics: document.getElementById("pane-analytics"),
  paneLookbook: document.getElementById("pane-lookbook"),
  lookbookTextarea: document.getElementById("lookbook-textarea"),
  lookbookRendered: document.getElementById("lookbook-rendered"),
  formatPopover: document.getElementById("format-popover"),
  exportPopover: document.getElementById("export-popover"),
  pluginsPopover: document.getElementById("plugins-popover"),
  toast: document.getElementById("toast"),
};

function showToast(msg) {
  els.toast.textContent = msg;
  els.toast.classList.remove("hidden");
  clearTimeout(showToast._t);
  showToast._t = setTimeout(() => els.toast.classList.add("hidden"), 2500);
}

function setAuthSession(data) {
  state.authToken = data?.token || "";
  state.authUser = data?.username || "";
  state.authRole = data?.role || "admin";
  if (state.authToken) {
    localStorage.setItem("md2script-auth-token", state.authToken);
    localStorage.setItem("md2script-auth-user", state.authUser);
    localStorage.setItem("md2script-auth-role", state.authRole);
  } else {
    localStorage.removeItem("md2script-auth-token");
    localStorage.removeItem("md2script-auth-user");
    localStorage.removeItem("md2script-auth-role");
  }
}

async function apiFetch(url, opts = {}) {
  const headers = new Headers(opts.headers || {});
  if (state.authToken && !headers.has("Authorization")) {
    headers.set("Authorization", `Bearer ${state.authToken}`);
  }
  const res = await window.fetch(url, { ...opts, headers });
  if (res.status === 401 && !state.loginPromptOpen) {
    state.loginPromptOpen = true;
    openLoginModal(async (authData) => {
      state.loginPromptOpen = false;
      setAuthSession(authData);
      showToast(`Signed in as ${authData.username} (${authData.role})`);
      await loadTemplatesAndLibrary();
      connectFileWatcherSse();
      const current = state.savedScripts.find((s) => s.id === state.currentId);
      const next = current || state.savedScripts[0];
      if (next) await openSavedScript(next.id);
    });
  }
  return res;
}
setApiFetch(apiFetch);

/** Run calls one after another, so that a later save never overtakes an earlier one. */
function serialized(task) {
  let last = Promise.resolve();
  return (...args) => {
    const run = last.then(() => task(...args));
    last = run.catch((e) => console.error(e));
    return last;
  };
}

/** Asset URL -> promise of a data URL. Asset names are unique, so entries never go stale. */
const assetDataUrls = new Map();

function toDataUrl(blob) {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(reader.result);
    reader.onerror = () => reject(reader.error);
    reader.readAsDataURL(blob);
  });
}

/**
 * `<img>` cannot send the login token, so uploaded images are fetched with it instead.
 * A blob URL would belong to our origin: opening an SVG through it could run its scripts here.
 */
async function setImageSource(img, src) {
  if (!state.authToken || !src.startsWith("/api/assets/")) {
    img.src = src;
    return;
  }
  if (!assetDataUrls.has(src)) {
    assetDataUrls.set(
      src,
      apiFetch(src).then(async (res) => {
        if (!res.ok) throw new Error(`${src}: ${res.status}`);
        return toDataUrl(await res.blob());
      })
    );
  }
  try {
    img.src = await assetDataUrls.get(src);
  } catch (_) {
    assetDataUrls.delete(src);
  }
}

function getLayoutOptions() {
  const wm = document.getElementById("opt-watermark").value.trim();
  const revColor = document.getElementById("opt-rev-color").value;
  return {
    paper_size: document.getElementById("opt-paper").value,
    script_mode: document.getElementById("opt-mode").value,
    include_title_page: document.getElementById("opt-title-page").checked,
    show_scene_numbers: document.getElementById("opt-scene-numbers").checked,
    scene_continued: document.getElementById("opt-scene-continued").checked,
    bold_scene_headings: document.getElementById("opt-bold-headings").checked,
    auto_contd: document.getElementById("opt-auto-contd").checked,
    colored_pages: document.getElementById("opt-colored-pages").checked,
    changed_pages_only: document.getElementById("opt-changed-only").checked,
    include_sections: document.getElementById("opt-include-sections").checked,
    include_synopses: document.getElementById("opt-include-synopses").checked,
    include_notes: document.getElementById("opt-include-notes").checked,
    revision_color: revColor || null,
    revision_date: revColor ? new Date().toISOString().slice(0, 10) : null,
    watermark: wm || null,
    only_scenes: state.sidesFilter.only_scenes,
    only_character: state.sidesFilter.only_character,
    highlight_character: state.sidesFilter.highlight_character,
    lock_pages: document.getElementById("opt-lock-pages").checked,
    justify_prose: document.getElementById("opt-justify-prose").checked,
    custom_pages: state.meta.custom_pages || [],
  };
}

/* UNIFIED FOUNTAIN LINE CLASSIFIER (SHARED BY SYNTAX HIGHLIGHTER & SCOPED FIND/REPLACE) */
const TITLE_KEY_RE = /^[A-Za-z][A-Za-z0-9 _-]{0,30}:/;
const TITLE_TRANS_RE = /^(FADE IN:|.* TO:)$/i;
const PAGE_BREAK_RE = /^\s*={3,}\s*$/;
const SECTION_LINE_RE = /^\s*#{1,6}(?!.*#\s*$)/;
const SYNOPSIS_LINE_RE = /^\s*=(?!=)/;
const LYRIC_LINE_RE = /^\s*~/;
const FORCED_SLUG_RE = /^\s*\.[A-Za-z0-9]/;
const STD_SLUG_RE = /^\s*(INT\.\/EXT\.|INT\/EXT\.?|I\/E\.?|INT\.|EXT\.|EST\.)(\s|$)/i;
const FORCED_TRANS_RE = /^\s*>/;
const STD_TRANS_RE = /^[A-Z0-9 '".-]+TO:$/;
const FORCED_CHAR_RE = /^\s*@/;
const STD_CHAR_RE = /^[A-Z0-9 '.\-]+(\s*\(.*\))?(\s*\^)?$/;
const HAS_UPPER_RE = /[A-Z]/;
const PAREN_LINE_RE = /^\s*\(.*\)\s*$/;
const INLINE_EMPH_RE = /(\*{1,3}[^*\n]+\*{1,3}|_[^_\n]+_)/g;

function classifyFountainLines(lines) {
  const roles = new Array(lines.length);
  let inBoneyard = false;
  let inTitle = true;
  let sawNonBlank = false;
  let inDialogue = false;

  for (let i = 0; i < lines.length; i++) {
    const raw = lines[i];
    const trimmed = raw.trim();
    const prevBlank = i === 0 || lines[i - 1].trim() === "";
    const nextBlank = i + 1 >= lines.length || lines[i + 1].trim() === "";

    if (!sawNonBlank && trimmed !== "") {
      sawNonBlank = true;
      if (!TITLE_KEY_RE.test(raw) || TITLE_TRANS_RE.test(trimmed)) {
        inTitle = false;
      }
    } else if (sawNonBlank && inTitle && trimmed === "") {
      inTitle = false;
    }

    if (inBoneyard) {
      const closes = raw.includes("*/");
      if (closes) inBoneyard = false;
      roles[i] = closes ? "boneyard_close" : "boneyard";
      continue;
    }
    if (trimmed === "") {
      inDialogue = false;
      roles[i] = "blank";
      continue;
    }
    if (trimmed.startsWith("/*")) {
      if (!raw.includes("*/")) inBoneyard = true;
      roles[i] = "boneyard";
      continue;
    }

    if (inTitle) {
      roles[i] = "title";
    } else if (PAGE_BREAK_RE.test(raw)) {
      inDialogue = false;
      roles[i] = "break";
    } else if (SECTION_LINE_RE.test(raw)) {
      inDialogue = false;
      roles[i] = "section";
    } else if (SYNOPSIS_LINE_RE.test(raw)) {
      inDialogue = false;
      roles[i] = "synopsis";
    } else if (LYRIC_LINE_RE.test(raw)) {
      roles[i] = "lyric";
    } else if (prevBlank && (FORCED_SLUG_RE.test(raw) || STD_SLUG_RE.test(raw))) {
      inDialogue = false;
      roles[i] = "slug";
    } else if (FORCED_TRANS_RE.test(raw) || (prevBlank && nextBlank && STD_TRANS_RE.test(trimmed))) {
      inDialogue = false;
      roles[i] = "transition";
    } else if (
      prevBlank &&
      !nextBlank &&
      (FORCED_CHAR_RE.test(raw) || (STD_CHAR_RE.test(trimmed) && HAS_UPPER_RE.test(trimmed)))
    ) {
      inDialogue = true;
      roles[i] = "character";
    } else if (inDialogue && PAREN_LINE_RE.test(raw)) {
      roles[i] = "paren";
    } else if (inDialogue) {
      roles[i] = "dialogue";
    } else {
      roles[i] = "action";
    }

    // Track unclosed inline `/*` boneyard opened mid-line
    const openIdx = raw.lastIndexOf("/*");
    if (openIdx !== -1 && raw.indexOf("*/", openIdx + 2) === -1) {
      inBoneyard = true;
    }
  }
  return roles;
}

function sanitizeHexColor(raw) {
  const s = String(raw || "").trim();
  return /^#(?:[0-9a-fA-F]{3}|[0-9a-fA-F]{6})$/.test(s) ? s : "#5cc8ff";
}

function renderLineRoleInner(raw, role) {
  if (!raw) return "";
  switch (role) {
    case "blank":
      return escapeHtml(raw);
    case "boneyard":
      return `<span class="tok-boneyard">${escapeHtml(raw)}</span>`;
    case "boneyard_close": {
      const closeIdx = raw.indexOf("*/");
      return `<span class="tok-boneyard">${escapeHtml(raw.slice(0, closeIdx + 2))}</span>${highlightInline(raw.slice(closeIdx + 2))}`;
    }
    case "title": {
      const colon = raw.indexOf(":");
      if (colon > 0 && !raw.startsWith(" ") && !raw.startsWith("\t")) {
        return `<span class="tok-title-key">${escapeHtml(raw.slice(0, colon + 1))}</span>${highlightInline(raw.slice(colon + 1))}`;
      }
      return highlightInline(raw);
    }
    case "break":
      return `<span class="tok-break">${escapeHtml(raw)}</span>`;
    case "section":
      return `<span class="tok-section">${escapeHtml(raw)}</span>`;
    case "synopsis":
      return `<span class="tok-synopsis">${escapeHtml(raw)}</span>`;
    case "lyric":
      return `<span class="tok-lyric">${escapeHtml(raw)}</span>`;
    case "slug":
      return `<span class="tok-slug">${escapeHtml(raw)}</span>`;
    case "transition":
      return `<span class="tok-trans">${escapeHtml(raw)}</span>`;
    case "character":
      return `<span class="tok-char">${escapeHtml(raw)}</span>`;
    case "paren":
      return `<span class="tok-paren">${escapeHtml(raw)}</span>`;
    default:
      return highlightInline(raw);
  }
}

/* INCREMENTAL SYNTAX HIGHLIGHTING + FOCUS MODE + REVISION LINE MARKERS */
function renderSyntaxHighlight(text, activeLine) {
  const lines = text.split("\n");
  const n = lines.length;
  const roles = classifyFountainLines(lines);
  const revList = state.laidOut?.changed_lines || [];
  const revKey = revList.join(",");
  const revSet = revList.length ? new Set(revList) : null;

  let peersByLine = null;
  let peerKey = "";
  for (const pc of state.peerCursors || []) {
    if (pc.client_id !== state.clientId && pc.line >= 1) {
      if (!peersByLine) peersByLine = new Map();
      const arr = peersByLine.get(pc.line) || [];
      arr.push(pc);
      peersByLine.set(pc.line, arr);
      peerKey += `${pc.line}:${pc.client_id}:${pc.color}:${pc.username}|`;
    }
  }

  const cache = state.hlCache;
  const oldLines = cache.lines;
  const oldLen = oldLines.length;
  const canReuseInner = cache.grammarMode === state.grammarMode && oldLen > 0;

  let linePre = 0;
  let lineSuf = 0;
  if (canReuseInner) {
    const minL = oldLen < n ? oldLen : n;
    while (linePre < minL && oldLines[linePre] === lines[linePre] && cache.roles[linePre] === roles[linePre]) {
      linePre++;
    }
    const maxSuf = minL - linePre;
    while (
      lineSuf < maxSuf &&
      oldLines[oldLen - 1 - lineSuf] === lines[n - 1 - lineSuf] &&
      cache.roles[oldLen - 1 - lineSuf] === roles[n - 1 - lineSuf]
    ) {
      lineSuf++;
    }
  }

  const newInners = new Array(n);
  const newFullHtmls = new Array(n);
  const newClasses = new Array(n);
  const newStyles = new Array(n);

  for (let i = 0; i < n; i++) {
    const ln = i + 1;
    const raw = lines[i];
    let inner;
    if (canReuseInner && i < linePre) {
      inner = cache.innerByLine[i];
    } else if (canReuseInner && i >= n - lineSuf) {
      inner = cache.innerByLine[oldLen - (n - i)];
    } else {
      inner = renderLineRoleInner(raw, roles[i]);
    }
    newInners[i] = inner;

    let cls = "hl-line";
    if (ln === activeLine) cls += " active-line";
    else if (Math.abs(ln - activeLine) <= 3) cls += " focus-near";
    if (revSet && revSet.has(ln)) cls += " revised-line";

    let styleVal = "";
    let peerFlags = "";
    const linePeers = peersByLine?.get(ln);
    if (linePeers?.length) {
      cls += " peer-cursor-line";
      styleVal = `--peer-col:${sanitizeHexColor(linePeers[0].color)}`;
      peerFlags = linePeers
        .map(
          (p) =>
            `<span class="peer-cursor-flag" style="--peer-col:${sanitizeHexColor(p.color)}">${escapeHtml(p.username || "Peer")}</span>`
        )
        .join("");
    }

    const suffix = i + 1 < n ? "\n" : n > 1 && raw === "" ? " " : "";
    newClasses[i] = cls;
    newStyles[i] = styleVal;
    newFullHtmls[i] = inner + peerFlags + suffix;
  }

  const children = els.backdrop.children;
  const domLen = children.length;

  if (domLen === 0 || domLen !== cache.fullHtmls.length || Math.abs(n - domLen) > 600) {
    const htmlParts = new Array(n);
    for (let i = 0; i < n; i++) {
      const styleAttr = newStyles[i] ? ` style="${newStyles[i]}"` : "";
      htmlParts[i] = `<span class="${newClasses[i]}"${styleAttr}>${newFullHtmls[i]}</span>`;
    }
    els.backdrop.innerHTML = htmlParts.join("");
  } else {
    let domPre = 0;
    const minD = domLen < n ? domLen : n;
    while (
      domPre < minD &&
      cache.fullHtmls[domPre] === newFullHtmls[domPre] &&
      cache.classes[domPre] === newClasses[domPre] &&
      cache.styles[domPre] === newStyles[domPre]
    ) {
      domPre++;
    }
    let domSuf = 0;
    const maxDSuf = minD - domPre;
    while (
      domSuf < maxDSuf &&
      cache.fullHtmls[domLen - 1 - domSuf] === newFullHtmls[n - 1 - domSuf] &&
      cache.classes[domLen - 1 - domSuf] === newClasses[n - 1 - domSuf] &&
      cache.styles[domLen - 1 - domSuf] === newStyles[n - 1 - domSuf]
    ) {
      domSuf++;
    }

    const oldMid = domLen - domPre - domSuf;
    const newMid = n - domPre - domSuf;
    const sharedMid = oldMid < newMid ? oldMid : newMid;

    for (let k = 0; k < sharedMid; k++) {
      const idx = domPre + k;
      const el = children[idx];
      if (cache.classes[idx] !== newClasses[idx]) el.className = newClasses[idx];
      if (cache.styles[idx] !== newStyles[idx]) {
        if (newStyles[idx]) el.setAttribute("style", newStyles[idx]);
        else el.removeAttribute("style");
      }
      if (cache.fullHtmls[idx] !== newFullHtmls[idx]) el.innerHTML = newFullHtmls[idx];
    }

    if (newMid > oldMid) {
      const frag = document.createDocumentFragment();
      for (let k = sharedMid; k < newMid; k++) {
        const idx = domPre + k;
        const sp = document.createElement("span");
        sp.className = newClasses[idx];
        if (newStyles[idx]) sp.setAttribute("style", newStyles[idx]);
        sp.innerHTML = newFullHtmls[idx];
        frag.appendChild(sp);
      }
      els.backdrop.insertBefore(frag, children[domPre + sharedMid] || null);
    } else if (oldMid > newMid) {
      const toRemove = oldMid - newMid;
      const removeAt = domPre + sharedMid;
      for (let r = 0; r < toRemove; r++) {
        children[removeAt]?.remove();
      }
    }
  }

  state.hlCache = {
    lines,
    roles,
    innerByLine: newInners,
    fullHtmls: newFullHtmls,
    classes: newClasses,
    styles: newStyles,
    revKey,
    peerKey,
    grammarMode: state.grammarMode,
  };
}

function highlightInline(raw) {
  if (!raw) return "";
  let out = "";
  if (!raw.includes("/*") && !raw.includes("[[")) {
    out = escapeHtml(raw);
  } else {
    let i = 0;
    while (i < raw.length) {
      const nextBone = raw.indexOf("/*", i);
      const nextNote = raw.indexOf("[[", i);
      let nextSpecial = -1;
      let isBone = false;
      if (nextBone !== -1 && (nextNote === -1 || nextBone <= nextNote)) {
        nextSpecial = nextBone;
        isBone = true;
      } else if (nextNote !== -1) {
        nextSpecial = nextNote;
      }
      if (nextSpecial === -1) {
        out += escapeHtml(raw.slice(i));
        break;
      }
      if (nextSpecial > i) {
        out += escapeHtml(raw.slice(i, nextSpecial));
      }
      if (isBone) {
        const end = raw.indexOf("*/", nextSpecial + 2);
        if (end === -1) {
          out += `<span class="tok-boneyard">${escapeHtml(raw.slice(nextSpecial))}</span>`;
          break;
        }
        out += `<span class="tok-boneyard">${escapeHtml(raw.slice(nextSpecial, end + 2))}</span>`;
        i = end + 2;
      } else {
        const end = raw.indexOf("]]", nextSpecial + 2);
        const sliceEnd = end === -1 ? raw.length : end + 2;
        out += `<span class="tok-note">${escapeHtml(raw.slice(nextSpecial, sliceEnd))}</span>`;
        i = sliceEnd;
      }
    }
  }
  let formatted =
    out.includes("*") || out.includes("_")
      ? out.replace(INLINE_EMPH_RE, '<span class="tok-emph">$1</span>')
      : out;
  if (state.grammarMode !== "off") {
    formatted = applyGrammarPosHighlight(formatted, state.grammarMode);
  }
  return formatted;
}

const JS_NON_ADV_LY = new Set(["family", "only", "early", "belly", "rally", "tally", "ally", "bully", "holy", "ugly", "lonely", "friendly", "likely", "lovely", "silly", "supply", "reply", "apply", "fly", "july"]);
const JS_WEAK_VERBS = new Set(["am", "is", "are", "was", "were", "be", "been", "being", "seem", "seems", "seemed", "feel", "feels", "felt", "start", "starts", "started", "begin", "begins", "began", "try", "tries", "tried", "have", "has", "had", "do", "does", "did", "go", "goes", "went", "get", "gets", "got"]);
const JS_VERBS = new Set(["run", "runs", "walk", "walks", "look", "looks", "stare", "stares", "turn", "turns", "open", "opens", "close", "closes", "pull", "pulls", "push", "pushes", "grab", "grabs", "hold", "holds", "drop", "drops", "cut", "cuts", "break", "breaks", "watch", "watches", "stand", "stands", "sit", "sits", "speak", "speaks", "whisper", "whispers", "shout", "shouts", "reach", "reaches", "step", "steps", "enter", "enters", "leave", "leaves", "fall", "falls", "rise", "rises", "burn", "burns", "shine", "shines", "slice", "slices", "trace", "traces", "warm", "warms", "set", "sets", "slosh", "sloshes", "shear", "shears", "creep", "creeps", "cast", "casts", "fracture", "fractures", "repeat", "repeats", "vibrate", "vibrates", "race", "races"]);
const JS_ADJECTIVES = new Set(["cold", "dark", "bright", "pale", "red", "blue", "green", "white", "black", "amber", "violet", "sharp", "low", "high", "deep", "ancient", "thick", "thin", "lone", "endless", "circular", "tin", "orange", "metallic", "silent", "quiet", "loud", "empty", "full", "dead", "live", "wet", "dry", "heavy", "light", "broken", "warm", "hot", "long", "short"]);
const JS_STOPWORDS = new Set(["the", "a", "an", "and", "or", "but", "in", "on", "at", "to", "for", "of", "with", "by", "from", "up", "down", "into", "over", "under", "across", "through", "beneath", "toward", "around", "as", "if", "that", "this", "these", "those", "it", "its", "he", "him", "his", "she", "her", "hers", "they", "them", "their", "we", "us", "our", "you", "your", "i", "me", "my", "who", "what", "where", "when", "why", "how", "not", "no", "then", "than", "out"]);

const JS_DETERMINERS = new Set(["the", "a", "an", "this", "that", "these", "those", "my", "your", "his", "her", "its", "our", "their", "every", "each", "some", "any", "no", "another"]);
const JS_PREPOSITIONS = new Set(["in", "on", "at", "into", "from", "of", "with", "without", "under", "over", "through", "by", "for", "across", "behind", "beneath", "toward", "around", "inside", "outside"]);
const JS_MODALS = new Set(["will", "would", "can", "could", "shall", "should", "may", "might", "must", "do", "does", "did", "let's", "please"]);
const JS_SUBJ_PRON = new Set(["i", "you", "he", "she", "we", "they", "who"]);
const JS_HOMOGRAPHS = new Set(["watch", "watches", "light", "lights", "run", "runs", "cut", "cuts", "break", "breaks", "look", "looks", "sound", "sounds", "turn", "turns", "step", "steps", "hold", "holds", "drop", "drops", "call", "calls", "walk", "walks", "drive", "drives", "fight", "fights", "smile", "smiles", "frown", "frowns", "fall", "falls", "rise", "rises", "play", "plays", "work", "works"]);

function classifyPosJs(word, prevPos = null, prevWord = "", nextWord = "", atClauseStart = false) {
  const l = word.toLowerCase();
  if (JS_STOPWORDS.has(l) || JS_MODALS.has(l)) return null;
  if (JS_WEAK_VERBS.has(l)) return "weak_verb";
  if ((l.endsWith("ly") && l.length > 4 && !JS_NON_ADV_LY.has(l)) || ["very", "quite", "rather", "almost", "always", "never", "already", "just", "suddenly"].includes(l)) return "adverb";

  const prevDet = JS_DETERMINERS.has(prevWord);
  const prevPrep = JS_PREPOSITIONS.has(prevWord);
  const nextIsNounCand = nextWord && !JS_STOPWORDS.has(nextWord) && !JS_PREPOSITIONS.has(nextWord) && !JS_MODALS.has(nextWord) && !JS_WEAK_VERBS.has(nextWord);

  if (prevDet || prevPos === "adjective" || prevPrep) {
    if (nextIsNounCand && (JS_ADJECTIVES.has(l) || (l.length > 4 && (l.endsWith("ed") || l.endsWith("en"))))) return "adjective";
    if (JS_HOMOGRAPHS.has(l) || JS_ADJECTIVES.has(l)) return "noun";
  }
  if ((prevWord === "to" || JS_MODALS.has(prevWord) || JS_SUBJ_PRON.has(prevWord) || prevPos === "adverb") && (JS_HOMOGRAPHS.has(l) || JS_VERBS.has(l))) {
    return "verb";
  }
  if (atClauseStart && (JS_DETERMINERS.has(nextWord) || JS_PREPOSITIONS.has(nextWord) || nextWord === "to") && (JS_HOMOGRAPHS.has(l) || JS_VERBS.has(l))) {
    return "verb";
  }
  if (JS_VERBS.has(l) || (l.length > 5 && (l.endsWith("ing") || l.endsWith("ed") || l.endsWith("ize")))) return "verb";
  if (JS_ADJECTIVES.has(l) || (l.length > 5 && (l.endsWith("ous") || l.endsWith("ful") || l.endsWith("less") || l.endsWith("ive") || l.endsWith("able") || l.endsWith("ible") || l.endsWith("ic")))) return "adjective";
  if (l.length >= 3) return "noun";
  return null;
}

const HTML_TAG_SPLIT_RE = /(<[^>]+>)/g;
const POS_WORD_TOKEN_RE = /\b([A-Za-z]{1,})\b/g;
const CLAUSE_BREAK_RE = /[.!?;:—]/;

function applyGrammarPosHighlight(escapedHtml, mode) {
  return escapedHtml
    .split(HTML_TAG_SPLIT_RE)
    .map((chunk) => {
      if (!chunk || chunk.startsWith("<")) return chunk;
      const toks = Array.from(chunk.matchAll(POS_WORD_TOKEN_RE), (m) => ({
        word: m[1],
        lower: m[1].toLowerCase(),
        idx: m.index,
      }));
      if (!toks.length) return chunk;
      let out = "";
      let cursor = 0;
      let prevPos = null;
      for (let i = 0; i < toks.length; i++) {
        const t = toks[i];
        const between = chunk.slice(cursor, t.idx);
        const clauseStart = i === 0 || CLAUSE_BREAK_RE.test(between);
        if (clauseStart) prevPos = null;
        const prevW = i > 0 && !clauseStart ? toks[i - 1].lower : "";
        const nextW = i + 1 < toks.length ? toks[i + 1].lower : "";
        out += between;
        const pos = t.word.length >= 2 ? classifyPosJs(t.word, prevPos, prevW, nextW, clauseStart) : null;
        prevPos = pos;
        if (pos && (mode === "all" || mode === pos || (mode === "verb" && pos === "weak_verb"))) {
          out += `<span class="pos-${pos}">${t.word}</span>`;
        } else {
          out += t.word;
        }
        cursor = t.idx + t.word.length;
      }
      out += chunk.slice(cursor);
      return out;
    })
    .join("");
}

function renderGrammarBar() {
  if (state.grammarMode === "off" || !state.grammar) {
    els.grammarBar.classList.add("hidden");
    return;
  }
  const g = state.grammar;
  const topAdv = (g.top_adverbs || []).slice(0, 4).map(([w, c]) => `${w} (${c})`).join(", ");
  els.grammarBar.classList.remove("hidden");
  els.grammarBar.innerHTML = `
    <span class="pos-adverb" style="padding:1px 6px">Adverbs: ${g.adverb_count}</span>
    <span class="pos-weak_verb" style="padding:1px 6px">Weak Verbs: ${g.weak_verb_count}</span>
    <span class="pos-verb" style="padding:1px 6px">Verbs: ${g.verb_count}</span>
    <span class="pos-adjective" style="padding:1px 6px">Adjectives: ${g.adjective_count}</span>
    <span class="pos-noun" style="padding:1px 6px">Nouns: ${g.noun_count}</span>
    ${topAdv ? `<span class="cast-quick-label">Top -ly: ${escapeHtml(topAdv)}</span>` : ""}
  `;
}

/* SMART PREDICTIVE AUTOCOMPLETE */
function updateAutocomplete() {
  const pos = els.editor.selectionStart || 0;
  if (pos !== els.editor.selectionEnd) return hideAutocomplete();

  const val = els.editor.value;
  const lineStart = val.lastIndexOf("\n", pos - 1) + 1;
  const linePrefix = val.slice(lineStart, pos);
  const prevLineEnd = lineStart - 1;
  const prevLineStart = prevLineEnd > 0 ? val.lastIndexOf("\n", prevLineEnd - 1) + 1 : 0;
  const prevBlank = lineStart === 0 || val.slice(prevLineStart, Math.max(0, prevLineEnd)).trim() === "";

  const suggestions = [];

  // 1. Scene Heading autocomplete (`INT.` / `EXT.` / `I/E.`)
  const slugMatch = linePrefix.match(/^\s*(INT\.\/EXT\.|INT\/EXT\.|I\/E\.|INT\.|EXT\.)\s*(.*)$/i);
  if (prevBlank && slugMatch) {
    const envPrefix = slugMatch[1].toUpperCase();
    const typedLoc = slugMatch[2].toUpperCase();

    if (typedLoc.includes(" - ")) {
      const [locPart, todPart] = typedLoc.split(" - ");
      ["DAY", "NIGHT", "CONTINUOUS", "MOMENTS LATER", "DAWN", "DUSK", "LATER"]
        .filter((t) => t.startsWith(todPart.trim()) && t !== todPart.trim())
        .forEach((tod) => {
          suggestions.push({
            text: `${envPrefix} ${locPart.trim()} - ${tod}`,
            kind: "Time",
          });
        });
    } else {
      const knownLocs = (state.analytics?.locations || []).map((l) => l.location);
      const defaults = ["APARTMENT - DAY", "OFFICE - DAY", "STREET - NIGHT", "CAR (MOVING) - NIGHT"];
      const pool = Array.from(new Set([...knownLocs.map((l) => `${l} - DAY`), ...knownLocs.map((l) => `${l} - NIGHT`), ...defaults]));
      pool
        .filter((item) => !typedLoc || item.startsWith(typedLoc))
        .slice(0, 7)
        .forEach((item) => {
          suggestions.push({ text: `${envPrefix} ${item}`, kind: "Slug" });
        });
    }
  }
  // 2. Character Cue autocomplete (2+ uppercase chars after blank line)
  else if (prevBlank && /^[A-Z@][A-Z0-9 '.\-]{1,22}$/.test(linePrefix.trim()) && !linePrefix.trim().startsWith("INT") && !linePrefix.trim().startsWith("EXT")) {
    const q = linePrefix.trim().replace(/^@/, "").toUpperCase();
    const chars = (state.laidOut?.stats?.characters || []).map((c) => c.name);
    chars
      .filter((c) => c.startsWith(q) && c !== q)
      .slice(0, 5)
      .forEach((c) => {
        suggestions.push({ text: c, kind: "Cast" });
        suggestions.push({ text: `${c} (V.O.)`, kind: "V.O." });
      });
    if (chars.includes(q)) {
      ["(V.O.)", "(O.S.)", "(CONT'D)"].forEach((ext) => {
        suggestions.push({ text: `${q} ${ext}`, kind: "Ext" });
      });
    }
  }
  // 3. Transition autocomplete
  else if (prevBlank && /^(>|CUT|SMASH|DISS|FADE|MATCH)/i.test(linePrefix.trim())) {
    const q = linePrefix.trim().toUpperCase();
    ["CUT TO:", "SMASH CUT TO:", "MATCH CUT TO:", "DISSOLVE TO:", "> FADE IN:", "> FADE TO BLACK."]
      .filter((t) => t.startsWith(q) && t !== q)
      .forEach((t) => suggestions.push({ text: t, kind: "Trans" }));
  }

  if (!suggestions.length) return hideAutocomplete();

  state.acItems = suggestions.slice(0, 7);
  state.acIndex = 0;
  state.acReplaceRange = [lineStart, pos];

  const lineSpan = els.backdrop.children[state.activeLine - 1];
  const topPx = lineSpan
    ? Math.min(els.editorStage.clientHeight - 160, Math.max(24, lineSpan.offsetTop - els.editor.scrollTop + 24))
    : 44;
  els.acPopup.style.top = `${topPx}px`;
  drawAutocompleteList();
  els.acPopup.classList.remove("hidden");
}

function drawAutocompleteList() {
  els.acPopup.innerHTML = state.acItems
    .map(
      (it, idx) => `
      <div class="ac-item${idx === state.acIndex ? " selected" : ""}" data-ac-idx="${idx}">
        <span>${escapeHtml(it.text)}</span>
        <span class="ac-kind">${escapeHtml(it.kind)}</span>
      </div>`
    )
    .join("");
  els.acPopup.querySelectorAll("[data-ac-idx]").forEach((row) => {
    row.addEventListener("mousedown", (e) => {
      e.preventDefault();
      acceptAutocomplete(Number(row.dataset.acIdx));
    });
  });
}

function acceptAutocomplete(idx = state.acIndex) {
  const item = state.acItems[idx];
  if (!item || !state.acReplaceRange) return hideAutocomplete();
  const [start, end] = state.acReplaceRange;
  const suffix = item.kind === "Cast" || item.kind === "V.O." || item.kind === "Ext" ? "\n" : "";
  els.editor.setRangeText(`${item.text}${suffix}`, start, end, "end");
  hideAutocomplete();
  onEditorMutated();
}

function hideAutocomplete() {
  state.acItems = [];
  state.acReplaceRange = null;
  els.acPopup.classList.add("hidden");
}

/* PARSE & ANALYZE VIA RUST ENGINE */
function scheduleParse(immediate = false) {
  clearTimeout(state.parseTimer);
  if (immediate) {
    runParse();
  } else {
    const len = els.editor.value.length;
    const delayMs = len > 80000 ? 150 : len > 25000 ? 110 : 85;
    state.parseTimer = setTimeout(runParse, delayMs);
  }
}

function computeOutlineFingerprint(nodes, filterQuery) {
  const parts = [filterQuery || ""];
  const visit = (list) => {
    for (let i = 0; i < (list?.length || 0); i++) {
      const n = list[i];
      parts.push(
        `${n.kind}:${n.depth}:${n.line}:${n.end_line}:${n.page}:${n.eighths}:${n.omitted ? 1 : 0}:${n.scene_number || ""}:${n.color || ""}:${n.title}:${(n.synopses || []).join("~")}:${(n.storylines || []).join(",")}:${(n.characters || []).slice(0, 4).join(",")}`
      );
      if (n.children?.length) visit(n.children);
    }
  };
  visit(nodes);
  return parts.join("|");
}

async function runParse() {
  const seq = ++state.parseSeq;
  const content = els.editor.value;
  const options = getLayoutOptions();
  const characterGroups = state.meta.character_groups || {};
  const includeGrammar = state.grammarMode !== "off";
  const t0 = performance.now();
  try {
    let data = null;
    let engineTag = "WASM Worker";

    // Primary path: parse, paginate, and analyze off-main-thread via Web Worker WASM engine
    // whenever no server-stored snapshot comparison is active.
    if (!state.compareSnapshotId) {
      data = await wasmParseOffline({
        content,
        options,
        character_groups: characterGroups,
        include_grammar: includeGrammar,
      });
      if (data?.__superseded || seq !== state.parseSeq) return;
    }

    // Fallback or server-side snapshot diff path:
    if (!data) {
      const res = await apiFetch("/api/parse", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          content,
          options,
          script_id: state.currentId,
          compare_snapshot_id: state.compareSnapshotId,
          character_groups: characterGroups,
          include_grammar: includeGrammar,
        }),
      });
      if (!res.ok) throw new Error(`HTTP ${res.status}`);
      data = await res.json();
      engineTag = "Rust";
    }

    if (seq !== state.parseSeq) return;
    const dt = (performance.now() - t0).toFixed(1);

    state.laidOut = data;
    state.analytics = data.analytics;
    state.grammar = data.grammar || null;

    els.engineLatency.textContent = `${engineTag} ${dt} ms`;
    const st = data.stats;
    els.quickMetrics.textContent = `${st.page_count} pg · ~${st.estimated_minutes} min · ${st.scene_count} scn`;

    if (state.compareSnapshotId) {
      els.compareBadge.textContent = `* ${data.changed_lines?.length || 0} rev lines`;
      els.compareBadge.classList.remove("hidden");
    } else {
      els.compareBadge.classList.add("hidden");
    }

    const hasSides =
      Boolean(state.sidesFilter.highlight_character) ||
      Boolean(state.sidesFilter.only_character) ||
      state.sidesFilter.only_scenes.length > 0;
    els.sidesActivePill.classList.toggle("hidden", !hasSides);

    const nextRevKey = (data.changed_lines || []).join(",");
    if (nextRevKey !== state.hlCache.revKey) {
      renderSyntaxHighlight(content, state.activeLine);
    }
    renderGrammarBar();
    renderPreviewPages(data);

    const outlineFp = computeOutlineFingerprint(data.outline, els.outlineFilter.value.trim().toLowerCase());
    if (outlineFp !== state.lastOutlineKey) {
      state.lastOutlineKey = outlineFp;
      renderOutlineTree(data.outline);
    } else {
      syncOutlineActiveLine(state.activeLine);
    }

    renderCastQuickbar(st.characters);
    renderReviewsPanel();
    updateActiveSceneIndicator();

    if (state.showTimeline) {
      const tlKey = `${st.page_count}#${outlineFp}`;
      if (tlKey !== state.lastTimelineKey) {
        state.lastTimelineKey = tlKey;
        renderTimeline(els.timelineDock, data, state.activeLine, jumpToLineAndPreview);
      } else {
        syncTimelineActiveLine(els.timelineDock, state.activeLine);
      }
    }
    if (state.layoutView === "overview") {
      mountOverview();
    } else if (state.layoutView === "corkboard") {
      mountCorkboard();
    } else if (state.layoutView === "analytics") {
      mountAnalytics();
    }
  } catch (err) {
    els.engineLatency.textContent = "Parse error";
    console.error(err);
  }
}

/* 1:1 WYSIWYG PAGINATED PREVIEW */
function computePageScale(widthPt) {
  if (state.zoomMode === "fit") {
    const avail = Math.max(300, els.previewScroll.clientWidth - 48);
    return Math.min(1.3, avail / widthPt);
  }
  return parseFloat(state.zoomMode) || 0.95;
}

function buildPageSheetDom(page, scale, wmText) {
  const sheet = document.createElement("div");
  const famClass = page.font_family && page.font_family !== "courier" ? ` font-${page.font_family}` : "";
  sheet.className = `screenplay-page${famClass}${page.paper_tint ? ` tint-${page.paper_tint}` : ""}`;
  sheet.style.width = `${page.width_pt}px`;
  sheet.style.height = `${page.height_pt}px`;
  sheet.style.transform = `scale(${scale})`;

  if (wmText) {
    const wm = document.createElement("div");
    wm.className = "page-watermark";
    wm.textContent = wmText.toUpperCase();
    sheet.appendChild(wm);
  }

  for (const img of page.images || []) {
    const im = document.createElement("img");
    im.className = "script-img";
    setImageSource(im, img.src);
    im.alt = img.alt || "";
    im.style.left = `${img.x_pt}px`;
    im.style.top = `${img.y_pt}px`;
    im.style.width = `${img.width_pt}px`;
    im.style.height = `${img.height_pt}px`;
    sheet.appendChild(im);
  }

  for (const run of page.runs) {
    const div = document.createElement("div");
    div.className = `script-run role-${run.role}${run.highlighted ? " hl-sides" : ""}${run.justify_width_pt ? " run-justified" : ""}`;
    div.style.left = `${run.x_pt}px`;
    div.style.top = `${run.y_pt - (run.font_size_pt || 12) * 0.82}px`;
    if (run.justify_width_pt) {
      div.style.width = `${run.justify_width_pt}px`;
    }
    if (run.font_size_pt) {
      div.style.fontSize = `${run.font_size_pt}px`;
      div.style.lineHeight = `${run.font_size_pt}px`;
    }
    if (run.source_line) {
      div.dataset.line = String(run.source_line);
      div.title = `Ln ${run.source_line}`;
    }
    for (const sp of run.spans) {
      if (!sp.bold && !sp.italic && !sp.underline) {
        div.appendChild(document.createTextNode(sp.text));
      } else {
        const s = document.createElement("span");
        if (sp.bold) s.classList.add("sp-b");
        if (sp.italic) s.classList.add("sp-i");
        if (sp.underline) s.classList.add("sp-u");
        s.textContent = sp.text;
        div.appendChild(s);
      }
    }
    sheet.appendChild(div);
  }

  const tag = document.createElement("div");
  tag.className = "page-tag";
  tag.textContent = page.is_title_page ? "TITLE PAGE" : `PAGE ${page.display_number || page.page_number}`;
  sheet.appendChild(tag);
  return sheet;
}

function ensureVirtualPageMounted(idx) {
  const vp = state.virtualPreview;
  if (!vp.laid || idx < 0 || idx >= vp.shells.length || vp.mounted.has(idx)) return;
  const shell = vp.shells[idx];
  const page = vp.laid.pages[idx];
  if (!shell || !page) return;
  shell.appendChild(buildPageSheetDom(page, vp.scale, vp.wmText));
  vp.mounted.add(idx);
}

function syncVirtualizedPreviewPages() {
  const vp = state.virtualPreview;
  vp.rafPending = false;
  if (!vp.laid?.pages?.length || !vp.shells.length) return;

  const total = vp.shells.length;
  // For short scripts (<= 16 pages), mount all pages directly; for long scripts/novels (50..600+ pages), window ±3 pages!
  if (total <= 16) {
    for (let i = 0; i < total; i++) ensureVirtualPageMounted(i);
    return;
  }

  const viewTop = els.previewScroll.scrollTop;
  const viewBottom = viewTop + Math.max(600, els.previewScroll.clientHeight);

  // Binary search monotonically ordered page shells to avoid O(N) DOM layout reads per scroll frame.
  let lo = 0;
  let hi = total - 1;
  let firstVis = 0;
  while (lo <= hi) {
    const mid = (lo + hi) >>> 1;
    const sh = vp.shells[mid];
    if (sh.offsetTop + sh.offsetHeight >= viewTop) {
      firstVis = mid;
      hi = mid - 1;
    } else {
      lo = mid + 1;
    }
  }

  let lastVis = firstVis;
  while (lastVis + 1 < total && vp.shells[lastVis + 1].offsetTop <= viewBottom) {
    lastVis += 1;
  }

  const mountStart = Math.max(0, firstVis - 3);
  const mountEnd = Math.min(total - 1, lastVis + 3);
  for (let i = mountStart; i <= mountEnd; i++) {
    ensureVirtualPageMounted(i);
  }

  // Unmount distant pages outside ±6 buffer to keep DOM lightweight at 60 FPS
  for (const mountedIdx of vp.mounted) {
    if (mountedIdx < firstVis - 6 || mountedIdx > lastVis + 6) {
      const sh = vp.shells[mountedIdx];
      if (sh) sh.innerHTML = "";
      vp.mounted.delete(mountedIdx);
    }
  }
  updatePreviewPageIndicator();
}

function renderPreviewPages(laid) {
  if (!laid?.pages?.length) {
    els.previewPages.innerHTML = "";
    state.virtualPreview = { laid: null, scale: 0.95, wmText: "", shells: [], mounted: new Set(), rafPending: false };
    return;
  }
  const scale = computePageScale(laid.pages[0].width_pt);
  const wmText = laid.options?.watermark || "";
  const frag = document.createDocumentFragment();
  const shells = new Array(laid.pages.length);

  laid.pages.forEach((page, idx) => {
    const shell = document.createElement("div");
    shell.className = "page-shell";
    shell.dataset.pageNumber = String(page.page_number);
    shell.dataset.pageIdx = String(idx);
    shell.style.width = `${Math.round(page.width_pt * scale)}px`;
    shell.style.height = `${Math.round(page.height_pt * scale)}px`;
    shells[idx] = shell;
    frag.appendChild(shell);
  });

  els.previewPages.innerHTML = "";
  els.previewPages.appendChild(frag);
  state.virtualPreview = {
    laid,
    scale,
    wmText,
    shells,
    mounted: new Set(),
    rafPending: false,
  };
  syncVirtualizedPreviewPages();
  updatePreviewPageIndicator();
}

function updatePreviewPageIndicator() {
  const vp = state.virtualPreview;
  if (!state.laidOut || !vp.shells.length) return;
  const shells = vp.shells;
  const mid = els.previewScroll.scrollTop + els.previewScroll.clientHeight * 0.33;
  let lo = 0;
  let hi = shells.length - 1;
  let cur = 0;
  while (lo <= hi) {
    const m = (lo + hi) >>> 1;
    if (shells[m].offsetTop <= mid) {
      cur = m;
      lo = m + 1;
    } else {
      hi = m - 1;
    }
  }
  const pg = state.laidOut.pages[cur];
  els.previewPageIndicator.textContent = pg?.is_title_page
    ? `Title (1/${shells.length})`
    : `p.${pg?.display_number || cur + 1} (${cur + 1}/${shells.length})`;
}

/* STRUCTURE / OUTLINE TREE */
function renderOutlineTree(nodes) {
  const q = els.outlineFilter.value.trim().toLowerCase();
  els.outlineTree.innerHTML = "";
  if (!nodes?.length) {
    els.outlineTree.innerHTML = `<div class="outline-empty">Add <code># Act I</code> sections or <code>INT. / EXT.</code> scene headings.</div>`;
    return;
  }
  const frag = document.createDocumentFragment();
  nodes.forEach((n, i) => {
    const el = buildOutlineNodeEl(n, i, nodes, q);
    if (el) frag.appendChild(el);
  });
  els.outlineTree.appendChild(frag);
}

function matchesQuery(node, q) {
  if (!q) return true;
  if (node.title.toLowerCase().includes(q)) return true;
  if (node.synopses?.some((s) => s.toLowerCase().includes(q))) return true;
  if (node.storylines?.some((s) => s.toLowerCase().includes(q))) return true;
  if (node.characters?.some((c) => c.toLowerCase().includes(q))) return true;
  return node.children?.some((c) => matchesQuery(c, q));
}

function attachOutlineDragDrop(el, node) {
  el.draggable = true;
  el.addEventListener("dragstart", (e) => {
    e.stopPropagation();
    state.draggingOutlineNode = { line: node.line, end_line: node.end_line };
    el.classList.add("dragging");
    if (e.dataTransfer) {
      e.dataTransfer.effectAllowed = "move";
      e.dataTransfer.setData("text/plain", `${node.line}:${node.end_line}`);
    }
  });
  el.addEventListener("dragend", () => {
    el.classList.remove("dragging");
    state.draggingOutlineNode = null;
  });
  el.addEventListener("dragover", (e) => {
    e.preventDefault();
    e.stopPropagation();
    el.classList.add("drag-over");
  });
  el.addEventListener("dragleave", () => el.classList.remove("drag-over"));
  el.addEventListener("drop", (e) => {
    e.preventDefault();
    e.stopPropagation();
    el.classList.remove("drag-over");
    const src = state.draggingOutlineNode;
    if (!src) return;
    if (node.line < src.line || node.line > src.end_line) {
      moveBlockBeforeTarget(src.line, src.end_line, node.line);
    }
  });
}

function buildOutlineNodeEl(node, idx, siblings, q) {
  if (!matchesQuery(node, q)) return null;
  const isActive = state.activeLine >= node.line && state.activeLine <= node.end_line;
  const wrap = document.createElement("div");
  wrap.className = "outline-node";

  if (node.kind === "section") {
    const head = document.createElement("div");
    head.className = `outline-section-header${isActive && !node.children?.some((c) => state.activeLine >= c.line && state.activeLine <= c.end_line) ? " active" : ""}`;
    head.dataset.line = String(node.line);
    head.dataset.endLine = String(node.end_line);
    head.innerHTML = `
      <span class="outline-section-title">⠿ ${"#".repeat(Math.min(node.depth, 3))} ${escapeHtml(node.title)}</span>
      <span class="node-right-controls">
        ${idx > 0 ? `<button class="move-btn" data-move="up">↑</button>` : ""}
        ${idx + 1 < siblings.length ? `<button class="move-btn" data-move="down">↓</button>` : ""}
        <span class="page-pill">${formatEighthsJs(node.eighths)} · p.${node.page}</span>
      </span>`;
    attachOutlineDragDrop(head, node);
    head.addEventListener("click", (e) => {
      const mb = e.target.closest(".move-btn");
      if (mb) {
        e.stopPropagation();
        reorderSiblingBlock(siblings, idx, mb.dataset.move === "up" ? -1 : 1);
        return;
      }
      jumpToLineAndPreview(node.line, node.page);
    });
    wrap.appendChild(head);

    if (node.children?.length) {
      const box = document.createElement("div");
      box.className = "outline-children";
      node.children.forEach((ch, ci) => {
        const b = buildOutlineNodeEl(ch, ci, node.children, q);
        if (b) box.appendChild(b);
      });
      wrap.appendChild(box);
    }
  } else {
    const card = document.createElement("div");
    card.className = `outline-scene${isActive ? " active" : ""}`;
    card.dataset.line = String(node.line);
    card.dataset.endLine = String(node.end_line);
    const borderCol = resolveTagColor(node.color);
    if (borderCol) card.style.borderLeft = `3px solid ${borderCol}`;

    const locKey = (node.location_type || "OTHER").replace("/", "");
    const cleanTitle = node.title.replace(/^(INT\.\/EXT\.|INT\/EXT\.?|I\/E\.?|INT\.|EXT\.|EST\.)\s*/i, "");
    const plots = (node.storylines || []).map((p) => `<span class="plot-pill">${escapeHtml(p)}</span>`).join("");
    const cast = (node.characters || []).slice(0, 3).map((c) => `<span class="cast-mini-pill">${escapeHtml(c)}</span>`).join("");

    card.innerHTML = `
      <div class="scene-top-row">
        <div class="scene-badges">
          <span class="loc-pill loc-${escapeHtml(locKey)}">${escapeHtml(node.location_type || "SCN")}</span>
          <span class="scene-num-tag">#${escapeHtml(node.scene_number || "")}</span>
        </div>
        <div class="node-right-controls">
          ${idx > 0 ? `<button class="move-btn" data-move="up">↑</button>` : ""}
          ${idx + 1 < siblings.length ? `<button class="move-btn" data-move="down">↓</button>` : ""}
          <span class="page-pill">${formatEighthsJs(node.eighths)} · p.${node.page}</span>
        </div>
      </div>
      <div class="scene-title-text">${escapeHtml(cleanTitle || node.title)}</div>
      ${node.synopses?.length ? `<div class="scene-synopsis">${escapeHtml(node.synopses.join(" "))}</div>` : ""}
      ${plots || cast ? `<div class="scene-meta-row"><div class="scene-cast-pills">${plots}${cast}</div></div>` : ""}
    `;
    card.addEventListener("click", (e) => {
      const mb = e.target.closest(".move-btn");
      if (mb) {
        e.stopPropagation();
        reorderSiblingBlock(siblings, idx, mb.dataset.move === "up" ? -1 : 1);
        return;
      }
      jumpToLineAndPreview(node.line, node.page);
    });
    attachOutlineDragDrop(card, node);
    wrap.appendChild(card);
  }
  return wrap;
}

function syncOutlineActiveLine(activeLine) {
  const scenes = els.outlineTree.querySelectorAll(".outline-scene[data-line]");
  for (let i = 0; i < scenes.length; i++) {
    const el = scenes[i];
    const hit = activeLine >= Number(el.dataset.line) && activeLine <= Number(el.dataset.endLine);
    el.classList.toggle("active", hit);
  }
  const sections = els.outlineTree.querySelectorAll(".outline-section-header[data-line]");
  for (let i = 0; i < sections.length; i++) {
    const head = sections[i];
    const inRange = activeLine >= Number(head.dataset.line) && activeLine <= Number(head.dataset.endLine);
    const childBox = head.nextElementSibling;
    const childActive = inRange && Boolean(childBox?.classList.contains("outline-children") && childBox.querySelector(".active"));
    head.classList.toggle("active", inRange && !childActive);
  }
}

/* FOUNTAIN AST BLOCK MUTATIONS FOR CORKBOARD & OUTLINE */
function reorderSiblingBlock(siblings, index, delta) {
  const targetIdx = index + delta;
  if (targetIdx < 0 || targetIdx >= siblings.length) return;
  const first = delta < 0 ? siblings[targetIdx] : siblings[index];
  const second = delta < 0 ? siblings[index] : siblings[targetIdx];
  moveBlockBeforeTarget(second.line, second.end_line, first.line);
}

function moveBlockBeforeTarget(srcStartLine, srcEndLine, targetLine) {
  const lines = els.editor.value.split("\n");
  const s = srcStartLine - 1;
  const e = Math.min(lines.length - 1, srcEndLine - 1);
  if (s < 0 || e < s) return;

  const movingBlock = lines.slice(s, e + 1);
  const remaining = [...lines.slice(0, s), ...lines.slice(e + 1)];
  let insertIdx = targetLine - 1;
  if (targetLine > srcEndLine) {
    insertIdx -= movingBlock.length;
  }
  insertIdx = Math.max(0, Math.min(remaining.length, insertIdx));

  remaining.splice(insertIdx, 0, "", ...movingBlock, "");
  const rebuilt = remaining.join("\n").replace(/\n{4,}/g, "\n\n\n");
  updateEditorContent(rebuilt, true);
  showToast("Reordered scene block");
}

function updateSceneSynopsisInFountain(startLine, endLine, newSynopsis) {
  const lines = els.editor.value.split("\n");
  const s = startLine - 1;
  const e = Math.min(lines.length - 1, endLine - 1);
  let foundSynIdx = -1;
  for (let i = s + 1; i <= e; i++) {
    const t = lines[i].trim();
    if (t.startsWith("=") && !t.startsWith("===")) {
      foundSynIdx = i;
      break;
    }
    if (t !== "" && !t.startsWith("[[")) break;
  }
  if (foundSynIdx !== -1) {
    if (newSynopsis) lines[foundSynIdx] = `= ${newSynopsis}`;
    else lines.splice(foundSynIdx, 1);
  } else if (newSynopsis) {
    lines.splice(s + 1, 0, `= ${newSynopsis}`);
  }
  updateEditorContent(lines.join("\n"), true);
}

function setSceneTagInFountain(startLine, endLine, tagKey, tagValue) {
  const lines = els.editor.value.split("\n");
  const s = startLine - 1;
  const e = Math.min(lines.length - 1, endLine - 1);
  const prefix = `[[${tagKey}:`;

  if (tagKey === "color") {
    for (let i = e; i >= s; i--) {
      if (lines[i].trim().toLowerCase().startsWith("[[color")) {
        lines.splice(i, 1);
      }
    }
  }
  if (tagValue) {
    lines.splice(s + 1, 0, `${prefix} ${tagValue}]]`);
  }
  updateEditorContent(lines.join("\n"), true);
}

/* MOUNT FULL-SCREEN VIEWS: CORKBOARD, ANALYTICS, LOOKBOOK */
function switchWorkspaceView(view) {
  state.layoutView = view;
  document.querySelectorAll(".view-btn").forEach((b) => {
    b.classList.toggle("active", b.dataset.layout === view);
  });
  els.workspace.className = `workspace layout-${view}`;
  els.paneOverview.classList.toggle("hidden", view !== "overview");
  els.paneCorkboard.classList.toggle("hidden", view !== "corkboard");
  els.paneAnalytics.classList.toggle("hidden", view !== "analytics");
  els.paneLookbook.classList.toggle("hidden", view !== "lookbook");

  if (view === "overview") mountOverview();
  else if (view === "corkboard") mountCorkboard();
  else if (view === "analytics") mountAnalytics();
  else if (view === "lookbook") renderLookbookPreview();
  else if (state.laidOut) renderPreviewPages(state.laidOut);
}

function mountOverview() {
  renderOverviewGrid(els.paneOverview, state.laidOut, {
    onJump: (ln, pg) => {
      switchWorkspaceView("studio");
      jumpToLineAndPreview(ln, pg);
    },
  });
}

function mountCorkboard() {
  renderCorkboard(els.paneCorkboard, state.laidOut, {
    onJump: (ln) => {
      switchWorkspaceView("studio");
      jumpToLineAndPreview(ln);
    },
    onAppendScene: () => {
      const val = els.editor.value.trimEnd();
      updateEditorContent(`${val}\n\nINT. NEW SCENE - DAY\n= Beat description...\n\nAction.\n`, true);
    },
    onMoveSceneBlock: moveBlockBeforeTarget,
    onUpdateSynopsis: updateSceneSynopsisInFountain,
    onSetSceneTag: setSceneTagInFountain,
  });
}

function mountAnalytics() {
  renderAnalyticsDashboard(els.paneAnalytics, state.laidOut, state.analytics, {
    onJump: (ln, pg) => {
      switchWorkspaceView("studio");
      jumpToLineAndPreview(ln, pg);
    },
    onDownloadReport: downloadBreakdownReport,
    onSetCharacterGroup: (charName, group) => {
      state.meta.character_groups = state.meta.character_groups || {};
      state.meta.character_groups[charName] = group;
      scheduleSaveMeta();
      scheduleParse(true);
    },
  });
}

function renderLookbookPreview() {
  const md = els.lookbookTextarea.value || "";
  let html = escapeHtml(md)
    .replace(/^### (.*)$/gm, "<h3>$1</h3>")
    .replace(/^## (.*)$/gm, "<h2>$1</h2>")
    .replace(/^# (.*)$/gm, "<h1>$1</h1>")
    .replace(/!\[([^\]]*)\]\(([^)]+)\)/g, '<img alt="$1" data-src="$2" />')
    .replace(/\*\*([^*]+)\*\*/g, "<strong>$1</strong>")
    .replace(/\*([^*]+)\*/g, "<em>$1</em>")
    .replace(/\n\n+/g, "</p><p>")
    .replace(/\n/g, "<br/>");
  els.lookbookRendered.innerHTML = `<p>${html}</p>`;
  els.lookbookRendered.querySelectorAll("img[data-src]").forEach((img) => setImageSource(img, img.dataset.src));
}

/* THE SHELF (Scratchpad, Cut Lines & Todos) */
function renderShelf() {
  const items = state.meta.shelf || [];
  if (!items.length) {
    els.shelfList.innerHTML = `<div class="outline-empty">Store cut dialogue, reusable snippets, and script todos here, or select text and click <strong>→ Shelf</strong>.</div>`;
    return;
  }
  els.shelfList.innerHTML = items
    .map(
      (it, idx) => `
      <div class="item-card">
        <div class="item-card-top">
          <label style="display:flex;align-items:center;gap:6px;cursor:pointer">
            ${it.kind === "todo" ? `<input type="checkbox" data-shelf-toggle="${idx}" ${it.done ? "checked" : ""} />` : `<span class="item-card-cat">${escapeHtml(it.kind)}</span>`}
            <span class="item-card-title" style="${it.done ? "text-decoration:line-through;opacity:0.6" : ""}">${escapeHtml(it.title)}</span>
          </label>
          <div class="inline-btns">
            ${it.content ? `<button class="chip-btn" data-shelf-ins="${idx}" title="Insert at cursor">Insert</button>` : ""}
            <button class="del-script-btn" data-shelf-del="${idx}">✕</button>
          </div>
        </div>
        ${it.content ? `<div class="item-card-desc" style="font-family:var(--font-editor);white-space:pre-wrap">${escapeHtml(it.content.slice(0, 220))}</div>` : ""}
      </div>`
    )
    .join("");

  els.shelfList.querySelectorAll("[data-shelf-toggle]").forEach((cb) => {
    cb.addEventListener("change", () => {
      const idx = Number(cb.dataset.shelfToggle);
      state.meta.shelf[idx].done = cb.checked;
      renderShelf();
      scheduleSaveMeta();
    });
  });
  els.shelfList.querySelectorAll("[data-shelf-ins]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const it = state.meta.shelf[Number(btn.dataset.shelfIns)];
      if (it?.content) insertAtCursor(`\n${it.content}\n`, "");
    });
  });
  els.shelfList.querySelectorAll("[data-shelf-del]").forEach((btn) => {
    btn.addEventListener("click", () => {
      state.meta.shelf.splice(Number(btn.dataset.shelfDel), 1);
      renderShelf();
      scheduleSaveMeta();
    });
  });
}

/* WRITERS' ROOM REVIEW THREADS + INLINE [[review: ...]] */
function renderReviewsPanel() {
  const inlineReviews = [];
  walkOutline(state.laidOut?.outline, (n) => {
    for (const r of n.reviews || []) {
      inlineReviews.push({ line: n.line, scene: n.title, text: r });
    }
  });

  const threads = state.meta.review_threads || [];
  if (!inlineReviews.length && !threads.length) {
    els.reviewsList.innerHTML = `<div class="outline-empty">Post anchored margin comments above or write <code>[[review: note]]</code> inline.</div>`;
    return;
  }

  let html = "";
  threads.forEach((th, idx) => {
    html += `
      <div class="item-card" data-rev-jump="${th.line}">
        <div class="item-card-top">
          <span class="item-card-title">${escapeHtml(th.author)} <span class="page-pill">Ln ${th.line}</span></span>
          <button class="del-script-btn" data-rev-del="${idx}" title="Resolve">✓</button>
        </div>
        <div class="item-card-desc">${escapeHtml(th.text)}</div>
      </div>`;
  });
  inlineReviews.forEach((ir) => {
    html += `
      <div class="item-card" data-rev-jump="${ir.line}">
        <div class="item-card-top">
          <span class="item-card-cat">[[review]]</span>
          <span class="page-pill">Ln ${ir.line}</span>
        </div>
        <div class="item-card-desc">${escapeHtml(ir.text)}</div>
      </div>`;
  });
  els.reviewsList.innerHTML = html;

  els.reviewsList.querySelectorAll("[data-rev-jump]").forEach((card) => {
    card.addEventListener("click", (e) => {
      const del = e.target.closest("[data-rev-del]");
      if (del) {
        e.stopPropagation();
        state.meta.review_threads.splice(Number(del.dataset.revDel), 1);
        renderReviewsPanel();
        scheduleSaveMeta();
        return;
      }
      jumpToLineAndPreview(Number(card.dataset.revJump));
    });
  });
}

/** Time alone is not unique: two writers can add a record in the same millisecond. */
function newRecordId() {
  return `${Date.now().toString(36)}-${state.clientId}`;
}

function scheduleSaveMeta(delayMs = 350) {
  state.metaDirty = true;
  clearTimeout(state.metaSaveTimer);
  state.metaSaveTimer = setTimeout(saveMeta, delayMs);
}

/** Show metadata from the server. Only call this while `metaDirty` is false. */
function adoptMeta(meta) {
  state.meta = meta;
  state.metaBase = structuredClone(meta);
  els.projectInput.value = meta.project || "Default Project";
  if (els.lookbookTextarea.value !== meta.lookbook_md) {
    els.lookbookTextarea.value = meta.lookbook_md || "";
    renderLookbookPreview();
  }
  renderShelf();
  renderReviewsPanel();
}

const saveMeta = serialized(async () => {
  clearTimeout(state.metaSaveTimer);
  // A script without a file sends its metadata when it is created.
  if (!state.metaDirty || state.isNew) return;
  const id = state.currentId;
  state.meta.project = els.projectInput.value.trim() || "Default Project";
  state.meta.lookbook_md = els.lookbookTextarea.value;
  const sent = structuredClone(state.meta);
  state.metaDirty = false;
  let res;
  try {
    res = await apiFetch(`/api/scripts/${encodeURIComponent(id)}/meta`, {
      method: "PUT",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ ...sent, base: state.metaBase, client_id: state.clientId }),
    });
  } catch (_) {
    if (id === state.currentId) scheduleSaveMeta(5000);
    return;
  }
  if (!res.ok) {
    showToast(res.status === 403 ? "Viewer role is read-only" : "Could not save notes and settings");
    return;
  }
  const merged = await res.json();
  if (id !== state.currentId) return;
  // If something changed while saving, those changes are relative to what we sent.
  if (state.metaDirty) state.metaBase = sent;
  else adoptMeta(merged);
});

/** Another writer saved metadata. Our own unsaved changes are merged when we save them. */
const refreshMeta = serialized(async () => {
  const id = state.currentId;
  if (state.metaDirty) return;
  const res = await apiFetch(`/api/scripts/${encodeURIComponent(id)}/meta`);
  if (!res.ok) return;
  const meta = await res.json();
  if (id === state.currentId && !state.metaDirty) adoptMeta(meta);
});

/* CAST QUICKBAR, JUMP, TYPEWRITER SCROLLING */
function renderCastQuickbar(characters) {
  if (!characters?.length) {
    els.castQuickbar.classList.add("hidden");
    return;
  }
  els.castQuickbar.classList.remove("hidden");
  els.castQuickbar.innerHTML =
    `<span class="cast-quick-label">Cast:</span>` +
    characters
      .slice(0, 8)
      .map((c) => `<button class="cast-quick-chip" data-char="${escapeHtml(c.name)}">${escapeHtml(c.name)}</button>`)
      .join("");
  els.castQuickbar.querySelectorAll("[data-char]").forEach((b) =>
    b.addEventListener("click", () => insertAtCursor(`\n\n${b.dataset.char}\n`, ""))
  );
}

function jumpToLineAndPreview(lineNo, pageNo) {
  const lines = els.editor.value.split("\n");
  const clamped = Math.max(1, Math.min(lines.length, lineNo || 1));
  let offset = 0;
  for (let i = 0; i < clamped - 1; i++) offset += lines[i].length + 1;

  els.editor.focus();
  els.editor.setSelectionRange(offset, offset + (lines[clamped - 1]?.length || 0));
  state.activeLine = clamped;
  renderSyntaxHighlight(els.editor.value, clamped);

  const lineSpan = els.backdrop.children[clamped - 1];
  if (lineSpan) {
    const t = Math.max(0, lineSpan.offsetTop - els.editor.clientHeight * 0.35);
    els.editor.scrollTop = t;
    els.backdrop.scrollTop = t;
  }
  updateCursorStatus();

  // Ensure target virtualized page is mounted before querying `.script-run[data-line]`
  if (state.laidOut?.pages) {
    let targetIdx = state.laidOut.pages.findIndex((p) =>
      p.runs?.some((r) => r.source_line === clamped)
    );
    if (targetIdx === -1 && pageNo) {
      targetIdx = state.laidOut.pages.findIndex((p) => p.page_number === pageNo);
    }
    if (targetIdx >= 0) ensureVirtualPageMounted(targetIdx);
  }

  const runEl = els.previewPages.querySelector(`.script-run[data-line="${clamped}"]`);
  if (runEl) {
    const shell = runEl.closest(".page-shell");
    if (shell) {
      const scale = computePageScale(state.laidOut?.pages[0]?.width_pt || 612);
      const runTop = parseFloat(runEl.style.top || "0") * scale;
      els.previewScroll.scrollTo({ top: Math.max(0, shell.offsetTop + runTop - 90), behavior: "smooth" });
      runEl.classList.add("flash-target");
      setTimeout(() => runEl.classList.remove("flash-target"), 900);
    }
  } else if (pageNo) {
    const shell = els.previewPages.querySelector(`.page-shell[data-page-number="${pageNo}"]`);
    if (shell) els.previewScroll.scrollTo({ top: Math.max(0, shell.offsetTop - 16), behavior: "smooth" });
  }
}

function applyActiveLineClasses(prevLine, nextLine) {
  const children = els.backdrop.children;
  if (!children || children.length === 0) return false;
  const cachedClasses = state.hlCache.classes;
  const clearBand = (center) => {
    for (let d = -3; d <= 3; d++) {
      const idx = center - 1 + d;
      const el = children[idx];
      if (el) {
        el.classList.remove("active-line", "focus-near");
        if (idx >= 0 && idx < cachedClasses.length) cachedClasses[idx] = el.className;
      }
    }
  };
  clearBand(prevLine);
  for (let d = -3; d <= 3; d++) {
    const idx = nextLine - 1 + d;
    const el = children[idx];
    if (el) {
      el.classList.add(d === 0 ? "active-line" : "focus-near");
      if (idx >= 0 && idx < cachedClasses.length) cachedClasses[idx] = el.className;
    }
  }
  return true;
}

function updateCursorStatus(arg) {
  const skipHighlight = Boolean(arg && arg.skipHighlight === true);
  const val = els.editor.value;
  const pos = els.editor.selectionStart || 0;
  let ln = 1;
  let lastNl = -1;
  let searchFrom = 0;
  while (searchFrom < pos) {
    const nl = val.indexOf("\n", searchFrom);
    if (nl === -1 || nl >= pos) break;
    ln++;
    lastNl = nl;
    searchFrom = nl + 1;
  }
  const col = pos - lastNl;
  els.cursorPos.textContent = `Ln ${ln}, Col ${col}`;

  if (state.activeLine !== ln) {
    const prevLine = state.activeLine;
    state.activeLine = ln;
    if (!skipHighlight && !applyActiveLineClasses(prevLine, ln)) {
      renderSyntaxHighlight(val, ln);
    }
    updateActiveSceneIndicator();
    if (state.laidOut) syncOutlineActiveLine(ln);
    if (state.showTimeline && state.laidOut) {
      syncTimelineActiveLine(els.timelineDock, ln);
    }
    if (document.getElementById("opt-typewriter").checked) {
      const lineSpan = els.backdrop.children[ln - 1];
      if (lineSpan) {
        const centered = Math.max(0, lineSpan.offsetTop - els.editor.clientHeight * 0.45);
        els.editor.scrollTop = centered;
        els.backdrop.scrollTop = centered;
      }
    }
  }
  clearTimeout(state.cursorBroadcastTimer);
  state.cursorBroadcastTimer = setTimeout(() => {
    state.room.send({
      type: "cursor_move",
      username: state.authUser || `Writer-${state.clientId.slice(0, 3)}`,
      color: state.peerColor,
      line: ln,
      col,
    });
  }, 90);
}

function updateActiveSceneIndicator() {
  if (!state.laidOut) return;
  let found = null;
  walkOutline(state.laidOut.outline, (n) => {
    if (state.activeLine >= n.line && state.activeLine <= n.end_line) found = n;
  });
  els.activeSceneLabel.textContent = found ? found.title : "Title / Opening";
}

/* UNDO / REDO HISTORY STACK + CRASH RECOVERY + DEBOUNCED AUTOSAVE */
function pushUndoSnapshot() {
  const cur = els.editor.value;
  const top = state.undoStack[state.undoStack.length - 1];
  if (top && top.content === cur) return;
  state.undoStack.push({
    content: cur,
    selStart: els.editor.selectionStart || 0,
    selEnd: els.editor.selectionEnd || 0,
  });
  if (state.undoStack.length > 120) state.undoStack.shift();
  state.redoStack = [];
}

function performUndo() {
  if (!state.undoStack.length) return showToast("Nothing to undo");
  state.redoStack.push({
    content: els.editor.value,
    selStart: els.editor.selectionStart || 0,
    selEnd: els.editor.selectionEnd || 0,
  });
  const snap = state.undoStack.pop();
  els.editor.value = snap.content;
  els.editor.setSelectionRange(snap.selStart, snap.selEnd);
  onEditorMutated();
}

function performRedo() {
  if (!state.redoStack.length) return showToast("Nothing to redo");
  state.undoStack.push({
    content: els.editor.value,
    selStart: els.editor.selectionStart || 0,
    selEnd: els.editor.selectionEnd || 0,
  });
  const snap = state.redoStack.pop();
  els.editor.value = snap.content;
  els.editor.setSelectionRange(snap.selStart, snap.selEnd);
  onEditorMutated();
}

function flushCrashDraftNow() {
  clearTimeout(state.crashStashTimer);
  state.crashStashTimer = null;
  if (!state.dirty) return;
  try {
    localStorage.setItem(
      `md2script-draft:${state.currentId}`,
      JSON.stringify({ content: els.editor.value, ts: Date.now() })
    );
  } catch (_) {}
}

function stashCrashDraftAndScheduleAutosave() {
  clearTimeout(state.crashStashTimer);
  state.crashStashTimer = setTimeout(flushCrashDraftNow, 500);

  clearTimeout(state.autosaveTimer);
  const autoOn = document.getElementById("opt-autosave")?.checked;
  if (autoOn && state.authRole !== "viewer") {
    state.autosaveTimer = setTimeout(() => {
      if (state.dirty) saveCurrentScript({ silent: true });
    }, 2000);
  }
}

function checkCrashRecoveryDraft(scriptId, diskContent) {
  els.recoveryBar.classList.add("hidden");
  try {
    const raw = localStorage.getItem(`md2script-draft:${scriptId}`);
    if (!raw) return;
    const draft = JSON.parse(raw);
    if (!draft?.content || draft.content === diskContent) {
      localStorage.removeItem(`md2script-draft:${scriptId}`);
      return;
    }
    const timeStr = new Date(draft.ts || Date.now()).toLocaleTimeString();
    els.recoveryBar.classList.remove("hidden");
    els.recoveryBar.innerHTML = `
      <span>Unsaved local crash-recovery draft found (${escapeHtml(timeStr)})</span>
      <div class="inline-btns">
        <button class="chip-btn" id="btn-recover-restore">Restore Draft</button>
        <button class="chip-btn" id="btn-recover-discard">Discard</button>
      </div>`;
    els.recoveryBar.querySelector("#btn-recover-restore").addEventListener("click", () => {
      els.recoveryBar.classList.add("hidden");
      updateEditorContent(draft.content);
      showToast("Restored local recovery draft");
    });
    els.recoveryBar.querySelector("#btn-recover-discard").addEventListener("click", () => {
      localStorage.removeItem(`md2script-draft:${scriptId}`);
      els.recoveryBar.classList.add("hidden");
    });
  } catch (_) {}
}

/* SCREENPLAY-SCOPED FIND & REPLACE */
function recomputeFindMatches(jumpToNearest = false) {
  const query = els.findInput.value;
  if (!query) {
    state.findMatches = [];
    state.findIndex = -1;
    els.findCount.textContent = "0/0";
    return;
  }
  const text = els.editor.value;
  const scope = els.findScope.value;
  const caseSens = els.findCase.checked;
  const useRegex = els.findRegex.checked;

  let rx;
  try {
    const pat = useRegex ? query : query.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
    rx = new RegExp(pat, caseSens ? "g" : "gi");
  } catch (_) {
    els.findCount.textContent = "Regex?";
    state.findMatches = [];
    return;
  }

  const lines = text.split("\n");
  const roles = classifyFountainLines(lines);
  const matches = [];
  let lineOffset = 0;

  for (let i = 0; i < lines.length; i++) {
    const lnText = lines[i];
    const role = roles[i];
    const roleAllowed =
      scope === "all" ||
      (scope === "dialogue" && role === "dialogue") ||
      (scope === "action" && role === "action") ||
      (scope === "slug" && role === "slug") ||
      (scope === "character" && role === "character") ||
      (scope === "notes" && (role === "synopsis" || lnText.includes("[[")));

    if (roleAllowed) {
      rx.lastIndex = 0;
      let m;
      while ((m = rx.exec(lnText)) !== null) {
        if (m[0].length === 0) {
          rx.lastIndex++;
          continue;
        }
        if (scope === "notes" && role !== "synopsis") {
          const before = lnText.slice(0, m.index);
          if (before.lastIndexOf("[[") <= before.lastIndexOf("]]")) continue;
        }
        matches.push({ start: lineOffset + m.index, end: lineOffset + m.index + m[0].length });
      }
    }
    lineOffset += lnText.length + 1;
  }

  state.findMatches = matches;
  if (!matches.length) {
    state.findIndex = -1;
    els.findCount.textContent = "0/0";
    return;
  }
  if (jumpToNearest || state.findIndex < 0 || state.findIndex >= matches.length) {
    const cur = els.editor.selectionStart || 0;
    const idx = matches.findIndex((m) => m.start >= cur);
    state.findIndex = idx === -1 ? 0 : idx;
  }
  els.findCount.textContent = `${state.findIndex + 1}/${matches.length}`;
}

function selectFindMatch(delta) {
  if (!state.findMatches.length) recomputeFindMatches(true);
  if (!state.findMatches.length) return;
  state.findIndex = (state.findIndex + delta + state.findMatches.length) % state.findMatches.length;
  const hit = state.findMatches[state.findIndex];
  els.findCount.textContent = `${state.findIndex + 1}/${state.findMatches.length}`;
  els.editor.focus();
  els.editor.setSelectionRange(hit.start, hit.end);
  updateCursorStatus();
  const lineSpan = els.backdrop.children[state.activeLine - 1];
  if (lineSpan) {
    const t = Math.max(0, lineSpan.offsetTop - els.editor.clientHeight * 0.35);
    els.editor.scrollTop = t;
    els.backdrop.scrollTop = t;
  }
}

function replaceCurrentFindMatch() {
  recomputeFindMatches(false);
  if (!state.findMatches.length || state.findIndex < 0) return;
  const hit = state.findMatches[state.findIndex];
  const rep = els.replaceInput.value;
  pushUndoSnapshot();
  els.editor.setRangeText(rep, hit.start, hit.end, "end");
  onEditorMutated();
  recomputeFindMatches(true);
}

function replaceAllFindMatches() {
  recomputeFindMatches(false);
  const count = state.findMatches.length;
  if (!count) return showToast("No matches in selected scope");
  const rep = els.replaceInput.value;
  pushUndoSnapshot();
  let txt = els.editor.value;
  for (let i = state.findMatches.length - 1; i >= 0; i--) {
    const hit = state.findMatches[i];
    txt = txt.slice(0, hit.start) + rep + txt.slice(hit.end);
  }
  updateEditorContent(txt, true);
  recomputeFindMatches(false);
  showToast(`Replaced ${count} match(es)`);
}

function openFindBar(focusReplace = false) {
  els.findBar.classList.remove("hidden");
  const sel = els.editor.value.slice(els.editor.selectionStart, els.editor.selectionEnd);
  if (sel && !sel.includes("\n")) els.findInput.value = sel;
  recomputeFindMatches(true);
  (focusReplace ? els.replaceInput : els.findInput).focus();
  (focusReplace ? els.replaceInput : els.findInput).select();
}

function onEditorMutated() {
  setDirty(true);
  stashCrashDraftAndScheduleAutosave();
  updateCursorStatus({ skipHighlight: true });
  renderSyntaxHighlight(els.editor.value, state.activeLine);
  if (!els.findBar.classList.contains("hidden")) recomputeFindMatches(false);
  scheduleParse();
  state.room.edit(els.editor.value);
}

/** Show text that came from the shared room or the server, keeping the caret where it was. */
function showRemoteText(next) {
  const prev = els.editor.value;
  if (next === prev) return;
  const shortest = Math.min(prev.length, next.length);
  let start = 0;
  while (start < shortest && prev[start] === next[start]) start++;
  let end = 0;
  while (end < shortest - start && prev[prev.length - 1 - end] === next[next.length - 1 - end]) end++;
  const move = (pos) => {
    if (pos <= start) return pos;
    if (pos >= prev.length - end) return pos + next.length - prev.length;
    return Math.min(pos, next.length - end);
  };
  const { selectionStart, selectionEnd, scrollTop } = els.editor;
  els.editor.value = next;
  els.editor.setSelectionRange(move(selectionStart), move(selectionEnd));
  els.editor.scrollTop = scrollTop;
  updateCursorStatus({ skipHighlight: true });
  renderSyntaxHighlight(next, state.activeLine);
  scheduleParse();
}

function updateEditorContent(newText, markDirty = true) {
  if (markDirty && els.editor.value && els.editor.value !== newText) {
    pushUndoSnapshot();
  }
  els.editor.value = newText;
  if (markDirty) {
    setDirty(true);
    stashCrashDraftAndScheduleAutosave();
  }
  updateCursorStatus({ skipHighlight: true });
  renderSyntaxHighlight(newText, state.activeLine);
  if (!els.findBar.classList.contains("hidden")) recomputeFindMatches(false);
  scheduleParse(true);
  if (markDirty) state.room.edit(newText);
}

function insertAtCursor(before, after = "", placeholder = "") {
  pushUndoSnapshot();
  const start = els.editor.selectionStart;
  const end = els.editor.selectionEnd;
  const selected = els.editor.value.slice(start, end) || placeholder;
  els.editor.focus();
  els.editor.setRangeText(`${before}${selected}${after}`, start, end, "select");
  els.editor.setSelectionRange(start + before.length, start + before.length + selected.length);
  onEditorMutated();
}

function applyToolbarSnippet(kind) {
  switch (kind) {
    case "title":
      getPaletteActions().openTitleBuilder();
      break;
    case "act": insertAtCursor("\n\n# ", "\n= Act synopsis...\n", "Act II"); break;
    case "synopsis": insertAtCursor("\n= ", "\n", "Scene beat..."); break;
    case "int": insertAtCursor("\n\nINT. ", "\n\n", "LOCATION - DAY"); break;
    case "ext": insertAtCursor("\n\nEXT. ", "\n\n", "LOCATION - NIGHT"); break;
    case "character": insertAtCursor("\n\n", "\nDialogue...\n", "CHARACTER"); break;
    case "paren": insertAtCursor("\n(", ")\n", "beat"); break;
    case "dual": insertAtCursor("\n\n", " ^\nOverlapping speech...\n", "SECOND CHARACTER"); break;
    case "transition": insertAtCursor("\n\n", "\n\n", "CUT TO:"); break;
    case "note": insertAtCursor("[[", "]]", "Writer note"); break;
    case "storyline": insertAtCursor("\n[[storyline: ", "]]\n", "A-Plot"); break;
    case "pagebreak": insertAtCursor("\n\n===\n\n", ""); break;
  }
}

/* LIBRARY, UNIVERSAL IMPORT / PDF MELTER, EXPORTS & REPORTS */
function setDirty(dirty) {
  state.dirty = dirty;
  els.saveStatus.textContent = dirty ? "Unsaved" : "Saved";
  els.saveStatus.classList.toggle("dirty", dirty);
}

async function loadTemplatesAndLibrary() {
  const [tplRes, listRes] = await Promise.all([apiFetch("/api/templates"), apiFetch("/api/scripts")]);
  if (!tplRes.ok || !listRes.ok) return;
  state.templates = await tplRes.json();
  state.savedScripts = await listRes.json();
  renderTemplatesList();
  renderSavedScriptsList();
}

function renderSavedScriptsList() {
  if (!state.savedScripts.length) {
    els.savedList.innerHTML = `<div class="outline-empty">No saved scripts yet.</div>`;
    return;
  }
  // Group by Project / Series folder
  const byProj = {};
  for (const s of state.savedScripts) {
    const p = s.project || "Default Project";
    (byProj[p] = byProj[p] || []).push(s);
  }
  let html = "";
  for (const [proj, list] of Object.entries(byProj)) {
    html += `<div class="project-group-title">📁 ${escapeHtml(proj)}</div>`;
    html += list
      .map(
        (s) => `
      <div class="item-card${s.id === state.currentId ? " current" : ""}" data-id="${escapeHtml(s.id)}">
        <div class="item-card-top">
          <span class="item-card-title">${escapeHtml(s.title)}</span>
          <button class="del-script-btn" data-del="${escapeHtml(s.id)}">✕</button>
        </div>
        <div class="item-card-desc">${escapeHtml(s.filename)} · ${(s.size_bytes / 1024).toFixed(1)} KB</div>
      </div>`
      )
      .join("");
  }
  els.savedList.innerHTML = html;

  els.savedList.querySelectorAll(".item-card").forEach((card) => {
    card.addEventListener("click", async (e) => {
      const del = e.target.closest("[data-del]");
      if (del) {
        e.stopPropagation();
        const id = del.dataset.del;
        if (!confirm(`Delete "${id}"? This cannot be undone.`)) return;
        const res = await apiFetch(`/api/scripts/${encodeURIComponent(id)}`, { method: "DELETE" });
        if (!res.ok) {
          showToast(res.status === 403 ? "Viewer role is read-only" : "Could not delete script");
          return;
        }
        if (id === state.currentId) detachDeletedScript();
        await loadTemplatesAndLibrary();
        showToast("Deleted script");
        return;
      }
      if (state.isNew || card.dataset.id !== state.currentId) await openSavedScript(card.dataset.id);
    });
  });
}

function renderTemplatesList() {
  els.templatesList.innerHTML = state.templates
    .map(
      (t) => `
      <div class="item-card" data-tpl="${escapeHtml(t.id)}">
        <div class="item-card-top">
          <span class="item-card-title">${escapeHtml(t.name)}</span>
          <span class="item-card-cat">${escapeHtml(t.category)}</span>
        </div>
        <div class="item-card-desc">${escapeHtml(t.description)}</div>
      </div>`
    )
    .join("");
  els.templatesList.querySelectorAll("[data-tpl]").forEach((card) => {
    card.addEventListener("click", () => {
      const tpl = state.templates.find((t) => t.id === card.dataset.tpl);
      if (tpl) createScript(tpl.id, tpl.content);
    });
  });
}

function renderFountainGuide() {
  els.guideList.innerHTML = FOUNTAIN_GUIDE_ITEMS.map(
    (g, i) => `
      <div class="guide-card">
        <div class="guide-card-head">
          <span class="guide-card-title">${escapeHtml(g.title)}</span>
          <button class="chip-btn" data-gidx="${i}">Insert</button>
        </div>
        <pre class="guide-code">${escapeHtml(g.code)}</pre>
      </div>`
  ).join("");
  els.guideList.querySelectorAll("[data-gidx]").forEach((b) =>
    b.addEventListener("click", () => insertAtCursor(FOUNTAIN_GUIDE_ITEMS[Number(b.dataset.gidx)].snippet, ""))
  );
}

/** Point the editor at a script file. The caller puts the text into the editor. */
function attachScript(detail) {
  state.currentId = detail.id;
  state.isNew = false;
  state.compareSnapshotId = null;
  els.slugInput.value = detail.id;
  els.editor.readOnly = false;
  state.peerCursors = [];
  state.room.open(detail.id, detail.content);
}

/** The open script's file is gone. Keep the text; saving it makes a new file. */
function detachDeletedScript() {
  clearTimeout(state.autosaveTimer);
  clearTimeout(state.metaSaveTimer);
  state.room.close();
  state.isNew = true;
  setDirty(true);
  els.collabPill.textContent = "○";
  els.collabPill.title = "This script was deleted";
}

/** Save what is still pending for the open script before another one replaces it. */
async function leaveCurrentScript() {
  if (state.isNew) return flushCrashDraftNow();
  if (state.dirty && state.authRole !== "viewer") await saveCurrentScript({ silent: true });
  await saveMeta();
  // Whatever could not be saved is offered again when the script is next opened.
  flushCrashDraftNow();
}

/** Returns whether the script is now open. */
async function openSavedScript(id) {
  const request = ++state.openRequest;
  await leaveCurrentScript();
  const res = await apiFetch(`/api/scripts/${encodeURIComponent(id)}`);
  if (!res.ok) {
    showToast("Could not open script");
    return false;
  }
  const detail = await res.json();
  await saveMeta(); // Notes may have changed while the script was loading.
  if (request !== state.openRequest) return false; // Another script was opened meanwhile.
  flushCrashDraftNow();
  clearTimeout(state.autosaveTimer);
  clearTimeout(state.metaSaveTimer);
  state.metaDirty = false;
  state.undoStack = [];
  state.redoStack = [];
  attachScript(detail);
  updateEditorContent(detail.content, false);
  setDirty(false);
  adoptMeta(detail.meta);
  checkCrashRecoveryDraft(detail.id, detail.content);
  renderSavedScriptsList();
  return true;
}

/** Ask the server for a new file. It picks a free name, so nothing is ever overwritten. */
async function requestNewScript(name, content) {
  const res = await apiFetch("/api/scripts", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ id: name, content, create: true }),
  });
  if (res.ok) return res.json();
  showToast(res.status === 403 ? "Viewer role is read-only" : "Could not create script");
  return null;
}

/** Create a script and open it. Returns whether that worked. */
async function createScript(name, content) {
  const created = await requestNewScript(name, content);
  if (!created || !(await openSavedScript(created.id))) return false;
  await loadTemplatesAndLibrary();
  showToast(`Created ${created.filename}`);
  return true;
}

/** Give the text in the editor its own new file and keep working on that one. */
async function saveAsNewScript(name) {
  const created = await requestNewScript(name, els.editor.value);
  if (!created) return;
  try {
    localStorage.removeItem(`md2script-draft:${state.currentId}`);
  } catch (_) {}
  attachScript(created);
  state.room.edit(els.editor.value);
  setDirty(els.editor.value !== created.content);
  if (state.dirty) stashCrashDraftAndScheduleAutosave();
  // The new file starts with empty metadata, so everything we have is a change.
  state.metaBase = created.meta;
  state.metaDirty = true;
  await saveMeta();
  await loadTemplatesAndLibrary();
  showToast(`Saved ${created.filename}`);
}

const saveCurrentScript = serialized(async ({ silent = false } = {}) => {
  const name = els.slugInput.value.trim();
  if (state.isNew) return saveAsNewScript(name || "untitled-script");
  // Autosave ignores a half-typed name; only an explicit save makes a copy under it.
  if (!silent && name && name !== state.currentId) return saveAsNewScript(name);

  const id = state.currentId;
  const sent = els.editor.value;
  let res = null;
  try {
    res = await apiFetch(`/api/scripts/${encodeURIComponent(id)}`, {
      method: "PUT",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ content: sent, live: state.room.live, base_content: state.room.base }),
    });
  } catch (_) {}
  if (!res?.ok) {
    if (!silent) showToast(res?.status === 403 ? "Viewer role is read-only" : "Save failed");
    // The server is unreachable or in trouble: keep trying while there is something to save.
    if (!res || res.status >= 500) stashCrashDraftAndScheduleAutosave();
    return;
  }
  const saved = await res.json();
  if (id !== state.currentId) return;
  state.room.saved(sent, saved.content);
  setDirty(els.editor.value !== saved.content);
  if (state.dirty) {
    stashCrashDraftAndScheduleAutosave();
  } else {
    clearTimeout(state.crashStashTimer);
    try {
      localStorage.removeItem(`md2script-draft:${id}`);
    } catch (_) {}
  }
  if (silent) {
    if (!state.dirty) els.saveStatus.textContent = "Autosaved";
  } else {
    await saveMeta();
    await loadTemplatesAndLibrary();
    showToast(`Saved ${saved.filename}`);
  }
});

function arrayBufferToBase64(buffer) {
  const bytes = new Uint8Array(buffer);
  let binary = "";
  const chunk = 0x8000;
  for (let i = 0; i < bytes.length; i += chunk) {
    binary += String.fromCharCode(...bytes.subarray(i, i + chunk));
  }
  return btoa(binary);
}

async function importOrMeltFile(file) {
  const buf = await file.arrayBuffer();
  const data_base64 = arrayBufferToBase64(buf);
  const res = await apiFetch("/api/import", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ filename: file.name, data_base64 }),
  });
  if (!res.ok) {
    const msg = await res.text();
    showToast(`Import failed: ${msg}`);
    return;
  }
  const out = await res.json();
  const stem = file.name.replace(/\.[^.]+$/, "") || "imported-script";
  if (!(await createScript(stem, out.fountain))) return;
  if (out.shelf_json) {
    try {
      state.meta.shelf = JSON.parse(out.shelf_json);
      renderShelf();
      scheduleSaveMeta();
    } catch (_) {}
  }
  showToast(`${out.detected_format}: imported ${file.name}`);
}

async function exportFormat(fmt, extraRecipients = []) {
  const filename = els.slugInput.value.trim() || "screenplay";
  if (fmt === "fountain") {
    downloadBlob(new Blob([els.editor.value], { type: "text/plain;charset=utf-8" }), `${filename}.fountain`);
    return;
  }
  const inlineTab = fmt === "pdf-tab";
  const endpoint =
    fmt === "pdf" || inlineTab
      ? `/api/export/pdf${inlineTab ? "?disposition=inline" : ""}`
      : `/api/export/${encodeURIComponent(fmt)}`;

  let blob = null;
  let usedOfflineWasm = false;
  try {
    const res = await apiFetch(endpoint, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        content: els.editor.value,
        filename,
        options: getLayoutOptions(),
        script_id: state.currentId,
        compare_snapshot_id: state.compareSnapshotId,
        recipients: extraRecipients,
        shelf_json: JSON.stringify(state.meta.shelf || []),
      }),
    });
    if (!res.ok) throw new Error(`HTTP ${res.status}`);
    blob = await res.blob();
  } catch (_) {
    if (fmt === "pdf" || inlineTab) {
      const pdfBytes = await wasmRenderPdfOffline({
        content: els.editor.value,
        options: getLayoutOptions(),
      });
      if (pdfBytes) {
        blob = new Blob([pdfBytes], { type: "application/pdf" });
        usedOfflineWasm = true;
      }
    }
  }
  if (!blob) return showToast("Export failed");
  if (inlineTab) {
    window.open(URL.createObjectURL(blob), "_blank", "noopener");
  } else {
    const extMap = {
      pdf: "pdf",
      epub: "epub",
      docx: "docx",
      fdx: "fdx",
      html: "html",
      rtf: "rtf",
      txt: "txt",
      textbundle: "textbundle.zip",
      "watermark-batch": "watermarked-batch.zip",
    };
    downloadBlob(blob, `${filename}.${extMap[fmt] || fmt}`);
    showToast(
      `Exported ${filename}.${extMap[fmt] || fmt}${usedOfflineWasm ? " (Offline Rust WASM)" : ""}`
    );
  }
}

async function downloadBreakdownReport(kind, fmt) {
  const res = await apiFetch(`/api/reports/${encodeURIComponent(kind)}?format=${encodeURIComponent(fmt)}`, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({
      content: els.editor.value,
      options: getLayoutOptions(),
      script_id: state.currentId,
      character_groups: state.meta.character_groups || {},
    }),
  });
  if (!res.ok) return showToast("Report generation failed");
  const blob = await res.blob();
  const slug = els.slugInput.value.trim() || "screenplay";
  downloadBlob(blob, `${slug}-${kind}-report.${fmt}`);
  showToast(`Downloaded ${kind} ${fmt.toUpperCase()} report`);
}

function downloadBlob(blob, filename) {
  const url = URL.createObjectURL(blob);
  const a = document.createElement("a");
  a.href = url;
  a.download = filename;
  document.body.appendChild(a);
  a.click();
  a.remove();
  setTimeout(() => URL.revokeObjectURL(url), 5000);
}

/* WRITING SPRINTS TIMER */
function startSprint(minutes) {
  clearInterval(state.sprintTimer);
  state.sprintDurationMin = minutes;
  state.sprintStartWords = state.laidOut?.stats?.word_count || 0;
  state.sprintEndMs = Date.now() + minutes * 60 * 1000;

  const tick = () => {
    const remSec = Math.max(0, Math.round((state.sprintEndMs - Date.now()) / 1000));
    const mm = String(Math.floor(remSec / 60)).padStart(2, "0");
    const ss = String(remSec % 60).padStart(2, "0");
    els.sprintPill.textContent = `⏱ ${mm}:${ss}`;
    if (remSec <= 0) finishSprint(true);
  };
  tick();
  state.sprintTimer = setInterval(tick, 1000);
  showToast(`Started ${minutes}m writing sprint!`);
}

async function finishSprint(completedFull = false) {
  if (!state.sprintTimer) return;
  clearInterval(state.sprintTimer);
  state.sprintTimer = null;
  els.sprintPill.textContent = "⏱ Sprint";

  const curWords = state.laidOut?.stats?.word_count || 0;
  const delta = curWords - state.sprintStartWords;
  await apiFetch("/api/sprints", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({
      script_id: state.currentId,
      duration_minutes: state.sprintDurationMin,
      words_delta: delta,
      total_words: curWords,
    }),
  });
  showToast(
    `${completedFull ? "Sprint complete!" : "Sprint logged:"} ${delta >= 0 ? "+" : ""}${delta} words`
  );
}

/* REAL-TIME WRITERS' ROOM WEBSOCKET (3-WAY MERGE + REMOTE CURSORS) & EXTERNAL FILE WATCHER SSE */
function connectRoomSocket(scriptId) {
  const proto = location.protocol === "https:" ? "wss" : "ws";
  const tokQ = state.authToken ? `?token=${encodeURIComponent(state.authToken)}` : "";
  return new WebSocket(`${proto}://${location.host}/api/ws/${encodeURIComponent(scriptId)}${tokQ}`);
}

function showPeerCount(peers) {
  const n = Math.max(1, peers || 1);
  els.collabPill.textContent = `● ${n}`;
  els.collabPill.title = `${n} writer(s) connected to ${state.currentId} (CRDT live)`;
}

function showPeerCursors(cursors) {
  state.peerCursors = (cursors || []).filter((c) => c.client_id !== state.clientId);
  renderSyntaxHighlight(els.editor.value, state.activeLine);
}

function onRoomEvent(msg) {
  switch (msg.type) {
    case "joined":
      els.editor.readOnly = !msg.can_write;
      showPeerCount(msg.peers);
      showPeerCursors(msg.cursors);
      break;
    case "peers":
      showPeerCount(msg.peers);
      break;
    case "cursors":
      showPeerCursors(msg.cursors);
      break;
    case "meta_sync":
      if (msg.sender !== state.clientId) refreshMeta();
      break;
    case "deleted":
      detachDeletedScript();
      showToast("Another writer deleted this script. Saving keeps your copy as a new file.");
      break;
    case "error":
      showToast(msg.message);
      break;
    case "offline":
      els.collabPill.textContent = "○";
      els.collabPill.title = "Offline: reconnecting. Your edits are kept and merged afterwards.";
      showPeerCursors([]);
      break;
  }
}

state.room = new RoomSync({
  clientId: state.clientId,
  connect: connectRoomSocket,
  onText: showRemoteText,
  onEvent: onRoomEvent,
});

function connectFileWatcherSse() {
  try {
    const tokQ = state.authToken ? `?token=${encodeURIComponent(state.authToken)}` : "";
    state.fileEvents?.close();
    const es = new EventSource(`/api/events${tokQ}`);
    state.fileEvents = es;
    es.onmessage = async (ev) => {
      try {
        const data = JSON.parse(ev.data);
        const id = state.currentId;
        if (data.type !== "disk_change" || data.id !== id || state.isNew) return;
        // Reading the script makes the server merge the file into the live room, if there is one.
        const res = await apiFetch(`/api/scripts/${encodeURIComponent(id)}`);
        if (!res.ok || state.room.live) return;
        const detail = await res.json();
        // Unsaved edits are merged with the file by the next save.
        if (id === state.currentId && !state.dirty) state.room.saved(els.editor.value, detail.content);
      } catch (_) {}
    };
  } catch (_) {}
}

/* PLUGINS LOADER */
async function initPlugins() {
  const registry = createPluginRegistry(() => ({
    scriptId: state.currentId,
    activeLine: state.activeLine,
    laidOut: state.laidOut,
    analytics: state.analytics,
    getContent: () => els.editor.value,
    setContent: (txt) => updateEditorContent(txt, true),
    jumpToLine: (ln) => jumpToLineAndPreview(ln),
    showModal,
    closeModal,
    toast: showToast,
    escapeHtml,
  }));

  const drawMenu = () => {
    const list = registry.list();
    els.pluginsPopover.innerHTML =
      `<div class="popover-title">Plugins (./plugins/)</div>` +
      (list.length
        ? list
            .map(
              (p) =>
                `<button class="menu-item-btn" data-plug="${escapeHtml(p.id)}" title="${escapeHtml(p.description || "")}">${escapeHtml(p.name)}</button>`
            )
            .join("")
        : `<div class="item-card-desc">No plugins loaded.</div>`);
    els.pluginsPopover.querySelectorAll("[data-plug]").forEach((btn) => {
      btn.addEventListener("click", () => {
        els.pluginsPopover.classList.add("hidden");
        registry.run(btn.dataset.plug);
      });
    });
  };
  document.addEventListener("md2script:plugins-updated", drawMenu);

  const res = await apiFetch("/api/plugins");
  if (res.ok) {
    const descriptors = await res.json();
    for (const d of descriptors) {
      const s = document.createElement("script");
      s.src = `/plugins/${encodeURIComponent(d.filename)}`;
      document.body.appendChild(s);
    }
  }
  drawMenu();
}

/* LOCAL SELF-HOSTED OLLAMA RESEARCH HELPER */
async function askLocalOllama() {
  const prompt = window.prompt("Ask your local self-hosted Ollama (http://127.0.0.1:11434) for synonyms, era facts, or beat ideas:");
  if (!prompt) return;
  try {
    const r = await fetch("http://127.0.0.1:11434/api/generate", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ model: "llama3.2", prompt, stream: false }),
    });
    const d = await r.json();
    showModal("Local Ollama Research", `<div class="item-card-desc" style="white-space:pre-wrap">${escapeHtml(d.response || "No output")}</div>`);
  } catch (_) {
    showModal(
      "Local Ollama Offline",
      `<div class="item-card-desc">No local Ollama instance detected on <code>http://127.0.0.1:11434</code>. Start Ollama locally with <code>ollama serve</code> for 100% private offline research lookups.</div>`
    );
  }
}

function applyCustomThemePalette(themeObj) {
  if (!themeObj?.colors) return;
  for (const [cssVar, val] of Object.entries(themeObj.colors)) {
    document.documentElement.style.setProperty(cssVar, val);
  }
  localStorage.setItem("md2script-custom-theme", JSON.stringify(themeObj));
  showToast(`Applied custom theme: ${themeObj.name}`);
}

function clearCustomThemeVars() {
  ["--bg-app", "--bg-surface", "--bg-elevated", "--text-main", "--accent", "--cyan", "--paper-bg", "--paper-ink"].forEach((v) =>
    document.documentElement.style.removeProperty(v)
  );
  localStorage.removeItem("md2script-custom-theme");
}

/* COMMAND PALETTE ACTIONS MAP */
function getPaletteActions() {
  return {
    insertWord: (w) => insertAtCursor(w, ""),
    openLookup: (initialWord) => {
      const sel = els.editor.value.slice(els.editor.selectionStart, els.editor.selectionEnd).trim();
      openLookupModal(initialWord || sel, (chosen) => insertAtCursor(chosen, ""));
    },
    openTitleBuilder: () =>
      openTitlePageBuilderModal({
        content: els.editor.value,
        customPages: state.meta.custom_pages || [],
        characters: state.laidOut?.stats?.characters || [],
        lookbookMd: els.lookbookTextarea.value,
        onApply: (updatedFountain, customPages) => {
          state.meta.custom_pages = customPages;
          scheduleSaveMeta();
          updateEditorContent(updatedFountain, true);
          showToast(`Updated Title Page & ${customPages.length} custom PDF page(s)`);
        },
      }),
    openThemeBuilder: () =>
      openThemeBuilderModal({
        customThemes: state.meta.custom_themes || [],
        applyCustomTheme: applyCustomThemePalette,
        clearCustomThemeVars,
        onSaveCustomTheme: (th) => {
          state.meta.custom_themes = (state.meta.custom_themes || []).filter((x) => x.name !== th.name);
          state.meta.custom_themes.unshift(th);
          applyCustomThemePalette(th);
          scheduleSaveMeta();
        },
      }),
    openNames: () =>
      openNameDatabaseModal((name, asCue) => {
        if (asCue) insertAtCursor(`\n\n${name}\n`, "");
        else insertAtCursor(name, "");
      }),
    openRename: () =>
      openRenameCharacterModal(state.laidOut?.stats?.characters || [], els.editor.value, (updated, count, oldN, newN) => {
        updateEditorContent(updated, true);
        showToast(`Renamed ${oldN} → ${newN} (${count} replacements)`);
      }),
    openProduction: async () => {
      // Snapshots belong to a file.
      if (state.isNew) await saveCurrentScript({ silent: true });
      openProductionModal({
        scriptId: state.currentId,
        content: els.editor.value,
        compareSnapshotId: state.compareSnapshotId,
        onSetCompareSnapshot: (snapId, revCol) => {
          state.compareSnapshotId = snapId;
          if (revCol) document.getElementById("opt-rev-color").value = revCol;
          scheduleParse(true);
          showToast(snapId ? "Live revision compare (*) active" : "Cleared revision compare");
        },
        onRestoreContent: (txt, lbl) => {
          updateEditorContent(txt, true);
          showToast(`Restored snapshot: ${lbl}`);
        },
        onJumpToLine: (ln) => jumpToLineAndPreview(ln),
        onExportBatchWatermarks: (recipients) => exportFormat("watermark-batch", recipients),
      });
    },
    openSides: () =>
      openSidesModal(state.laidOut?.stats?.characters || [], state.sidesFilter, (newSides, downloadNow) => {
        state.sidesFilter = newSides;
        scheduleParse(true);
        if (downloadNow) setTimeout(() => exportFormat("pdf"), 120);
      }),
    openSprints: () =>
      openSprintsModal({
        scriptId: state.currentId,
        sprintActive: Boolean(state.sprintTimer),
        currentWords: state.laidOut?.stats?.word_count || 0,
        onStartSprint: startSprint,
        onStopSprint: () => finishSprint(false),
        toast: showToast,
      }),
    switchView: switchWorkspaceView,
    toggleTypewriter: () => {
      const cb = document.getElementById("opt-typewriter");
      cb.checked = !cb.checked;
      showToast(`Typewriter scrolling ${cb.checked ? "ON" : "OFF"}`);
    },
    toggleFocusMode: () => {
      const cb = document.getElementById("opt-focus-mode");
      cb.checked = !cb.checked;
      els.editorStage.classList.toggle("focus-mode", cb.checked);
      showToast(`Focus mode ${cb.checked ? "ON" : "OFF"}`);
    },
    triggerImport: () => document.getElementById("file-import-input").click(),
    openFindBar: () => openFindBar(false),
    openWorkspaceSearch: () =>
      openWorkspaceSearchModal(async (hit) => {
        if (hit.slug && hit.slug !== state.currentId) {
          await openSavedScript(hit.slug);
        }
        if (hit.kind === "lookbook") {
          switchWorkspaceView("lookbook");
        } else if (hit.line) {
          jumpToLineAndPreview(hit.line);
        }
      }),
    openUsersAndShares: () =>
      openUsersAndSharesModal({
        // Read when used: saving a new script first gives it its id.
        get scriptId() {
          return state.currentId;
        },
        hasStoredToken: Boolean(state.authToken),
        ensureSaved: () => saveCurrentScript({ silent: true }),
        onAuthenticated: (authData) => setAuthSession(authData),
        onLogout: () => {
          setAuthSession(null);
          showToast("Signed out");
        },
        toast: showToast,
      }),
    askLocalOllama,
  };
}

/* EVENT WIRING */
function bindEvents() {
  const actions = getPaletteActions();

  els.editor.addEventListener("beforeinput", (e) => {
    const now = Date.now();
    if (now - state.lastTypingSnapMs > 900 || e.inputType === "insertLineBreak" || e.inputType?.startsWith("deleteBy")) {
      pushUndoSnapshot();
      state.lastTypingSnapMs = now;
    }
  });

  els.editor.addEventListener("input", () => {
    onEditorMutated();
    updateAutocomplete();
  });

  els.editor.addEventListener("scroll", () => {
    els.backdrop.scrollTop = els.editor.scrollTop;
    els.backdrop.scrollLeft = els.editor.scrollLeft;
  });

  els.editor.addEventListener("keydown", (e) => {
    if (!els.acPopup.classList.contains("hidden") && state.acItems.length) {
      if (e.key === "ArrowDown") {
        e.preventDefault();
        state.acIndex = (state.acIndex + 1) % state.acItems.length;
        drawAutocompleteList();
        return;
      }
      if (e.key === "ArrowUp") {
        e.preventDefault();
        state.acIndex = (state.acIndex - 1 + state.acItems.length) % state.acItems.length;
        drawAutocompleteList();
        return;
      }
      if (e.key === "Tab" || e.key === "Enter") {
        e.preventDefault();
        acceptAutocomplete();
        return;
      }
      if (e.key === "Escape") {
        hideAutocomplete();
        return;
      }
    }
    // Slash lookup trigger at column 0 of an empty line
    if (e.key === "/" && !e.metaKey && !e.ctrlKey) {
      const pos = els.editor.selectionStart;
      const ls = els.editor.value.lastIndexOf("\n", pos - 1) + 1;
      const le = els.editor.value.indexOf("\n", pos);
      const curLine = els.editor.value.slice(ls, le === -1 ? els.editor.value.length : le);
      if (curLine === "") {
        e.preventDefault();
        openCommandPalette(actions);
      }
    }
  });

  ["click", "keyup", "select"].forEach((ev) => els.editor.addEventListener(ev, updateCursorStatus));
  els.editor.addEventListener("blur", () => setTimeout(hideAutocomplete, 150));

  // Preview click-to-jump
  els.previewPages.addEventListener("click", (e) => {
    const run = e.target.closest(".script-run[data-line]");
    if (run) jumpToLineAndPreview(Number(run.dataset.line));
  });
  els.previewScroll.addEventListener("scroll", () => {
    if (!state.virtualPreview.rafPending) {
      state.virtualPreview.rafPending = true;
      requestAnimationFrame(syncVirtualizedPreviewPages);
    }
  });

  // Topbar view switcher & timeline toggle
  document.querySelectorAll(".view-btn").forEach((btn) =>
    btn.addEventListener("click", () => switchWorkspaceView(btn.dataset.layout))
  );

  document.getElementById("btn-toggle-timeline").addEventListener("click", (e) => {
    state.showTimeline = !state.showTimeline;
    e.currentTarget.classList.toggle("btn-secondary", state.showTimeline);
    els.timelineDock.classList.toggle("hidden", !state.showTimeline);
    document.body.classList.toggle("has-timeline", state.showTimeline);
    if (state.showTimeline && state.laidOut) {
      renderTimeline(els.timelineDock, state.laidOut, state.activeLine, jumpToLineAndPreview);
    }
  });

  // Sidebar tabs
  document.querySelectorAll(".sidebar-tab").forEach((tab) =>
    tab.addEventListener("click", () => {
      document.querySelectorAll(".sidebar-tab").forEach((t) => t.classList.remove("active"));
      document.querySelectorAll(".tab-panel").forEach((p) => p.classList.remove("active"));
      tab.classList.add("active");
      document.getElementById(`tab-${tab.dataset.tab}`).classList.add("active");
    })
  );

  // Popover toggles
  const bindPopover = (btnId, popEl) => {
    document.getElementById(btnId).addEventListener("click", (e) => {
      e.stopPropagation();
      [els.formatPopover, els.exportPopover, els.pluginsPopover].forEach((p) => {
        if (p !== popEl) p.classList.add("hidden");
      });
      popEl.classList.toggle("hidden");
    });
  };
  bindPopover("btn-format-settings", els.formatPopover);
  bindPopover("btn-export-menu", els.exportPopover);
  bindPopover("btn-plugins-menu", els.pluginsPopover);

  document.addEventListener("click", (e) => {
    if (!e.target.closest(".dropdown-wrap")) {
      els.formatPopover.classList.add("hidden");
      els.exportPopover.classList.add("hidden");
      els.pluginsPopover.classList.add("hidden");
    }
  });

  // Modal close
  document.getElementById("modal-close").addEventListener("click", closeModal);
  document.getElementById("modal-backdrop").addEventListener("click", (e) => {
    if (e.target.id === "modal-backdrop") closeModal();
  });

  // Tools & Modals buttons
  document.getElementById("btn-cmd-palette").addEventListener("click", () => openCommandPalette(actions));
  document.getElementById("btn-lookup-word").addEventListener("click", () => actions.openLookup(""));
  document.getElementById("btn-theme-builder").addEventListener("click", () => {
    els.formatPopover.classList.add("hidden");
    actions.openThemeBuilder();
  });
  document.getElementById("grammar-mode-select").addEventListener("change", (e) => {
    state.grammarMode = e.target.value;
    renderSyntaxHighlight(els.editor.value, state.activeLine);
    if (state.grammarMode !== "off" && !state.grammar) {
      scheduleParse(true);
    } else {
      renderGrammarBar();
    }
  });
  document.getElementById("btn-open-names").addEventListener("click", actions.openNames);
  document.getElementById("btn-open-rename").addEventListener("click", actions.openRename);
  document.getElementById("btn-revisions").addEventListener("click", actions.openProduction);
  document.getElementById("btn-sprint-pill").addEventListener("click", actions.openSprints);
  document.getElementById("menu-open-sides").addEventListener("click", () => {
    els.exportPopover.classList.add("hidden");
    actions.openSides();
  });
  document.getElementById("menu-open-batch").addEventListener("click", () => {
    els.exportPopover.classList.add("hidden");
    actions.openProduction();
  });
  document.getElementById("menu-open-share").addEventListener("click", () => {
    els.exportPopover.classList.add("hidden");
    actions.openUsersAndShares();
  });

  // Undo / Redo & Scoped Find/Replace bar controls
  document.getElementById("btn-undo").addEventListener("click", performUndo);
  document.getElementById("btn-redo").addEventListener("click", performRedo);
  document.getElementById("btn-toggle-find").addEventListener("click", () => {
    if (els.findBar.classList.contains("hidden")) openFindBar(false);
    else els.findBar.classList.add("hidden");
  });
  document.getElementById("btn-find-close").addEventListener("click", () => els.findBar.classList.add("hidden"));
  els.findInput.addEventListener("input", () => recomputeFindMatches(true));
  els.findScope.addEventListener("change", () => recomputeFindMatches(true));
  els.findCase.addEventListener("change", () => recomputeFindMatches(true));
  els.findRegex.addEventListener("change", () => recomputeFindMatches(true));
  document.getElementById("btn-find-next").addEventListener("click", () => selectFindMatch(1));
  document.getElementById("btn-find-prev").addEventListener("click", () => selectFindMatch(-1));
  document.getElementById("btn-replace-one").addEventListener("click", replaceCurrentFindMatch);
  document.getElementById("btn-replace-all").addEventListener("click", replaceAllFindMatches);
  els.findInput.addEventListener("keydown", (e) => {
    if (e.key === "Enter") {
      e.preventDefault();
      selectFindMatch(e.shiftKey ? -1 : 1);
    } else if (e.key === "Escape") {
      els.findBar.classList.add("hidden");
      els.editor.focus();
    }
  });

  // Export menu items
  document.querySelectorAll("[data-exp]").forEach((btn) =>
    btn.addEventListener("click", () => {
      els.exportPopover.classList.add("hidden");
      exportFormat(btn.dataset.exp);
    })
  );

  // Theme, Focus & Layout options
  document.getElementById("opt-theme").addEventListener("change", (e) => {
    clearCustomThemeVars();
    document.documentElement.dataset.theme = e.target.value;
    localStorage.setItem("md2script-theme", e.target.value);
  });
  document.getElementById("opt-focus-mode").addEventListener("change", (e) => {
    els.editorStage.classList.toggle("focus-mode", e.target.checked);
  });

  [
    "opt-mode",
    "opt-paper",
    "opt-rev-color",
    "opt-watermark",
    "opt-title-page",
    "opt-scene-numbers",
    "opt-scene-continued",
    "opt-bold-headings",
    "opt-auto-contd",
    "opt-colored-pages",
    "opt-changed-only",
    "opt-lock-pages",
    "opt-justify-prose",
    "opt-include-sections",
    "opt-include-synopses",
    "opt-include-notes",
  ].forEach((id) => {
    document.getElementById(id).addEventListener("change", () => scheduleParse(true));
  });

  // Outline quick actions
  els.outlineFilter.addEventListener("input", () => {
    if (state.laidOut) {
      state.lastOutlineKey = computeOutlineFingerprint(
        state.laidOut.outline,
        els.outlineFilter.value.trim().toLowerCase()
      );
      renderOutlineTree(state.laidOut.outline);
    }
  });
  document.getElementById("btn-struct-add-act").addEventListener("click", () => {
    updateEditorContent(`${els.editor.value.trimEnd()}\n\n# New Act\n= Act synopsis...\n`, true);
  });
  document.getElementById("btn-struct-add-scene").addEventListener("click", () => {
    updateEditorContent(`${els.editor.value.trimEnd()}\n\nINT. NEW LOCATION - DAY\n\nAction.\n`, true);
  });

  // Shelf & Cut-to-Shelf
  document.getElementById("btn-shelf-add").addEventListener("click", () => {
    const kind = document.getElementById("shelf-kind").value;
    const title = document.getElementById("shelf-title").value.trim() || "Note";
    const content = document.getElementById("shelf-content").value.trim();
    state.meta.shelf = state.meta.shelf || [];
    state.meta.shelf.unshift({
      id: newRecordId(),
      kind,
      title,
      content,
      done: false,
      created_at: new Date().toISOString(),
    });
    document.getElementById("shelf-title").value = "";
    document.getElementById("shelf-content").value = "";
    renderShelf();
    scheduleSaveMeta();
  });

  document.getElementById("btn-cut-to-shelf").addEventListener("click", () => {
    const s = els.editor.selectionStart;
    const e = els.editor.selectionEnd;
    const sel = els.editor.value.slice(s, e).trim();
    if (!sel) return showToast("Select text in the editor first to send to The Shelf");
    state.meta.shelf = state.meta.shelf || [];
    state.meta.shelf.unshift({
      id: newRecordId(),
      kind: "cut",
      title: `Cut from Ln ${state.activeLine}`,
      content: sel,
      done: false,
      created_at: new Date().toISOString(),
    });
    pushUndoSnapshot();
    els.editor.setRangeText("", s, e, "start");
    onEditorMutated();
    renderShelf();
    scheduleSaveMeta();
    showToast("Moved selection to The Shelf");
  });

  // Review thread post
  document.getElementById("btn-review-add").addEventListener("click", () => {
    const author = document.getElementById("review-author").value.trim() || "Writer";
    const text = document.getElementById("review-text").value.trim();
    if (!text) return;
    state.meta.review_threads = state.meta.review_threads || [];
    state.meta.review_threads.unshift({
      id: newRecordId(),
      line: state.activeLine,
      author,
      text,
      resolved: false,
      created_at: new Date().toISOString(),
      replies: [],
    });
    document.getElementById("review-text").value = "";
    renderReviewsPanel();
    scheduleSaveMeta();
  });

  // Lookbook & image asset upload
  els.lookbookTextarea.addEventListener("input", () => {
    renderLookbookPreview();
    scheduleSaveMeta();
  });
  els.projectInput.addEventListener("change", scheduleSaveMeta);

  document.getElementById("lookbook-img-input").addEventListener("change", async (e) => {
    const file = e.target.files?.[0];
    if (!file) return;
    const data_base64 = arrayBufferToBase64(await file.arrayBuffer());
    const r = await apiFetch("/api/assets", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ filename: file.name, data_base64 }),
    });
    if (r.ok) {
      const d = await r.json();
      els.lookbookTextarea.value += `\n\n![${file.name}](${d.url})\n`;
      renderLookbookPreview();
      scheduleSaveMeta();
      showToast("Embedded image into Lookbook");
    }
    e.target.value = "";
  });

  // Toolbar snippets & wraps
  document.querySelectorAll("[data-snippet]").forEach((b) =>
    b.addEventListener("click", () => applyToolbarSnippet(b.dataset.snippet))
  );
  document.querySelectorAll("[data-wrap]").forEach((b) =>
    b.addEventListener("click", () => insertAtCursor(b.dataset.wrap, b.dataset.wrap, "text"))
  );

  // Zoom
  els.zoomSelect.addEventListener("change", () => {
    state.zoomMode = els.zoomSelect.value;
    if (state.laidOut) renderPreviewPages(state.laidOut);
  });
  const zoomSteps = ["0.65", "0.8", "0.95", "1.1", "1.25"];
  document.getElementById("zoom-out").addEventListener("click", () => {
    const cur = zoomSteps.indexOf(state.zoomMode);
    state.zoomMode = zoomSteps[Math.max(0, (cur === -1 ? 2 : cur) - 1)];
    els.zoomSelect.value = state.zoomMode;
    if (state.laidOut) renderPreviewPages(state.laidOut);
  });
  document.getElementById("zoom-in").addEventListener("click", () => {
    const cur = zoomSteps.indexOf(state.zoomMode);
    state.zoomMode = zoomSteps[Math.min(zoomSteps.length - 1, (cur === -1 ? 2 : cur) + 1)];
    els.zoomSelect.value = state.zoomMode;
    if (state.laidOut) renderPreviewPages(state.laidOut);
  });

  // Save, New, Universal Import / Melt PDF
  document.getElementById("btn-save").addEventListener("click", () => saveCurrentScript());
  document.getElementById("btn-new-script").addEventListener("click", () => {
    createScript(
      "untitled",
      `Title:\n    _**UNTITLED**_\nCredit: Written by\nAuthor: Your Name\n\n# Act I\n= Opening sequence\n\nINT. LOCATION - DAY\n\n`
    );
  });

  document.getElementById("file-import-input").addEventListener("change", async (e) => {
    const file = e.target.files?.[0];
    if (file) await importOrMeltFile(file);
    e.target.value = "";
  });

  window.addEventListener("pagehide", flushCrashDraftNow);

  // Global keyboard shortcuts
  document.addEventListener("keydown", (e) => {
    const mod = e.metaKey || e.ctrlKey;
    const k = e.key.toLowerCase();
    if (mod && k === "s") {
      e.preventDefault();
      saveCurrentScript();
    } else if (mod && k === "e") {
      e.preventDefault();
      exportFormat("pdf");
    } else if (mod && k === "k") {
      e.preventDefault();
      openCommandPalette(actions);
    } else if (mod && e.shiftKey && k === "f") {
      e.preventDefault();
      actions.openWorkspaceSearch();
    } else if (mod && k === "f") {
      e.preventDefault();
      openFindBar(false);
    } else if (mod && k === "h") {
      e.preventDefault();
      openFindBar(true);
    } else if (mod && k === "z" && !e.shiftKey) {
      e.preventDefault();
      performUndo();
    } else if ((mod && k === "z" && e.shiftKey) || (mod && k === "y")) {
      e.preventDefault();
      performRedo();
    } else if (e.key === "Escape") {
      closeModal();
    } else if (mod && document.activeElement === els.editor) {
      if (k === "b") { e.preventDefault(); insertAtCursor("**", "**", "bold"); }
      else if (k === "i") { e.preventDefault(); insertAtCursor("*", "*", "italic"); }
      else if (k === "u") { e.preventDefault(); insertAtCursor("_", "_", "underline"); }
    }
  });
}

/* BOOTSTRAP */
async function init() {
  const savedTheme = localStorage.getItem("md2script-theme");
  if (savedTheme) {
    document.documentElement.dataset.theme = savedTheme;
    document.getElementById("opt-theme").value = savedTheme;
  }
  const savedCustom = localStorage.getItem("md2script-custom-theme");
  if (savedCustom) {
    try { applyCustomThemePalette(JSON.parse(savedCustom)); } catch (_) {}
  }

  if ("serviceWorker" in navigator) {
    navigator.serviceWorker.register("/sw.js").catch(() => {});
  }
  preloadWasmEngine();

  renderFountainGuide();
  bindEvents();
  await Promise.all([loadTemplatesAndLibrary(), initPlugins()]);
  connectFileWatcherSse();

  if (state.savedScripts.length > 0) {
    await openSavedScript(state.savedScripts[0].id);
  } else if (state.templates.length > 0) {
    updateEditorContent(state.templates[0].content, false);
  }
}

init();
