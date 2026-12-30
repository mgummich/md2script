//! One test per fixed audit finding: script loss, live sync, auth, and untrusted input.

mod common;

use axum::http::StatusCode;
use base64::Engine;
use common::{
    call, spawn_server, temp_workspace, ws_connect, ws_handshake, ws_send_text, ws_wait_for,
};
use md2script::crdt::CrdtDoc;
use md2script::server::{AppState, AuthSession, build_router};
use md2script::workspace::UserRole;
use serde_json::{Value, json};
use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

fn state_for(dir: &Path) -> AppState {
    let mut state = AppState::new(dir.to_path_buf(), PathBuf::from("no-web-overrides"));
    state.auth_token = None;
    state
}

fn write_script(dir: &Path, name: &str, content: &str) {
    std::fs::write(dir.join(name), content).unwrap();
}

async fn create_user(app: &axum::Router, auth: &str, name: &str, role: &str) -> StatusCode {
    call(
        app,
        "POST",
        "/api/auth/users",
        &[("authorization", auth)],
        Some(json!({ "username": name, "password": "correct-horse", "role": role })),
    )
    .await
    .status
}

async fn login(app: &axum::Router, name: &str) -> String {
    let res = call(
        app,
        "POST",
        "/api/auth/login",
        &[],
        Some(json!({ "username": name, "password": "correct-horse" })),
    )
    .await;
    assert_eq!(res.status, StatusCode::OK);
    res.json()["token"].as_str().unwrap().to_string()
}

async fn content_of(app: &axum::Router, id: &str) -> String {
    let res = call(app, "GET", &format!("/api/scripts/{id}"), &[], None).await;
    assert_eq!(res.status, StatusCode::OK, "GET {id}");
    res.json()["content"].as_str().unwrap().to_string()
}

/* ---------- script names ---------- */

#[tokio::test]
async fn creating_a_script_never_replaces_an_existing_one() {
    let dir = temp_workspace("create").await;
    let app = build_router(state_for(&dir));
    let mut ids = Vec::new();
    for (title, body) in [
        ("Война", "one"),
        ("羅生門", "two"),
        ("Beta", "three"),
        ("Beta", "four"),
    ] {
        let content = format!("Title: {title}\n\n{body}\n");
        let res = call(
            &app,
            "POST",
            "/api/scripts",
            &[],
            Some(json!({ "content": content, "create": true })),
        )
        .await;
        assert_eq!(res.status, StatusCode::OK);
        ids.push((res.json()["id"].as_str().unwrap().to_string(), content));
    }
    assert_eq!(
        ids.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(),
        ["война", "羅生門", "beta", "beta-2"]
    );
    for (id, content) in &ids {
        let on_disk = std::fs::read_to_string(dir.join(format!("{id}.fountain"))).unwrap();
        assert_eq!(&on_disk, content);
    }
}

#[tokio::test]
async fn every_listed_script_can_be_opened_saved_and_deleted() {
    let dir = temp_workspace("names").await;
    write_script(&dir, "My Script_v2.fountain", "INT. A - DAY\n");
    let app = build_router(state_for(&dir));
    let listed = call(&app, "GET", "/api/scripts", &[], None).await.json();
    assert_eq!(listed[0]["id"], "My Script_v2");

    assert_eq!(content_of(&app, "My%20Script_v2").await, "INT. A - DAY\n");
    let saved = call(
        &app,
        "POST",
        "/api/scripts",
        &[],
        Some(json!({ "id": "My Script_v2", "content": "INT. B - DAY\n" })),
    )
    .await;
    assert_eq!(saved.json()["id"], "My Script_v2");
    assert_eq!(
        std::fs::read_to_string(dir.join("My Script_v2.fountain")).unwrap(),
        "INT. B - DAY\n"
    );
    let deleted = call(&app, "DELETE", "/api/scripts/My%20Script_v2", &[], None).await;
    assert_eq!(deleted.status, StatusCode::OK);
    assert!(!dir.join("My Script_v2.fountain").exists());
}

