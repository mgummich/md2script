use crate::crdt::{CrdtDoc, CrdtOp};
use crate::workspace::{
    PersistedSession, ScriptWorkspaceMeta, ShareLink, SnapshotRecord, SnapshotSummary, SprintEntry,
    SprintTracker, UserAccount, UserRole, UserSummary, three_way_merge_lines,
};
use anyhow::{Context, Result, anyhow};
use chrono::Utc;
use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior, params};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::ops::{Deref, DerefMut};
use std::path::{Path, PathBuf};
#[cfg(unix)]
use std::sync::{Mutex as StdMutex, OnceLock};
use std::time::Duration;

pub const WORKSPACE_DB_FILENAME: &str = "studio.db";

/// Compact the append-only CRDT operation log into a single checkpoint once this many
/// character operations accumulate for a script.
const CRDT_COMPACT_OP_THRESHOLD: i64 = 256;

const SCHEMA_VERSION: i64 = 3;

const SCHEMA_V1_SQL: &str = r#"
CREATE TABLE IF NOT EXISTS users (
    username      TEXT PRIMARY KEY COLLATE NOCASE,
    salt          TEXT NOT NULL DEFAULT '',
    password_hash TEXT NOT NULL,
    role          TEXT NOT NULL,
    created_at    TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS sessions (
    token        TEXT PRIMARY KEY,
    username     TEXT NOT NULL,
    role         TEXT NOT NULL,
    created_unix INTEGER NOT NULL,
    expires_unix INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_sessions_expires ON sessions(expires_unix);

CREATE TABLE IF NOT EXISTS share_links (
    token         TEXT PRIMARY KEY,
    script_id     TEXT NOT NULL,
    label         TEXT NOT NULL,
    created_by    TEXT NOT NULL,
    created_at    TEXT NOT NULL,
    expires_unix  INTEGER,
    passcode_hash TEXT
);
CREATE INDEX IF NOT EXISTS idx_share_links_script ON share_links(script_id);

CREATE TABLE IF NOT EXISTS sprint_config (
    id              INTEGER PRIMARY KEY CHECK (id = 1),
    daily_word_goal INTEGER NOT NULL DEFAULT 1000,
    daily_page_goal INTEGER NOT NULL DEFAULT 5
);
INSERT OR IGNORE INTO sprint_config (id, daily_word_goal, daily_page_goal) VALUES (1, 1000, 5);

CREATE TABLE IF NOT EXISTS sprint_entries (
    seq              INTEGER PRIMARY KEY AUTOINCREMENT,
    id               TEXT NOT NULL UNIQUE,
    date             TEXT NOT NULL,
    script_id        TEXT NOT NULL,
    duration_minutes INTEGER NOT NULL,
    words_delta      INTEGER NOT NULL,
    total_words      INTEGER NOT NULL,
    created_at       TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_sprint_entries_date ON sprint_entries(date);

CREATE TABLE IF NOT EXISTS script_meta (
    slug         TEXT PRIMARY KEY,
    project      TEXT NOT NULL,
    episode_code TEXT,
    meta_json    TEXT NOT NULL,
    updated_at   TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_script_meta_project ON script_meta(project);

CREATE TABLE IF NOT EXISTS snapshots (
    script_id      TEXT NOT NULL,
    id             TEXT NOT NULL,
    label          TEXT NOT NULL,
    revision_color TEXT,
    created_at     TEXT NOT NULL,
    git_commit     TEXT,
    content        TEXT NOT NULL,
    size_bytes     INTEGER NOT NULL,
    PRIMARY KEY (script_id, id)
);
CREATE INDEX IF NOT EXISTS idx_snapshots_script_id ON snapshots(script_id, id DESC);

CREATE TABLE IF NOT EXISTS crdt_checkpoints (
    script_id    TEXT PRIMARY KEY,
    revision     INTEGER NOT NULL,
    disk_sha256  TEXT NOT NULL,
    base_content TEXT NOT NULL,
    crdt_json    TEXT NOT NULL,
    unflushed    INTEGER NOT NULL DEFAULT 0,
    updated_unix INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS crdt_op_log (
    seq          INTEGER PRIMARY KEY AUTOINCREMENT,
    script_id    TEXT NOT NULL,
    revision     INTEGER NOT NULL,
    sender       TEXT NOT NULL,
    op_count     INTEGER NOT NULL,
    ops_json     TEXT NOT NULL,
    created_unix INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_crdt_op_log_script_seq ON crdt_op_log(script_id, seq ASC);
"#;

#[derive(Debug, Clone)]
pub struct HydratedCrdtRoom {
    pub revision: u64,
    pub content: String,
    pub crdt: CrdtDoc,
    pub recovered_from_journal: bool,
}

pub fn workspace_db_path(scripts_dir: &Path) -> PathBuf {
    scripts_dir.join(".workspace").join(WORKSPACE_DB_FILENAME)
}

pub fn sha256_hex(content: &str) -> String {
    let digest = Sha256::digest(content.as_bytes());
    let mut out = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write;
        let _ = write!(out, "{:02x}", b);
    }
    out
}

#[cfg(unix)]
const MAX_IDLE_CONNS_PER_DB: usize = 4;

#[cfg(unix)]
struct DbPoolBucket {
    dev: u64,
    ino: u64,
    idle: Vec<Connection>,
}

#[cfg(unix)]
fn db_pool() -> &'static StdMutex<HashMap<PathBuf, DbPoolBucket>> {
    static POOL: OnceLock<StdMutex<HashMap<PathBuf, DbPoolBucket>>> = OnceLock::new();
    POOL.get_or_init(|| StdMutex::new(HashMap::new()))
}

struct PooledConnection {
    conn: Option<Connection>,
    #[cfg(unix)]
    db_path: PathBuf,
    #[cfg(unix)]
    dev: u64,
    #[cfg(unix)]
    ino: u64,
}

impl Deref for PooledConnection {
    type Target = Connection;
    fn deref(&self) -> &Self::Target {
        self.conn.as_ref().expect("pooled connection active")
    }
}

impl DerefMut for PooledConnection {
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.conn.as_mut().expect("pooled connection active")
    }
}

impl Drop for PooledConnection {
    fn drop(&mut self) {
        #[cfg(unix)]
        if let Some(conn) = self.conn.take() {
            use std::os::unix::fs::MetadataExt;
            // Never return a connection with an open transaction or an unlinked/recreated inode.
            if !conn.is_autocommit() {
                return;
            }
            if let Ok(meta) = std::fs::metadata(&self.db_path)
                && meta.dev() == self.dev
                && meta.ino() == self.ino
                && let Ok(mut map) = db_pool().lock()
            {
                let bucket = map
                    .entry(self.db_path.clone())
                    .or_insert_with(|| DbPoolBucket {
                        dev: self.dev,
                        ino: self.ino,
                        idle: Vec::with_capacity(MAX_IDLE_CONNS_PER_DB),
                    });
                if bucket.dev != self.dev || bucket.ino != self.ino {
                    bucket.dev = self.dev;
                    bucket.ino = self.ino;
                    bucket.idle.clear();
                }
                if bucket.idle.len() < MAX_IDLE_CONNS_PER_DB {
                    bucket.idle.push(conn);
                }
            }
        }
    }
}

fn checkout_connection(scripts_dir: &Path) -> Result<PooledConnection> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let db_path = workspace_db_path(scripts_dir);
        if let Ok(meta) = std::fs::metadata(&db_path) {
            let dev = meta.dev();
            let ino = meta.ino();
            if let Ok(mut map) = db_pool().lock()
                && let Some(bucket) = map.get_mut(&db_path)
            {
                if bucket.dev == dev && bucket.ino == ino {
                    if let Some(conn) = bucket.idle.pop() {
                        return Ok(PooledConnection {
                            conn: Some(conn),
                            db_path,
                            dev,
                            ino,
                        });
                    }
                } else {
                    // Workspace DB was deleted and recreated; evict stale file descriptors.
                    bucket.idle.clear();
                }
            }
        }
        let conn = open_connection(scripts_dir)?;
        let meta = std::fs::metadata(&db_path)?;
        Ok(PooledConnection {
            conn: Some(conn),
            db_path,
            dev: meta.dev(),
            ino: meta.ino(),
        })
    }
    #[cfg(not(unix))]
    {
        Ok(PooledConnection {
            conn: Some(open_connection(scripts_dir)?),
        })
    }
}

/// Run a synchronous SQLite operation on Tokio's blocking pool so async reactor threads
/// never stall on disk I/O, WAL locks, or Argon2id hashing.
pub async fn with_db<T, F>(scripts_dir: &Path, op: F) -> Result<T>
where
    T: Send + 'static,
    F: FnOnce(&mut Connection) -> Result<T> + Send + 'static,
{
    let dir = scripts_dir.to_path_buf();
    tokio::task::spawn_blocking(move || {
        let mut conn = checkout_connection(&dir)?;
        op(&mut conn)
    })
    .await
    .map_err(|e| anyhow!("SQLite blocking worker panicked: {}", e))?
}

/// Open a WAL-mode SQLite connection with multi-process busy timeout and apply schema +
/// legacy JSON migrations atomically on first initialization.
pub fn open_connection(scripts_dir: &Path) -> Result<Connection> {
    let meta_dir = scripts_dir.join(".workspace");
    std::fs::create_dir_all(&meta_dir)
        .with_context(|| format!("Failed to create workspace directory {:?}", meta_dir))?;
    let db_path = meta_dir.join(WORKSPACE_DB_FILENAME);

    let mut conn = Connection::open(&db_path)
        .with_context(|| format!("Failed to open workspace SQLite DB {:?}", db_path))?;
    conn.busy_timeout(Duration::from_millis(5_000))?;
    conn.execute_batch("PRAGMA foreign_keys = ON; PRAGMA synchronous = NORMAL;")?;

    let current_version: i64 = conn.query_row("PRAGMA user_version;", [], |row| row.get(0))?;
    if current_version < SCHEMA_VERSION {
        // WAL mode is persisted in the SQLite database header for all subsequent connections.
        let _ = conn.pragma_update(None, "journal_mode", "WAL");

        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let locked_version: i64 = tx.query_row("PRAGMA user_version;", [], |row| row.get(0))?;
        let mut migrated_files = Vec::new();
        if locked_version < 1 {
            tx.execute_batch(SCHEMA_V1_SQL)?;
            migrated_files = migrate_legacy_workspace_files(&tx, &meta_dir)?;
        }
        if locked_version < 2 {
            apply_schema_v2(&tx)?;
        }
        if locked_version < 3 {
            apply_schema_v3(&tx)?;
        }
        if locked_version < SCHEMA_VERSION {
            tx.pragma_update(None, "user_version", SCHEMA_VERSION)?;
        }
        tx.commit()?;

        // Rename legacy JSON files only AFTER the SQLite transaction commits durably.
        for path in migrated_files {
            let mut backup = path.as_os_str().to_os_string();
            backup.push(".migrated");
            let _ = std::fs::rename(&path, PathBuf::from(backup));
        }
    }

    Ok(conn)
}

/// Upgrade a v1 workspace database to v2 idempotently:
/// 1. Index `sessions(username COLLATE NOCASE)` for `O(log N)` user session revocation.
/// 2. Add nullable `(title, size_bytes, mtime_ns)` summary cache columns to `script_meta`
///    so `GET /api/scripts` avoids reading unchanged script files from disk.
fn apply_schema_v2(tx: &Transaction<'_>) -> Result<()> {
    tx.execute_batch(
        "CREATE INDEX IF NOT EXISTS idx_sessions_username ON sessions(username COLLATE NOCASE);",
    )?;

    let mut existing_cols = HashSet::new();
    {
        let mut stmt = tx.prepare("PRAGMA table_info(script_meta)")?;
        let col_names = stmt.query_map([], |row| row.get::<_, String>(1))?;
        for col in col_names {
            existing_cols.insert(col?);
        }
    }

    for (col_name, sql_type) in [
        ("title", "TEXT"),
        ("size_bytes", "INTEGER"),
        ("mtime_ns", "INTEGER"),
    ] {
        if !existing_cols.contains(col_name) {
            tx.execute(
                &format!(
                    "ALTER TABLE script_meta ADD COLUMN {} {}",
                    col_name, sql_type
                ),
                [],
            )?;
        }
    }
    Ok(())
}

/// Upgrade a v2 workspace database to v3 idempotently:
/// Create `workspace_fts` (SQLite FTS5 BM25 full-text index across manuscripts, lookbooks,
/// and shelf notes) paired with `fts_doc_map` for `O(log N)` rowid updates and deletes.
fn apply_schema_v3(tx: &Transaction<'_>) -> Result<()> {
    tx.execute_batch(
        "CREATE TABLE IF NOT EXISTS fts_doc_map (
             doc_key   TEXT PRIMARY KEY,
             fts_rowid INTEGER NOT NULL
         );
         CREATE VIRTUAL TABLE IF NOT EXISTS workspace_fts USING fts5(
             slug UNINDEXED,
             kind UNINDEXED,
             project,
             title,
             body,
             tokenize = 'unicode61'
         );",
    )?;
    Ok(())
}

