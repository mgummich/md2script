use crate::analytics::{
    ReportKind, ScreenplayAnalytics, analyze_script, generate_breakdown_report,
};
use crate::crdt::{CrdtDoc, CrdtOp};
pub use crate::fountain::sanitize_slug;
use crate::fountain::{
    escape_html_or_xml, parse_fountain, plain_text_from_fountain, rename_character,
};
use crate::interop::{
    export_docx, export_epub, export_fdx, export_formatted_txt, export_html, export_rtf,
    export_textbundle, import_any_to_fountain, import_textbundle,
};
use crate::layout::{
    LaidOutScript, LayoutOptions, compute_changed_lines, compute_locked_page_anchors,
    layout_script_full, layout_script_with_changed_set,
};
use crate::lookup::{GrammarReport, LookupResponse, analyze_grammar, lookup_word};
use crate::names::{NameSearchResponse, search_character_names};
use crate::pdf::{render_pdf_with_assets, render_watermarked_batch_zip};
use crate::store::{
    FtsScriptSyncEntry, HydratedCrdtRoom, LastAdminError, ScriptCacheUpdate, WorkspaceSearchHit,
};
use crate::studio::history::default_history_dir;
use crate::studio::room::{Author, Journal, RoomUpdate};
pub use crate::studio::room::{PeerCursor, RoomState};
use crate::templates::{FEATURE_FILM_TEMPLATE, ScriptTemplate, builtin_templates};
use crate::workspace::{
    PluginDescriptor, ScriptWorkspaceMeta, ShareAccessResult, ShareLink, SnapshotRecord,
    SnapshotSummary, SprintEntry, SprintTracker, UserRole, UserSummary, append_crdt_journal_ops,
    checkpoint_crdt_for_disk, checkpoint_unflushed_crdt, create_or_update_user,
    create_persisted_session, create_share_link_with_options, create_snapshot,
    delete_script_workspace_records, delete_share_link, delete_user, get_snapshot, has_any_users,
    hydrate_crdt_room, list_plugins, list_share_links_for_script, list_snapshots, list_users,
    load_script_meta, load_sprints, load_workspace_script_index, merge_and_save_script_meta,
    record_sprint_session, recover_unflushed_manuscript, resolve_persisted_session,
    revoke_persisted_session, save_script_meta, search_workspace, spawn_file_watcher,
    sync_fts_scripts, three_way_merge_lines, upsert_script_cache_entries, verify_share_link_access,
    verify_user_credentials,
};
use axum::body::Bytes;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{
    ConnectInfo, DefaultBodyLimit, Extension, Path as AxumPath, Query, Request, State,
};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::sse::{Event as SseEvent, KeepAlive, Sse};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use base64::Engine;
use chrono::Utc;
use flate2::Compression;
use flate2::write::GzEncoder;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::convert::Infallible;
use std::io::Write;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, UNIX_EPOCH};
use subtle::ConstantTimeEq;
use tokio::sync::{Mutex, OwnedSemaphorePermit, RwLock, Semaphore, broadcast};
use uuid::Uuid;

const EMBEDDED_INDEX_HTML: &str = include_str!("../web/index.html");
const EMBEDDED_STYLES_CSS: &str = include_str!("../web/styles.css");
const EMBEDDED_APP_JS: &str = include_str!("../web/app.js");
const EMBEDDED_CORKBOARD_JS: &str = include_str!("../web/corkboard.js");
const EMBEDDED_TIMELINE_JS: &str = include_str!("../web/timeline.js");
const EMBEDDED_ANALYTICS_JS: &str = include_str!("../web/analytics.js");
const EMBEDDED_OVERVIEW_JS: &str = include_str!("../web/overview.js");
const EMBEDDED_MODALS_JS: &str = include_str!("../web/modals.js");
const EMBEDDED_CRDT_CLIENT_JS: &str = include_str!("../web/crdt_client.js");
const EMBEDDED_WASM_CLIENT_JS: &str = include_str!("../web/wasm_client.js");
const EMBEDDED_WASM_WORKER_JS: &str = include_str!("../web/wasm_worker.js");
const EMBEDDED_ENGINE_WASM: &[u8] = include_bytes!("../web/engine.wasm");
const EMBEDDED_MANIFEST_JSON: &str = include_str!("../web/manifest.json");
const EMBEDDED_SW_JS: &str = include_str!("../web/sw.js");

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuthSession {
    pub username: String,
    pub role: UserRole,
    pub created_unix: u64,
    #[serde(default)]
    pub expires_unix: u64,
}

#[derive(Debug, Clone)]
struct AuthAttemptWindow {
    failures: u32,
    window_start_unix: u64,
}

const AUTH_RATE_WINDOW_SECS: u64 = 60;
const AUTH_MAX_FAILURES_PER_WINDOW: u32 = 8;

#[derive(Clone)]
pub struct AppState {
    pub scripts_dir: PathBuf,
    pub web_dir: PathBuf,
    pub plugins_dir: PathBuf,
    /// Git repository for snapshots, outside `scripts_dir`. Without it they are only in SQLite.
    pub history_dir: Option<PathBuf>,
    pub auth_token: Option<String>,
    pub fs_events_tx: broadcast::Sender<String>,
    pub rooms: Arc<RwLock<HashMap<String, RoomState>>>,
    pub sessions: Arc<RwLock<HashMap<String, AuthSession>>>,
    pub has_users_cache: Arc<RwLock<Option<bool>>>,
    auth_failures: Arc<Mutex<HashMap<String, AuthAttemptWindow>>>,
    argon2_semaphore: Arc<Semaphore>,
    heavy_job_semaphore: Arc<Semaphore>,
    /// Held from changing a script until it is journaled, written and broadcast, so all of these
    /// happen in one order. Always taken before `rooms`.
    /// shortcut: one lock for all scripts, use one per script if many rooms type at once.
    persist_lock: Arc<Mutex<()>>,
}

impl AppState {
    pub fn new(scripts_dir: PathBuf, web_dir: PathBuf) -> Self {
        let (fs_events_tx, _) = broadcast::channel(64);
        let cores = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4);
        Self {
            history_dir: default_history_dir(&scripts_dir),
            scripts_dir,
            web_dir,
            plugins_dir: PathBuf::from("plugins"),
            auth_token: std::env::var("MD2SCRIPT_AUTH_TOKEN")
                .ok()
                .filter(|s| !s.trim().is_empty()),
            fs_events_tx,
            rooms: Arc::new(RwLock::new(HashMap::new())),
            sessions: Arc::new(RwLock::new(HashMap::new())),
            has_users_cache: Arc::new(RwLock::new(None)),
            auth_failures: Arc::new(Mutex::new(HashMap::new())),
            argon2_semaphore: Arc::new(Semaphore::new(cores.clamp(2, 8))),
            heavy_job_semaphore: Arc::new(Semaphore::new((cores * 2).clamp(4, 16))),
            persist_lock: Arc::new(Mutex::new(())),
        }
    }

    pub fn with_watcher(self) -> Self {
        spawn_file_watcher(self.scripts_dir.clone(), self.fs_events_tx.clone());
        self
    }

    /// Whether login is required because accounts exist. A database error is an error, never
    /// "no users": that answer would give anonymous callers admin rights.
    async fn has_users(&self) -> Result<bool, (StatusCode, String)> {
        if let Some(cached) = *self.has_users_cache.read().await {
            return Ok(cached);
        }
        let exists = has_any_users(&self.scripts_dir).await.map_err(|e| {
            eprintln!("md2script: cannot read user accounts: {e:#}");
            (
                StatusCode::SERVICE_UNAVAILABLE,
                "User accounts are unavailable".to_string(),
            )
        })?;
        *self.has_users_cache.write().await = Some(exists);
        Ok(exists)
    }

    async fn evict_user_sessions(&self, username: &str) {
        let target = username.trim();
        let now_unix = Utc::now().timestamp().max(0) as u64;
        self.sessions.write().await.retain(|_, s| {
            (s.expires_unix == 0 || s.expires_unix > now_unix)
                && !s.username.eq_ignore_ascii_case(target)
        });
    }

    async fn check_auth_rate_limit(&self, key: &str) -> Result<(), (StatusCode, String)> {
        let now_unix = Utc::now().timestamp().max(0) as u64;
        let mut guard = self.auth_failures.lock().await;
        if let Some(win) = guard.get_mut(key) {
            if now_unix.saturating_sub(win.window_start_unix) >= AUTH_RATE_WINDOW_SECS {
                guard.remove(key);
            } else if win.failures >= AUTH_MAX_FAILURES_PER_WINDOW {
                return Err((
                    StatusCode::TOO_MANY_REQUESTS,
                    "Too many failed authentication attempts; retry in 60 seconds".into(),
                ));
            }
        }
        Ok(())
    }

    async fn record_auth_failure(&self, key: String) {
        let now_unix = Utc::now().timestamp().max(0) as u64;
        let mut guard = self.auth_failures.lock().await;
        if guard.len() >= 512 {
            guard.retain(|_, w| {
                now_unix.saturating_sub(w.window_start_unix) < AUTH_RATE_WINDOW_SECS
            });
        }
        let entry = guard.entry(key).or_insert(AuthAttemptWindow {
            failures: 0,
            window_start_unix: now_unix,
        });
        if now_unix.saturating_sub(entry.window_start_unix) >= AUTH_RATE_WINDOW_SECS {
            entry.failures = 1;
            entry.window_start_unix = now_unix;
        } else {
            entry.failures = entry.failures.saturating_add(1);
        }
    }

    async fn clear_auth_failures(&self, key: &str) {
        self.auth_failures.lock().await.remove(key);
    }

    async fn acquire_argon2_permit(&self) -> Result<OwnedSemaphorePermit, (StatusCode, String)> {
        tokio::time::timeout(
            Duration::from_secs(15),
            self.argon2_semaphore.clone().acquire_owned(),
        )
        .await
        .map_err(|_| {
            (
                StatusCode::SERVICE_UNAVAILABLE,
                "Authentication service busy; retry shortly".into(),
            )
        })?
        .map_err(|_| {
            (
                StatusCode::SERVICE_UNAVAILABLE,
                "Authentication limiter closed".into(),
            )
        })
    }

    async fn acquire_heavy_job_permit(&self) -> Result<OwnedSemaphorePermit, (StatusCode, String)> {
        tokio::time::timeout(
            Duration::from_secs(30),
            self.heavy_job_semaphore.clone().acquire_owned(),
        )
        .await
        .map_err(|_| {
            (
                StatusCode::SERVICE_UNAVAILABLE,
                "Export/import queue busy; retry shortly".into(),
            )
        })?
        .map_err(|_| {
            (
                StatusCode::SERVICE_UNAVAILABLE,
                "Export/import limiter closed".into(),
            )
        })
    }
}

const MAX_ASSET_UPLOAD_BYTES: usize = 10 * 1024 * 1024;

fn token_matches_constant_time(candidate: &str, expected: &str) -> bool {
    bool::from(candidate.as_bytes().ct_eq(expected.as_bytes()))
}

/// Accept only strict `#RGB` or `#RRGGBB` hex colors for collaborator cursor styles,
/// preventing CSS property injection inside `style="--peer-col:..."`.
pub fn sanitize_hex_color(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Some(hex) = trimmed.strip_prefix('#')
        && matches!(hex.len(), 3 | 6)
        && hex.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return trimmed.to_string();
    }
    "#5cc8ff".to_string()
}

fn percent_encode_component(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len() * 2);
    for b in raw.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            use std::fmt::Write;
            let _ = write!(out, "%{:02X}", b);
        }
    }
    out
}

fn default_parse_include_grammar() -> bool {
    true
}