#[tokio::test]
async fn script_ids_cannot_leave_the_workspace() {
    let outer = temp_workspace("escape").await;
    let dir = outer.join("scripts");
    std::fs::create_dir_all(&dir).unwrap();
    write_script(&outer, "secret.fountain", "SECRET\n");
    let app = build_router(state_for(&dir));
    for id in ["..%2Fsecret", "%2E%2E%2Fsecret", "..%5Csecret"] {
        let res = call(&app, "GET", &format!("/api/scripts/{id}"), &[], None).await;
        assert_eq!(res.status, StatusCode::NOT_FOUND, "{id}");
    }
}

/* ---------- live sync ---------- */

#[tokio::test]
async fn autosave_of_a_live_script_keeps_a_co_writers_new_text() {
    let dir = temp_workspace("autosave").await;
    write_script(&dir, "duet.fountain", "Hello\n");
    let app = build_router(state_for(&dir));
    let addr = spawn_server(app.clone()).await;
    let mut anna = ws_connect(addr, "/api/ws/duet").await.unwrap();
    let mut ben = ws_connect(addr, "/api/ws/duet").await.unwrap();
    ws_wait_for(&mut anna, "joined").await;
    let joined = ws_wait_for(&mut ben, "joined").await;

    let mut bens_doc = CrdtDoc::from_initial_text("Hello\n");
    let ops = bens_doc.local_edit_to_text("ben", "Hello!\n");
    ws_send_text(
        &mut ben,
        &json!({ "type": "crdt_ops", "sender": "ben", "epoch": joined["epoch"], "ops": ops })
            .to_string(),
    )
    .await;
    ws_wait_for(&mut anna, "crdt_ops").await;

    // Anna's browser autosaves the text it had before Ben's "!" arrived.
    let saved = call(
        &app,
        "POST",
        "/api/scripts",
        &[],
        Some(json!({ "id": "duet", "content": "Hello\n", "live": true })),
    )
    .await;
    assert_eq!(saved.json()["content"], "Hello!\n");
    assert_eq!(
        std::fs::read_to_string(dir.join("duet.fountain")).unwrap(),
        "Hello!\n"
    );
}

#[tokio::test]
async fn offline_save_merges_and_is_sent_to_connected_writers() {
    let dir = temp_workspace("offline").await;
    write_script(&dir, "duet.fountain", "one\ntwo\nthree\n");
    let app = build_router(state_for(&dir));
    let addr = spawn_server(app.clone()).await;
    let mut ben = ws_connect(addr, "/api/ws/duet").await.unwrap();
    let joined = ws_wait_for(&mut ben, "joined").await;
    let mut bens_doc: CrdtDoc = serde_json::from_value(joined["crdt_state"].clone()).unwrap();
    let ops = bens_doc.local_edit_to_text("ben", "one\ntwo\nthree by ben\n");
    ws_send_text(
        &mut ben,
        &json!({ "type": "crdt_ops", "sender": "ben", "epoch": joined["epoch"], "ops": ops })
            .to_string(),
    )
    .await;
    ws_wait_for(&mut ben, "crdt_ops").await;

    let saved = call(
        &app,
        "POST",
        "/api/scripts",
        &[],
        Some(json!({
            "id": "duet",
            "content": "one by anna\ntwo\nthree\n",
            "base_content": "one\ntwo\nthree\n",
        })),
    )
    .await;
    assert_eq!(saved.json()["content"], "one by anna\ntwo\nthree by ben\n");

    let update = ws_wait_for(&mut ben, "crdt_ops").await;
    bens_doc.apply_ops(&serde_json::from_value::<Vec<_>>(update["ops"].clone()).unwrap());
    assert_eq!(bens_doc.text(), "one by anna\ntwo\nthree by ben\n");
}