fn role_to_str(role: UserRole) -> &'static str {
    match role {
        UserRole::Admin => "admin",
        UserRole::Editor => "editor",
        UserRole::Viewer => "viewer",
    }
}

fn role_from_str(raw: &str) -> UserRole {
    match raw.trim().to_ascii_lowercase().as_str() {
        "admin" => UserRole::Admin,
        "editor" => UserRole::Editor,
        _ => UserRole::Viewer,
    }
}

fn migrate_legacy_workspace_files(tx: &Transaction<'_>, meta_dir: &Path) -> Result<Vec<PathBuf>> {
    let mut migrated = Vec::new();

    let users_path = meta_dir.join("_users.json");
    if let Ok(bytes) = std::fs::read(&users_path)
        && let Ok(users) = serde_json::from_slice::<Vec<UserAccount>>(&bytes)
    {
        for u in users {
            tx.execute(
                "INSERT OR IGNORE INTO users (username, salt, password_hash, role, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    u.username,
                    u.salt,
                    u.password_hash,
                    role_to_str(u.role),
                    u.created_at
                ],
            )?;
        }
        migrated.push(users_path);
    }

    let sessions_path = meta_dir.join("_sessions.json");
    if let Ok(bytes) = std::fs::read(&sessions_path)
        && let Ok(sessions) = serde_json::from_slice::<Vec<PersistedSession>>(&bytes)
    {
        for s in sessions {
            tx.execute(
                "INSERT OR IGNORE INTO sessions (token, username, role, created_unix, expires_unix)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    s.token,
                    s.username,
                    role_to_str(s.role),
                    s.created_unix as i64,
                    s.expires_unix as i64
                ],
            )?;
        }
        migrated.push(sessions_path);
    }

    let shares_path = meta_dir.join("_shares.json");
    if let Ok(bytes) = std::fs::read(&shares_path)
        && let Ok(shares) = serde_json::from_slice::<Vec<ShareLink>>(&bytes)
    {
        for s in shares {
            tx.execute(
                "INSERT OR IGNORE INTO share_links
                 (token, script_id, label, created_by, created_at, expires_unix, passcode_hash)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    s.token,
                    s.script_id,
                    s.label,
                    s.created_by,
                    s.created_at,
                    s.expires_unix.map(|v| v as i64),
                    s.passcode_hash
                ],
            )?;
        }
        migrated.push(shares_path);
    }

    let sprints_path = meta_dir.join("_sprints.json");
    if let Ok(bytes) = std::fs::read(&sprints_path)
        && let Ok(tracker) = serde_json::from_slice::<SprintTracker>(&bytes)
    {
        tx.execute(
            "UPDATE sprint_config SET daily_word_goal = ?1, daily_page_goal = ?2 WHERE id = 1",
            params![
                tracker.daily_word_goal as i64,
                tracker.daily_page_goal as i64
            ],
        )?;
        for entry in tracker.sessions {
            tx.execute(
                "INSERT OR IGNORE INTO sprint_entries
                 (id, date, script_id, duration_minutes, words_delta, total_words, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    entry.id,
                    entry.date,
                    entry.script_id,
                    entry.duration_minutes as i64,
                    entry.words_delta,
                    entry.total_words as i64,
                    entry.created_at
                ],
            )?;
        }
        migrated.push(sprints_path);
    }

    if let Ok(entries) = std::fs::read_dir(meta_dir) {
        let now = Utc::now().to_rfc3339();
        for entry in entries.flatten() {
            let path = entry.path();
            let Some(fname) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            let Some(slug) = fname.strip_suffix(".meta.json") else {
                continue;
            };
            if let Ok(bytes) = std::fs::read(&path)
                && let Ok(meta) = serde_json::from_slice::<ScriptWorkspaceMeta>(&bytes)
                && let Ok(normalized_json) = serde_json::to_string(&meta)
            {
                tx.execute(
                    "INSERT OR IGNORE INTO script_meta
                     (slug, project, episode_code, meta_json, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![slug, meta.project, meta.episode_code, normalized_json, now],
                )?;
                migrated.push(path);
            }
        }
    }

    let snaps_root = meta_dir.join("snapshots");
    if let Ok(script_dirs) = std::fs::read_dir(&snaps_root) {
        for dir_entry in script_dirs.flatten() {
            let dir_path = dir_entry.path();
            if !dir_path.is_dir() {
                continue;
            }
            let Some(script_id) = dir_path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            let Ok(files) = std::fs::read_dir(&dir_path) else {
                continue;
            };
            for file_entry in files.flatten() {
                let fpath = file_entry.path();
                if fpath.extension().and_then(|e| e.to_str()) != Some("json") {
                    continue;
                }
                if let Ok(bytes) = std::fs::read(&fpath)
                    && let Ok(rec) = serde_json::from_slice::<SnapshotRecord>(&bytes)
                {
                    let size_bytes = rec.content.len() as i64;
                    tx.execute(
                        "INSERT OR IGNORE INTO snapshots
                         (script_id, id, label, revision_color, created_at, git_commit, content, size_bytes)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                        params![
                            script_id,
                            rec.id,
                            rec.label,
                            rec.revision_color,
                            rec.created_at,
                            rec.git_commit,
                            rec.content,
                            size_bytes
                        ],
                    )?;
                    migrated.push(fpath);
                }
            }
        }
    }

    Ok(migrated)
}