#[derive(Debug, Deserialize)]
pub struct ParseRequest {
    pub content: String,
    #[serde(default)]
    pub options: LayoutOptions,
    pub script_id: Option<String>,
    pub compare_against: Option<String>,
    pub compare_snapshot_id: Option<String>,
    #[serde(default)]
    pub character_groups: HashMap<String, String>,
    #[serde(default = "default_parse_include_grammar")]
    pub include_grammar: bool,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ParseResponse {
    #[serde(flatten)]
    pub laid_out: LaidOutScript,
    pub analytics: ScreenplayAnalytics,
    pub grammar: Option<GrammarReport>,
}

#[derive(Debug, Deserialize)]
pub struct ExportRequest {
    pub content: String,
    pub filename: Option<String>,
    #[serde(default)]
    pub options: LayoutOptions,
    pub script_id: Option<String>,
    pub compare_against: Option<String>,
    pub compare_snapshot_id: Option<String>,
    #[serde(default)]
    pub recipients: Vec<String>,
    pub shelf_json: Option<String>,
}

#[derive(Debug, Deserialize, Default)]
pub struct ExportQuery {
    pub disposition: Option<String>,
    pub format: Option<String>,
    pub character: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ImportRequest {
    pub filename: String,
    pub data_base64: String,
}

#[derive(Debug, Serialize)]
pub struct ImportResponse {
    pub fountain: String,
    pub shelf_json: Option<String>,
    pub detected_format: String,
}

#[derive(Debug, Deserialize)]
pub struct RenameCharacterRequest {
    pub content: String,
    pub old_name: String,
    pub new_name: String,
}

#[derive(Debug, Serialize)]
pub struct RenameCharacterResponse {
    pub content: String,
    pub replacements: usize,
}

#[derive(Debug, Deserialize, Default)]
pub struct LookupQuery {
    pub q: Option<String>,
}

#[derive(Debug, Deserialize, Default)]
pub struct WorkspaceSearchQuery {
    pub q: Option<String>,
    pub project: Option<String>,
    pub limit: Option<usize>,
}

#[derive(Debug, Serialize)]
pub struct WorkspaceSearchResponse {
    pub query: String,
    pub results: Vec<WorkspaceSearchHit>,
}

#[derive(Debug, Deserialize, Default)]
pub struct NameQuery {
    pub q: Option<String>,
    pub origin: Option<String>,
    pub gender: Option<String>,
    pub limit: Option<usize>,
    pub seed: Option<usize>,
}

#[derive(Debug, Serialize)]
pub struct SavedScriptSummary {
    pub id: String,
    pub filename: String,
    pub title: String,
    pub project: String,
    pub episode_code: Option<String>,
    pub updated_unix: u64,
    pub size_bytes: u64,
}

#[derive(Debug, Serialize)]
pub struct SavedScriptDetail {
    pub id: String,
    pub filename: String,
    pub title: String,
    pub content: String,
    pub meta: ScriptWorkspaceMeta,
}

#[derive(Debug, Default, Deserialize)]
pub struct SaveScriptRequest {
    pub id: Option<String>,
    pub content: String,
    pub project: Option<String>,
    /// Start a new script. If the name is taken, a free one is chosen and returned.
    #[serde(default)]
    pub create: bool,
    /// The sender is connected to the script's room, whose text is saved instead of `content`.
    #[serde(default)]
    pub live: bool,
    /// Text the sender started from. Changes others made since then are merged, not replaced.
    pub base_content: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct SaveMetaRequest {
    #[serde(flatten)]
    pub meta: ScriptWorkspaceMeta,
    /// Metadata the sender started from. Without it, `meta` replaces what is stored.
    pub base: Option<ScriptWorkspaceMeta>,
    pub client_id: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct CreateSnapshotRequest {
    pub label: String,
    pub revision_color: Option<String>,
    pub content: String,
}

#[derive(Debug, Deserialize)]
pub struct LogSprintRequest {
    pub script_id: String,
    pub duration_minutes: usize,
    pub words_delta: i64,
    pub total_words: usize,
    pub daily_word_goal: Option<usize>,
    pub daily_page_goal: Option<usize>,
}

#[derive(Debug, Deserialize)]
pub struct AssetUploadRequest {
    pub filename: String,
    pub data_base64: String,
}

#[derive(Debug, Deserialize, Default)]
pub struct LoginRequest {
    pub username: Option<String>,
    pub password: Option<String>,
    pub token: Option<String>,
    pub ttl_hours: Option<u64>,
}

#[derive(Debug, Deserialize)]
pub struct UpsertUserRequest {
    pub username: String,
    pub password: String,
    #[serde(default)]
    pub role: UserRole,
}

#[derive(Debug, Deserialize, Default)]
pub struct CreateShareRequest {
    pub label: Option<String>,
    pub ttl_hours: Option<u64>,
    pub passcode: Option<String>,
}

#[derive(Debug, Deserialize, Default)]
pub struct ShareAccessQuery {
    pub passcode: Option<String>,
}

pub fn build_router(state: AppState) -> Router {
    let shared = Arc::new(state);
    Router::new()
        .route("/", get(serve_index))
        .route("/styles.css", get(serve_styles))
        .route("/app.js", get(serve_app_js))
        .route("/corkboard.js", get(serve_corkboard_js))
        .route("/timeline.js", get(serve_timeline_js))
        .route("/analytics.js", get(serve_analytics_js))
        .route("/overview.js", get(serve_overview_js))
        .route("/modals.js", get(serve_modals_js))
        .route("/crdt_client.js", get(serve_crdt_client_js))
        .route("/wasm_client.js", get(serve_wasm_client_js))
        .route("/wasm_worker.js", get(serve_wasm_worker_js))
        .route("/engine.wasm", get(serve_engine_wasm))
        .route("/manifest.json", get(serve_manifest))
        .route("/sw.js", get(serve_sw))
        .route("/plugins/{filename}", get(serve_plugin_file))
        .route("/share/{token}", get(serve_public_share_page))
        .route("/api/health", get(api_health))
        .route("/api/auth/status", get(api_auth_status))
        .route("/api/auth/login", post(api_auth_login))
        .route("/api/auth/logout", post(api_auth_logout))
        .route("/api/auth/users", get(api_list_users).post(api_upsert_user))
        .route("/api/auth/users/{username}", delete(api_delete_user))
        .route("/api/share/{token}", get(api_public_share_json))
        .route("/api/share/{token}/pdf", get(api_public_share_pdf))
        .route("/api/templates", get(api_templates))
        .route("/api/names", get(api_search_names))
        .route("/api/lookup", get(api_lookup))
        .route("/api/search", get(api_search_workspace))
        .route("/api/parse", post(api_parse))
        .route("/api/import", post(api_import))
        .route("/api/refactor/rename-character", post(api_rename_character))
        .route("/api/export/pdf", post(api_export_pdf))
        .route("/api/export/{format}", post(api_export_any))
        .route("/api/reports/{kind}", post(api_report))
        .route("/api/scripts", get(api_list_scripts).post(api_save_script))
        .route(
            "/api/scripts/{id}",
            get(api_get_script)
                .put(api_put_script)
                .delete(api_delete_script),
        )
        .route(
            "/api/scripts/{id}/meta",
            get(api_get_script_meta).put(api_put_script_meta),
        )
        .route(
            "/api/scripts/{id}/snapshots",
            get(api_list_snapshots).post(api_create_snapshot),
        )
        .route(
            "/api/scripts/{id}/snapshots/{snap_id}",
            get(api_get_snapshot),
        )
        .route(
            "/api/scripts/{id}/shares",
            get(api_list_script_shares).post(api_create_script_share),
        )
        .route("/api/shares/{token}", delete(api_delete_share))
        .route("/api/sprints", get(api_get_sprints).post(api_log_sprint))
        .route("/api/assets", post(api_upload_asset))
        .route("/api/assets/{filename}", get(api_get_asset))
        .route("/api/plugins", get(api_list_plugins))
        .route("/api/events", get(api_sse_events))
        .route("/api/ws/{id}", get(api_ws_room))
        .layer(DefaultBodyLimit::max(25 * 1024 * 1024))
        .layer(middleware::from_fn_with_state(
            shared.clone(),
            optional_auth_middleware,
        ))
        .with_state(shared)
}

fn extract_request_token(req: &Request) -> Option<String> {
    if let Some(tok) = req
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "))
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
    {
        return Some(tok);
    }
    req.uri().query().and_then(|q| {
        for kv in q.split('&') {
            if let Some(val) = kv.strip_prefix("token=")
                && !val.trim().is_empty()
            {
                return Some(val.trim().to_string());
            }
        }
        None
    })
}

async fn resolve_session_from_token(state: &AppState, tok: &str) -> Option<AuthSession> {
    if let Some(ref expected) = state.auth_token
        && token_matches_constant_time(tok, expected)
    {
        return Some(AuthSession {
            username: "studio-admin".to_string(),
            role: UserRole::Admin,
            created_unix: 0,
            expires_unix: u64::MAX,
        });
    }
    let now_unix = Utc::now().timestamp().max(0) as u64;
    // Bound first so the read guard is released before the write lock below is requested.
    let cached = state.sessions.read().await.get(tok).cloned();
    if let Some(mem) = cached {
        if mem.expires_unix == 0 || mem.expires_unix > now_unix {
            return Some(mem);
        }
        state.sessions.write().await.remove(tok);
    }
    if let Some(persisted) = resolve_persisted_session(&state.scripts_dir, tok).await {
        let sess = AuthSession {
            username: persisted.username,
            role: persisted.role,
            created_unix: persisted.created_unix,
            expires_unix: persisted.expires_unix,
        };
        let mut sessions = state.sessions.write().await;
        sessions.retain(|_, s| s.expires_unix == 0 || s.expires_unix > now_unix);
        sessions.insert(tok.to_string(), sess.clone());
        return Some(sess);
    }
    None
}

async fn optional_auth_middleware(
    State(state): State<Arc<AppState>>,
    mut req: Request,
    next: Next,
) -> Response {
    let path = req.uri().path().to_string();
    let method = req.method().clone();

    // Public routes: static web assets, health, auth handshake, and read-only share links
    if !path.starts_with("/api/")
        || path == "/api/health"
        || path == "/api/auth/status"
        || path == "/api/auth/login"
        || path.starts_with("/api/share/")
    {
        return next.run(req).await;
    }

    let has_users = match state.has_users().await {
        Ok(exists) => exists,
        Err(unavailable) => return unavailable.into_response(),
    };
    let auth_required = state.auth_token.is_some() || has_users;
    let maybe_tok = extract_request_token(&req);
    let resolved_session = match maybe_tok {
        Some(ref t) => resolve_session_from_token(&state, t).await,
        None => None,
    };

    if !auth_required {
        let session = resolved_session.unwrap_or(AuthSession {
            username: "local".to_string(),
            role: UserRole::Admin,
            created_unix: 0,
            expires_unix: u64::MAX,
        });
        req.extensions_mut().insert(session);
        return next.run(req).await;
    }

    let Some(session) = resolved_session else {
        return (
            StatusCode::UNAUTHORIZED,
            "Unauthorized: valid login session or MD2SCRIPT_AUTH_TOKEN required",
        )
            .into_response();
    };

    // Role-based access control (Viewer = read/export only; Editor = write scripts; Admin = manage users)
    match session.role {
        UserRole::Viewer => {
            let viewer_allowed = method == Method::GET
                || path == "/api/parse"
                || path.starts_with("/api/export/")
                || path.starts_with("/api/reports/")
                || path == "/api/auth/logout";
            if !viewer_allowed {
                return (
                    StatusCode::FORBIDDEN,
                    "Forbidden: viewer role has read-only access",
                )
                    .into_response();
            }
        }
        UserRole::Editor => {
            if path.starts_with("/api/auth/users") && method != Method::GET {
                return (
                    StatusCode::FORBIDDEN,
                    "Forbidden: admin role required to manage user accounts",
                )
                    .into_response();
            }
        }
        UserRole::Admin => {}
    }

    req.extensions_mut().insert(session);
    next.run(req).await
}

pub async fn ensure_scripts_dir(dir: &Path) -> std::io::Result<()> {
    tokio::fs::create_dir_all(dir).await?;
    let mut rd = tokio::fs::read_dir(dir).await?;
    let mut has_script = false;
    while let Some(entry) = rd.next_entry().await? {
        if is_script_file(&entry.path()) {
            has_script = true;
            break;
        }
    }
    if !has_script {
        let starter = dir.join("the-glass-horizon.fountain");
        tokio::fs::write(starter, FEATURE_FILM_TEMPLATE).await?;
    }
    Ok(())
}

struct PrecompressedAsset {
    raw: Bytes,
    gzip: Bytes,
    etag: String,
}

fn gzip_bytes(raw: &[u8]) -> Bytes {
    let mut enc = GzEncoder::new(Vec::with_capacity(raw.len() / 2), Compression::default());
    let _ = enc.write_all(raw);
    Bytes::from(enc.finish().unwrap_or_else(|_| raw.to_vec()))
}

fn compute_etag_for_bytes(raw: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(raw);
    let mut hex = String::with_capacity(18);
    hex.push('"');
    for b in &digest[..8] {
        use std::fmt::Write as _;
        let _ = write!(hex, "{:02x}", b);
    }
    hex.push('"');
    hex
}

fn embedded_asset_cache() -> &'static HashMap<&'static str, PrecompressedAsset> {
    static CACHE: OnceLock<HashMap<&'static str, PrecompressedAsset>> = OnceLock::new();
    CACHE.get_or_init(|| {
        let entries: &[(&'static str, &'static [u8])] = &[
            ("index.html", EMBEDDED_INDEX_HTML.as_bytes()),
            ("styles.css", EMBEDDED_STYLES_CSS.as_bytes()),
            ("app.js", EMBEDDED_APP_JS.as_bytes()),
            ("corkboard.js", EMBEDDED_CORKBOARD_JS.as_bytes()),
            ("timeline.js", EMBEDDED_TIMELINE_JS.as_bytes()),
            ("analytics.js", EMBEDDED_ANALYTICS_JS.as_bytes()),
            ("overview.js", EMBEDDED_OVERVIEW_JS.as_bytes()),
            ("modals.js", EMBEDDED_MODALS_JS.as_bytes()),
            ("crdt_client.js", EMBEDDED_CRDT_CLIENT_JS.as_bytes()),
            ("wasm_client.js", EMBEDDED_WASM_CLIENT_JS.as_bytes()),
            ("wasm_worker.js", EMBEDDED_WASM_WORKER_JS.as_bytes()),
            ("engine.wasm", EMBEDDED_ENGINE_WASM),
            ("manifest.json", EMBEDDED_MANIFEST_JSON.as_bytes()),
            ("sw.js", EMBEDDED_SW_JS.as_bytes()),
        ];
        let mut map = HashMap::with_capacity(entries.len());
        for &(name, bytes) in entries {
            map.insert(
                name,
                PrecompressedAsset {
                    raw: Bytes::from_static(bytes),
                    gzip: gzip_bytes(bytes),
                    etag: compute_etag_for_bytes(bytes),
                },
            );
        }
        map
    })
}

fn client_accepts_gzip(headers: &HeaderMap) -> bool {
    headers
        .get(header::ACCEPT_ENCODING)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|s| {
            s.split(',').any(|part| {
                let mut pieces = part.trim().split(';');
                let enc = pieces.next().unwrap_or("").trim();
                if !enc.eq_ignore_ascii_case("gzip") {
                    return false;
                }
                !pieces.any(|p| p.trim().eq_ignore_ascii_case("q=0"))
            })
        })
}

fn if_none_match_hits(headers: &HeaderMap, etag: &str) -> bool {
    headers
        .get(header::IF_NONE_MATCH)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|raw| {
            raw.split(',').any(|cand| {
                let trimmed = cand.trim();
                trimmed == "*" || trimmed == etag || trimmed.strip_prefix("W/") == Some(etag)
            })
        })
}

async fn serve_asset_bytes(
    web_dir: &Path,
    filename: &'static str,
    fallback: &'static [u8],
    mime: &'static str,
    req_headers: &HeaderMap,
) -> Response {
    let disk_override = match tokio::fs::read(web_dir.join(filename)).await {
        Ok(raw) => Some(raw),
        Err(_) => tokio::fs::read(Path::new("src/web").join(filename))
            .await
            .ok(),
    };

    let wants_gzip = client_accepts_gzip(req_headers);

    let (etag, body_bytes, is_gzipped) = match disk_override {
        Some(disk_raw) if disk_raw.as_slice() != fallback => {
            let etag = compute_etag_for_bytes(&disk_raw);
            if if_none_match_hits(req_headers, &etag) {
                return build_not_modified_response(&etag);
            }
            if wants_gzip && disk_raw.len() >= 256 {
                (etag, gzip_bytes(&disk_raw), true)
            } else {
                (etag, Bytes::from(disk_raw), false)
            }
        }
        _ => {
            if let Some(pre) = embedded_asset_cache().get(filename) {
                if if_none_match_hits(req_headers, &pre.etag) {
                    return build_not_modified_response(&pre.etag);
                }
                if wants_gzip && pre.gzip.len() < pre.raw.len() {
                    (pre.etag.clone(), pre.gzip.clone(), true)
                } else {
                    (pre.etag.clone(), pre.raw.clone(), false)
                }
            } else {
                let etag = compute_etag_for_bytes(fallback);
                (etag, Bytes::from_static(fallback), false)
            }
        }
    };

    let mut resp_headers = HeaderMap::new();
    resp_headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(mime));
    resp_headers.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("public, max-age=0, must-revalidate"),
    );
    resp_headers.insert(header::VARY, HeaderValue::from_static("Accept-Encoding"));
    if let Ok(etag_val) = HeaderValue::from_str(&etag) {
        resp_headers.insert(header::ETAG, etag_val);
    }
    if is_gzipped {
        resp_headers.insert(header::CONTENT_ENCODING, HeaderValue::from_static("gzip"));
    }
    (StatusCode::OK, resp_headers, body_bytes).into_response()
}

