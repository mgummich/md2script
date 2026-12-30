# Self-Hosting & Security

**md2script** is designed for zero-maintenance private self-hosting by solo writers, production offices, and multi-writer television rooms.

---

## Docker Compose Deployment

The repository ships with a hardened multi-stage Alpine `Dockerfile` (non-root `md2script` user, `apk` stripped from runtime, `git` for draft snapshots, and the 12 `Liberation*.ttf` TrueType fonts for Unicode PDF subsetting without `libpoppler` C++ attack surface) and a least-privilege `docker-compose.yml`:

```yaml
services:
  md2script:
    build: .
    ports:
      - "127.0.0.1:3000:3000"
    volumes:
      - ./scripts:/data/scripts
      - ./plugins:/data/plugins
      - history:/data/history
    environment:
      # Optional static service token (in addition to or instead of Argon2id UI users):
      # MD2SCRIPT_AUTH_TOKEN: "replace-with-openssl-rand-hex-32"
      RUST_LOG: info
    read_only: true
    tmpfs:
      - /tmp:rw,noexec,nosuid,size=64m
    cap_drop:
      - ALL
    security_opt:
      - no-new-privileges:true
    restart: unless-stopped

volumes:
  history:
```

Launch or upgrade in place:

```bash
docker compose up -d --build
```

---

## Reverse Proxy (HTTPS & WebSockets)

Because real-time CRDT co-editing uses WebSockets (`/api/ws/{id}`) and external disk watching uses Server-Sent Events (`/api/events`), configure your reverse proxy to forward `Upgrade` headers and allow up to `25 MB` request bodies (for PDF Melter and image uploads).

=== "Caddy (Automatic HTTPS)"

    ```caddyfile
    studio.example.com {
        request_body {
            max_size 25MB
        }
        reverse_proxy 127.0.0.1:3000
    }
    ```

=== "Nginx"

    ```nginx
    server {
        listen 443 ssl http2;
        server_name studio.example.com;

        client_max_body_size 25M;

        location / {
            proxy_pass http://127.0.0.1:3000;
            proxy_http_version 1.1;
            proxy_set_header Host $host;
            proxy_set_header X-Real-IP $remote_addr;
            proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
            proxy_set_header X-Forwarded-Proto $scheme;

            # Required for /api/ws/{id} CRDT WebSockets & /api/events SSE
            proxy_set_header Upgrade $http_upgrade;
            proxy_set_header Connection "upgrade";
            proxy_read_timeout 3600s;
            proxy_buffering off;
        }
    }
    ```

---

## Authentication & Role-Based Access Control (RBAC)

By default on a fresh local installation with **zero user accounts** and **no `MD2SCRIPT_AUTH_TOKEN`**, the studio runs in local single-user mode on `127.0.0.1`.

As soon as you create your first user account (or set `MD2SCRIPT_AUTH_TOKEN`), authentication is enforced automatically across all API routes, WebSockets, and SSE streams:

1. **Bootstrap First Admin**:
   - Open **Export -> Share & Team Accounts** (or `Cmd/Ctrl+K` -> `/share`) and create your first user.
   - The very first account created is **guaranteed `admin` role** so you can never lock yourself out.
2. **Argon2id Hashing & Persistent Sessions**:
   - Passwords are hashed on blocking worker threads using **RFC 9106 Argon2id** (`19 MiB` memory cost, `2` iterations, random 128-bit salt).
   - Sign-ins issue opaque `sess_<uuid>` tokens persisted in `.workspace/studio.db` (`sessions` table) with configurable TTL expiration so active writers stay signed in across server restarts.
3. **Roles**:
   - **`admin`** — Full manuscript read/write/export access plus user creation, role assignment, and account deletion (`/api/auth/users`).
   - **`editor`** — Create, edit, snapshot, export, manage `/share/{token}` links, and co-edit over CRDT WebSockets.
   - **`viewer`** — Read-only access; HTTP `POST`/`PUT`/`DELETE` mutations and mutating WebSocket messages (`crdt_ops`, `content_sync`) are blocked while live reading & cursor presence remain active.