/* ========================= USERS & SESSIONS ========================= */

pub(crate) fn db_has_any_users(conn: &Connection) -> Result<bool> {
    let exists: Option<i64> = conn
        .query_row("SELECT 1 FROM users LIMIT 1", [], |row| row.get(0))
        .optional()?;
    Ok(exists.is_some())
}

pub(crate) fn db_load_users(conn: &Connection) -> Result<Vec<UserAccount>> {
    let mut stmt = conn.prepare_cached(
        "SELECT username, salt, password_hash, role, created_at
         FROM users
         ORDER BY username ASC",
    )?;
    let rows = stmt.query_map([], |row| {
        let role_str: String = row.get(3)?;
        Ok(UserAccount {
            username: row.get(0)?,
            salt: row.get(1)?,
            password_hash: row.get(2)?,
            role: role_from_str(&role_str),
            created_at: row.get(4)?,
        })
    })?;
    rows.collect::<rusqlite::Result<Vec<_>>>()
        .map_err(Into::into)
}

pub(crate) fn db_find_user(conn: &Connection, username: &str) -> Result<Option<UserAccount>> {
    let mut stmt = conn.prepare_cached(
        "SELECT username, salt, password_hash, role, created_at
         FROM users
         WHERE username = ?1",
    )?;
    stmt.query_row(params![username.trim()], |row| {
        let role_str: String = row.get(3)?;
        Ok(UserAccount {
            username: row.get(0)?,
            salt: row.get(1)?,
            password_hash: row.get(2)?,
            role: role_from_str(&role_str),
            created_at: row.get(4)?,
        })
    })
    .optional()
    .map_err(Into::into)
}

pub(crate) fn db_upsert_user(
    conn: &mut Connection,
    username: &str,
    password_hash: &str,
    role: UserRole,
    now_rfc3339: &str,
    revoke_existing_sessions: bool,
) -> Result<UserSummary> {
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let existing: Option<(String, String)> = tx
        .query_row(
            "SELECT username, created_at FROM users WHERE username = ?1",
            params![username],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;

    let summary = if let Some((canonical_name, created_at)) = existing {
        tx.execute(
            "UPDATE users SET salt = '', password_hash = ?1, role = ?2 WHERE username = ?3",
            params![password_hash, role_to_str(role), canonical_name],
        )?;
        if revoke_existing_sessions {
            tx.execute(
                "DELETE FROM sessions WHERE username = ?1 COLLATE NOCASE",
                params![canonical_name],
            )?;
        }
        UserSummary {
            username: canonical_name,
            role,
            created_at,
        }
    } else {
        tx.execute(
            "INSERT INTO users (username, salt, password_hash, role, created_at)
             VALUES (?1, '', ?2, ?3, ?4)",
            params![username, password_hash, role_to_str(role), now_rfc3339],
        )?;
        UserSummary {
            username: username.to_string(),
            role,
            created_at: now_rfc3339.to_string(),
        }
    };
    tx.commit()?;
    Ok(summary)
}

pub(crate) fn db_delete_user(conn: &mut Connection, username: &str) -> Result<bool> {
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let removed = tx.execute(
        "DELETE FROM users WHERE username = ?1",
        params![username.trim()],
    )?;
    if removed > 0 {
        // Revoke active sessions belonging to the deleted user atomically.
        tx.execute(
            "DELETE FROM sessions WHERE username = ?1 COLLATE NOCASE",
            params![username.trim()],
        )?;
    }
    tx.commit()?;
    Ok(removed > 0)
}

pub(crate) fn db_load_sessions(conn: &Connection) -> Result<Vec<PersistedSession>> {
    let mut stmt = conn.prepare_cached(
        "SELECT token, username, role, created_unix, expires_unix
         FROM sessions
         ORDER BY created_unix ASC",
    )?;
    let rows = stmt.query_map([], |row| {
        let role_str: String = row.get(2)?;
        let created: i64 = row.get(3)?;
        let expires: i64 = row.get(4)?;
        Ok(PersistedSession {
            token: row.get(0)?,
            username: row.get(1)?,
            role: role_from_str(&role_str),
            created_unix: created.max(0) as u64,
            expires_unix: expires.max(0) as u64,
        })
    })?;
    rows.collect::<rusqlite::Result<Vec<_>>>()
        .map_err(Into::into)
}

pub(crate) fn db_insert_session(
    conn: &mut Connection,
    sess: &PersistedSession,
    now_unix: u64,
) -> Result<()> {
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    tx.execute(
        "DELETE FROM sessions WHERE expires_unix <= ?1",
        params![now_unix as i64],
    )?;
    tx.execute(
        "INSERT INTO sessions (token, username, role, created_unix, expires_unix)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            sess.token,
            sess.username,
            role_to_str(sess.role),
            sess.created_unix as i64,
            sess.expires_unix as i64
        ],
    )?;
    tx.commit()?;
    Ok(())
}