fn build_not_modified_response(etag: &str) -> Response {
    let mut headers = HeaderMap::new();
    headers.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("public, max-age=0, must-revalidate"),
    );
    headers.insert(header::VARY, HeaderValue::from_static("Accept-Encoding"));
    if let Ok(etag_val) = HeaderValue::from_str(etag) {
        headers.insert(header::ETAG, etag_val);
    }
    (StatusCode::NOT_MODIFIED, headers, Bytes::new()).into_response()
}

async fn serve_static_asset(
    web_dir: &Path,
    filename: &'static str,
    fallback: &'static str,
    mime: &'static str,
    headers: &HeaderMap,
) -> Response {
    serve_asset_bytes(web_dir, filename, fallback.as_bytes(), mime, headers).await
}

async fn serve_index(State(s): State<Arc<AppState>>, headers: HeaderMap) -> Response {
    serve_static_asset(
        &s.web_dir,
        "index.html",
        EMBEDDED_INDEX_HTML,
        "text/html; charset=utf-8",
        &headers,
    )
    .await
}

async fn serve_styles(State(s): State<Arc<AppState>>, headers: HeaderMap) -> Response {
    serve_static_asset(
        &s.web_dir,
        "styles.css",
        EMBEDDED_STYLES_CSS,
        "text/css; charset=utf-8",
        &headers,
    )
    .await
}
async fn serve_app_js(State(s): State<Arc<AppState>>, headers: HeaderMap) -> Response {
    serve_static_asset(
        &s.web_dir,
        "app.js",
        EMBEDDED_APP_JS,
        "application/javascript; charset=utf-8",
        &headers,
    )
    .await
}
async fn serve_corkboard_js(State(s): State<Arc<AppState>>, headers: HeaderMap) -> Response {
    serve_static_asset(
        &s.web_dir,
        "corkboard.js",
        EMBEDDED_CORKBOARD_JS,
        "application/javascript; charset=utf-8",
        &headers,
    )
    .await
}
async fn serve_timeline_js(State(s): State<Arc<AppState>>, headers: HeaderMap) -> Response {
    serve_static_asset(
        &s.web_dir,
        "timeline.js",
        EMBEDDED_TIMELINE_JS,
        "application/javascript; charset=utf-8",
        &headers,
    )
    .await
}
async fn serve_analytics_js(State(s): State<Arc<AppState>>, headers: HeaderMap) -> Response {
    serve_static_asset(
        &s.web_dir,
        "analytics.js",
        EMBEDDED_ANALYTICS_JS,
        "application/javascript; charset=utf-8",
        &headers,
    )
    .await
}
async fn serve_overview_js(State(s): State<Arc<AppState>>, headers: HeaderMap) -> Response {
    serve_static_asset(
        &s.web_dir,
        "overview.js",
        EMBEDDED_OVERVIEW_JS,
        "application/javascript; charset=utf-8",
        &headers,
    )
    .await
}
async fn serve_modals_js(State(s): State<Arc<AppState>>, headers: HeaderMap) -> Response {
    serve_static_asset(
        &s.web_dir,
        "modals.js",
        EMBEDDED_MODALS_JS,
        "application/javascript; charset=utf-8",
        &headers,
    )
    .await
}
async fn serve_crdt_client_js(State(s): State<Arc<AppState>>, headers: HeaderMap) -> Response {
    serve_static_asset(
        &s.web_dir,
        "crdt_client.js",
        EMBEDDED_CRDT_CLIENT_JS,
        "application/javascript; charset=utf-8",
        &headers,
    )
    .await
}
async fn serve_wasm_client_js(State(s): State<Arc<AppState>>, headers: HeaderMap) -> Response {
    serve_static_asset(
        &s.web_dir,
        "wasm_client.js",
        EMBEDDED_WASM_CLIENT_JS,
        "application/javascript; charset=utf-8",
        &headers,
    )
    .await
}
async fn serve_wasm_worker_js(State(s): State<Arc<AppState>>, headers: HeaderMap) -> Response {
    serve_static_asset(
        &s.web_dir,
        "wasm_worker.js",
        EMBEDDED_WASM_WORKER_JS,
        "application/javascript; charset=utf-8",
        &headers,
    )
    .await
}
async fn serve_engine_wasm(State(s): State<Arc<AppState>>, headers: HeaderMap) -> Response {
    serve_asset_bytes(
        &s.web_dir,
        "engine.wasm",
        EMBEDDED_ENGINE_WASM,
        "application/wasm",
        &headers,
    )
    .await
}
async fn serve_manifest(State(s): State<Arc<AppState>>, headers: HeaderMap) -> Response {
    serve_static_asset(
        &s.web_dir,
        "manifest.json",
        EMBEDDED_MANIFEST_JSON,
        "application/manifest+json",
        &headers,
    )
    .await
}
async fn serve_sw(State(s): State<Arc<AppState>>, headers: HeaderMap) -> Response {
    serve_static_asset(
        &s.web_dir,
        "sw.js",
        EMBEDDED_SW_JS,
        "application/javascript; charset=utf-8",
        &headers,
    )
    .await
}

async fn serve_plugin_file(
    State(state): State<Arc<AppState>>,
    AxumPath(filename): AxumPath<String>,
) -> Result<Response, (StatusCode, String)> {
    let safe = sanitize_filename(&filename);
    if !safe.ends_with(".js") {
        return Err((StatusCode::BAD_REQUEST, "Invalid plugin file".into()));
    }
    let code = tokio::fs::read_to_string(state.plugins_dir.join(safe))
        .await
        .map_err(|_| (StatusCode::NOT_FOUND, "Plugin not found".into()))?;
    Ok((
        [(
            header::CONTENT_TYPE,
            "application/javascript; charset=utf-8",
        )],
        code,
    )
        .into_response())
}

async fn api_health(
    State(state): State<Arc<AppState>>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let has_users = state.has_users().await?;
    Ok(Json(serde_json::json!({
        "status": "ok",
        "engine": "md2script-rust",
        "fountain_spec": "1.1",
        "auth_required": state.auth_token.is_some() || has_users,
        "has_users": has_users,
        "version": env!("CARGO_PKG_VERSION"),
    })))
}

async fn api_auth_status(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let has_users = state.has_users().await?;
    let auth_required = state.auth_token.is_some() || has_users;
    let bearer = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "))
        .map(|s| s.trim());

    let session = match bearer {
        Some(t) if !t.is_empty() => resolve_session_from_token(&state, t).await,
        _ => None,
    };

    Ok(Json(serde_json::json!({
        "auth_required": auth_required,
        "has_users": has_users,
        "authenticated": !auth_required || session.is_some(),
        "username": session.as_ref().map(|s| s.username.as_str()).unwrap_or(if auth_required { "" } else { "local" }),
        "role": session.as_ref().map(|s| s.role).unwrap_or(UserRole::Admin),
    })))
}

