//! Git history of snapshots, kept in a repository outside the scripts folder.
//!
//! Git runs commands named in a repository's config and hooks. Anyone who can write to the
//! scripts folder (a network share, a sync tool) could plant them there, so Git is never pointed
//! at a `.git` inside it. Only commits are copied from such a repository, never its settings.

use anyhow::{Context, Result, bail, ensure};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use tokio::io::AsyncWriteExt;
use tokio::process::Command;

/// Written last, so that an interrupted setup is repeated.
const READY_MARKER: &str = "md2script-ready";

/// Per-user location for the history of one scripts folder, or `None` without a home directory.
pub fn default_history_dir(scripts_dir: &Path) -> Option<PathBuf> {
    let var = |name| {
        std::env::var_os(name)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
    };
    let data = var("XDG_DATA_HOME")
        .or_else(|| var("LOCALAPPDATA"))
        .or_else(|| Some(var("HOME")?.join(".local/share")))?;
    let scripts = scripts_dir
        .canonicalize()
        .or_else(|_| std::path::absolute(scripts_dir))
        .ok()?;
    let id = crate::store::sha256_hex(&scripts.to_string_lossy());
    Some(data.join("md2script/history").join(&id[..16]))
}

/// Create the history repository if needed and copy commits from an old `scripts/.git` into it.
pub async fn prepare_history(history_dir: &Path, scripts_dir: &Path) -> Result<()> {
    // Checked every time: in an unsafe folder, others could have written the marker too.
    create_private_dir(history_dir, scripts_dir)?;
    if tokio::fs::try_exists(history_dir.join(READY_MARKER)).await? {
        return Ok(());
    }
    let (old_repo, history) = (scripts_dir.join(".git"), history_dir.to_path_buf());
    let old_head = tokio::task::spawn_blocking(move || copy_commits(&old_repo, &history)).await??;

    let format = match &old_head {
        Some(hash) if hash.len() == 64 => "--object-format=sha256",
        _ => "--object-format=sha1",
    };
    git(history_dir, scripts_dir, &["init", "--quiet", format]).await?;
    if let Some(hash) = &old_head {
        let copied = ["rev-list", "--objects", "--quiet", hash];
        git(history_dir, scripts_dir, &copied)
            .await
            .context("commits in the scripts folder's .git are incomplete")?;
        git(history_dir, scripts_dir, &["update-ref", "HEAD", hash]).await?;
    }
    tokio::fs::write(history_dir.join(READY_MARKER), "").await?;
    Ok(())
}

/// Commit the current state of the scripts folder and return the short commit hash.
pub async fn commit_scripts(
    history_dir: &Path,
    scripts_dir: &Path,
    message: &str,
) -> Result<String> {
    prepare_history(history_dir, scripts_dir).await?;
    // Not `git add`: it looks for changes inside nested repositories and thereby loads their
    // config. Repositories are listed with a trailing slash and left out.
    let list = [
        "ls-files",
        "-z",
        "--cached",
        "--others",
        "--exclude-standard",
    ];
    let mut files = run_git(history_dir, scripts_dir, &list, &[]).await?;
    files = files
        .split_inclusive(|b| *b == 0)
        .filter(|path| !path.ends_with(b"/\0"))
        .collect::<Vec<_>>()
        .concat();
    let stage = ["update-index", "--add", "--remove", "-z", "--stdin"];
    run_git(history_dir, scripts_dir, &stage, &files).await?;
    let commit = ["commit", "--quiet", "--allow-empty", "-m", message];
    git(history_dir, scripts_dir, &commit).await?;
    git(history_dir, scripts_dir, &["rev-parse", "--short", "HEAD"]).await
}

async fn git(history_dir: &Path, scripts_dir: &Path, args: &[&str]) -> Result<String> {
    let out = run_git(history_dir, scripts_dir, args, &[]).await?;
    Ok(String::from_utf8_lossy(&out).trim().to_string())
}