pub(crate) fn db_resolve_session(
    conn: &Connection,
    token: &str,
    now_unix: u64,
) -> Result<Option<PersistedSession>> {
    let mut stmt = conn.prepare_cached(
        "SELECT token, username, role, created_unix, expires_unix
         FROM sessions
         WHERE token = ?1 AND expires_unix > ?2",
    )?;
    stmt.query_row(params![token.trim(), now_unix as i64], |row| {
        let role_str: String = row.get(2)?;
        let created: i64 = row.get(3)?;
        let expires: i64 = row.get(4)?;
        Ok(PersistedSession {
            token: row.get(0)?,
            username: row.get(1)?,
            role: role_from_str(&role_str),
            created_unix: created.max(0) as u64,
            expires_unix: expires.max(0) as u64,
        })
    })
    .optional()
    .map_err(Into::into)
}

pub(crate) fn db_revoke_session(conn: &mut Connection, token: &str, now_unix: u64) -> Result<bool> {
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let deleted = tx.execute(
        "DELETE FROM sessions WHERE token = ?1",
        params![token.trim()],
    )?;
    tx.execute(
        "DELETE FROM sessions WHERE expires_unix <= ?1",
        params![now_unix as i64],
    )?;
    tx.commit()?;
    Ok(deleted > 0)
}

/* ========================= SHARE LINKS ========================= */

fn map_share_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<ShareLink> {
    let expires_unix: Option<i64> = row.get(5)?;
    let passcode_hash: Option<String> = row.get(6)?;
    Ok(ShareLink {
        token: row.get(0)?,
        script_id: row.get(1)?,
        label: row.get(2)?,
        created_by: row.get(3)?,
        created_at: row.get(4)?,
        expires_unix: expires_unix.map(|v| v.max(0) as u64),
        has_passcode: passcode_hash.is_some(),
        passcode_hash,
    })
}

pub(crate) fn db_load_all_shares(conn: &Connection) -> Result<Vec<ShareLink>> {
    let mut stmt = conn.prepare_cached(
        "SELECT token, script_id, label, created_by, created_at, expires_unix, passcode_hash
         FROM share_links
         ORDER BY created_at ASC",
    )?;
    let rows = stmt.query_map([], map_share_row)?;
    rows.collect::<rusqlite::Result<Vec<_>>>()
        .map_err(Into::into)
}

pub(crate) fn db_list_shares_for_script(
    conn: &Connection,
    script_id: &str,
) -> Result<Vec<ShareLink>> {
    let mut stmt = conn.prepare_cached(
        "SELECT token, script_id, label, created_by, created_at, expires_unix, passcode_hash
         FROM share_links
         WHERE script_id = ?1
         ORDER BY created_at ASC",
    )?;
    let rows = stmt.query_map(params![script_id], |row| Ok(map_share_row(row)?.redacted()))?;
    rows.collect::<rusqlite::Result<Vec<_>>>()
        .map_err(Into::into)
}

pub(crate) fn db_insert_share(conn: &Connection, link: &ShareLink) -> Result<()> {
    conn.execute(
        "INSERT INTO share_links
         (token, script_id, label, created_by, created_at, expires_unix, passcode_hash)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            link.token,
            link.script_id,
            link.label,
            link.created_by,
            link.created_at,
            link.expires_unix.map(|v| v as i64),
            link.passcode_hash
        ],
    )?;
    Ok(())
}

pub(crate) fn db_resolve_share(conn: &Connection, token: &str) -> Result<Option<ShareLink>> {
    let mut stmt = conn.prepare_cached(
        "SELECT token, script_id, label, created_by, created_at, expires_unix, passcode_hash
         FROM share_links
         WHERE token = ?1",
    )?;
    stmt.query_row(params![token.trim()], map_share_row)
        .optional()
        .map_err(Into::into)
}

pub(crate) fn db_delete_share(conn: &Connection, token: &str) -> Result<bool> {
    let deleted = conn.execute(
        "DELETE FROM share_links WHERE token = ?1",
        params![token.trim()],
    )?;
    Ok(deleted > 0)
}

/* ========================= SCRIPT METADATA & SNAPSHOTS ========================= */

pub(crate) fn db_load_script_meta(conn: &Connection, slug: &str) -> Result<ScriptWorkspaceMeta> {
    let mut stmt = conn.prepare_cached("SELECT meta_json FROM script_meta WHERE slug = ?1")?;
    let raw: Option<String> = stmt.query_row(params![slug], |row| row.get(0)).optional()?;
    match raw {
        Some(json_str) => Ok(serde_json::from_str(&json_str).unwrap_or_default()),
        None => Ok(ScriptWorkspaceMeta::default()),
    }
}

pub(crate) fn db_save_script_meta(
    conn: &mut Connection,
    slug: &str,
    meta: &ScriptWorkspaceMeta,
) -> Result<()> {
    let meta_json = serde_json::to_string(meta)?;
    let now = Utc::now().to_rfc3339();
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    tx.execute(
        "INSERT INTO script_meta (slug, project, episode_code, meta_json, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT(slug) DO UPDATE SET
             project = excluded.project,
             episode_code = excluded.episode_code,
             meta_json = excluded.meta_json,
             updated_at = excluded.updated_at",
        params![slug, meta.project, meta.episode_code, meta_json, now],
    )?;
    let title: String = tx
        .query_row(
            "SELECT COALESCE(title, ?1) FROM script_meta WHERE slug = ?1",
            params![slug],
            |r| r.get(0),
        )
        .unwrap_or_else(|_| slug.to_string());
    upsert_fts_doc_tx(
        &tx,
        &format!("lookbook:{}", slug),
        slug,
        "lookbook",
        &meta.project,
        &title,
        &meta.lookbook_md,
    )?;
    let shelf_body: String = meta
        .shelf
        .iter()
        .map(|s| format!("{}\n{}", s.title, s.content))
        .collect::<Vec<_>>()
        .join("\n\n");
    upsert_fts_doc_tx(
        &tx,
        &format!("shelf:{}", slug),
        slug,
        "shelf",
        &meta.project,
        &title,
        &shelf_body,
    )?;
    tx.commit()?;
    Ok(())
}