#[tokio::test]
async fn edits_in_flight_during_a_paste_land_in_the_right_place() {
    let dir = temp_workspace("epoch").await;
    write_script(&dir, "duet.fountain", "first line\nsecond line\n");
    let app = build_router(state_for(&dir));
    let addr = spawn_server(app.clone()).await;
    let mut anna = ws_connect(addr, "/api/ws/duet").await.unwrap();
    let mut ben = ws_connect(addr, "/api/ws/duet").await.unwrap();
    ws_wait_for(&mut anna, "joined").await;
    let joined = ws_wait_for(&mut ben, "joined").await;

    let pasted = format!("{}first line\nsecond line\n", "PASTED\n".repeat(10));
    ws_send_text(
        &mut anna,
        &json!({
            "type": "content_sync", "sender": "anna", "epoch": "anna-1",
            "base_content": "first line\nsecond line\n", "content": pasted,
        })
        .to_string(),
    )
    .await;
    let synced = ws_wait_for(&mut ben, "content_sync").await;

    // Ben typed before the paste reached his browser, so his edit names the old epoch.
    let mut bens_doc: CrdtDoc = serde_json::from_value(joined["crdt_state"].clone()).unwrap();
    let ops = bens_doc.local_edit_to_text("ben", "first line\nsecond line, edited\n");
    ws_send_text(
        &mut ben,
        &json!({ "type": "crdt_ops", "sender": "ben", "epoch": joined["epoch"], "ops": ops })
            .to_string(),
    )
    .await;
    let rebased = ws_wait_for(&mut ben, "crdt_ops").await;

    let want = format!("{}first line\nsecond line, edited\n", "PASTED\n".repeat(10));
    assert_eq!(content_of(&app, "duet").await, want);
    let mut current = CrdtDoc::from_initial_text(synced["content"].as_str().unwrap());
    current.apply_ops(&serde_json::from_value::<Vec<_>>(rebased["ops"].clone()).unwrap());
    assert_eq!(current.text(), want, "clients converge on the server text");
}

#[tokio::test]
async fn external_file_edits_reach_an_open_room() {
    let dir = temp_workspace("external").await;
    write_script(&dir, "duet.fountain", "one\ntwo\n");
    let app = build_router(state_for(&dir));
    let addr = spawn_server(app.clone()).await;
    let mut anna = ws_connect(addr, "/api/ws/duet").await.unwrap();
    ws_wait_for(&mut anna, "joined").await;

    write_script(&dir, "duet.fountain", "one\ntwo from vim\n");
    assert_eq!(content_of(&app, "duet").await, "one\ntwo from vim\n");
    ws_wait_for(&mut anna, "crdt_ops").await;
}

#[tokio::test]
async fn deleting_a_live_script_tells_its_writers() {
    let dir = temp_workspace("deleted").await;
    write_script(&dir, "duet.fountain", "one\n");
    let app = build_router(state_for(&dir));
    let addr = spawn_server(app.clone()).await;
    let mut anna = ws_connect(addr, "/api/ws/duet").await.unwrap();
    ws_wait_for(&mut anna, "joined").await;
    call(&app, "DELETE", "/api/scripts/duet", &[], None).await;
    ws_wait_for(&mut anna, "deleted").await;
}

#[tokio::test]
async fn concurrent_comment_edits_are_merged_and_announced_after_saving() {
    let dir = temp_workspace("meta").await;
    write_script(&dir, "duet.fountain", "one\n");
    let app = build_router(state_for(&dir));
    let addr = spawn_server(app.clone()).await;
    let mut ben = ws_connect(addr, "/api/ws/duet").await.unwrap();
    ws_wait_for(&mut ben, "joined").await;

    let base = call(&app, "GET", "/api/scripts/duet/meta", &[], None)
        .await
        .json();
    let with_comment = |id: &str| {
        let mut meta = base.clone();
        meta["review_threads"] =
            json!([{ "id": id, "line": 1, "author": id, "text": "note", "created_at": "" }]);
        meta["base"] = base.clone();
        meta
    };
    for id in ["anna", "ben"] {
        let res = call(
            &app,
            "PUT",
            "/api/scripts/duet/meta",
            &[],
            Some(with_comment(id)),
        )
        .await;
        assert_eq!(res.status, StatusCode::OK);
        ws_wait_for(&mut ben, "meta_sync").await;
    }
    let stored = call(&app, "GET", "/api/scripts/duet/meta", &[], None)
        .await
        .json();
    let mut authors: Vec<&str> = stored["review_threads"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["id"].as_str().unwrap())
        .collect();
    authors.sort_unstable();
    assert_eq!(authors, ["anna", "ben"]);
}