async fn run_git(
    history_dir: &Path,
    scripts_dir: &Path,
    args: &[&str],
    input: &[u8],
) -> Result<Vec<u8>> {
    let mut child = Command::new("git")
        .arg("--git-dir")
        .arg(std::path::absolute(history_dir)?)
        .arg("--work-tree")
        .arg(std::path::absolute(scripts_dir)?)
        .args(["-c", "user.name=md2script"])
        .args(["-c", "user.email=studio@md2script.local"])
        .args(args)
        .current_dir(scripts_dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .context("cannot run git")?;
    if let Some(mut stdin) = child.stdin.take() {
        // A write error means that git stopped early; its exit status tells why.
        let _ = stdin.write_all(input).await;
    }
    let out = child.wait_with_output().await?;
    ensure!(
        out.status.success(),
        "git {}: {}",
        args[0],
        String::from_utf8_lossy(&out.stderr).trim()
    );
    Ok(out.stdout)
}

fn create_private_dir(history: &Path, scripts: &Path) -> Result<()> {
    std::fs::create_dir_all(history)
        .with_context(|| format!("cannot create {}", history.display()))?;
    if history.canonicalize()?.starts_with(scripts.canonicalize()?) {
        bail!("the history folder must be outside the scripts folder");
    }
    // Fails if another user owns the folder, whose Git config we would then be trusting.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(history, std::fs::Permissions::from_mode(0o700))
            .with_context(|| format!("{} belongs to another user", history.display()))?;
    }
    Ok(())
}

/// Copy the object files of `old` and return its current commit, if it has one.
fn copy_commits(old: &Path, history: &Path) -> Result<Option<String>> {
    if !old.symlink_metadata().is_ok_and(|m| m.is_dir()) {
        return Ok(None);
    }
    let Some(head) = current_commit(old)? else {
        return Ok(None);
    };
    for entry in std::fs::read_dir(old.join("objects"))? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        // `info` is skipped: it can point Git at object folders elsewhere.
        if !entry.file_type()?.is_dir() || !(name == "pack" || is_hex(&name, &[2])) {
            continue;
        }
        let target = history.join("objects").join(&name);
        std::fs::create_dir_all(&target)?;
        for file in std::fs::read_dir(entry.path())? {
            let file = file?;
            let to = target.join(file.file_name());
            if file.file_type()?.is_file() && !to.exists() {
                // Renamed when complete, so an interrupted copy is not taken for a whole file.
                let partial = to.with_extension("partial");
                std::fs::copy(file.path(), &partial)?;
                std::fs::rename(&partial, &to)?;
            }
        }
    }
    Ok(Some(head))
}

/// Resolve HEAD by reading files, because running Git in `old` would load its config.
fn current_commit(old: &Path) -> Result<Option<String>> {
    ensure!(
        !old.join("reftable").exists(),
        "the scripts folder's .git stores branches as reftable, which cannot be copied"
    );
    let head = std::fs::read_to_string(old.join("HEAD"))?;
    let head = head.trim();
    let Some(branch) = head.strip_prefix("ref: ") else {
        ensure!(
            is_hex(head, &[40, 64]),
            "unreadable HEAD in the scripts folder's .git"
        );
        return Ok(Some(head.to_string()));
    };
    ensure!(
        branch.starts_with("refs/heads/") && !branch.split('/').any(|part| part == ".."),
        "unexpected branch name in the scripts folder's .git"
    );
    let hash = match std::fs::read_to_string(old.join(branch)) {
        Ok(hash) => Some(hash.trim().to_string()),
        Err(_) => std::fs::read_to_string(old.join("packed-refs"))
            .unwrap_or_default()
            .lines()
            .find_map(|line| Some(line.strip_suffix(branch)?.strip_suffix(' ')?.to_string())),
    };
    if let Some(hash) = &hash {
        ensure!(
            is_hex(hash, &[40, 64]),
            "unreadable branch in the scripts folder's .git"
        );
    }
    Ok(hash)
}

fn is_hex(text: &str, lengths: &[usize]) -> bool {
    lengths.contains(&text.len()) && text.bytes().all(|b| b.is_ascii_hexdigit())
}