#[derive(Debug, Clone)]
pub struct ScriptListIndexRow {
    pub project: String,
    pub episode_code: Option<String>,
    pub cached_title: Option<String>,
    pub cached_size_bytes: Option<u64>,
    pub cached_mtime_ns: Option<i64>,
}

#[derive(Debug, Clone, Default)]
pub struct WorkspaceScriptIndex {
    pub rows: HashMap<String, ScriptListIndexRow>,
    pub dirty_crdt_slugs: HashSet<String>,
    pub indexed_fts_scripts: HashSet<String>,
}

#[derive(Debug, Clone)]
pub struct ScriptCacheUpdate {
    pub slug: String,
    pub title: String,
    pub size_bytes: u64,
    pub mtime_ns: i64,
}

#[derive(Debug, Clone)]
pub struct FtsScriptSyncEntry {
    pub slug: String,
    pub project: String,
    pub title: String,
    pub content: String,
    pub size_bytes: u64,
    pub mtime_ns: i64,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct WorkspaceSearchHit {
    pub slug: String,
    pub kind: String,
    pub project: String,
    pub title: String,
    pub line: usize,
    pub snippet: String,
}

/// Fetch `(project, episode_code)` for all scripts in a single indexed scan without
/// deserializing full lookbook, shelf, or review thread payloads.
pub(crate) fn db_load_script_project_summaries(
    conn: &Connection,
) -> Result<HashMap<String, (String, Option<String>)>> {
    let mut stmt = conn.prepare_cached("SELECT slug, project, episode_code FROM script_meta")?;
    let rows = stmt.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            (row.get::<_, String>(1)?, row.get::<_, Option<String>>(2)?),
        ))
    })?;
    rows.collect::<rusqlite::Result<HashMap<_, _>>>()
        .map_err(Into::into)
}

/// Fetch cached script listing summaries plus any script IDs with unflushed CRDT journal state
/// in a single batched database read for `GET /api/scripts`.
pub(crate) fn db_load_workspace_script_index(conn: &Connection) -> Result<WorkspaceScriptIndex> {
    let mut stmt = conn.prepare_cached(
        "SELECT slug, project, episode_code, title, size_bytes, mtime_ns FROM script_meta",
    )?;
    let mapped = stmt.query_map([], |row| {
        let slug: String = row.get(0)?;
        let raw_size: Option<i64> = row.get(4)?;
        Ok((
            slug,
            ScriptListIndexRow {
                project: row.get(1)?,
                episode_code: row.get(2)?,
                cached_title: row.get(3)?,
                cached_size_bytes: raw_size.map(|v| v.max(0) as u64),
                cached_mtime_ns: row.get(5)?,
            },
        ))
    })?;
    let mut rows = HashMap::new();
    for item in mapped {
        let (slug, entry) = item?;
        rows.insert(slug, entry);
    }

    let mut dirty_stmt = conn.prepare_cached(
        "SELECT DISTINCT script_id FROM crdt_op_log
         UNION
         SELECT script_id FROM crdt_checkpoints WHERE unflushed != 0",
    )?;
    let dirty_rows = dirty_stmt.query_map([], |row| row.get::<_, String>(0))?;
    let mut dirty_crdt_slugs = HashSet::new();
    for item in dirty_rows {
        dirty_crdt_slugs.insert(item?);
    }

    let mut fts_stmt =
        conn.prepare_cached("SELECT doc_key FROM fts_doc_map WHERE doc_key LIKE 'script:%'")?;
    let fts_rows = fts_stmt.query_map([], |row| row.get::<_, String>(0))?;
    let mut indexed_fts_scripts = HashSet::new();
    for item in fts_rows {
        if let Some(slug) = item?.strip_prefix("script:") {
            indexed_fts_scripts.insert(slug.to_string());
        }
    }

    Ok(WorkspaceScriptIndex {
        rows,
        dirty_crdt_slugs,
        indexed_fts_scripts,
    })
}

pub(crate) fn db_upsert_script_cache_entries(
    conn: &mut Connection,
    entries: &[ScriptCacheUpdate],
) -> Result<()> {
    if entries.is_empty() {
        return Ok(());
    }
    let default_project = ScriptWorkspaceMeta::default().project;
    let now = Utc::now().to_rfc3339();
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    {
        let mut stmt = tx.prepare_cached(
            "INSERT INTO script_meta
             (slug, project, episode_code, meta_json, updated_at, title, size_bytes, mtime_ns)
             VALUES (?1, ?2, NULL, '{}', ?3, ?4, ?5, ?6)
             ON CONFLICT(slug) DO UPDATE SET
                 title = excluded.title,
                 size_bytes = excluded.size_bytes,
                 mtime_ns = excluded.mtime_ns",
        )?;
        for entry in entries {
            stmt.execute(params![
                entry.slug,
                default_project,
                now,
                entry.title,
                entry.size_bytes as i64,
                entry.mtime_ns,
            ])?;
        }
    }
    tx.commit()?;
    Ok(())
}

pub(crate) fn db_delete_script_records(conn: &mut Connection, slug: &str) -> Result<()> {
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    tx.execute(
        "DELETE FROM crdt_op_log WHERE script_id = ?1",
        params![slug],
    )?;
    tx.execute(
        "DELETE FROM crdt_checkpoints WHERE script_id = ?1",
        params![slug],
    )?;
    tx.execute(
        "DELETE FROM share_links WHERE script_id = ?1",
        params![slug],
    )?;
    tx.execute(
        "UPDATE script_meta SET title = NULL, size_bytes = NULL, mtime_ns = NULL WHERE slug = ?1",
        params![slug],
    )?;
    for kind in ["script", "lookbook", "shelf"] {
        delete_fts_doc_tx(&tx, &format!("{}:{}", kind, slug))?;
    }
    tx.commit()?;
    Ok(())
}

fn delete_fts_doc_tx(tx: &Transaction<'_>, doc_key: &str) -> Result<()> {
    let existing_rowid: Option<i64> = tx
        .query_row(
            "SELECT fts_rowid FROM fts_doc_map WHERE doc_key = ?1",
            params![doc_key],
            |r| r.get(0),
        )
        .optional()?;
    if let Some(rid) = existing_rowid {
        tx.execute("DELETE FROM workspace_fts WHERE rowid = ?1", params![rid])?;
        tx.execute(
            "DELETE FROM fts_doc_map WHERE doc_key = ?1",
            params![doc_key],
        )?;
    }
    Ok(())
}

fn upsert_fts_doc_tx(
    tx: &Transaction<'_>,
    doc_key: &str,
    slug: &str,
    kind: &str,
    project: &str,
    title: &str,
    body: &str,
) -> Result<()> {
    delete_fts_doc_tx(tx, doc_key)?;
    if body.trim().is_empty() {
        return Ok(());
    }
    tx.execute(
        "INSERT INTO workspace_fts (slug, kind, project, title, body) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![slug, kind, project, title, body],
    )?;
    let rid = tx.last_insert_rowid();
    tx.execute(
        "INSERT OR REPLACE INTO fts_doc_map (doc_key, fts_rowid) VALUES (?1, ?2)",
        params![doc_key, rid],
    )?;
    Ok(())
}