async fn api_auth_login(
    State(state): State<Arc<AppState>>,
    peer: Option<Extension<ConnectInfo<SocketAddr>>>,
    Json(req): Json<LoginRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    // The socket address, not X-Forwarded-For: callers can put anything in that header.
    let client_tag = peer.map_or_else(
        || "local".to_string(),
        |Extension(ConnectInfo(addr))| addr.ip().to_string(),
    );
    // Guesses at the shared access token count together, whatever username they come with.
    let token_rate_key = format!("token:{client_tag}");
    let rate_key = format!(
        "login:{}:{}",
        client_tag,
        req.username
            .as_deref()
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase()
    );
    state.check_auth_rate_limit(&rate_key).await?;

    // 1. Direct shared studio token login
    if req.token.is_some() {
        state.check_auth_rate_limit(&token_rate_key).await?;
    }
    if let Some(provided_tok) = req
        .token
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        && let Some(ref expected) = state.auth_token
        && token_matches_constant_time(provided_tok, expected)
    {
        state.clear_auth_failures(&rate_key).await;
        return Ok(Json(serde_json::json!({
            "token": expected,
            "username": "studio-admin",
            "role": UserRole::Admin,
        })));
    }

    // 2. Multi-user account login (username + Argon2id password, persisted with TTL)
    if let (Some(u), Some(p)) = (req.username.as_deref(), req.password.as_deref()) {
        let verified_user = {
            let _permit = state.acquire_argon2_permit().await?;
            // Checked again after queueing, so a burst of parallel guesses cannot slip through.
            state.check_auth_rate_limit(&rate_key).await?;
            verify_user_credentials(&state.scripts_dir, u, p).await
        };
        if let Some(user) = verified_user {
            state.clear_auth_failures(&rate_key).await;
            let ttl_secs = req.ttl_hours.unwrap_or(24 * 30).max(1).saturating_mul(3600);
            let persisted =
                create_persisted_session(&state.scripts_dir, &user.username, user.role, ttl_secs)
                    .await
                    .map_err(internal_err)?;
            let sess = AuthSession {
                username: persisted.username.clone(),
                role: persisted.role,
                created_unix: persisted.created_unix,
                expires_unix: persisted.expires_unix,
            };
            {
                let now_unix = Utc::now().timestamp().max(0) as u64;
                let mut sessions = state.sessions.write().await;
                sessions.retain(|_, s| s.expires_unix == 0 || s.expires_unix > now_unix);
                sessions.insert(persisted.token.clone(), sess);
            }
            return Ok(Json(serde_json::json!({
                "token": persisted.token,
                "username": user.username,
                "role": user.role,
                "expires_unix": persisted.expires_unix,
            })));
        }
        if let Some(ref expected) = state.auth_token
            // Checked only now, because parallel guesses may have failed while this one queued.
            && state.check_auth_rate_limit(&token_rate_key).await.is_ok()
            && token_matches_constant_time(p.trim(), expected)
        {
            state.clear_auth_failures(&rate_key).await;
            return Ok(Json(serde_json::json!({
                "token": expected,
                "username": "studio-admin",
                "role": UserRole::Admin,
            })));
        }
    }

    state.record_auth_failure(rate_key).await;
    if state.auth_token.is_some() {
        state.record_auth_failure(token_rate_key).await;
    }
    Err((
        StatusCode::UNAUTHORIZED,
        "Invalid username, password, or access token".into(),
    ))
}

async fn api_auth_logout(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Json<serde_json::Value> {
    if let Some(tok) = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "))
        .map(|s| s.trim())
    {
        state.sessions.write().await.remove(tok);
        let _ = revoke_persisted_session(&state.scripts_dir, tok).await;
    }
    Json(serde_json::json!({ "ok": true }))
}

async fn api_list_users(State(state): State<Arc<AppState>>) -> Json<Vec<UserSummary>> {
    Json(list_users(&state.scripts_dir).await)
}

async fn api_upsert_user(
    State(state): State<Arc<AppState>>,
    Extension(session): Extension<AuthSession>,
    Json(req): Json<UpsertUserRequest>,
) -> Result<Json<UserSummary>, (StatusCode, String)> {
    let any_users = has_any_users(&state.scripts_dir)
        .await
        .map_err(internal_err)?;
    if any_users && session.role != UserRole::Admin {
        return Err((StatusCode::FORBIDDEN, "Admin role required".into()));
    }
    let role = if !any_users {
        // Ensure first created account is always an Admin so user cannot lock themselves out
        UserRole::Admin
    } else {
        req.role
    };
    let created = {
        let _permit = state.acquire_argon2_permit().await?;
        create_or_update_user(&state.scripts_dir, &req.username, &req.password, role)
            .await
            .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?
    };
    state.evict_user_sessions(&created.username).await;
    *state.has_users_cache.write().await = Some(true);
    Ok(Json(created))
}

async fn api_delete_user(
    State(state): State<Arc<AppState>>,
    Extension(session): Extension<AuthSession>,
    AxumPath(username): AxumPath<String>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    if session.role != UserRole::Admin {
        return Err((StatusCode::FORBIDDEN, "Admin role required".into()));
    }
    let deleted = delete_user(&state.scripts_dir, &username)
        .await
        .map_err(|e| {
            if e.is::<LastAdminError>() {
                (StatusCode::CONFLICT, e.to_string())
            } else {
                internal_err(e)
            }
        })?;
    state.evict_user_sessions(&username).await;
    Ok(Json(serde_json::json!({ "deleted": deleted })))
}

async fn api_list_script_shares(
    State(state): State<Arc<AppState>>,
    AxumPath(id): AxumPath<String>,
) -> Json<Vec<ShareLink>> {
    let slug = resolve_script_id(&state.scripts_dir, &id).await;
    Json(list_share_links_for_script(&state.scripts_dir, &slug).await)
}

async fn api_create_script_share(
    State(state): State<Arc<AppState>>,
    Extension(session): Extension<AuthSession>,
    AxumPath(id): AxumPath<String>,
    Json(req): Json<CreateShareRequest>,
) -> Result<Json<ShareLink>, (StatusCode, String)> {
    let slug = resolve_script_id(&state.scripts_dir, &id).await;
    if resolve_existing_script(&state.scripts_dir, &slug)
        .await
        .is_none()
    {
        return Err((
            StatusCode::NOT_FOUND,
            format!("Save script '{}' before creating a share link", slug),
        ));
    }
    let link = create_share_link_with_options(
        &state.scripts_dir,
        &slug,
        req.label.as_deref().unwrap_or("Table Read Share"),
        &session.username,
        req.ttl_hours,
        req.passcode.as_deref(),
    )
    .await
    .map_err(internal_err)?;
    Ok(Json(link))
}

fn extract_share_passcode<'a>(
    query: &'a ShareAccessQuery,
    headers: &'a HeaderMap,
) -> Option<&'a str> {
    query
        .passcode
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            headers
                .get("x-share-passcode")
                .and_then(|v| v.to_str().ok())
                .filter(|s| !s.trim().is_empty())
        })
}

async fn resolve_verified_share(
    state: &AppState,
    token: &str,
    passcode: Option<&str>,
) -> Result<ShareLink, (StatusCode, String)> {
    let rate_key = format!("share:{}", token.trim());
    state.check_auth_rate_limit(&rate_key).await?;
    let outcome = {
        let _permit = state.acquire_argon2_permit().await?;
        state.check_auth_rate_limit(&rate_key).await?;
        verify_share_link_access(&state.scripts_dir, token, passcode).await
    };
    match outcome {
        ShareAccessResult::NotFound => Err((StatusCode::NOT_FOUND, "Share link not found".into())),
        ShareAccessResult::Expired => Err((StatusCode::GONE, "Share link has expired".into())),
        ShareAccessResult::PasscodeRequired => {
            if passcode.is_some() {
                state.record_auth_failure(rate_key).await;
            }
            Err((
                StatusCode::UNAUTHORIZED,
                "Passcode required for this share link".into(),
            ))
        }
        ShareAccessResult::Granted(link) => {
            state.clear_auth_failures(&rate_key).await;
            Ok(link)
        }
    }
}

async fn api_delete_share(
    State(state): State<Arc<AppState>>,
    AxumPath(token): AxumPath<String>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let deleted = delete_share_link(&state.scripts_dir, &token)
        .await
        .map_err(internal_err)?;
    Ok(Json(serde_json::json!({ "deleted": deleted })))
}

async fn load_verified_shared_script(
    state: &AppState,
    token: &str,
    passcode: Option<&str>,
) -> Result<(ShareLink, String), (StatusCode, String)> {
    let share = resolve_verified_share(state, token, passcode).await?;
    let path = resolve_existing_script(&state.scripts_dir, &share.script_id)
        .await
        .ok_or_else(|| (StatusCode::NOT_FOUND, "Shared script not found".into()))?;
    let content = read_script_with_journal_recovery(state, &share.script_id, &path).await?;
    Ok((share, content))
}

async fn api_public_share_json(
    State(state): State<Arc<AppState>>,
    AxumPath(token): AxumPath<String>,
    Query(query): Query<ShareAccessQuery>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let pass = extract_share_passcode(&query, &headers);
    let (share, content) = load_verified_shared_script(&state, &token, pass).await?;
    let title = infer_script_title(&content, &share.script_id);
    let doc = parse_fountain(&content);
    let laid = layout_script_with_changed_set(&doc, LayoutOptions::default(), &HashSet::new());

    Ok(Json(serde_json::json!({
        "script_id": share.script_id,
        "title": title,
        "label": share.label,
        "created_at": share.created_at,
        "expires_unix": share.expires_unix,
        "has_passcode": share.has_passcode,
        "readonly": true,
        "content": content,
        "laid_out": laid,
    })))
}

async fn api_public_share_pdf(
    State(state): State<Arc<AppState>>,
    AxumPath(token): AxumPath<String>,
    Query(query): Query<ShareAccessQuery>,
    headers: HeaderMap,
) -> Result<Response, (StatusCode, String)> {
    let pass = extract_share_passcode(&query, &headers);
    let (share, content) = load_verified_shared_script(&state, &token, pass).await?;
    let _permit = state.acquire_heavy_job_permit().await?;
    let doc = parse_fountain(&content);
    let laid = layout_script_with_changed_set(&doc, LayoutOptions::default(), &HashSet::new());
    let pdf = render_pdf_with_assets(&laid, Some(&state.scripts_dir));
    Ok(build_download_response(
        "application/pdf",
        "inline",
        &format!("{}.pdf", share.script_id),
        pdf,
    ))
}

async fn serve_public_share_page(
    State(state): State<Arc<AppState>>,
    AxumPath(token): AxumPath<String>,
    Query(query): Query<ShareAccessQuery>,
    headers: HeaderMap,
) -> Result<Html<String>, (StatusCode, String)> {
    let pass = extract_share_passcode(&query, &headers);
    let share = match resolve_verified_share(&state, &token, pass).await {
        Ok(link) => link,
        Err((StatusCode::UNAUTHORIZED, _)) => {
            let prompt_html = r#"<!DOCTYPE html><html><head><meta charset="utf-8"><title>Protected Table Read</title></head>
            <body style="background:#0f1115;color:#e8ecf4;font-family:system-ui,sans-serif;display:flex;align-items:center;justify-content:center;height:100vh;margin:0">
              <form method="GET" style="background:#161920;padding:24px 28px;border-radius:10px;border:1px solid #2b313f;display:flex;flex-direction:column;gap:12px;min-width:300px">
                <h3 style="margin:0">🔒 Protected Table Read</h3>
                <p style="margin:0;font-size:13px;color:#9aa3b5">Enter the share passcode to view this script.</p>
                <input name="passcode" type="password" placeholder="Passcode" autofocus style="padding:8px 10px;border-radius:6px;border:1px solid #2b313f;background:#0f1115;color:#fff" />
                <button type="submit" style="background:#e5a93c;color:#111;border:0;padding:8px 12px;border-radius:6px;font-weight:700;cursor:pointer">Unlock Script</button>
              </form>
            </body></html>"#;
            return Ok(Html(prompt_html.to_string()));
        }
        Err(other) => return Err(other),
    };
    let path = resolve_existing_script(&state.scripts_dir, &share.script_id)
        .await
        .ok_or_else(|| (StatusCode::NOT_FOUND, "Shared script not found".into()))?;
    let content = read_script_with_journal_recovery(&state, &share.script_id, &path).await?;
    let mut rendered = export_html(&content, LayoutOptions::default());
    let pdf_q = match pass {
        Some(pw) => format!("?passcode={}", percent_encode_component(pw)),
        None => String::new(),
    };
    let banner = format!(
        r#"<div style="position:sticky;top:0;z-index:20;background:#161920;color:#e8ecf4;padding:10px 20px;display:flex;justify-content:space-between;align-items:center;font-family:system-ui,sans-serif;border-bottom:1px solid #2b313f">
          <div><strong>🎬 md2script Read-Only Share</strong> · {}</div>
          <a href="/api/share/{}/pdf{}" style="background:#e5a93c;color:#111;padding:6px 12px;border-radius:5px;text-decoration:none;font-weight:600;font-size:13px">Download PDF</a>
        </div>"#,
        escape_html_or_xml(&share.label),
        escape_html_or_xml(&share.token),
        pdf_q
    );
    rendered = rendered.replacen("<body>", &format!("<body>{}", banner), 1);
    Ok(Html(rendered))
}

