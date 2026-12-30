# REST, WebSocket & Plugin API

**md2script** exposes a clean JSON/binary HTTP API, a real-time CRDT WebSocket room protocol, an SSE disk-watcher stream, and a browser JavaScript Plugin SDK.

---

## Authentication

When authentication is enabled (either user accounts exist in `.workspace/studio.db` or `MD2SCRIPT_AUTH_TOKEN` is configured), pass your session token (`sess_...`) or static service token via either:

- **HTTP Header (Recommended)**: `Authorization: Bearer <token>`
- **Query Parameter** (for browser WebSocket upgrades, SSE `EventSource`, or direct downloads): `?token=<token>`

Public endpoints that do **not** require a studio login:

- `GET /api/health`, `GET /api/auth/status`, `POST /api/auth/login`
- `GET /share/{token}`, `GET /api/share/{token}`, `GET /api/share/{token}/pdf` (governed by the share link's own TTL and optional passcode via `?passcode=` or `X-Share-Passcode` header)
- Static studio shell assets (`/`, `/app.js`, `/engine.wasm`, `/sw.js`, etc.)

---

## HTTP REST Endpoints

### Health & Authentication

| Method & Path | Role | Description |
| :--- | :--- | :--- |
| `GET /api/health` | Public | Returns `{ "status": "ok", "engine": "md2script-rust", "fountain_spec": "1.1", "auth_required": bool }`. |
| `GET /api/auth/status` | Public | Returns current session state, `authenticated`, `username`, and `role`. |
| `POST /api/auth/login` | Public | Body `{ "username", "password", "ttl_hours"? }` or `{ "token" }`. Returns `{ "token": "sess_...", "username", "role", "expires_unix" }`. |
| `POST /api/auth/logout` | Any | Revokes the caller's persisted session token in SQLite. |
| `GET /api/auth/users` | `admin` | Lists `[{ "username", "role", "created_at" }]`. |
| `POST /api/auth/users` | `admin` *(or bootstrap)* | Body `{ "username", "password", "role": "admin"\|"editor"\|"viewer" }`. Creates or updates an Argon2id account. |
| `DELETE /api/auth/users/{username}` | `admin` | Deletes user and atomically revokes their active sessions. |

### Scripts, Metadata, Snapshots & Share Links

| Method & Path | Role | Description |
| :--- | :--- | :--- |
| `GET /api/scripts` | `viewer`+ | Lists saved manuscripts sorted by `project` and `updated_unix`. |
| `POST /api/scripts` | `editor`+ | Body `{ "id"?, "content", "project"?, "create"?, "live"?, "base_content"? }`. Saves a manuscript. With `"create": true` it never overwrites: if the name is taken, the response `id` is a free one (`beta-2`). |
| `GET /api/scripts/{id}` | `viewer`+ | Loads `{ "id", "filename", "title", "content", "meta" }` (with automatic CRDT crash-journal recovery). |
| `PUT /api/scripts/{id}` | `editor`+ | Same body as `POST`. Saves the manuscript, checkpoints the CRDT journal, and returns the stored text. `base_content` is the text you started from; edits others made since then are merged instead of replaced. `"live": true` means you are connected to the script's room, whose text is saved instead of `content`. |
| `DELETE /api/scripts/{id}` | `editor`+ | Deletes manuscript file and cleans up room, CRDT journal, and share records. |
| `GET /api/scripts/{id}/meta` | `viewer`+ | Returns `ScriptWorkspaceMeta` (`project`, `episode_code`, `shelf`, `lookbook_md`, `character_groups`, `review_threads`, `custom_pages`, `custom_themes`). |
| `PUT /api/scripts/{id}/meta` | `editor`+ | Body is a `ScriptWorkspaceMeta` plus optional `base` (the metadata you started from) and `client_id`. With `base`, only your changes are applied to the stored version. Returns the merged result and sends `meta_sync` to the room. |
| `GET /api/scripts/{id}/snapshots` | `viewer`+ | Lists `SnapshotSummary` entries without loading full manuscript blobs. |
| `POST /api/scripts/{id}/snapshots` | `editor`+ | Body `{ "label", "revision_color"?, "content" }`. Stores the snapshot in SQLite and commits the scripts folder to the Git history (`--history-dir`). `git_commit` is `null` if the commit failed; the server log says why. |
| `GET /api/scripts/{id}/snapshots/{snap_id}` | `viewer`+ | Returns full `SnapshotRecord` including historical `content`. |
| `GET /api/scripts/{id}/shares` | `viewer`+ | Lists active redacted `ShareLink` tokens for `{id}`. |
| `POST /api/scripts/{id}/shares` | `editor`+ | Body `{ "label"?, "ttl_hours"?, "passcode"? }`. Creates a `/share/{token}` link. |
| `DELETE /api/shares/{token}` | `editor`+ | Revokes a share link immediately. |

### Parsing, Exports, Melter, Reports & Craft Tools

| Method & Path | Description |
| :--- | :--- |
| `POST /api/parse` | Parses Fountain, paginates (`LayoutOptions`), computes revision diffs/locked A-pages, runs analytics, and returns `{ ...LaidOutScript, analytics, grammar }`. |
| `POST /api/export/pdf` | Accepts `ExportRequest` (`?disposition=inline\|attachment`) and returns `%PDF-1.4` bytes. |
| `POST /api/export/{format}` | `{format}` in `pdf`, `epub`, `docx`, `fdx`, `html`, `rtf`, `txt`, `textbundle`, `highland`, `watermark-batch`. |
| `POST /api/import` | Body `{ "filename", "data_base64" }`. Melts `.pdf`, `.docx`, `.fdx`, `.fadein`, `.celtx`, `.astx`, `.textbundle`, `.highland`, or `.txt` into `{ "fountain", "shelf_json"?, "detected_format" }`. |
| `POST /api/reports/{kind}` | `{kind}` in `scene`, `location`, `character`, `dialogue`, `breakdown` (`?format=pdf\|csv\|json&character=NAME`; extracts `[[prop:...]]`, `[[vfx:...]]`, `[[wardrobe:...]]`, `[[sfx:...]]`, `[[stunt:...]]`, `[[extras:...]]`). |
| `GET /api/search?q=<query>&project=&limit=40` | Workspace-wide BM25 full-text search (SQLite FTS5) across all saved manuscripts, lookbooks, and shelf notes. |
| `POST /api/refactor/rename-character` | Body `{ "content", "old_name", "new_name" }` -> `{ "content", "replacements" }`. |
| `GET /api/lookup?q=<word>` | Offline dictionary definition, action synonyms, and phonetic rhymes. |
| `GET /api/names?q=&origin=&gender=&limit=60&seed=0` | Queries the 250,000+ multicultural character name engine. |
| `GET /api/templates` | Returns the 14 built-in starter templates. |
| `GET /api/sprints` / `POST /api/sprints` | Loads or logs a Writing Sprint session in `O(1)` via SQLite. |
| `POST /api/assets` / `GET /api/assets/{filename}` | Uploads base64 PNG/JPEG/WebP/SVG assets to `.workspace/assets/` and serves them for Lookbooks & PDF embedding. |
| `GET /api/events` | Server-Sent Events (`SSE`) stream pushing `{ "type": "disk_change", "id": "<slug>", "mtime": ... }` on external editor saves. |

---

## Real-Time WebSocket Protocol (`/api/ws/{id}`)

Connect to `ws://host/api/ws/<script-id>?token=<sess_token>`. Browsers must connect from the studio's own origin; a different `Origin` gets `403`.

Character ids are only valid within one **epoch**. A bulk replacement starts a new epoch, so every edit names the epoch it was made in. The server answers each edit with exactly one message whose `ack` is the sender's `connection` id. `RoomSync` in `src/web/crdt_client.js` is the reference client.

1. **Server Welcome (`joined`)**:
   ```json
   {
     "type": "joined",
     "room": "the-glass-horizon",
     "connection": "5f0c…",
     "can_write": true,
     "peers": 2,
     "revision": 14,
     "epoch": "9b1e…",
     "cursors": [],
     "crdt_state": { "clock": 1842, "sites": ["0", "client-7f2a"], "compact_nodes": [[1, 0, "I", 0, 1]] }
   }
   ```
2. **Character-Level CRDT Delta (`crdt_ops`)** *(bidirectional)*:
   ```json
   {
     "type": "crdt_ops",
     "sender": "client-7f2a",
     "epoch": "9b1e…",
     "ops": [
       { "op": "insert", "id": { "clock": 1843, "site": "client-7f2a" }, "after": { "clock": 1842, "site": "0" }, "ch": "!" },
       { "op": "delete", "target": { "clock": 120, "site": "0" } }
     ]
   }
   ```
   The server adds `ack`, `revision` and `rebased`. Edits from a recent older epoch are rebased onto the current text (`"rebased": true`; the sender must apply them too). If the epoch is too old, the server closes the socket and the client rejoins.
3. **Whole-Text Replacement (`content_sync`)** *(bulk pastes, and offline edits after a reconnect)*:
   ```json
   {
     "type": "content_sync",
     "sender": "client-7f2a",
     "epoch": "client-7f2a-1",
     "base_content": "Title: ...\n",
     "content": "Title: ...\n"
   }
   ```
   The sender picks an unused `epoch`. `base_content` is the text before the change; edits by others since then are merged line by line. If that changed the result, the broadcast has `"merged": true` and a new epoch, and the sender must adopt it too.
4. **Live Collaborator Cursors (`cursor_move` -> `cursors`)**:
   ```json
   {
     "type": "cursor_move",
     "sender": "client-7f2a",
     "username": "Nadia",
     "color": "#5cc8ff",
     "line": 48,
     "col": 12
   }
   ```
5. **Server Notifications**:
   - `meta_sync`: metadata was saved (`sender` is the `client_id` of the `PUT`); refresh `GET /api/scripts/{id}/meta`.
   - `deleted`: the script was deleted; do not reconnect.
   - `ack`: your edit changed nothing.

*(Note: Clients authenticated with `viewer` role receive `{"type":"error","message":"Forbidden: viewer role has read-only access"}` if they send `crdt_ops` or `content_sync`. Message types not listed as client messages above are ignored and never relayed.)*

---

## JavaScript Plugin SDK (`./plugins/*.js`)

Drop any `.js` file into `./plugins/` (or `--plugins-dir`) and reload the studio. The server discovers it automatically via `GET /api/plugins` and mounts it into the **Plugins** top-bar menu.

### Plugin Registration Contract

```javascript
window.Md2ScriptPlugins.register({
  id: "scene-slug-auditor",
  name: "Scene Time-of-Day Auditor",
  description: "Summarizes DAY vs NIGHT balance across all scene headings.",
  run(ctx) {
    const pages = ctx.laidOut?.pages || [];
    let day = 0;
    let night = 0;

    for (const line of ctx.getContent().split("\n")) {
      const upper = line.trim().toUpperCase();
      if (/^(INT\.|EXT\.|I\/E)/.test(upper)) {
        if (upper.includes("NIGHT")) night++;
        else if (upper.includes("DAY")) day++;
      }
    }

    ctx.showModal(
      `Time-of-Day Audit (${pages.length} pgs)`,
      `<p><strong>DAY scenes:</strong> ${day} · <strong>NIGHT scenes:</strong> ${night}</p>`
    );
  }
});
```

### `ctx` Context Object Properties

| Property / Method | Type | Description |
| :--- | :--- | :--- |
| `ctx.scriptId` | `string` | Active manuscript slug (e.g., `"the-glass-horizon"`). |
| `ctx.activeLine` | `number` | Current 1-based editor cursor line number. |
| `ctx.laidOut` | `object \| null` | Latest `LaidOutScript` (`pages`, `outline`, `stats`, `notes`, `diagnostics`). |
| `ctx.analytics` | `object \| null` | Latest `ScreenplayAnalytics` (`network_nodes`, `page_balance`, `locations`, `writer_lints`). |
| `ctx.getContent()` | `() => string` | Returns the full raw Fountain/Markdown manuscript text. |
| `ctx.setContent(newText)` | `(string) => void` | Updates the editor content, pushes undo history, re-paginates, and broadcasts CRDT deltas. |
| `ctx.jumpToLine(lineNo)` | `(number) => void` | Scrolls both the editor cursor and virtualized page preview to `lineNo`. |
| `ctx.showModal(title, html, onMount?)` | `function` | Opens the Studio modal dialog with custom HTML (`use ctx.escapeHtml(...)` on untrusted strings). |
| `ctx.closeModal()` | `() => void` | Closes the active Studio modal. |
| `ctx.toast(message)` | `(string) => void` | Displays a non-blocking status toast notification. |
| `ctx.escapeHtml(raw)` | `(string) => string` | Safely escapes `&`, `<`, `>`, and `"` for modal HTML rendering. |