/* ---------- authentication ---------- */

#[tokio::test]
async fn expired_session_does_not_block_the_server() {
    let dir = temp_workspace("expired").await;
    let mut state = state_for(&dir);
    state.auth_token = Some("static-token".into());
    state.sessions.write().await.insert(
        "old".into(),
        AuthSession {
            username: "anna".into(),
            role: UserRole::Editor,
            created_unix: 1,
            expires_unix: 2,
        },
    );
    let app = build_router(state);
    let res = tokio::time::timeout(
        Duration::from_secs(2),
        call(
            &app,
            "GET",
            "/api/scripts",
            &[("authorization", "Bearer old")],
            None,
        ),
    )
    .await
    .expect("request with an expired session must finish");
    assert_eq!(res.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn unreadable_user_database_keeps_the_api_closed() {
    let dir = temp_workspace("baddb").await;
    std::fs::create_dir_all(dir.join(".workspace")).unwrap();
    std::fs::write(
        dir.join(".workspace/studio.db"),
        "not a database ".repeat(400),
    )
    .unwrap();
    let app = build_router(state_for(&dir));
    let res = call(&app, "GET", "/api/scripts", &[], None).await;
    assert_eq!(res.status, StatusCode::SERVICE_UNAVAILABLE);
}

#[tokio::test]
async fn last_admin_cannot_be_deleted_or_demoted() {
    let dir = temp_workspace("admin").await;
    let app = build_router(state_for(&dir));
    assert_eq!(create_user(&app, "", "root", "admin").await, StatusCode::OK);
    let auth = format!("Bearer {}", login(&app, "root").await);
    assert_eq!(
        create_user(&app, &auth, "ed", "editor").await,
        StatusCode::OK
    );
    let headers = [("authorization", auth.as_str())];

    let deleted = call(&app, "DELETE", "/api/auth/users/root", &headers, None).await;
    assert_eq!(deleted.status, StatusCode::CONFLICT);
    assert_eq!(
        create_user(&app, &auth, "root", "viewer").await,
        StatusCode::BAD_REQUEST
    );
    let anonymous = call(&app, "GET", "/api/scripts", &[], None).await;
    assert_eq!(anonymous.status, StatusCode::UNAUTHORIZED);

    assert_eq!(
        create_user(&app, &auth, "second", "admin").await,
        StatusCode::OK
    );
    let deleted = call(&app, "DELETE", "/api/auth/users/second", &headers, None).await;
    assert_eq!(deleted.status, StatusCode::OK);
}

#[tokio::test]
async fn login_limit_ignores_forwarded_for() {
    let dir = temp_workspace("xff").await;
    let app = build_router(state_for(&dir));
    create_user(&app, "", "root", "admin").await;
    let mut last = StatusCode::OK;
    for i in 0..9 {
        let ip = format!("203.0.113.{i}");
        last = call(
            &app,
            "POST",
            "/api/auth/login",
            &[("x-forwarded-for", &ip)],
            Some(json!({ "username": "root", "password": "wrong" })),
        )
        .await
        .status;
    }
    assert_eq!(last, StatusCode::TOO_MANY_REQUESTS);
}

#[tokio::test]
async fn access_token_guesses_are_limited_across_usernames() {
    let dir = temp_workspace("tokenguess").await;
    let mut state = state_for(&dir);
    state.auth_token = Some("static-token".into());
    let app = build_router(state);
    for i in 0..9 {
        let guess = json!({ "username": format!("u{i}"), "password": "guess" });
        call(&app, "POST", "/api/auth/login", &[], Some(guess)).await;
    }
    let right = json!({ "username": "u10", "password": "static-token" });
    let res = call(&app, "POST", "/api/auth/login", &[], Some(right)).await;
    assert_ne!(res.status, StatusCode::OK);
}

#[tokio::test]
async fn share_page_passcode_guesses_are_limited() {
    let dir = temp_workspace("share").await;
    write_script(&dir, "duet.fountain", "one\n");
    let app = build_router(state_for(&dir));
    let link = call(
        &app,
        "POST",
        "/api/scripts/duet/shares",
        &[],
        Some(json!({ "passcode": "4711" })),
    )
    .await
    .json();
    let page = format!("/share/{}", link["token"].as_str().unwrap());
    let prompt = call(&app, "GET", &page, &[], None).await;
    assert!(String::from_utf8_lossy(&prompt.body).contains("Protected Table Read"));
    for _ in 0..8 {
        call(&app, "GET", &format!("{page}?passcode=0000"), &[], None).await;
    }
    let ninth = call(&app, "GET", &format!("{page}?passcode=4711"), &[], None).await;
    assert_eq!(ninth.status, StatusCode::TOO_MANY_REQUESTS);
}

#[tokio::test]
async fn websocket_rejects_other_origins() {
    let dir = temp_workspace("origin").await;
    write_script(&dir, "duet.fountain", "one\n");
    let addr = spawn_server(build_router(state_for(&dir))).await;
    for (origin, status) in [
        ("https://evil.example".to_string(), "403"),
        ("null".to_string(), "403"),
        (format!("http://{addr}"), "101"),
    ] {
        let (_stream, head) = ws_handshake(addr, "/api/ws/duet", &format!("Origin: {origin}\r\n"))
            .await
            .unwrap();
        assert!(
            head.starts_with(&format!("HTTP/1.1 {status}")),
            "{origin}: {head}"
        );
    }
}

#[tokio::test]
async fn viewers_cannot_broadcast_forged_messages() {
    let dir = temp_workspace("viewer").await;
    write_script(&dir, "duet.fountain", "one\n");
    let app = build_router(state_for(&dir));
    create_user(&app, "", "root", "admin").await;
    let admin = login(&app, "root").await;
    create_user(&app, &format!("Bearer {admin}"), "vera", "viewer").await;
    let viewer = login(&app, "vera").await;
    let addr = spawn_server(app).await;
    let mut anna = ws_connect(addr, &format!("/api/ws/duet?token={admin}"))
        .await
        .unwrap();
    let mut vera = ws_connect(addr, &format!("/api/ws/duet?token={viewer}"))
        .await
        .unwrap();
    ws_wait_for(&mut anna, "joined").await;
    ws_wait_for(&mut vera, "joined").await;
    ws_send_text(
        &mut vera,
        r#"{"type":"joined","crdt_state":{"compact_nodes":[]}}"#,
    )
    .await;
    // A cursor move is allowed, so it marks the point by which the forgery would have arrived.
    ws_send_text(
        &mut vera,
        r#"{"type":"cursor_move","sender":"vera","username":"Vera","line":1,"col":1}"#,
    )
    .await;
    loop {
        let msg: Value = serde_json::from_str(&common::ws_recv_text(&mut anna).await).unwrap();
        assert_ne!(msg["type"], "joined", "forged message was relayed");
        if msg["type"] == "cursors" {
            break;
        }
    }
}

/* ---------- untrusted input and downloads ---------- */

#[tokio::test]
async fn download_headers_accept_any_disposition_and_unicode_names() {
    let dir = temp_workspace("headers").await;
    let app = build_router(state_for(&dir));
    let script = json!({ "content": "INT. A - DAY\n\nHi.\n", "filename": "羅生門" });
    let report = call(
        &app,
        "POST",
        "/api/reports/scenes?format=csv&disposition=a%0Ab",
        &[],
        Some(script.clone()),
    )
    .await;
    assert_eq!(report.status, StatusCode::OK);
    assert!(
        report.headers["content-disposition"]
            .to_str()
            .unwrap()
            .starts_with("attachment;")
    );
    let pdf = call(&app, "POST", "/api/export/pdf", &[], Some(script)).await;
    assert_eq!(pdf.status, StatusCode::OK);
    assert!(
        pdf.headers["content-disposition"]
            .to_str()
            .unwrap()
            .contains("filename*=UTF-8''%E7%BE%85")
    );
}

#[tokio::test]
async fn watermarked_batch_accepts_repeated_and_non_latin_names() {
    let dir = temp_workspace("batch").await;
    let app = build_router(state_for(&dir));
    let res = call(
        &app,
        "POST",
        "/api/export/watermark-batch",
        &[],
        Some(json!({
            "content": "INT. A - DAY\n\nHi.\n",
            "recipients": ["李雷", "王芳", "Sam", "Sam"],
        })),
    )
    .await;
    assert_eq!(res.status, StatusCode::OK);
    let archive = zip::ZipArchive::new(Cursor::new(res.body)).unwrap();
    assert_eq!(archive.len(), 4);
}

#[tokio::test]
async fn oversized_archive_entries_are_rejected() {
    let dir = temp_workspace("bomb").await;
    let app = build_router(state_for(&dir));
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let deflated = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    zip.start_file("text.fountain", deflated).unwrap();
    zip.write_all(&vec![b' '; 40 * 1024 * 1024]).unwrap();
    let bomb = zip.finish().unwrap().into_inner();
    let res = call(
        &app,
        "POST",
        "/api/import",
        &[],
        Some(json!({
            "filename": "bomb.textbundle",
            "data_base64": base64::engine::general_purpose::STANDARD.encode(bomb),
        })),
    )
    .await;
    assert_eq!(res.status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn uploaded_svg_is_served_without_script_rights() {
    let dir = temp_workspace("svg").await;
    let app = build_router(state_for(&dir));
    let up = call(
        &app,
        "POST",
        "/api/assets",
        &[],
        Some(json!({
            "filename": "x.svg",
            "data_base64": base64::engine::general_purpose::STANDARD.encode("<svg/>"),
        })),
    )
    .await
    .json();
    let res = call(&app, "GET", up["url"].as_str().unwrap(), &[], None).await;
    assert_eq!(res.headers["x-content-type-options"], "nosniff");
    assert!(
        res.headers["content-security-policy"]
            .to_str()
            .unwrap()
            .contains("sandbox")
    );
}

/* ---------- Git history of snapshots ---------- */

fn git(dir: &Path, args: &[&str]) -> String {
    let out = std::process::Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "git {args:?}: {err}");
    String::from_utf8(out.stdout).unwrap().trim().to_string()
}

async fn take_snapshot(app: &axum::Router, label: &str) -> Value {
    let body = json!({ "label": label, "content": "INT. LAB - DAY\n" });
    let res = call(app, "POST", "/api/scripts/pilot/snapshots", &[], Some(body)).await;
    assert_eq!(res.status, StatusCode::OK);
    res.json()
}

#[cfg(unix)]
#[tokio::test]
async fn snapshots_never_run_commands_planted_in_the_scripts_folder() {
    use std::os::unix::fs::PermissionsExt;
    let dir = temp_workspace("git-planted").await;
    let marker = dir.with_extension("marker");
    let payload = dir.join("payload.sh");
    std::fs::write(
        &payload,
        format!("#!/bin/sh\ntouch '{}'\n", marker.display()),
    )
    .unwrap();
    std::fs::set_permissions(&payload, std::fs::Permissions::from_mode(0o755)).unwrap();
    // One repository in the folder itself, and one nested in it as a submodule would be.
    for repo in [dir.clone(), dir.join("nested")] {
        std::fs::create_dir_all(&repo).unwrap();
        git(&repo, &["init", "-q"]);
        write_script(&repo, "x.fountain", "INT. X - DAY\n");
        git(&repo, &["add", "x.fountain"]);
        git(&repo, &["commit", "-qm", "old"]);
        git(
            &repo,
            &["config", "core.fsmonitor", payload.to_str().unwrap()],
        );
        std::fs::create_dir_all(repo.join(".git/hooks")).unwrap();
        std::fs::copy(&payload, repo.join(".git/hooks/pre-commit")).unwrap();
    }

    let mut state = state_for(&dir);
    state.history_dir = Some(dir.with_extension("history"));
    let app = build_router(state);
    for label in ["one", "two"] {
        assert!(take_snapshot(&app, label).await["git_commit"].is_string());
    }
    assert!(!marker.exists(), "a planted command ran");

    // Files are still added, changed and removed as before.
    std::fs::remove_file(dir.join("x.fountain")).unwrap();
    write_script(&dir, "Война.md", "new");
    take_snapshot(&app, "three").await;
    let history = dir.with_extension("history");
    let tree = git(
        &history,
        &[
            "-c",
            "core.quotePath=off",
            "ls-tree",
            "-r",
            "--name-only",
            "HEAD",
        ],
    );
    let has = |name: &str| tree.lines().any(|line| line == name);
    assert!(
        has("pilot.fountain") && has("Война.md") && !has("x.fountain"),
        "{tree}"
    );
}

#[tokio::test]
async fn existing_snapshot_history_moves_out_of_the_scripts_folder() {
    let dir = temp_workspace("git-move").await;
    let history = dir.with_extension("history");
    git(&dir, &["init", "-q", "-b", "drafts"]);
    write_script(&dir, "pilot.fountain", "INT. OLD - DAY\n");
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-qm", "loose"]);
    git(&dir, &["commit", "-qm", "packed", "--allow-empty"]);
    git(&dir, &["gc", "-q"]); // Moves objects into a pack and the branch into packed-refs.
    git(&dir, &["commit", "-qm", "newest", "--allow-empty"]);
    let old_head = git(&dir, &["rev-parse", "HEAD"]);

    let mut state = state_for(&dir);
    state.history_dir = Some(history.clone());
    let app = build_router(state);
    let first = take_snapshot(&app, "White").await;
    take_snapshot(&app, "Blue").await;

    let log = git(&history, &["log", "--format=%s"]);
    let subjects: Vec<_> = log.lines().collect();
    assert_eq!(
        subjects,
        ["[pilot] Blue", "[pilot] White", "newest", "packed", "loose"]
    );
    let short = git(&history, &["rev-parse", "--short", "HEAD~1"]);
    assert_eq!(first["git_commit"], short);
    assert_eq!(
        git(&history, &["show", "HEAD~4:pilot.fountain"]),
        "INT. OLD - DAY"
    );
    // The folder's own repository may be the writer's: it is copied, never changed.
    assert_eq!(git(&dir, &["rev-parse", "HEAD"]), old_head);
}

#[tokio::test]
async fn history_that_cannot_be_moved_is_not_silently_replaced() {
    let dir = temp_workspace("git-broken").await;
    let history = dir.with_extension("history");
    git(&dir, &["init", "-q"]);
    git(&dir, &["commit", "-qm", "old", "--allow-empty"]);
    let objects = dir.join(".git/objects");
    std::fs::rename(&objects, dir.join(".git/away")).unwrap();
    std::fs::create_dir(&objects).unwrap();

    let mut state = state_for(&dir);
    state.history_dir = Some(history.clone());
    let app = build_router(state);
    assert!(take_snapshot(&app, "a").await["git_commit"].is_null());

    // Once the old repository is readable again, nothing has been lost.
    std::fs::remove_dir_all(&objects).unwrap();
    std::fs::rename(dir.join(".git/away"), &objects).unwrap();
    assert!(take_snapshot(&app, "b").await["git_commit"].is_string());
    assert_eq!(git(&history, &["log", "--format=%s"]), "[pilot] b\nold");
}

#[tokio::test]
async fn history_inside_the_scripts_folder_is_refused() {
    let dir = temp_workspace("git-inside").await;
    // Someone with access to the folder prepared a repository that looks already set up.
    let planted = dir.join("history");
    git(&dir, &["init", "-q", "--bare", "history"]);
    std::fs::write(planted.join("md2script-ready"), "").unwrap();

    let mut state = state_for(&dir);
    state.history_dir = Some(planted);
    let app = build_router(state);
    assert!(take_snapshot(&app, "a").await["git_commit"].is_null());
    let list = call(&app, "GET", "/api/scripts/pilot/snapshots", &[], None).await;
    assert_eq!(list.json().as_array().unwrap().len(), 1, "still in SQLite");
}