async fn api_templates() -> Json<Vec<ScriptTemplate>> {
    Json(builtin_templates())
}

async fn api_search_names(Query(q): Query<NameQuery>) -> Json<NameSearchResponse> {
    let res = search_character_names(
        q.q.as_deref().unwrap_or(""),
        q.origin.as_deref(),
        q.gender.as_deref(),
        q.limit.unwrap_or(60),
        q.seed.unwrap_or(0),
    );
    Json(res)
}

async fn api_lookup(Query(q): Query<LookupQuery>) -> Json<LookupResponse> {
    Json(lookup_word(q.q.as_deref().unwrap_or("")))
}

async fn api_search_workspace(
    State(state): State<Arc<AppState>>,
    Query(q): Query<WorkspaceSearchQuery>,
) -> Result<Json<WorkspaceSearchResponse>, (StatusCode, String)> {
    let raw_query = q.q.unwrap_or_default();
    if raw_query.trim().is_empty() {
        return Ok(Json(WorkspaceSearchResponse {
            query: String::new(),
            results: Vec::new(),
        }));
    }

    // Lazily synchronize any unindexed or externally modified manuscripts on disk into FTS5.
    if let Ok(mut rd) = tokio::fs::read_dir(&state.scripts_dir).await {
        let index = load_workspace_script_index(&state.scripts_dir).await;
        let default_project = ScriptWorkspaceMeta::default().project;
        let mut sync_batch = Vec::new();

        while let Ok(Some(entry)) = rd.next_entry().await {
            let path = entry.path();
            if !is_script_file(&path) {
                continue;
            }
            let Ok(meta) = entry.metadata().await else {
                continue;
            };
            let mtime_ns = metadata_mtime_ns(&meta);
            let disk_size = meta.len();
            let id = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("script")
                .to_string();

            let row = index.rows.get(&id);
            let fts_fresh = index.indexed_fts_scripts.contains(&id)
                && !index.dirty_crdt_slugs.contains(&id)
                && row.is_some_and(|r| {
                    r.cached_mtime_ns == Some(mtime_ns) && r.cached_size_bytes == Some(disk_size)
                });
            if fts_fresh {
                continue;
            }

            if let Ok(content) = read_script_with_journal_recovery(&state, &id, &path).await {
                let title = infer_script_title(&content, &id);
                let project = row
                    .map(|r| r.project.clone())
                    .unwrap_or_else(|| default_project.clone());
                let refreshed_mtime_ns = tokio::fs::metadata(&path)
                    .await
                    .map(|m| metadata_mtime_ns(&m))
                    .unwrap_or(mtime_ns);
                sync_batch.push(FtsScriptSyncEntry {
                    slug: id,
                    project,
                    title,
                    size_bytes: content.len() as u64,
                    content,
                    mtime_ns: refreshed_mtime_ns,
                });
            }
        }

        if !sync_batch.is_empty() {
            let _ = sync_fts_scripts(&state.scripts_dir, sync_batch).await;
        }
    }

    let results = search_workspace(
        &state.scripts_dir,
        &raw_query,
        q.project.as_deref(),
        q.limit.unwrap_or(40),
    )
    .await;
    Ok(Json(WorkspaceSearchResponse {
        query: raw_query,
        results,
    }))
}

async fn resolve_baseline_and_changed(
    state: &AppState,
    script_id: Option<&str>,
    compare_against: Option<&str>,
    compare_snapshot_id: Option<&str>,
    current_content: &str,
) -> (Option<String>, HashSet<usize>) {
    if let Some(old_text) = compare_against {
        let changed = compute_changed_lines(old_text, current_content);
        return (Some(old_text.to_string()), changed);
    }
    if let (Some(sid), Some(snap_id)) = (script_id, compare_snapshot_id) {
        let slug = resolve_script_id(&state.scripts_dir, sid).await;
        if let Some(snap) = get_snapshot(&state.scripts_dir, &slug, snap_id).await {
            let changed = compute_changed_lines(&snap.content, current_content);
            return (Some(snap.content), changed);
        }
    }
    (None, HashSet::new())
}

async fn prepare_laid_out_script(
    state: &AppState,
    content: &str,
    mut opts: LayoutOptions,
    script_id: Option<&str>,
    compare_against: Option<&str>,
    compare_snapshot_id: Option<&str>,
    mut groups: HashMap<String, String>,
) -> (
    crate::fountain::Document,
    LaidOutScript,
    HashMap<String, String>,
) {
    let doc = parse_fountain(content);
    let (baseline_opt, changed_set) = resolve_baseline_and_changed(
        state,
        script_id,
        compare_against,
        compare_snapshot_id,
        content,
    )
    .await;

    if let Some(sid) = script_id {
        let slug = resolve_script_id(&state.scripts_dir, sid).await;
        let meta = load_script_meta(&state.scripts_dir, &slug).await;
        if groups.is_empty() {
            groups = meta.character_groups;
        }
        if opts.custom_pages.is_empty() && !meta.custom_pages.is_empty() {
            opts.custom_pages = meta.custom_pages;
        }
    }

    let anchors = match (&baseline_opt, opts.lock_pages) {
        (Some(old_src), true) => compute_locked_page_anchors(old_src, content, &opts),
        _ => BTreeMap::new(),
    };
    let laid = layout_script_full(&doc, opts, &changed_set, &anchors);
    (doc, laid, groups)
}

async fn api_parse(
    State(state): State<Arc<AppState>>,
    Json(req): Json<ParseRequest>,
) -> Json<ParseResponse> {
    let (doc, laid, groups) = prepare_laid_out_script(
        &state,
        &req.content,
        req.options,
        req.script_id.as_deref(),
        req.compare_against.as_deref(),
        req.compare_snapshot_id.as_deref(),
        req.character_groups,
    )
    .await;
    let analytics = analyze_script(&doc, &laid, &groups);
    let grammar = req.include_grammar.then(|| analyze_grammar(&req.content));
    Json(ParseResponse {
        laid_out: laid,
        analytics,
        grammar,
    })
}

async fn api_import(
    State(state): State<Arc<AppState>>,
    Json(req): Json<ImportRequest>,
) -> Result<Json<ImportResponse>, (StatusCode, String)> {
    let _permit = state.acquire_heavy_job_permit().await?;
    let raw = base64::engine::general_purpose::STANDARD
        .decode(req.data_base64.trim())
        .map_err(|e| (StatusCode::BAD_REQUEST, format!("Invalid base64: {}", e)))?;

    let lower = req.filename.to_ascii_lowercase();
    let detected = if lower.ends_with(".pdf") {
        "PDF Melter"
    } else if lower.ends_with(".fdx") {
        "Final Draft (.fdx)"
    } else if lower.ends_with(".docx") {
        "Word Document (.docx)"
    } else if lower.ends_with(".fadein") {
        "Fade In (.fadein)"
    } else if lower.ends_with(".celtx") {
        "Celtx (.celtx)"
    } else if lower.ends_with(".astx") {
        "Adobe Story (.astx)"
    } else if lower.ends_with(".textbundle") || lower.ends_with(".highland") {
        "TextBundle / Highland"
    } else {
        "Fountain / Plain Text"
    };

    let is_bundle = lower.ends_with(".textbundle") || lower.ends_with(".highland");
    let filename = req.filename;
    let (fountain, shelf_json) =
        tokio::task::spawn_blocking(move || -> anyhow::Result<(String, Option<String>)> {
            if is_bundle {
                import_textbundle(&raw)
            } else {
                let text = import_any_to_fountain(&filename, &raw)?;
                Ok((text, None))
            }
        })
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Import worker failed: {}", e),
            )
        })?
        .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;

    Ok(Json(ImportResponse {
        fountain,
        shelf_json,
        detected_format: detected.to_string(),
    }))
}

async fn api_rename_character(
    Json(req): Json<RenameCharacterRequest>,
) -> Json<RenameCharacterResponse> {
    let (content, replacements) = rename_character(&req.content, &req.old_name, &req.new_name);
    Json(RenameCharacterResponse {
        content,
        replacements,
    })
}

fn resolve_export_slug_and_disposition(
    doc: &crate::fountain::Document,
    requested_filename: Option<&str>,
    requested_disposition: Option<&str>,
) -> (String, &'static str) {
    let fallback_title = doc.title_value("title");
    let raw_name = requested_filename
        .or(fallback_title.as_deref())
        .unwrap_or("screenplay");
    let disp = match requested_disposition {
        Some("inline") => "inline",
        _ => "attachment",
    };
    (sanitize_slug(raw_name), disp)
}

async fn api_export_pdf(
    State(state): State<Arc<AppState>>,
    Query(query): Query<ExportQuery>,
    Json(req): Json<ExportRequest>,
) -> Response {
    let _permit = match state.acquire_heavy_job_permit().await {
        Ok(p) => p,
        Err((code, msg)) => return (code, msg).into_response(),
    };
    let (doc, laid, _) = prepare_laid_out_script(
        &state,
        &req.content,
        req.options,
        req.script_id.as_deref(),
        req.compare_against.as_deref(),
        req.compare_snapshot_id.as_deref(),
        HashMap::new(),
    )
    .await;
    let pdf_bytes = render_pdf_with_assets(&laid, Some(&state.scripts_dir));
    let (clean_slug, disp_mode) = resolve_export_slug_and_disposition(
        &doc,
        req.filename.as_deref(),
        query.disposition.as_deref(),
    );
    let pdf_filename = format!("{}.pdf", clean_slug);

    build_download_response("application/pdf", disp_mode, &pdf_filename, pdf_bytes)
}

