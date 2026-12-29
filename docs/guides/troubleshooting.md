# Troubleshooting

Common setup, font, WebSocket, and database issues and how to resolve them.

---

## Offline WASM Engine Out of Sync After Editing Core Rust Modules

**Symptom**: Browser offline mode or `/engine.wasm` behavior does not reflect recent changes in `src/parser/`, `src/rendering/`, `src/craft/`, or `src/collab/`.

**Fix**: Rebuild the `wasm32-unknown-unknown` target before compiling the release server binary (`src/studio/server.rs` embeds `src/web/engine.wasm` at compile time):

```bash
make wasm
make build
```

If an installed browser Service Worker cached an older bundle, perform a hard reload (`Cmd+Shift+R` / `Ctrl+Shift+R`) or unregister the worker under DevTools -> Application -> Service Workers.

---

## Non-ASCII / Unicode Characters Render as `?` in Exported PDFs

**Symptom**: Cyrillic, Greek, Hebrew, Arabic, or accented glyphs fall back to `?` inside generated PDFs on minimal container hosts.

**Cause**: Base-14 PDF Type1 fonts only cover WinAnsi (`CP1252`). Unicode runs embed a binary-subsetted system TrueType font (`src/rendering/ttf_img.rs`).

**Fix**: Install Liberation or DejaVu TrueType fonts on the host (already included in the repository `Dockerfile`):

```bash
# Alpine Linux
apk add --no-cache font-liberation font-dejavu

# Debian / Ubuntu
apt-get install -y fonts-liberation2 fonts-dejavu-core
```

---

## Real-Time CRDT Co-Editing Disconnects Behind Reverse Proxy

**Symptom**: Studio opens over HTTPS, but live peer cursors and character-level edits do not sync across browser tabs.

**Fix**: Ensure your reverse proxy forwards HTTP/1.1 `Upgrade: websocket` headers on `/api/ws/{id}` and disables response buffering on `/api/events` (SSE):

```nginx
proxy_http_version 1.1;
proxy_set_header Upgrade $http_upgrade;
proxy_set_header Connection "upgrade";
proxy_read_timeout 3600s;
proxy_buffering off;
```

---

## `413 Payload Too Large` When Melting Large Scanned PDFs

**Symptom**: Uploading a multi-megabyte PDF or high-resolution lookbook PNG fails behind Nginx or Caddy.

**Fix**: `md2script` accepts request bodies up to `25 MB` (`DefaultBodyLimit::max(25 * 1024 * 1024)`). Raise your reverse-proxy limit to match (`client_max_body_size 25M;` in Nginx). Note that purely raster/scanned PDFs without text streams or `/ToUnicode` CMaps require `pdftotext` (`poppler-utils`) or prior OCR.

---

## Inspecting or Repairing `.workspace/studio.db`

**Symptom**: Need to reset a forgotten admin password or inspect pending CRDT journal entries on a self-hosted server.

**Fix**: Use the `sqlite3` CLI directly against `<scripts-dir>/.workspace/studio.db` (safe while running in WAL mode):

```bash
# List user accounts and roles
sqlite3 scripts/.workspace/studio.db "SELECT username, role, created_at FROM users;"

# Delete a locked-out user (deleting the last user re-enables first-account admin bootstrap)
sqlite3 scripts/.workspace/studio.db "DELETE FROM users WHERE username = 'admin';"
```