pub(crate) fn db_sync_fts_scripts(
    conn: &mut Connection,
    entries: &[FtsScriptSyncEntry],
) -> Result<()> {
    if entries.is_empty() {
        return Ok(());
    }
    let now = Utc::now().to_rfc3339();
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    for entry in entries {
        tx.execute(
            "INSERT INTO script_meta
             (slug, project, episode_code, meta_json, updated_at, title, size_bytes, mtime_ns)
             VALUES (?1, ?2, NULL, '{}', ?3, ?4, ?5, ?6)
             ON CONFLICT(slug) DO UPDATE SET
                 title = excluded.title,
                 size_bytes = excluded.size_bytes,
                 mtime_ns = excluded.mtime_ns",
            params![
                entry.slug,
                entry.project,
                now,
                entry.title,
                entry.size_bytes as i64,
                entry.mtime_ns,
            ],
        )?;
        let effective_project: String = tx
            .query_row(
                "SELECT project FROM script_meta WHERE slug = ?1",
                params![entry.slug],
                |r| r.get(0),
            )
            .unwrap_or_else(|_| entry.project.clone());
        upsert_fts_doc_tx(
            &tx,
            &format!("script:{}", entry.slug),
            &entry.slug,
            "script",
            &effective_project,
            &entry.title,
            &entry.content,
        )?;
    }
    tx.commit()?;
    Ok(())
}

fn build_fts5_match_expression(raw_query: &str) -> Option<(String, Vec<String>)> {
    let mut tokens = Vec::new();
    for tok in raw_query.split(|c: char| !c.is_alphanumeric() && c != '_') {
        let trimmed = tok.trim();
        if !trimmed.is_empty() {
            tokens.push(trimmed.to_lowercase());
            if tokens.len() >= 12 {
                break;
            }
        }
    }
    if tokens.is_empty() {
        return None;
    }
    let expr = tokens
        .iter()
        .map(|t| format!("\"{}\"*", t))
        .collect::<Vec<_>>()
        .join(" ");
    Some((expr, tokens))
}

fn locate_line_and_snippet(body: &str, tokens_lower: &[String]) -> (usize, String) {
    let mut best_line_no = 1usize;
    let mut best_line_txt = "";
    let mut best_score = 0usize;

    for (idx, line) in body.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let lower = trimmed.to_lowercase();
        let hits = tokens_lower
            .iter()
            .filter(|t| lower.contains(t.as_str()))
            .count();
        if hits > best_score {
            best_score = hits;
            best_line_no = idx + 1;
            best_line_txt = trimmed;
            if hits == tokens_lower.len() {
                break;
            }
        } else if best_line_txt.is_empty() {
            best_line_no = idx + 1;
            best_line_txt = trimmed;
        }
    }

    let snippet: String = if best_line_txt.chars().count() > 140 {
        best_line_txt.chars().take(139).collect::<String>() + "…"
    } else {
        best_line_txt.to_string()
    };
    (best_line_no, snippet)
}

pub(crate) fn db_search_workspace(
    conn: &Connection,
    raw_query: &str,
    project_filter: Option<&str>,
    limit: usize,
) -> Result<Vec<WorkspaceSearchHit>> {
    let Some((match_expr, tokens)) = build_fts5_match_expression(raw_query) else {
        return Ok(Vec::new());
    };
    let clean_proj = project_filter
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("all"));
    let capped_limit = limit.clamp(1, 100) as i64;

    let mut stmt = conn.prepare_cached(
        "SELECT slug, kind, project, title, body
         FROM workspace_fts
         WHERE workspace_fts MATCH ?1
           AND (?2 IS NULL OR project = ?2 COLLATE NOCASE)
         ORDER BY bm25(workspace_fts, 0.0, 0.0, 2.0, 5.0, 1.0)
         LIMIT ?3",
    )?;
    let rows = stmt.query_map(params![match_expr, clean_proj, capped_limit], |row| {
        let slug: String = row.get(0)?;
        let kind: String = row.get(1)?;
        let project: String = row.get(2)?;
        let title: String = row.get(3)?;
        let body: String = row.get(4)?;
        let (line, snippet) = locate_line_and_snippet(&body, &tokens);
        Ok(WorkspaceSearchHit {
            slug,
            kind,
            project,
            title,
            line,
            snippet,
        })
    })?;
    rows.collect::<rusqlite::Result<Vec<_>>>()
        .map_err(Into::into)
}

pub(crate) fn db_insert_snapshot(
    conn: &Connection,
    slug: &str,
    rec: &SnapshotRecord,
) -> Result<()> {
    conn.execute(
        "INSERT OR REPLACE INTO snapshots
         (script_id, id, label, revision_color, created_at, git_commit, content, size_bytes)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            slug,
            rec.id,
            rec.label,
            rec.revision_color,
            rec.created_at,
            rec.git_commit,
            rec.content,
            rec.content.len() as i64
        ],
    )?;
    Ok(())
}

pub(crate) fn db_list_snapshots(conn: &Connection, slug: &str) -> Result<Vec<SnapshotSummary>> {
    let mut stmt = conn.prepare_cached(
        "SELECT id, label, revision_color, created_at, git_commit, size_bytes
         FROM snapshots
         WHERE script_id = ?1
         ORDER BY id DESC",
    )?;
    let rows = stmt.query_map(params![slug], |row| {
        let size: i64 = row.get(5)?;
        Ok(SnapshotSummary {
            id: row.get(0)?,
            label: row.get(1)?,
            revision_color: row.get(2)?,
            created_at: row.get(3)?,
            git_commit: row.get(4)?,
            size_bytes: size.max(0) as usize,
        })
    })?;
    rows.collect::<rusqlite::Result<Vec<_>>>()
        .map_err(Into::into)
}

pub(crate) fn db_get_snapshot(
    conn: &Connection,
    slug: &str,
    snap_id: &str,
) -> Result<Option<SnapshotRecord>> {
    let mut stmt = conn.prepare_cached(
        "SELECT id, label, revision_color, created_at, git_commit, content
         FROM snapshots
         WHERE script_id = ?1 AND id = ?2",
    )?;
    stmt.query_row(params![slug, snap_id], |row| {
        Ok(SnapshotRecord {
            id: row.get(0)?,
            label: row.get(1)?,
            revision_color: row.get(2)?,
            created_at: row.get(3)?,
            git_commit: row.get(4)?,
            content: row.get(5)?,
        })
    })
    .optional()
    .map_err(Into::into)
}

/* ========================= WRITING SPRINTS ========================= */