async fn api_export_any(
    State(state): State<Arc<AppState>>,
    AxumPath(format): AxumPath<String>,
    Query(query): Query<ExportQuery>,
    Json(req): Json<ExportRequest>,
) -> Result<Response, (StatusCode, String)> {
    let doc = parse_fountain(&req.content);
    let (slug, disp) = resolve_export_slug_and_disposition(
        &doc,
        req.filename.as_deref(),
        query.disposition.as_deref(),
    );

    match format.to_ascii_lowercase().as_str() {
        "pdf" => Ok(api_export_pdf(State(state), Query(query), Json(req)).await),
        "epub" => {
            let epub = export_epub(&doc).map_err(internal_err)?;
            Ok(build_download_response(
                "application/epub+zip",
                "attachment",
                &format!("{}.epub", slug),
                epub,
            ))
        }
        "docx" => {
            let docx = export_docx(&doc).map_err(internal_err)?;
            Ok(build_download_response(
                "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
                "attachment",
                &format!("{}.docx", slug),
                docx,
            ))
        }
        "fdx" => {
            let xml = export_fdx(&doc).map_err(internal_err)?;
            Ok(build_download_response(
                "application/xml; charset=utf-8",
                disp,
                &format!("{}.fdx", slug),
                xml.into_bytes(),
            ))
        }
        "html" => {
            let html = export_html(&req.content, req.options);
            Ok(build_download_response(
                "text/html; charset=utf-8",
                disp,
                &format!("{}.html", slug),
                html.into_bytes(),
            ))
        }
        "rtf" => {
            let rtf = export_rtf(&doc);
            Ok(build_download_response(
                "application/rtf",
                disp,
                &format!("{}.rtf", slug),
                rtf.into_bytes(),
            ))
        }
        "txt" => {
            let txt = export_formatted_txt(&req.content, req.options);
            Ok(build_download_response(
                "text/plain; charset=utf-8",
                disp,
                &format!("{}.txt", slug),
                txt.into_bytes(),
            ))
        }
        "textbundle" | "highland" => {
            let zip =
                export_textbundle(&req.content, req.shelf_json.as_deref()).map_err(internal_err)?;
            let ext = if format.eq_ignore_ascii_case("highland") {
                "highland"
            } else {
                "textbundle.zip"
            };
            Ok(build_download_response(
                "application/zip",
                "attachment",
                &format!("{}.{}", slug, ext),
                zip,
            ))
        }
        "watermark-batch" => {
            if req.recipients.is_empty() {
                return Err((
                    StatusCode::BAD_REQUEST,
                    "Provide at least one recipient name for batch watermarking".into(),
                ));
            }
            let _permit = state.acquire_heavy_job_permit().await?;
            let (_base, changed_set) = resolve_baseline_and_changed(
                &state,
                req.script_id.as_deref(),
                req.compare_against.as_deref(),
                req.compare_snapshot_id.as_deref(),
                &req.content,
            )
            .await;
            let zip = render_watermarked_batch_zip(
                &doc,
                &req.options,
                &changed_set,
                &slug,
                &req.recipients,
            )
            .map_err(internal_err)?;
            Ok(build_download_response(
                "application/zip",
                "attachment",
                &format!("{}-watermarked-batch.zip", slug),
                zip,
            ))
        }
        other => Err((
            StatusCode::BAD_REQUEST,
            format!("Unsupported export format '{}'", other),
        )),
    }
}

async fn api_report(
    State(state): State<Arc<AppState>>,
    AxumPath(kind_str): AxumPath<String>,
    Query(query): Query<ExportQuery>,
    Json(req): Json<ParseRequest>,
) -> Result<Response, (StatusCode, String)> {
    let kind = ReportKind::from_slug(&kind_str).ok_or_else(|| {
        (
            StatusCode::BAD_REQUEST,
            format!("Unknown report '{}'", kind_str),
        )
    })?;
    let doc = parse_fountain(&req.content);
    let mut groups = req.character_groups;
    if groups.is_empty()
        && let Some(ref sid) = req.script_id
    {
        let slug = resolve_script_id(&state.scripts_dir, sid).await;
        groups = load_script_meta(&state.scripts_dir, &slug)
            .await
            .character_groups;
    }
    let laid = layout_script_with_changed_set(&doc, req.options, &HashSet::new());
    let analytics = analyze_script(&doc, &laid, &groups);
    let fmt = query.format.as_deref().unwrap_or("pdf");
    let disp = query.disposition.as_deref().unwrap_or("attachment");
    let report = generate_breakdown_report(
        kind,
        fmt,
        &doc,
        &laid,
        &analytics,
        query.character.as_deref(),
    );
    Ok(build_download_response(
        report.content_type,
        disp,
        &report.filename,
        report.bytes,
    ))
}

fn metadata_mtime_ns(meta: &std::fs::Metadata) -> i64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos().min(i64::MAX as u128) as i64)
        .unwrap_or(0)
}

async fn api_list_scripts(
    State(state): State<Arc<AppState>>,
) -> Result<Json<Vec<SavedScriptSummary>>, (StatusCode, String)> {
    let mut rd = tokio::fs::read_dir(&state.scripts_dir)
        .await
        .map_err(internal_err)?;
    let index = load_workspace_script_index(&state.scripts_dir).await;
    let active_rooms: HashMap<String, String> = {
        let rooms = state.rooms.read().await;
        rooms
            .iter()
            .filter(|(_, r)| r.tx.receiver_count() > 0)
            .map(|(k, r)| (k.clone(), r.content.clone()))
            .collect()
    };
    let default_project = ScriptWorkspaceMeta::default().project;
    let mut items = Vec::new();
    let mut cache_updates = Vec::new();

    while let Some(entry) = rd.next_entry().await.map_err(internal_err)? {
        let path = entry.path();
        if !is_script_file(&path) {
            continue;
        }
        let meta = entry.metadata().await.map_err(internal_err)?;
        let mtime_ns = metadata_mtime_ns(&meta);
        let disk_size = meta.len();
        let updated_unix = (mtime_ns.max(0) as u64) / 1_000_000_000;
        let filename = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("script.fountain")
            .to_string();
        let id = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("script")
            .to_string();

        let indexed_row = index.rows.get(&id);
        let (project, episode_code) = indexed_row
            .map(|r| (r.project.clone(), r.episode_code.clone()))
            .unwrap_or_else(|| (default_project.clone(), None));

        let (title, size_bytes) = if let Some(live_content) = active_rooms.get(&id) {
            (
                infer_script_title(live_content, &id),
                live_content.len() as u64,
            )
        } else if !index.dirty_crdt_slugs.contains(&id)
            && let Some(row) = indexed_row
            && row.cached_mtime_ns == Some(mtime_ns)
            && row.cached_size_bytes == Some(disk_size)
            && let Some(ref cached_title) = row.cached_title
        {
            (cached_title.clone(), disk_size)
        } else {
            let content = read_script_with_journal_recovery(&state, &id, &path)
                .await
                .unwrap_or_default();
            let inferred_title = infer_script_title(&content, &id);
            let effective_size = content.len() as u64;
            let refreshed_mtime_ns = tokio::fs::metadata(&path)
                .await
                .map(|m| metadata_mtime_ns(&m))
                .unwrap_or(mtime_ns);
            cache_updates.push(ScriptCacheUpdate {
                slug: id.clone(),
                title: inferred_title.clone(),
                size_bytes: effective_size,
                mtime_ns: refreshed_mtime_ns,
            });
            (inferred_title, effective_size)
        };

        items.push(SavedScriptSummary {
            id,
            filename,
            title,
            project,
            episode_code,
            updated_unix,
            size_bytes,
        });
    }

    if !cache_updates.is_empty() {
        let _ = upsert_script_cache_entries(&state.scripts_dir, cache_updates).await;
    }

    items.sort_by(|a, b| {
        a.project
            .cmp(&b.project)
            .then_with(|| b.updated_unix.cmp(&a.updated_unix))
            .then_with(|| a.id.cmp(&b.id))
    });
    Ok(Json(items))
}

async fn api_get_script(
    State(state): State<Arc<AppState>>,
    AxumPath(id): AxumPath<String>,
) -> Result<Json<SavedScriptDetail>, (StatusCode, String)> {
    let slug = resolve_script_id(&state.scripts_dir, &id).await;
    let path = resolve_existing_script(&state.scripts_dir, &slug)
        .await
        .ok_or_else(|| {
            (
                StatusCode::NOT_FOUND,
                format!("Script '{}' not found", slug),
            )
        })?;

    let content = read_script_with_journal_recovery(&state, &slug, &path).await?;
    let filename = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("script.fountain")
        .to_string();
    let title = infer_script_title(&content, &slug);
    let meta = load_script_meta(&state.scripts_dir, &slug).await;

    Ok(Json(SavedScriptDetail {
        id: slug,
        filename,
        title,
        content,
        meta,
    }))
}

async fn api_save_script(
    State(state): State<Arc<AppState>>,
    Json(req): Json<SaveScriptRequest>,
) -> Result<Json<SavedScriptDetail>, (StatusCode, String)> {
    let requested = req
        .id
        .clone()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| infer_script_title(&req.content, "untitled-script"));
    let _persist = state.persist_lock.lock().await;
    let slug = if req.create {
        unused_script_id(&state, &requested).await
    } else {
        resolve_script_id(&state.scripts_dir, &requested).await
    };
    set_script_project(&state, &slug, req.project.as_deref()).await;
    write_script_locked(&state, &slug, &req).await.map(Json)
}

async fn api_put_script(
    State(state): State<Arc<AppState>>,
    AxumPath(id): AxumPath<String>,
    Json(req): Json<SaveScriptRequest>,
) -> Result<Json<SavedScriptDetail>, (StatusCode, String)> {
    let _persist = state.persist_lock.lock().await;
    let slug = resolve_script_id(&state.scripts_dir, &id).await;
    set_script_project(&state, &slug, req.project.as_deref()).await;
    write_script_locked(&state, &slug, &req).await.map(Json)
}

async fn api_delete_script(
    State(state): State<Arc<AppState>>,
    AxumPath(id): AxumPath<String>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let slug = resolve_script_id(&state.scripts_dir, &id).await;
    let path = resolve_existing_script(&state.scripts_dir, &slug)
        .await
        .ok_or_else(|| {
            (
                StatusCode::NOT_FOUND,
                format!("Script '{}' not found", slug),
            )
        })?;
    let _persist = state.persist_lock.lock().await;
    tokio::fs::remove_file(path).await.map_err(internal_err)?;
    if let Some(room) = state.rooms.write().await.remove(&slug) {
        let _ = room
            .tx
            .send(serde_json::json!({ "type": "deleted" }).to_string());
    }
    let _ = delete_script_workspace_records(&state.scripts_dir, &slug).await;
    Ok(Json(serde_json::json!({ "deleted": slug })))
}

async fn api_get_script_meta(
    State(state): State<Arc<AppState>>,
    AxumPath(id): AxumPath<String>,
) -> Json<ScriptWorkspaceMeta> {
    let slug = resolve_script_id(&state.scripts_dir, &id).await;
    Json(load_script_meta(&state.scripts_dir, &slug).await)
}

async fn api_put_script_meta(
    State(state): State<Arc<AppState>>,
    AxumPath(id): AxumPath<String>,
    Json(req): Json<SaveMetaRequest>,
) -> Result<Json<ScriptWorkspaceMeta>, (StatusCode, String)> {
    let _persist = state.persist_lock.lock().await;
    let slug = resolve_script_id(&state.scripts_dir, &id).await;
    let saved = merge_and_save_script_meta(&state.scripts_dir, &slug, req.base, req.meta)
        .await
        .map_err(internal_err)?;
    // Announced here, after saving, so peers that refetch get the new version.
    if let Some(room) = state.rooms.read().await.get(&slug) {
        let _ = room
            .tx
            .send(serde_json::json!({ "type": "meta_sync", "sender": req.client_id }).to_string());
    }
    Ok(Json(saved))
}

async fn api_list_snapshots(
    State(state): State<Arc<AppState>>,
    AxumPath(id): AxumPath<String>,
) -> Json<Vec<SnapshotSummary>> {
    let slug = resolve_script_id(&state.scripts_dir, &id).await;
    Json(list_snapshots(&state.scripts_dir, &slug).await)
}

async fn api_create_snapshot(
    State(state): State<Arc<AppState>>,
    AxumPath(id): AxumPath<String>,
    Json(req): Json<CreateSnapshotRequest>,
) -> Result<Json<SnapshotRecord>, (StatusCode, String)> {
    let _persist = state.persist_lock.lock().await;
    let slug = resolve_script_id(&state.scripts_dir, &id).await;
    // With writers connected, the snapshot is of the shared text, not of one browser's copy.
    let save = SaveScriptRequest {
        content: req.content,
        live: true,
        ..SaveScriptRequest::default()
    };
    let saved = write_script_locked(&state, &slug, &save).await?;
    let snap = create_snapshot(
        &state.scripts_dir,
        state.history_dir.as_deref(),
        &slug,
        &req.label,
        req.revision_color,
        &saved.content,
    )
    .await
    .map_err(internal_err)?;
    Ok(Json(snap))
}

async fn api_get_snapshot(
    State(state): State<Arc<AppState>>,
    AxumPath((id, snap_id)): AxumPath<(String, String)>,
) -> Result<Json<SnapshotRecord>, (StatusCode, String)> {
    let slug = resolve_script_id(&state.scripts_dir, &id).await;
    let snap = get_snapshot(&state.scripts_dir, &slug, &snap_id)
        .await
        .ok_or_else(|| (StatusCode::NOT_FOUND, "Snapshot not found".into()))?;
    Ok(Json(snap))
}

async fn api_get_sprints(State(state): State<Arc<AppState>>) -> Json<SprintTracker> {
    Json(load_sprints(&state.scripts_dir).await)
}

