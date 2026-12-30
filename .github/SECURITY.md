# Security Policy

## Supported Versions

| Version | Supported |
| ------- | --------- |
| `0.1.x` | Yes       |

## Reporting a Vulnerability

Please **do not** open public GitHub issues for suspected security vulnerabilities.

Instead, report vulnerabilities privately via **GitHub Private Vulnerability Reporting** (under the repository's **Security -> Advisories -> Report a vulnerability** tab) or by emailing the maintainer directly. Include:

- A concise description of the vulnerability and affected component (`src/server.rs`, `src/store.rs`, `src/ttf_img.rs`, `web/`, etc.).
- Steps or a minimal request/script payload to reproduce the issue.
- Impact assessment (authentication bypass, XSS, path traversal, privilege escalation, denial of service).

You can expect an acknowledgment within **72 hours** and a remediation plan or patch once triaged.

## Built-In Security Controls

- **Password & Share-Passcode Hashing**: User passwords and optional `/share/{token}` passcodes are hashed with **RFC 9106 Argon2id** (`m = 19,456 KiB`, `t = 2`, `p = 1`, random 128-bit salts). Legacy SHA-256 hashes are compared in constant time (`subtle::ConstantTimeEq`) and transparently upgraded to Argon2id on login.
- **Constant-Time Static Token Verification**: `MD2SCRIPT_AUTH_TOKEN` bearer/query comparisons use `subtle::ConstantTimeEq` to prevent timing side-channels.
- **Role-Based Access Control (RBAC)**:
  - `admin` — Full read/write access plus `/api/auth/users` user management.
  - `editor` — Create, edit, snapshot, share, and co-edit scripts over HTTP and WebSockets.
  - `viewer` — Read-only access; mutating HTTP methods and mutating WebSocket frames (`crdt_ops`, `content_sync`) are rejected. Unknown frames are never relayed to other writers.
- **Fail-Closed Accounts**: If the user database cannot be read, the API answers `503`. The last `admin` cannot be deleted or demoted.
- **Guess Limits**: Sign-ins, access tokens, and share passcodes (page and API) are blocked for a minute after eight failures. Forwarded-address headers are not trusted.
- **Cross-Site Protection**: WebSocket upgrades whose `Origin` differs from `Host` are refused. Uploaded assets are served with `nosniff` and a sandboxing Content-Security-Policy, so an SVG cannot run scripts.
- **Snapshot History**: Git runs only on a private repository outside the scripts folder. A `.git` planted in the scripts folder or below it is never loaded.
- **Import Limits**: Zip-based imports and embedded PNGs are read with a fixed decompressed-size budget.
- **Workspace Asset Sandbox**: Embedded Markdown/Fountain PDF image paths (`![alt](path)`) are canonicalized and restricted strictly to the configured `--scripts-dir` root, blocking `..` traversal, arbitrary host paths, and out-of-root symlinks.
- **HTML & URL Output Encoding**: User-supplied share labels, tokens, and passcodes are HTML-escaped and RFC 3986 percent-encoded before rendering.

## Self-Hosting Hardening Checklist

1. **Always terminate TLS (HTTPS / WSS)** in front of `md2script` (Caddy, Nginx, Traefik, or Cloudflare Tunnel) before exposing an instance outside `127.0.0.1`.
2. **Enable Authentication immediately**: Either create your initial `admin` user account in the Studio UI (**Share / Users**) or set `MD2SCRIPT_AUTH_TOKEN` to a high-entropy secret (`openssl rand -hex 32`).
3. **Restrict filesystem mounts**: In Docker, mount only dedicated `./scripts:/data/scripts` and `./plugins:/data/plugins` folders, plus a named volume for `/data/history`. Only load trusted `.js` files into `./plugins/`, as plugins execute inside the browser Studio origin.
4. **Use Expiring & Passcode-Protected Share Links**: Set `ttl_hours` and a passcode when sharing pre-release manuscripts externally via `/share/{token}`.