pub(crate) fn db_load_sprints(conn: &Connection) -> Result<SprintTracker> {
    let (word_goal, page_goal): (i64, i64) = conn
        .query_row(
            "SELECT daily_word_goal, daily_page_goal FROM sprint_config WHERE id = 1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap_or((1000, 5));

    let mut stmt = conn.prepare_cached(
        "SELECT id, date, script_id, duration_minutes, words_delta, total_words, created_at
         FROM sprint_entries
         ORDER BY seq ASC",
    )?;
    let sessions = stmt
        .query_map([], |row| {
            let dur: i64 = row.get(3)?;
            let total: i64 = row.get(5)?;
            Ok(SprintEntry {
                id: row.get(0)?,
                date: row.get(1)?,
                script_id: row.get(2)?,
                duration_minutes: dur.max(0) as usize,
                words_delta: row.get(4)?,
                total_words: total.max(0) as usize,
                created_at: row.get(6)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;

    Ok(SprintTracker {
        daily_word_goal: word_goal.max(1) as usize,
        daily_page_goal: page_goal.max(1) as usize,
        sessions,
    })
}

pub(crate) fn db_save_sprints_full(conn: &mut Connection, tracker: &SprintTracker) -> Result<()> {
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    tx.execute(
        "INSERT INTO sprint_config (id, daily_word_goal, daily_page_goal)
         VALUES (1, ?1, ?2)
         ON CONFLICT(id) DO UPDATE SET
             daily_word_goal = excluded.daily_word_goal,
             daily_page_goal = excluded.daily_page_goal",
        params![
            tracker.daily_word_goal as i64,
            tracker.daily_page_goal as i64
        ],
    )?;
    tx.execute("DELETE FROM sprint_entries", [])?;
    for entry in &tracker.sessions {
        tx.execute(
            "INSERT INTO sprint_entries
             (id, date, script_id, duration_minutes, words_delta, total_words, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                entry.id,
                entry.date,
                entry.script_id,
                entry.duration_minutes as i64,
                entry.words_delta,
                entry.total_words as i64,
                entry.created_at
            ],
        )?;
    }
    tx.commit()?;
    Ok(())
}

/// Append a single sprint session and/or update daily goals in `O(1)` without rewriting
/// historical sprint rows.
pub(crate) fn db_record_sprint(
    conn: &mut Connection,
    daily_word_goal: Option<usize>,
    daily_page_goal: Option<usize>,
    entry: Option<&SprintEntry>,
) -> Result<SprintTracker> {
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if let Some(wg) = daily_word_goal {
        tx.execute(
            "UPDATE sprint_config SET daily_word_goal = ?1 WHERE id = 1",
            params![wg.max(50) as i64],
        )?;
    }
    if let Some(pg) = daily_page_goal {
        tx.execute(
            "UPDATE sprint_config SET daily_page_goal = ?1 WHERE id = 1",
            params![pg.max(1) as i64],
        )?;
    }
    if let Some(e) = entry {
        tx.execute(
            "INSERT OR REPLACE INTO sprint_entries
             (id, date, script_id, duration_minutes, words_delta, total_words, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                e.id,
                e.date,
                e.script_id,
                e.duration_minutes as i64,
                e.words_delta,
                e.total_words as i64,
                e.created_at
            ],
        )?;
    }
    tx.commit()?;
    db_load_sprints(conn)
}

/* ========================= APPEND-ONLY CRDT JOURNAL & CRASH RECOVERY ========================= */

struct CheckpointRow {
    revision: u64,
    disk_sha256: String,
    base_content: String,
    crdt_json: String,
    unflushed: bool,
}

fn load_checkpoint_row(conn: &Connection, script_id: &str) -> Result<Option<CheckpointRow>> {
    let mut stmt = conn.prepare_cached(
        "SELECT revision, disk_sha256, base_content, crdt_json, unflushed
         FROM crdt_checkpoints
         WHERE script_id = ?1",
    )?;
    stmt.query_row(params![script_id], |row| {
        let rev: i64 = row.get(0)?;
        let unflushed_flag: i64 = row.get(4)?;
        Ok(CheckpointRow {
            revision: rev.max(1) as u64,
            disk_sha256: row.get(1)?,
            base_content: row.get(2)?,
            crdt_json: row.get(3)?,
            unflushed: unflushed_flag != 0,
        })
    })
    .optional()
    .map_err(Into::into)
}

fn load_pending_op_batches(conn: &Connection, script_id: &str) -> Result<Vec<(u64, Vec<CrdtOp>)>> {
    let mut stmt = conn.prepare_cached(
        "SELECT revision, ops_json
         FROM crdt_op_log
         WHERE script_id = ?1
         ORDER BY seq ASC",
    )?;
    let rows = stmt.query_map(params![script_id], |row| {
        let rev: i64 = row.get(0)?;
        let raw_json: String = row.get(1)?;
        Ok((rev.max(1) as u64, raw_json))
    })?;
    let mut out = Vec::new();
    for item in rows {
        let (rev, raw_json) = item?;
        if let Ok(ops) = serde_json::from_str::<Vec<CrdtOp>>(&raw_json) {
            out.push((rev, ops));
        }
    }
    Ok(out)
}

fn write_checkpoint_and_truncate_tx(
    tx: &Transaction<'_>,
    script_id: &str,
    revision: u64,
    disk_sha256: &str,
    base_content: &str,
    crdt: &CrdtDoc,
    unflushed: bool,
) -> Result<()> {
    let crdt_json = serde_json::to_string(crdt)?;
    let now_unix = Utc::now().timestamp().max(0);
    tx.execute(
        "INSERT INTO crdt_checkpoints
         (script_id, revision, disk_sha256, base_content, crdt_json, unflushed, updated_unix)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
         ON CONFLICT(script_id) DO UPDATE SET
             revision = excluded.revision,
             disk_sha256 = excluded.disk_sha256,
             base_content = excluded.base_content,
             crdt_json = excluded.crdt_json,
             unflushed = excluded.unflushed,
             updated_unix = excluded.updated_unix",
        params![
            script_id,
            revision.max(1) as i64,
            disk_sha256,
            base_content,
            crdt_json,
            i64::from(unflushed),
            now_unix
        ],
    )?;
    tx.execute(
        "DELETE FROM crdt_op_log WHERE script_id = ?1",
        params![script_id],
    )?;
    Ok(())
}

fn checkpoint_unflushed_tx(
    tx: &Transaction<'_>,
    script_id: &str,
    revision: u64,
    current_crdt: &CrdtDoc,
    disk_fallback: Option<&str>,
) -> Result<()> {
    // Preserve the original disk_sha256 & base_content so external disk edits remain detectable
    // until the manuscript file itself is flushed to disk.
    let existing_disk: Option<(String, String)> = tx
        .query_row(
            "SELECT disk_sha256, base_content FROM crdt_checkpoints WHERE script_id = ?1",
            params![script_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    let (disk_sha, base_txt) = match existing_disk {
        Some(pair) => pair,
        None => {
            let fallback = disk_fallback
                .map(str::to_string)
                .unwrap_or_else(|| current_crdt.text());
            (sha256_hex(&fallback), fallback)
        }
    };
    write_checkpoint_and_truncate_tx(
        tx,
        script_id,
        revision,
        &disk_sha,
        &base_txt,
        current_crdt,
        true,
    )
}

/// Append a delta batch of CRDT operations to the WAL journal. When the uncompacted
/// operation count reaches `CRDT_COMPACT_OP_THRESHOLD`, automatically fold into
/// `crdt_checkpoints` inside the same ACID transaction.
pub(crate) fn db_append_crdt_ops(
    conn: &mut Connection,
    script_id: &str,
    revision: u64,
    sender: &str,
    ops: &[CrdtOp],
    current_crdt_for_compaction: &CrdtDoc,
) -> Result<bool> {
    if ops.is_empty() {
        return Ok(false);
    }
    // Fast path for large batches: fold directly into `crdt_checkpoints` without first writing
    // and immediately deleting a multi-megabyte `crdt_op_log` row.
    if ops.len() as i64 >= CRDT_COMPACT_OP_THRESHOLD {
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        checkpoint_unflushed_tx(&tx, script_id, revision, current_crdt_for_compaction, None)?;
        tx.commit()?;
        return Ok(true);
    }

    let ops_json = serde_json::to_string(ops)?;
    let now_unix = Utc::now().timestamp().max(0);
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    tx.execute(
        "INSERT INTO crdt_op_log (script_id, revision, sender, op_count, ops_json, created_unix)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            script_id,
            revision as i64,
            sender,
            ops.len() as i64,
            ops_json,
            now_unix
        ],
    )?;

    let pending_ops: i64 = tx.query_row(
        "SELECT COALESCE(SUM(op_count), 0) FROM crdt_op_log WHERE script_id = ?1",
        params![script_id],
        |row| row.get(0),
    )?;

    let compacted = if pending_ops >= CRDT_COMPACT_OP_THRESHOLD {
        checkpoint_unflushed_tx(&tx, script_id, revision, current_crdt_for_compaction, None)?;
        true
    } else {
        false
    };

    tx.commit()?;
    Ok(compacted)
}

/// Write an unflushed CRDT checkpoint directly (used for bulk `content_sync` pastes/merges)
/// without generating hundreds of thousands of per-character journal rows.
pub(crate) fn db_checkpoint_unflushed_crdt(
    conn: &mut Connection,
    script_id: &str,
    revision: u64,
    current_crdt: &CrdtDoc,
    disk_fallback: Option<&str>,
) -> Result<()> {
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    checkpoint_unflushed_tx(&tx, script_id, revision, current_crdt, disk_fallback)?;
    tx.commit()?;
    Ok(())
}

/// Checkpoint the CRDT state and truncate `crdt_op_log` after `disk_content` has been
/// persisted to the `.fountain`/`.md` file on disk.
pub(crate) fn db_checkpoint_crdt_for_disk(
    conn: &mut Connection,
    script_id: &str,
    revision: u64,
    disk_content: &str,
    crdt: &CrdtDoc,
) -> Result<()> {
    let disk_sha = sha256_hex(disk_content);
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    write_checkpoint_and_truncate_tx(
        &tx,
        script_id,
        revision,
        &disk_sha,
        disk_content,
        crdt,
        false,
    )?;
    tx.commit()?;
    Ok(())
}

/// Hydrate a collaborative room from `crdt_checkpoints` + `crdt_op_log`, reconciling
/// uncompacted crash-journaled keystrokes with any external disk edits.
pub(crate) fn db_hydrate_crdt_room(
    conn: &mut Connection,
    script_id: &str,
    disk_content: &str,
) -> Result<HydratedCrdtRoom> {
    let current_disk_sha = sha256_hex(disk_content);
    let checkpoint = load_checkpoint_row(conn, script_id)?;
    let op_batches = load_pending_op_batches(conn, script_id)?;

    match checkpoint {
        None if op_batches.is_empty() => {
            let crdt = CrdtDoc::from_initial_text(disk_content);
            let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
            write_checkpoint_and_truncate_tx(
                &tx,
                script_id,
                1,
                &current_disk_sha,
                disk_content,
                &crdt,
                false,
            )?;
            tx.commit()?;
            Ok(HydratedCrdtRoom {
                revision: 1,
                content: disk_content.to_string(),
                crdt,
                recovered_from_journal: false,
            })
        }
        None => {
            let mut crdt = CrdtDoc::from_initial_text(disk_content);
            let mut rev = 1u64;
            for (batch_rev, ops) in &op_batches {
                crdt.apply_ops(ops);
                rev = rev.max(*batch_rev);
            }
            let recovered_text = crdt.text();
            let recovered_sha = sha256_hex(&recovered_text);
            let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
            write_checkpoint_and_truncate_tx(
                &tx,
                script_id,
                rev,
                &recovered_sha,
                &recovered_text,
                &crdt,
                false,
            )?;
            tx.commit()?;
            Ok(HydratedCrdtRoom {
                revision: rev,
                content: recovered_text,
                crdt,
                recovered_from_journal: true,
            })
        }
        Some(cp) => {
            let mut crdt: CrdtDoc = serde_json::from_str(&cp.crdt_json)
                .unwrap_or_else(|_| CrdtDoc::from_initial_text(&cp.base_content));
            crdt.rebuild_index();
            let mut rev = cp.revision;
            let had_op_log = !op_batches.is_empty();

            for (batch_rev, ops) in &op_batches {
                crdt.apply_ops(ops);
                rev = rev.max(*batch_rev);
            }
            let journal_text = crdt.text();
            let journal_diverged = had_op_log || cp.unflushed || journal_text != cp.base_content;

            if cp.disk_sha256 == current_disk_sha {
                if journal_diverged {
                    let new_sha = sha256_hex(&journal_text);
                    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
                    write_checkpoint_and_truncate_tx(
                        &tx,
                        script_id,
                        rev,
                        &new_sha,
                        &journal_text,
                        &crdt,
                        false,
                    )?;
                    tx.commit()?;
                }
                Ok(HydratedCrdtRoom {
                    revision: rev,
                    content: journal_text,
                    crdt,
                    recovered_from_journal: journal_diverged,
                })
            } else if !journal_diverged {
                // External editor (e.g., Vim / VS Code / git pull) modified the file while idle.
                let fresh_crdt = CrdtDoc::from_initial_text(disk_content);
                let next_rev = rev.saturating_add(1);
                let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
                write_checkpoint_and_truncate_tx(
                    &tx,
                    script_id,
                    next_rev,
                    &current_disk_sha,
                    disk_content,
                    &fresh_crdt,
                    false,
                )?;
                tx.commit()?;
                Ok(HydratedCrdtRoom {
                    revision: next_rev,
                    content: disk_content.to_string(),
                    crdt: fresh_crdt,
                    recovered_from_journal: false,
                })
            } else {
                // Both crash-journaled CRDT edits and external disk edits occurred: 3-way merge.
                let merged = three_way_merge_lines(&cp.base_content, &journal_text, disk_content);
                let _ = crdt.local_edit_to_text("recovery", &merged);
                let next_rev = rev.saturating_add(1);
                let merged_sha = sha256_hex(&merged);
                let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
                write_checkpoint_and_truncate_tx(
                    &tx,
                    script_id,
                    next_rev,
                    &merged_sha,
                    &merged,
                    &crdt,
                    false,
                )?;
                tx.commit()?;
                Ok(HydratedCrdtRoom {
                    revision: next_rev,
                    content: merged,
                    crdt,
                    recovered_from_journal: true,
                })
            }
        }
    }
}

/// Zero-allocation B-tree check on normal HTTP `GET` reads; replays CRDT journal and
/// reconciles only when uncompacted or unflushed journal edits exist after an unclean stop.
pub(crate) fn db_recover_unflushed_manuscript(
    conn: &mut Connection,
    script_id: &str,
    disk_content: &str,
) -> Result<Option<String>> {
    let needs_recovery: i64 = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM crdt_op_log WHERE script_id = ?1 LIMIT 1)
             OR EXISTS(SELECT 1 FROM crdt_checkpoints WHERE script_id = ?1 AND unflushed != 0)",
        params![script_id],
        |row| row.get(0),
    )?;

    if needs_recovery == 0 {
        return Ok(None);
    }

    let hydrated = db_hydrate_crdt_room(conn, script_id, disk_content)?;
    if hydrated.recovered_from_journal && hydrated.content != disk_content {
        Ok(Some(hydrated.content))
    } else {
        Ok(None)
    }
}

pub(crate) fn db_pending_crdt_op_count(conn: &Connection, script_id: &str) -> Result<usize> {
    let count: i64 = conn.query_row(
        "SELECT COALESCE(SUM(op_count), 0) FROM crdt_op_log WHERE script_id = ?1",
        params![script_id],
        |row| row.get(0),
    )?;
    Ok(count.max(0) as usize)
}