async fn api_log_sprint(
    State(state): State<Arc<AppState>>,
    Json(req): Json<LogSprintRequest>,
) -> Result<Json<SprintTracker>, (StatusCode, String)> {
    let entry = if req.duration_minutes > 0 || req.words_delta != 0 {
        let now = Utc::now();
        Some(SprintEntry {
            id: Uuid::new_v4().to_string(),
            date: now.format("%Y-%m-%d").to_string(),
            script_id: resolve_script_id(&state.scripts_dir, &req.script_id).await,
            duration_minutes: req.duration_minutes,
            words_delta: req.words_delta,
            total_words: req.total_words,
            created_at: now.to_rfc3339(),
        })
    } else {
        None
    };
    let tracker = record_sprint_session(
        &state.scripts_dir,
        req.daily_word_goal,
        req.daily_page_goal,
        entry,
    )
    .await
    .map_err(internal_err)?;
    Ok(Json(tracker))
}

async fn api_upload_asset(
    State(state): State<Arc<AppState>>,
    Json(req): Json<AssetUploadRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let trimmed_b64 = req.data_base64.trim();
    if trimmed_b64.is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            "Asset payload cannot be empty".into(),
        ));
    }
    if trimmed_b64.len() > (MAX_ASSET_UPLOAD_BYTES * 4) / 3 + 16 {
        return Err((
            StatusCode::PAYLOAD_TOO_LARGE,
            "Asset exceeds 10 MiB upload limit".into(),
        ));
    }
    let raw = base64::engine::general_purpose::STANDARD
        .decode(trimmed_b64)
        .map_err(|e| (StatusCode::BAD_REQUEST, format!("Invalid base64: {}", e)))?;
    if raw.is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            "Asset payload cannot be empty".into(),
        ));
    }
    if raw.len() > MAX_ASSET_UPLOAD_BYTES {
        return Err((
            StatusCode::PAYLOAD_TOO_LARGE,
            "Asset exceeds 10 MiB upload limit".into(),
        ));
    }
    let safe_name = format!(
        "{}-{}",
        &Uuid::new_v4().to_string()[..8],
        sanitize_filename(&req.filename)
    );
    let assets_dir = state.scripts_dir.join(".workspace").join("assets");
    tokio::fs::create_dir_all(&assets_dir)
        .await
        .map_err(internal_err)?;
    tokio::fs::write(assets_dir.join(&safe_name), raw)
        .await
        .map_err(internal_err)?;
    Ok(Json(serde_json::json!({
        "filename": safe_name,
        "url": format!("/api/assets/{}", safe_name),
    })))
}

async fn api_get_asset(
    State(state): State<Arc<AppState>>,
    AxumPath(filename): AxumPath<String>,
) -> Result<Response, (StatusCode, String)> {
    let safe = sanitize_filename(&filename);
    let path = state
        .scripts_dir
        .join(".workspace")
        .join("assets")
        .join(&safe);
    let bytes = tokio::fs::read(&path)
        .await
        .map_err(|_| (StatusCode::NOT_FOUND, "Asset not found".into()))?;
    let mime = if safe.ends_with(".png") {
        "image/png"
    } else if safe.ends_with(".jpg") || safe.ends_with(".jpeg") {
        "image/jpeg"
    } else if safe.ends_with(".webp") {
        "image/webp"
    } else if safe.ends_with(".gif") {
        "image/gif"
    } else if safe.ends_with(".svg") {
        "image/svg+xml"
    } else {
        "application/octet-stream"
    };
    // SVG can carry scripts. Without these headers, one opened from this origin could read the
    // viewer's stored login.
    Ok((
        [
            (header::CONTENT_TYPE, mime),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
            (
                header::CONTENT_SECURITY_POLICY,
                "default-src 'none'; style-src 'unsafe-inline'; sandbox",
            ),
        ],
        bytes,
    )
        .into_response())
}

async fn api_list_plugins(State(state): State<Arc<AppState>>) -> Json<Vec<PluginDescriptor>> {
    Json(list_plugins(&state.plugins_dir).await)
}

async fn api_sse_events(
    State(state): State<Arc<AppState>>,
) -> Sse<impl futures_util::Stream<Item = Result<SseEvent, Infallible>>> {
    let rx = state.fs_events_tx.subscribe();
    let stream = futures_util::stream::unfold(rx, |mut rx| async move {
        loop {
            match rx.recv().await {
                Ok(msg) => return Some((Ok(SseEvent::default().data(msg)), rx)),
                Err(broadcast::error::RecvError::Lagged(_)) => continue,
                Err(_) => return None,
            }
        }
    });
    Sse::new(stream).keep_alive(KeepAlive::default())
}

/// Browsers let any website open a WebSocket here, so the page's origin must be this server.
/// Clients that are not browsers send no `Origin` and are let through.
fn is_same_origin(headers: &HeaderMap) -> bool {
    let Some(origin) = headers.get(header::ORIGIN) else {
        return true;
    };
    let Some((_, origin_host)) = origin.to_str().ok().and_then(|o| o.split_once("://")) else {
        return false;
    };
    // Reverse proxies may rewrite `Host` or drop its port. Page scripts can set neither header.
    ["host", "x-forwarded-host"]
        .into_iter()
        .filter_map(|name| headers.get(name)?.to_str().ok())
        .any(|host| {
            origin_host.eq_ignore_ascii_case(host)
                || origin_host
                    .rsplit_once(':')
                    .is_some_and(|(name, _port)| name.eq_ignore_ascii_case(host))
        })
}

async fn api_ws_room(
    ws: WebSocketUpgrade,
    State(state): State<Arc<AppState>>,
    Extension(session): Extension<AuthSession>,
    AxumPath(id): AxumPath<String>,
    headers: HeaderMap,
) -> Response {
    if !is_same_origin(&headers) {
        return (StatusCode::FORBIDDEN, "Cross-origin WebSocket refused").into_response();
    }
    let room_id = resolve_script_id(&state.scripts_dir, &id).await;
    let can_write = session.role != UserRole::Viewer;
    ws.on_upgrade(move |socket| handle_ws_client(socket, state, room_id, can_write))
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum ClientMessage {
    CrdtOps {
        #[serde(default)]
        sender: String,
        epoch: Option<String>,
        ops: Vec<CrdtOp>,
    },
    ContentSync {
        #[serde(default)]
        sender: String,
        epoch: Option<String>,
        base_content: Option<String>,
        content: String,
    },
    CursorMove {
        #[serde(default)]
        sender: String,
        #[serde(default)]
        username: String,
        #[serde(default)]
        color: String,
        #[serde(default)]
        line: usize,
        #[serde(default)]
        col: usize,
    },
    /// Never relayed: a peer could otherwise forge server messages.
    #[serde(other)]
    Unknown,
}

enum AfterMessage {
    Continue,
    Tell(String),
    /// The client is out of step. It reconnects and merges by text.
    Close,
}

async fn handle_ws_client(
    mut socket: WebSocket,
    state: Arc<AppState>,
    room_id: String,
    can_write: bool,
) {
    let connection = Uuid::new_v4().simple().to_string();
    let Some((tx, mut rx, welcome)) = join_room(&state, &room_id, &connection, can_write).await
    else {
        return;
    };
    let mut client_id: Option<String> = None;

    if socket.send(Message::Text(welcome.into())).await.is_ok() {
        let _ = tx.send(peers_message(tx.receiver_count()));
        loop {
            tokio::select! {
                incoming = socket.recv() => match incoming {
                    Some(Ok(Message::Text(text))) => {
                        let outcome = handle_client_message(
                            &state, &room_id, &connection, can_write, &mut client_id, &text,
                        )
                        .await;
                        match outcome {
                            AfterMessage::Continue => {}
                            AfterMessage::Tell(reply) => {
                                if socket.send(Message::Text(reply.into())).await.is_err() {
                                    break;
                                }
                            }
                            AfterMessage::Close => break,
                        }
                    }
                    Some(Ok(Message::Close(_)) | Err(_)) | None => break,
                    Some(Ok(_)) => {}
                },
                broadcast = rx.recv() => match broadcast {
                    Ok(msg) => {
                        if socket.send(Message::Text(msg.into())).await.is_err() {
                            break;
                        }
                    }
                    // This client missed messages, so its text may be wrong. Make it rejoin.
                    Err(_) => break,
                },
            }
        }
    }

    // Dropped before the count below, so it covers exactly the remaining peers.
    drop(rx);
    leave_room(&state, &room_id, client_id.as_deref()).await;
}

fn peers_message(peers: usize) -> String {
    serde_json::json!({ "type": "peers", "peers": peers }).to_string()
}

/// Subscribe to a room, loading it from the script file and the CRDT journal if nobody is in it.
async fn join_room(
    state: &AppState,
    room_id: &str,
    connection: &str,
    can_write: bool,
) -> Option<(
    broadcast::Sender<String>,
    broadcast::Receiver<String>,
    String,
)> {
    let _persist = state.persist_lock.lock().await;
    if !state.rooms.read().await.contains_key(room_id) {
        let room = load_room(state, room_id).await?;
        state.rooms.write().await.insert(room_id.to_string(), room);
    }
    let rooms = state.rooms.read().await;
    let room = rooms.get(room_id)?;
    let rx = room.tx.subscribe();
    let welcome = room.joined_message(room_id, connection, can_write);
    Some((room.tx.clone(), rx, welcome))
}

async fn load_room(state: &AppState, room_id: &str) -> Option<RoomState> {
    let path = resolve_existing_script(&state.scripts_dir, room_id).await;
    let mut saved = String::new();
    if let Some(p) = &path {
        // An unreadable file must not become an empty room: leaving it would empty the file.
        saved = match tokio::fs::read_to_string(p).await {
            Ok(text) => text,
            Err(e) => {
                eprintln!("md2script: cannot open room '{room_id}': {e}");
                return None;
            }
        };
    }
    let hydrated = hydrate_crdt_room(&state.scripts_dir, room_id, &saved)
        .await
        .unwrap_or_else(|_| HydratedCrdtRoom {
            revision: 1,
            content: saved.clone(),
            crdt: CrdtDoc::from_initial_text(&saved),
            recovered_from_journal: false,
        });
    if hydrated.recovered_from_journal
        && let Some(p) = &path
        && tokio::fs::write(p, &hydrated.content).await.is_ok()
    {
        saved = hydrated.content.clone();
    }
    Some(RoomState::new(hydrated, saved))
}

async fn handle_client_message(
    state: &AppState,
    room_id: &str,
    connection: &str,
    can_write: bool,
    client_id: &mut Option<String>,
    text: &str,
) -> AfterMessage {
    let Ok(message) = serde_json::from_str::<ClientMessage>(text) else {
        return AfterMessage::Close;
    };
    if !can_write
        && matches!(
            message,
            ClientMessage::CrdtOps { .. } | ClientMessage::ContentSync { .. }
        )
    {
        return AfterMessage::Tell(
            serde_json::json!({
                "type": "error",
                "message": "Forbidden: viewer role has read-only access",
            })
            .to_string(),
        );
    }
    let applied = match message {
        ClientMessage::CrdtOps { sender, epoch, ops } => {
            let _persist = state.persist_lock.lock().await;
            update_room_locked(state, room_id, &sender, |room| {
                let author = Author {
                    sender: &sender,
                    connection,
                };
                room.apply_ops(author, epoch.as_deref(), ops)
            })
            .await
        }
        ClientMessage::ContentSync {
            sender,
            epoch,
            base_content,
            content,
        } => {
            let _persist = state.persist_lock.lock().await;
            update_room_locked(state, room_id, &sender, |room| {
                let author = Author {
                    sender: &sender,
                    connection,
                };
                Some(room.apply_content(author, epoch.as_deref(), base_content.as_deref(), content))
            })
            .await
        }
        ClientMessage::CursorMove {
            sender,
            username,
            color,
            line,
            col,
        } => {
            let id: String = sender.trim().chars().take(48).collect();
            if !id.is_empty() {
                let name: String = username.trim().chars().take(32).collect();
                let cursor = PeerCursor {
                    client_id: id.clone(),
                    username: if name.is_empty() {
                        "Writer".to_string()
                    } else {
                        name
                    },
                    color: sanitize_hex_color(&color),
                    line: line.max(1),
                    col: col.max(1),
                };
                let previous = client_id.replace(id);
                move_cursor(state, room_id, previous.as_deref(), cursor).await;
            }
            true
        }
        ClientMessage::Unknown => true,
    };
    if applied {
        AfterMessage::Continue
    } else {
        AfterMessage::Close
    }
}

async fn move_cursor(
    state: &AppState,
    room_id: &str,
    previous_id: Option<&str>,
    cursor: PeerCursor,
) {
    let mut rooms = state.rooms.write().await;
    let Some(room) = rooms.get_mut(room_id) else {
        return;
    };
    if let Some(old) = previous_id
        && old != cursor.client_id
    {
        room.cursors.remove(old);
    }
    if room.cursors.len() < 64 || room.cursors.contains_key(&cursor.client_id) {
        room.cursors.insert(cursor.client_id.clone(), cursor);
    }
    let _ = room.tx.send(room.cursors_message());
}

/// Change a live room, journal the change, then broadcast it. Returns `false` if the room is
/// gone or the change was refused. The caller holds `persist_lock`.
async fn update_room_locked(
    state: &AppState,
    room_id: &str,
    sender: &str,
    change: impl FnOnce(&mut RoomState) -> Option<RoomUpdate>,
) -> bool {
    let (tx, update, revision, crdt) = {
        let mut rooms = state.rooms.write().await;
        let Some(room) = rooms.get_mut(room_id) else {
            return false;
        };
        let Some(update) = change(room) else {
            return false;
        };
        (room.tx.clone(), update, room.revision, room.crdt.clone())
    };
    let dir = &state.scripts_dir;
    let journaled = match update.journal {
        Journal::Nothing => Ok(()),
        Journal::Ops(ops) => append_crdt_journal_ops(dir, room_id, revision, sender, ops, crdt)
            .await
            .map(|_compacted| ()),
        Journal::Checkpoint => checkpoint_unflushed_crdt(dir, room_id, revision, crdt).await,
    };
    if let Err(e) = journaled {
        eprintln!("md2script: cannot journal edits to '{room_id}': {e:#}");
    }
    let _ = tx.send(update.message);
    true
}

/// Bring edits that another program made to the script file into its live room.
/// The caller holds `persist_lock`.
async fn merge_external_edit_locked(state: &AppState, slug: &str, disk: &str) {
    let edited_outside = state
        .rooms
        .read()
        .await
        .get(slug)
        .is_some_and(|room| room.saved_content != disk);
    if edited_outside {
        update_room_locked(state, slug, "disk", |room| {
            let merged = three_way_merge_lines(&room.saved_content, &room.content, disk);
            room.saved_content = disk.to_string();
            Some(room.replace_text(Author::SERVER, merged))
        })
        .await;
    }
}

async fn leave_room(state: &AppState, room_id: &str, client_id: Option<&str>) {
    let _persist = state.persist_lock.lock().await;
    {
        let mut rooms = state.rooms.write().await;
        let Some(room) = rooms.get_mut(room_id) else {
            return;
        };
        if let Some(id) = client_id
            && room.cursors.remove(id).is_some()
        {
            let _ = room.tx.send(room.cursors_message());
        }
        let peers = room.tx.receiver_count();
        if peers > 0 {
            let _ = room.tx.send(peers_message(peers));
            return;
        }
    }
    flush_and_close_room_locked(state, room_id).await;
}

/// Write the last writer's text to the script file, then forget the room.
/// The caller holds `persist_lock`.
async fn flush_and_close_room_locked(state: &AppState, room_id: &str) {
    let path = resolve_existing_script(&state.scripts_dir, room_id).await;
    if let Some(p) = &path
        && let Ok(disk) = tokio::fs::read_to_string(p).await
    {
        merge_external_edit_locked(state, room_id, &disk).await;
    }
    let Some(room) = state.rooms.write().await.remove(room_id) else {
        return;
    };
    if let Some(p) = &path
        && room.content != room.saved_content
        && let Err(e) = tokio::fs::write(p, &room.content).await
    {
        // The journal still holds the text. Leave it there so the next open recovers it.
        eprintln!("md2script: cannot save '{room_id}': {e}");
        return;
    }
    let compacted = CrdtDoc::from_initial_text(&room.content);
    let checkpointed = checkpoint_crdt_for_disk(
        &state.scripts_dir,
        room_id,
        room.revision,
        &room.content,
        compacted,
    )
    .await;
    if let Err(e) = checkpointed {
        eprintln!("md2script: cannot checkpoint '{room_id}': {e:#}");
    }
}

fn build_download_response(
    content_type: &str,
    disp_mode: &str,
    filename: &str,
    bytes: Vec<u8>,
) -> Response {
    // Only the two known modes: this value can come straight from the query string.
    let mode = if disp_mode == "inline" {
        "inline"
    } else {
        "attachment"
    };
    // Header values are ASCII, so other names travel percent-encoded (RFC 6266).
    let ascii_name: String = filename
        .chars()
        .map(|c| match c {
            '"' | '\\' => '_',
            ' '..='~' => c,
            _ => '_',
        })
        .collect();
    let disposition = format!(
        "{mode}; filename=\"{ascii_name}\"; filename*=UTF-8''{}",
        percent_encode_component(filename)
    );
    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, content_type.to_string()),
            (header::CONTENT_DISPOSITION, disposition),
        ],
        bytes,
    )
        .into_response()
}

