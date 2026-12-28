use crate::layout::CustomPdfPage;
use anyhow::{anyhow, Result};
use argon2::password_hash::SaltString;
use argon2::{Algorithm, Argon2, Params, PasswordHash, PasswordHasher, PasswordVerifier, Version};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;
use tokio::process::Command;
use tokio::sync::broadcast;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShelfItem {
    pub id: String,
    pub kind: String, // "snippet" | "cut" | "todo" | "note"
    pub title: String,
    pub content: String,
    #[serde(default)]
    pub done: bool,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReviewReply {
    pub author: String,
    pub text: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReviewThread {
    pub id: String,
    pub line: usize,
    pub author: String,
    pub text: String,
    #[serde(default)]
    pub resolved: bool,
    pub created_at: String,
    #[serde(default)]
    pub replies: Vec<ReviewReply>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ScriptWorkspaceMeta {
    pub project: String,
    pub episode_code: Option<String>,
    pub shelf: Vec<ShelfItem>,
    pub lookbook_md: String,
    pub character_groups: HashMap<String, String>,
    pub review_threads: Vec<ReviewThread>,
    #[serde(default)]
    pub custom_pages: Vec<CustomPdfPage>,
    #[serde(default)]
    pub custom_themes: Vec<serde_json::Value>,
}

impl Default for ScriptWorkspaceMeta {
    fn default() -> Self {
        Self {
            project: "Default Project".to_string(),
            episode_code: None,
            shelf: Vec::new(),
            lookbook_md: "# Project Lookbook & Bible\n\nAdd visual tone notes, series rules, worldbuilding, and embedded reference images here.\n".to_string(),
            character_groups: HashMap::new(),
            review_threads: Vec::new(),
            custom_pages: Vec::new(),
            custom_themes: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SnapshotRecord {
    pub id: String,
    pub label: String,
    pub revision_color: Option<String>,
    pub created_at: String,
    pub git_commit: Option<String>,
    pub content: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SnapshotSummary {
    pub id: String,
    pub label: String,
    pub revision_color: Option<String>,
    pub created_at: String,
    pub git_commit: Option<String>,
    pub size_bytes: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SprintEntry {
    pub id: String,
    pub date: String,
    pub script_id: String,
    pub duration_minutes: usize,
    pub words_delta: i64,
    pub total_words: usize,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct SprintTracker {
    pub daily_word_goal: usize,
    pub daily_page_goal: usize,
    pub sessions: Vec<SprintEntry>,
}

impl Default for SprintTracker {
    fn default() -> Self {
        Self {
            daily_word_goal: 1000,
            daily_page_goal: 5,
            sessions: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct PluginDescriptor {
    pub id: String,
    pub filename: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum UserRole {
    Admin,
    #[default]
    Editor,
    Viewer,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserAccount {
    pub username: String,
    pub salt: String,
    pub password_hash: String,
    pub role: UserRole,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserSummary {
    pub username: String,
    pub role: UserRole,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShareLink {
    pub token: String,
    pub script_id: String,
    pub label: String,
    pub created_by: String,
    pub created_at: String,
    #[serde(default)]
    pub expires_unix: Option<u64>,
    #[serde(default)]
    pub has_passcode: bool,
    #[serde(default)]
    pub passcode_hash: Option<String>,
}

impl ShareLink {
    pub fn redacted(mut self) -> Self {
        self.has_passcode = self.passcode_hash.is_some() || self.has_passcode;
        self.passcode_hash = None;
        self
    }
}

#[derive(Debug, Clone)]
pub enum ShareAccessResult {
    NotFound,
    Expired,
    PasscodeRequired,
    Granted(ShareLink),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PersistedSession {
    pub token: String,
    pub username: String,
    pub role: UserRole,
    pub created_unix: u64,
    pub expires_unix: u64,
}

fn meta_dir(scripts_dir: &Path) -> PathBuf {
    scripts_dir.join(".workspace")
}

/// Hash a password or share-link passcode using RFC 9106 Argon2id (19 MiB, t=2, p=1).
pub fn hash_secret_argon2id(secret: &str) -> Result<String> {
    let salt = SaltString::encode_b64(Uuid::new_v4().as_bytes())
        .map_err(|e| anyhow!("Salt encode error: {}", e))?;
    let params = Params::new(19_456, 2, 1, None)
        .map_err(|e| anyhow!("Argon2id params error: {}", e))?;
    let argon = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    let phc = argon
        .hash_password(secret.as_bytes(), &salt)
        .map_err(|e| anyhow!("Argon2id hash error: {}", e))?
        .to_string();
    Ok(phc)
}

pub fn verify_secret_argon2id_or_legacy(secret: &str, stored_hash: &str, legacy_salt: &str) -> bool {
    if stored_hash.starts_with("$argon2") {
        let Ok(parsed) = PasswordHash::new(stored_hash) else {
            return false;
        };
        Argon2::default()
            .verify_password(secret.as_bytes(), &parsed)
            .is_ok()
    } else {
        hash_password_sha256(secret, legacy_salt) == stored_hash
    }
}

pub fn hash_password_sha256(password: &str, salt: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(salt.as_bytes());
    hasher.update(b":");
    hasher.update(password.as_bytes());
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write;
        let _ = write!(hex, "{:02x}", b);
    }
    hex
}

pub async fn load_users(scripts_dir: &Path) -> Vec<UserAccount> {
    let path = meta_dir(scripts_dir).join("_users.json");
    if let Ok(bytes) = tokio::fs::read(path).await {
        if let Ok(users) = serde_json::from_slice(&bytes) {
            return users;
        }
    }
    Vec::new()
}

async fn save_users(scripts_dir: &Path, users: &[UserAccount]) -> Result<()> {
    let dir = meta_dir(scripts_dir);
    tokio::fs::create_dir_all(&dir).await?;
    let path = dir.join("_users.json");
    tokio::fs::write(path, serde_json::to_vec_pretty(users)?).await?;
    Ok(())
}

pub async fn list_users(scripts_dir: &Path) -> Vec<UserSummary> {
    load_users(scripts_dir)
        .await
        .into_iter()
        .map(|u| UserSummary {
            username: u.username,
            role: u.role,
            created_at: u.created_at,
        })
        .collect()
}

pub async fn create_or_update_user(
    scripts_dir: &Path,
    username: &str,
    password: &str,
    role: UserRole,
) -> Result<UserSummary> {
    let clean: String = username
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
        .collect();
    if clean.is_empty() {
        return Err(anyhow!("Username cannot be empty"));
    }
    if password.len() < 4 {
        return Err(anyhow!("Password must be at least 4 characters"));
    }

    let mut users = load_users(scripts_dir).await;
    let password_hash = hash_secret_argon2id(password)?;
    let now = Utc::now().to_rfc3339();

    if let Some(existing) = users
        .iter_mut()
        .find(|u| u.username.eq_ignore_ascii_case(&clean))
    {
        existing.salt = String::new();
        existing.password_hash = password_hash;
        existing.role = role;
        let summary = UserSummary {
            username: existing.username.clone(),
            role: existing.role,
            created_at: existing.created_at.clone(),
        };
        save_users(scripts_dir, &users).await?;
        return Ok(summary);
    }

    let acc = UserAccount {
        username: clean.clone(),
        salt: String::new(),
        password_hash,
        role,
        created_at: now.clone(),
    };
    users.push(acc);
    save_users(scripts_dir, &users).await?;
    Ok(UserSummary {
        username: clean,
        role,
        created_at: now,
    })
}

pub async fn delete_user(scripts_dir: &Path, username: &str) -> Result<bool> {
    let mut users = load_users(scripts_dir).await;
    let before = users.len();
    users.retain(|u| !u.username.eq_ignore_ascii_case(username.trim()));
    if users.len() != before {
        save_users(scripts_dir, &users).await?;
        Ok(true)
    } else {
        Ok(false)
    }
}

pub async fn verify_user_credentials(
    scripts_dir: &Path,
    username: &str,
    password: &str,
) -> Option<UserSummary> {
    let users = load_users(scripts_dir).await;
    let found = users
        .into_iter()
        .find(|u| u.username.eq_ignore_ascii_case(username.trim()))?;
    if verify_secret_argon2id_or_legacy(password, &found.password_hash, &found.salt) {
        Some(UserSummary {
            username: found.username,
            role: found.role,
            created_at: found.created_at,
        })
    } else {
        None
    }
}

pub async fn load_persisted_sessions(scripts_dir: &Path) -> Vec<PersistedSession> {
    let path = meta_dir(scripts_dir).join("_sessions.json");
    if let Ok(bytes) = tokio::fs::read(path).await {
        if let Ok(list) = serde_json::from_slice::<Vec<PersistedSession>>(&bytes) {
            return list;
        }
    }
    Vec::new()
}

async fn save_persisted_sessions(scripts_dir: &Path, sessions: &[PersistedSession]) -> Result<()> {
    let dir = meta_dir(scripts_dir);
    tokio::fs::create_dir_all(&dir).await?;
    let path = dir.join("_sessions.json");
    tokio::fs::write(path, serde_json::to_vec_pretty(sessions)?).await?;
    Ok(())
}

pub async fn create_persisted_session(
    scripts_dir: &Path,
    username: &str,
    role: UserRole,
    ttl_secs: u64,
) -> Result<PersistedSession> {
    let now = Utc::now().timestamp().max(0) as u64;
    let mut sessions = load_persisted_sessions(scripts_dir).await;
    sessions.retain(|s| s.expires_unix > now);
    let sess = PersistedSession {
        token: format!("sess_{}", Uuid::new_v4().simple()),
        username: username.to_string(),
        role,
        created_unix: now,
        expires_unix: now.saturating_add(ttl_secs.max(60)),
    };
    sessions.push(sess.clone());
    save_persisted_sessions(scripts_dir, &sessions).await?;
    Ok(sess)
}

pub async fn resolve_persisted_session(scripts_dir: &Path, token: &str) -> Option<PersistedSession> {
    let now = Utc::now().timestamp().max(0) as u64;
    let sessions = load_persisted_sessions(scripts_dir).await;
    sessions
        .into_iter()
        .find(|s| s.token == token.trim() && s.expires_unix > now)
}

pub async fn revoke_persisted_session(scripts_dir: &Path, token: &str) -> Result<bool> {
    let now = Utc::now().timestamp().max(0) as u64;
    let mut sessions = load_persisted_sessions(scripts_dir).await;
    let before = sessions.len();
    sessions.retain(|s| s.token != token.trim() && s.expires_unix > now);
    if sessions.len() != before {
        save_persisted_sessions(scripts_dir, &sessions).await?;
        Ok(true)
    } else {
        Ok(false)
    }
}

pub async fn load_share_links(scripts_dir: &Path) -> Vec<ShareLink> {
    let path = meta_dir(scripts_dir).join("_shares.json");
    if let Ok(bytes) = tokio::fs::read(path).await {
        if let Ok(shares) = serde_json::from_slice(&bytes) {
            return shares;
        }
    }
    Vec::new()
}

async fn save_share_links(scripts_dir: &Path, links: &[ShareLink]) -> Result<()> {
    let dir = meta_dir(scripts_dir);
    tokio::fs::create_dir_all(&dir).await?;
    let path = dir.join("_shares.json");
    tokio::fs::write(path, serde_json::to_vec_pretty(links)?).await?;
    Ok(())
}

pub async fn list_share_links_for_script(scripts_dir: &Path, script_id: &str) -> Vec<ShareLink> {
    load_share_links(scripts_dir)
        .await
        .into_iter()
        .filter(|s| s.script_id == script_id)
        .map(|s| s.redacted())
        .collect()
}

pub async fn create_share_link_with_options(
    scripts_dir: &Path,
    script_id: &str,
    label: &str,
    created_by: &str,
    ttl_hours: Option<u64>,
    passcode: Option<&str>,
) -> Result<ShareLink> {
    let mut links = load_share_links(scripts_dir).await;
    let token = format!(
        "{}{}",
        Uuid::new_v4().simple(),
        &Uuid::new_v4().simple().to_string()[..8]
    );
    let now_unix = Utc::now().timestamp().max(0) as u64;
    let expires_unix = ttl_hours
        .filter(|&h| h > 0)
        .map(|h| now_unix.saturating_add(h.saturating_mul(3600)));

    let clean_pass = passcode.map(|p| p.trim()).filter(|p| !p.is_empty());
    let passcode_hash = match clean_pass {
        Some(pw) => Some(hash_secret_argon2id(pw)?),
        None => None,
    };

    let link = ShareLink {
        token,
        script_id: script_id.to_string(),
        label: if label.trim().is_empty() {
            "Table Read Link".to_string()
        } else {
            label.trim().to_string()
        },
        created_by: created_by.to_string(),
        created_at: Utc::now().to_rfc3339(),
        expires_unix,
        has_passcode: passcode_hash.is_some(),
        passcode_hash,
    };
    links.push(link.clone());
    save_share_links(scripts_dir, &links).await?;
    Ok(link.redacted())
}

pub async fn create_share_link(
    scripts_dir: &Path,
    script_id: &str,
    label: &str,
    created_by: &str,
) -> Result<ShareLink> {
    create_share_link_with_options(scripts_dir, script_id, label, created_by, None, None).await
}

pub async fn resolve_share_link(scripts_dir: &Path, token: &str) -> Option<ShareLink> {
    load_share_links(scripts_dir)
        .await
        .into_iter()
        .find(|s| s.token == token.trim())
}

pub async fn verify_share_link_access(
    scripts_dir: &Path,
    token: &str,
    provided_passcode: Option<&str>,
) -> ShareAccessResult {
    let Some(link) = resolve_share_link(scripts_dir, token).await else {
        return ShareAccessResult::NotFound;
    };
    let now_unix = Utc::now().timestamp().max(0) as u64;
    if let Some(exp) = link.expires_unix {
        if now_unix >= exp {
            return ShareAccessResult::Expired;
        }
    }
    if let Some(ref phash) = link.passcode_hash {
        let Some(pw) = provided_passcode.map(|s| s.trim()).filter(|s| !s.is_empty()) else {
            return ShareAccessResult::PasscodeRequired;
        };
        if !verify_secret_argon2id_or_legacy(pw, phash, "") {
            return ShareAccessResult::PasscodeRequired;
        }
    }
    ShareAccessResult::Granted(link.redacted())
}

pub async fn delete_share_link(scripts_dir: &Path, token: &str) -> Result<bool> {
    let mut links = load_share_links(scripts_dir).await;
    let before = links.len();
    links.retain(|s| s.token != token.trim());
    if links.len() != before {
        save_share_links(scripts_dir, &links).await?;
        Ok(true)
    } else {
        Ok(false)
    }
}

/// Pure-Rust line-level 3-way merge (`diff3` shared-anchor algorithm) for concurrent real-time
/// WebSocket co-editing without dropping non-overlapping peer edits.
pub fn three_way_merge_lines(base: &str, ours: &str, theirs: &str) -> String {
    if ours == theirs || base == theirs {
        return ours.to_string();
    }
    if base == ours {
        return theirs.to_string();
    }

    let b_lines: Vec<&str> = split_preserve_lines(base);
    let o_lines: Vec<&str> = split_preserve_lines(ours);
    let t_lines: Vec<&str> = split_preserve_lines(theirs);

    let bo_map = lcs_index_map(&b_lines, &o_lines);
    let bt_map = lcs_index_map(&b_lines, &t_lines);

    // Collect shared unchanged sync anchors `(b_idx, o_idx, t_idx)` strictly increasing
    let mut anchors: Vec<(usize, usize, usize)> = Vec::new();
    let mut last_o: Option<usize> = None;
    let mut last_t: Option<usize> = None;
    for b_idx in 0..b_lines.len() {
        if let (Some(&o_idx), Some(&t_idx)) = (bo_map.get(&b_idx), bt_map.get(&b_idx)) {
            if last_o.map_or(true, |lo| o_idx > lo) && last_t.map_or(true, |lt| t_idx > lt) {
                anchors.push((b_idx, o_idx, t_idx));
                last_o = Some(o_idx);
                last_t = Some(t_idx);
            }
        }
    }

    let mut merged: Vec<&str> = Vec::with_capacity(o_lines.len().max(t_lines.len()) + 8);
    let mut b_start = 0usize;
    let mut o_start = 0usize;
    let mut t_start = 0usize;

    anchors.push((b_lines.len(), o_lines.len(), t_lines.len()));

    for (b_end, o_end, t_end) in anchors {
        let b_chunk = &b_lines[b_start..b_end];
        let o_chunk = &o_lines[o_start..o_end];
        let t_chunk = &t_lines[t_start..t_end];

        if o_chunk == b_chunk {
            merged.extend_from_slice(t_chunk);
        } else if t_chunk == b_chunk || o_chunk == t_chunk {
            merged.extend_from_slice(o_chunk);
        } else if b_chunk.is_empty() {
            // Concurrent insertions at the exact same gap: keep both cleanly
            merged.extend_from_slice(o_chunk);
            merged.extend_from_slice(t_chunk);
        } else {
            // True same-line overlap: favor latest incoming edit without breaking Fountain syntax
            merged.extend_from_slice(t_chunk);
        }

        if b_end < b_lines.len() {
            merged.push(b_lines[b_end]);
            b_start = b_end + 1;
            o_start = o_end + 1;
            t_start = t_end + 1;
        }
    }

    let mut out = merged.join("\n");
    if (ours.ends_with('\n') || theirs.ends_with('\n')) && !out.ends_with('\n') && !out.is_empty() {
        out.push('\n');
    }
    out
}

fn split_preserve_lines(s: &str) -> Vec<&str> {
    let stripped = s.strip_suffix('\n').unwrap_or(s);
    if stripped.is_empty() {
        Vec::new()
    } else {
        stripped.split('\n').collect()
    }
}

fn lcs_index_map<'a>(a: &[&'a str], b: &[&'a str]) -> HashMap<usize, usize> {
    let mut map = HashMap::new();
    let n = a.len();
    let m = b.len();
    if n == 0 || m == 0 {
        return map;
    }

    // Match common prefix & suffix in O(N) first
    let mut pre = 0usize;
    while pre < n && pre < m && a[pre] == b[pre] {
        map.insert(pre, pre);
        pre += 1;
    }
    let mut suf = 0usize;
    while pre + suf < n && pre + suf < m && a[n - 1 - suf] == b[m - 1 - suf] {
        map.insert(n - 1 - suf, m - 1 - suf);
        suf += 1;
    }

    let sa = &a[pre..n - suf];
    let sb = &b[pre..m - suf];
    let la = sa.len();
    let lb = sb.len();
    if la == 0 || lb == 0 {
        return map;
    }

    if la * lb <= 1_500_000 {
        let stride = lb + 1;
        let mut dp = vec![0u32; (la + 1) * stride];
        for i in (0..la).rev() {
            for j in (0..lb).rev() {
                dp[i * stride + j] = if sa[i] == sb[j] {
                    dp[(i + 1) * stride + j + 1] + 1
                } else {
                    dp[(i + 1) * stride + j].max(dp[i * stride + j + 1])
                };
            }
        }
        let mut i = 0usize;
        let mut j = 0usize;
        while i < la && j < lb {
            if sa[i] == sb[j] {
                map.insert(pre + i, pre + j);
                i += 1;
                j += 1;
            } else if dp[(i + 1) * stride + j] >= dp[i * stride + j + 1] {
                i += 1;
            } else {
                j += 1;
            }
        }
    } else {
        // Greedy unique-line anchor fallback for huge scripts
        let mut pos_b: HashMap<&str, Option<usize>> = HashMap::new();
        for (idx, &ln) in sb.iter().enumerate() {
            if !ln.trim().is_empty() {
                pos_b
                    .entry(ln)
                    .and_modify(|v| *v = None)
                    .or_insert(Some(idx));
            }
        }
        let mut last_j = 0usize;
        for (idx_a, &ln) in sa.iter().enumerate() {
            if let Some(Some(idx_b)) = pos_b.get(ln) {
                if *idx_b >= last_j {
                    map.insert(pre + idx_a, pre + *idx_b);
                    last_j = *idx_b + 1;
                }
            }
        }
    }
    map
}

pub async fn load_script_meta(scripts_dir: &Path, slug: &str) -> ScriptWorkspaceMeta {
    let path = meta_dir(scripts_dir).join(format!("{}.meta.json", slug));
    if let Ok(bytes) = tokio::fs::read(path).await {
        if let Ok(parsed) = serde_json::from_slice(&bytes) {
            return parsed;
        }
    }
    ScriptWorkspaceMeta::default()
}

pub async fn save_script_meta(
    scripts_dir: &Path,
    slug: &str,
    meta: &ScriptWorkspaceMeta,
) -> Result<()> {
    let dir = meta_dir(scripts_dir);
    tokio::fs::create_dir_all(&dir).await?;
    let path = dir.join(format!("{}.meta.json", slug));
    let json = serde_json::to_vec_pretty(meta)?;
    tokio::fs::write(path, json).await?;
    Ok(())
}

pub async fn load_sprints(scripts_dir: &Path) -> SprintTracker {
    let path = meta_dir(scripts_dir).join("_sprints.json");
    if let Ok(bytes) = tokio::fs::read(path).await {
        if let Ok(parsed) = serde_json::from_slice(&bytes) {
            return parsed;
        }
    }
    SprintTracker::default()
}

pub async fn save_sprints(scripts_dir: &Path, tracker: &SprintTracker) -> Result<()> {
    let dir = meta_dir(scripts_dir);
    tokio::fs::create_dir_all(&dir).await?;
    let path = dir.join("_sprints.json");
    tokio::fs::write(path, serde_json::to_vec_pretty(tracker)?).await?;
    Ok(())
}

/// Create an immutable revision snapshot AND commit to local Git history inside `scripts_dir`.
pub async fn create_snapshot(
    scripts_dir: &Path,
    slug: &str,
    label: &str,
    revision_color: Option<String>,
    content: &str,
) -> Result<SnapshotRecord> {
    let now = Utc::now();
    let stamp = now.format("%Y%m%d-%H%M%S").to_string();
    let short_uid = &Uuid::new_v4().to_string()[..6];
    let id = format!("{}-{}", stamp, short_uid);

    let git_commit = try_git_commit(scripts_dir, &format!("[{}] {}", slug, label)).await;

    let rec = SnapshotRecord {
        id: id.clone(),
        label: if label.trim().is_empty() {
            "Draft Checkpoint".to_string()
        } else {
            label.trim().to_string()
        },
        revision_color,
        created_at: now.to_rfc3339(),
        git_commit,
        content: content.to_string(),
    };

    let snap_dir = meta_dir(scripts_dir).join("snapshots").join(slug);
    tokio::fs::create_dir_all(&snap_dir).await?;
    let path = snap_dir.join(format!("{}.json", id));
    tokio::fs::write(path, serde_json::to_vec_pretty(&rec)?).await?;

    Ok(rec)
}

pub async fn list_snapshots(scripts_dir: &Path, slug: &str) -> Vec<SnapshotSummary> {
    let snap_dir = meta_dir(scripts_dir).join("snapshots").join(slug);
    let Ok(mut rd) = tokio::fs::read_dir(snap_dir).await else {
        return Vec::new();
    };
    let mut out = Vec::new();
    while let Ok(Some(entry)) = rd.next_entry().await {
        if let Ok(bytes) = tokio::fs::read(entry.path()).await {
            if let Ok(rec) = serde_json::from_slice::<SnapshotRecord>(&bytes) {
                out.push(SnapshotSummary {
                    id: rec.id,
                    label: rec.label,
                    revision_color: rec.revision_color,
                    created_at: rec.created_at,
                    git_commit: rec.git_commit,
                    size_bytes: rec.content.len(),
                });
            }
        }
    }
    out.sort_by(|a, b| b.id.cmp(&a.id));
    out
}

pub async fn get_snapshot(scripts_dir: &Path, slug: &str, snap_id: &str) -> Option<SnapshotRecord> {
    let safe_id: String = snap_id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .collect();
    let path = meta_dir(scripts_dir)
        .join("snapshots")
        .join(slug)
        .join(format!("{}.json", safe_id));
    let bytes = tokio::fs::read(path).await.ok()?;
    serde_json::from_slice(&bytes).ok()
}

async fn try_git_commit(scripts_dir: &Path, message: &str) -> Option<String> {
    if tokio::fs::metadata(scripts_dir.join(".git")).await.is_err() {
        let _ = Command::new("git")
            .arg("init")
            .current_dir(scripts_dir)
            .output()
            .await;
    }
    let _ = Command::new("git")
        .args(["add", "-A"])
        .current_dir(scripts_dir)
        .output()
        .await;
    let _ = Command::new("git")
        .args([
            "-c",
            "user.name=md2script",
            "-c",
            "user.email=studio@md2script.local",
            "commit",
            "-m",
            message,
            "--allow-empty",
        ])
        .current_dir(scripts_dir)
        .output()
        .await
        .ok()?;
    let rev = Command::new("git")
        .args(["rev-parse", "--short", "HEAD"])
        .current_dir(scripts_dir)
        .output()
        .await
        .ok()?;
    if rev.status.success() {
        let hash = String::from_utf8_lossy(&rev.stdout).trim().to_string();
        if !hash.is_empty() {
            return Some(hash);
        }
    }
    None
}

/// Seed built-in community-style JavaScript plugins in `./plugins/` on startup.
pub async fn ensure_plugins_dir(plugins_dir: &Path) -> std::io::Result<()> {
    tokio::fs::create_dir_all(plugins_dir).await?;
    let builtins = [
        ("save-the-cat-beats.js", PLUGIN_SAVE_THE_CAT),
        ("dialogue-isolator.js", PLUGIN_DIALOGUE_ISOLATOR),
        ("table-read-tts.js", PLUGIN_TABLE_READ_TTS),
    ];
    for (fname, code) in builtins {
        let target = plugins_dir.join(fname);
        if tokio::fs::metadata(&target).await.is_err() {
            tokio::fs::write(target, code).await?;
        }
    }
    Ok(())
}

pub async fn list_plugins(plugins_dir: &Path) -> Vec<PluginDescriptor> {
    let Ok(mut rd) = tokio::fs::read_dir(plugins_dir).await else {
        return Vec::new();
    };
    let mut list = Vec::new();
    while let Ok(Some(entry)) = rd.next_entry().await {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) == Some("js") {
            if let Some(fname) = path.file_name().and_then(|n| n.to_str()) {
                let id = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("plugin")
                    .to_string();
                list.push(PluginDescriptor {
                    id,
                    filename: fname.to_string(),
                });
            }
        }
    }
    list.sort_by(|a, b| a.id.cmp(&b.id));
    list
}

/// Poll `scripts_dir` for external disk edits (e.g. VS Code / Neovim) and push SSE notifications.
pub fn spawn_file_watcher(scripts_dir: PathBuf, tx: broadcast::Sender<String>) {
    tokio::spawn(async move {
        let mut seen: HashMap<PathBuf, u128> = HashMap::new();
        loop {
            tokio::time::sleep(std::time::Duration::from_millis(1400)).await;
            let Ok(mut rd) = tokio::fs::read_dir(&scripts_dir).await else {
                continue;
            };
            while let Ok(Some(entry)) = rd.next_entry().await {
                let path = entry.path();
                if !matches!(
                    path.extension().and_then(|e| e.to_str()),
                    Some("fountain" | "md")
                ) {
                    continue;
                }
                let Ok(meta) = entry.metadata().await else {
                    continue;
                };
                let mtime = meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map(|d| d.as_millis())
                    .unwrap_or(0);
                if let Some(&prev) = seen.get(&path) {
                    if mtime > prev {
                        seen.insert(path.clone(), mtime);
                        if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                            let evt = serde_json::json!({
                                "type": "disk_change",
                                "id": stem,
                                "mtime": mtime,
                            })
                            .to_string();
                            let _ = tx.send(evt);
                        }
                    }
                } else {
                    seen.insert(path, mtime);
                }
            }
        }
    });
}

const PLUGIN_SAVE_THE_CAT: &str = r#"// Built-in Plugin: Structural 15-Beat Pacing Calculator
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
"#;

const PLUGIN_DIALOGUE_ISOLATOR: &str = r#"// Built-in Plugin: Character Dialogue Voice Isolator (Beat Dialogue Editor style)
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
"#;

const PLUGIN_TABLE_READ_TTS: &str = r#"// Built-in Plugin: Browser Table Read (Speech Synthesis)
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
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn three_way_merge_preserves_concurrent_non_overlapping_edits() {
        let base = "INT. OFFICE - DAY\n\nALICE\nHello there.\n\nBOB\nGeneral Kenobi.\n";
        let peer_a = "INT. OFFICE - NIGHT\n\nALICE\nHello there.\n\nBOB\nGeneral Kenobi.\n";
        let peer_b = "INT. OFFICE - DAY\n\nALICE\nHello there.\n\nBOB\nWe need to talk.\n";

        let merged = three_way_merge_lines(base, peer_a, peer_b);
        assert!(merged.contains("INT. OFFICE - NIGHT"));
        assert!(merged.contains("We need to talk."));
        assert!(!merged.contains("General Kenobi."));
    }
}