4. **Static Service Token (`MD2SCRIPT_AUTH_TOKEN`)**:
   - Setting `MD2SCRIPT_AUTH_TOKEN` (or `--auth-token`) enables headless CI/curl automation via `Authorization: Bearer <token>` with constant-time `subtle::ConstantTimeEq` verification.
5. **Safeguards**:
   - The last `admin` cannot be deleted or demoted.
   - If the account database cannot be read, the API answers `503` instead of falling back to open access.
   - Eight wrong sign-ins or share passcodes cause a one-minute block. Sign-ins are counted per account and connection address. `X-Forwarded-For` is ignored because callers can fake it, so behind a reverse proxy all visitors share the proxy's address.

!!! warning "Reverse proxies must forward `Host`"
    Live co-editing only accepts WebSockets whose `Origin` matches the `Host` header. If your proxy rewrites `Host`, writers stay offline with `403` on `/api/ws/`.

---

## Public Read-Only Table-Read Links (`/share/{token}`)

Writers with `admin` or `editor` privileges can mint revocable read-only share links for cast, directors, or producers without creating studio accounts:

- **Optional Expiration (`ttl_hours`)**: Automatically returns `410 Gone` once the table-read window closes.
- **Optional Argon2id Passcode**: Prompts guests with a clean unlock form (`GET /share/{token}`) or accepts `X-Share-Passcode` / `?passcode=` on `/api/share/{token}` and `/api/share/{token}/pdf`.
- Guests receive only the rendered screenplay sheet view and one-click vector PDF download — never raw workspace metadata or other scripts.

---

## Storage, Backups & Automatic Legacy Migration

### WAL-Mode SQLite (`.workspace/studio.db`)
All structured studio state — user accounts, persistent sessions, share links, writing sprints, project/lookbook/shelf/review metadata, draft snapshots, and the append-only CRDT operation journal — lives inside `<scripts-dir>/.workspace/studio.db` running in **Write-Ahead Logging (`WAL`)** mode, while manuscripts themselves remain clean plain-text `.fountain` / `.md` files in `<scripts-dir>/`.

### Zero-Downtime Online Backup
Because `.workspace/studio.db` runs in WAL mode, you can take consistent hot backups while writers are actively typing:

```bash
# 1. Online atomic backup of the SQLite studio database
sqlite3 scripts/.workspace/studio.db ".backup '/backups/studio-$(date +%F).db'"

# 2. Archive plain-text scripts and uploaded lookbook images
tar -czf "/backups/scripts-$(date +%F).tar.gz" \
  --exclude="scripts/.workspace/studio.db*" \
  scripts/

# 3. Archive the Git history of snapshots (the folder printed on startup)
tar -czf "/backups/history-$(date +%F).tar.gz" -C "$HISTORY_DIR" .
```

With Docker Compose, step 3 is `docker compose exec -T md2script tar -czf - -C /data/history . > history.tar.gz`.

### Git History of Snapshots
Every snapshot also commits the scripts folder to a Git repository in `--history-dir` (Docker: the `history` volume). It is kept outside the scripts folder because Git runs commands named in a repository's settings, and anyone who can write to a shared folder could plant them there.

- **Upgrading**: On the first start, commits on the current branch of an existing `scripts/.git` are copied over. That folder is never changed or used again. Delete it if only md2script used it, or keep using it as your own repository.
- **If copying fails**, the log says why and snapshots are stored only in SQLite. It is tried again on the next snapshot or start. To begin a new history instead, move `scripts/.git` away.
- **Look at the history**: `git --git-dir <history-dir> log --stat`.
- **It holds the database too**: Commits include `.workspace/studio.db` with password hashes and login sessions. Treat the folder and its backups as secret. Its permissions allow only the server's user.
- With plain `docker run`, name the volume (`-v md2script-history:/data/history`), or the history is lost with the container.

### Automatic Legacy JSON Migration
Upgrading an older deployment that stored `_users.json`, `_sessions.json`, `_shares.json`, `_sprints.json`, `*.meta.json`, or `snapshots/*/*.json` requires **zero manual steps**:

- On first startup, `src/store.rs` imports all legacy records inside an atomic `BEGIN IMMEDIATE` transaction, renames migrated files to `*.json.migrated` only after commit, and transparently upgrades any legacy salted SHA-256 user password hashes to Argon2id on each user's next login.