async fn read_script_with_journal_recovery(
    state: &AppState,
    slug: &str,
    path: &Path,
) -> Result<String, (StatusCode, String)> {
    let _persist = state.persist_lock.lock().await;
    read_script_locked(state, slug, path).await
}

/// Current text of a script: the live room if there is one, otherwise the file plus any edits
/// that a crash left in the journal. The caller holds `persist_lock`.
async fn read_script_locked(
    state: &AppState,
    slug: &str,
    path: &Path,
) -> Result<String, (StatusCode, String)> {
    let disk_content = tokio::fs::read_to_string(path)
        .await
        .map_err(internal_err)?;
    merge_external_edit_locked(state, slug, &disk_content).await;
    if let Some(room) = state.rooms.read().await.get(slug) {
        return Ok(room.content.clone());
    }
    if let Ok(Some(recovered)) =
        recover_unflushed_manuscript(&state.scripts_dir, slug, &disk_content).await
    {
        let _ = tokio::fs::write(path, &recovered).await;
        return Ok(recovered);
    }
    Ok(disk_content)
}

/// Save a script. The caller holds `persist_lock`.
async fn write_script_locked(
    state: &AppState,
    slug: &str,
    save: &SaveScriptRequest,
) -> Result<SavedScriptDetail, (StatusCode, String)> {
    let dir = &state.scripts_dir;
    tokio::fs::create_dir_all(dir).await.map_err(internal_err)?;
    let existing = resolve_existing_script(dir, slug).await;
    let current = match &existing {
        Some(p) => Some(read_script_locked(state, slug, p).await?),
        None => None,
    };
    let path = existing.unwrap_or_else(|| dir.join(format!("{}.fountain", slug)));

    // A connected editor already sent its edits to the room, and its copy may be older.
    if !save.live {
        update_room_locked(state, slug, "http", |room| {
            let next = match &save.base_content {
                Some(base) => three_way_merge_lines(base, &room.content, &save.content),
                None => save.content.clone(),
            };
            Some(room.replace_text(Author::SERVER, next))
        })
        .await;
    }
    let live_room = state
        .rooms
        .read()
        .await
        .get(slug)
        .map(|room| (room.revision, room.content.clone(), room.crdt.clone()));
    let (rev, content, crdt_snap) = live_room.unwrap_or_else(|| {
        let next = match (&save.base_content, &current) {
            (Some(base), Some(ours)) => three_way_merge_lines(base, ours, &save.content),
            _ => save.content.clone(),
        };
        let crdt = CrdtDoc::from_initial_text(&next);
        (1, next, crdt)
    });

    tokio::fs::write(&path, &content)
        .await
        .map_err(internal_err)?;
    if let Some(room) = state.rooms.write().await.get_mut(slug) {
        room.saved_content = content.clone();
    }
    let _ = checkpoint_crdt_for_disk(dir, slug, rev, &content, crdt_snap).await;

    let filename = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("script.fountain")
        .to_string();
    let title = infer_script_title(&content, slug);
    let meta = load_script_meta(dir, slug).await;
    if let Ok(fmeta) = tokio::fs::metadata(&path).await {
        let _ = sync_fts_scripts(
            dir,
            vec![FtsScriptSyncEntry {
                slug: slug.to_string(),
                project: meta.project.clone(),
                title: title.clone(),
                content: content.clone(),
                size_bytes: content.len() as u64,
                mtime_ns: metadata_mtime_ns(&fmeta),
            }],
        )
        .await;
    }

    Ok(SavedScriptDetail {
        id: slug.to_string(),
        filename,
        title,
        content,
        meta,
    })
}

async fn list_script_ids(dir: &Path) -> Vec<String> {
    let mut ids = Vec::new();
    if let Ok(mut rd) = tokio::fs::read_dir(dir).await {
        while let Ok(Some(entry)) = rd.next_entry().await {
            let path = entry.path();
            if is_script_file(&path)
                && let Some(stem) = path.file_stem().and_then(|s| s.to_str())
            {
                ids.push(stem.to_string());
            }
        }
    }
    ids
}

/// Map a requested id to a script id: the file with exactly that name, else the one matching its
/// slug, else the slug itself. The result is a listed name or a slug, so never a path.
async fn resolve_script_id(dir: &Path, requested: &str) -> String {
    let ids = list_script_ids(dir).await;
    if ids.iter().any(|id| id == requested) {
        return requested.to_string();
    }
    let slug = sanitize_slug(requested);
    if ids.contains(&slug) {
        return slug;
    }
    // File systems that ignore case would open this file for the slug anyway.
    ids.into_iter()
        .find(|id| id.to_lowercase() == slug)
        .unwrap_or(slug)
}

/// Slug for a new script that no file and no live room uses. The caller holds `persist_lock`.
async fn unused_script_id(state: &AppState, requested: &str) -> String {
    let mut taken: HashSet<String> = list_script_ids(&state.scripts_dir)
        .await
        .iter()
        .map(|id| id.to_lowercase())
        .collect();
    taken.extend(state.rooms.read().await.keys().cloned());
    let slug = sanitize_slug(requested);
    if !taken.contains(&slug) {
        return slug;
    }
    (2..)
        .map(|n| format!("{slug}-{n}"))
        .find(|candidate| !taken.contains(candidate))
        .unwrap_or(slug)
}

async fn set_script_project(state: &AppState, slug: &str, project: Option<&str>) {
    if let Some(project) = project {
        let mut meta = load_script_meta(&state.scripts_dir, slug).await;
        if meta.project != project {
            meta.project = project.to_string();
            let _ = save_script_meta(&state.scripts_dir, slug, &meta).await;
        }
    }
}

async fn resolve_existing_script(dir: &Path, slug: &str) -> Option<PathBuf> {
    for ext in ["fountain", "md"] {
        let candidate = dir.join(format!("{}.{}", slug, ext));
        if tokio::fs::metadata(&candidate).await.is_ok() {
            return Some(candidate);
        }
    }
    None
}

fn is_script_file(path: &Path) -> bool {
    matches!(
        path.extension().and_then(|e| e.to_str()),
        Some("fountain" | "md")
    )
}

fn infer_script_title(content: &str, fallback: &str) -> String {
    let doc = parse_fountain(content);
    if let Some(raw_title) = doc.title_value("title") {
        let first_line = raw_title.lines().next().unwrap_or("").trim();
        let plain = plain_text_from_fountain(first_line);
        if !plain.is_empty() {
            return plain;
        }
    }
    fallback.replace('-', " ")
}

fn sanitize_filename(input: &str) -> String {
    let name = Path::new(input)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("file");
    let clean: String = name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
        .collect();
    if clean.is_empty() || clean.starts_with('.') {
        format!("asset{}", clean)
    } else {
        clean
    }
}

fn internal_err<E: std::fmt::Display>(err: E) -> (StatusCode, String) {
    (StatusCode::INTERNAL_SERVER_ERROR, err.to_string())
}
