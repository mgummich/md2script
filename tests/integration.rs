use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode, header};
use base64::Engine;
use md2script::fountain::parse_fountain;
use md2script::interop::{export_fdx, import_fdx};
use md2script::server::{AppState, ParseResponse, build_router, ensure_scripts_dir};
use md2script::templates::{FEATURE_FILM_TEMPLATE, builtin_templates};
use std::path::PathBuf;
use tower::ServiceExt;

#[tokio::test]
async fn full_screenwriting_suite_end_to_end() {
    let tmp_dir = std::env::temp_dir().join(format!("md2script-suite-{}", std::process::id()));
    let _ = tokio::fs::remove_dir_all(&tmp_dir).await;
    ensure_scripts_dir(&tmp_dir).await.unwrap();

    let mut state = AppState::new(tmp_dir.clone(), PathBuf::from("web"));
    state.auth_token = None;
    let app = build_router(state);

    // 1. Studio index & modular JS assets serve cleanly
    for uri in [
        "/",
        "/styles.css",
        "/app.js",
        "/corkboard.js",
        "/timeline.js",
        "/analytics.js",
        "/overview.js",
        "/modals.js",
    ] {
        let res = app
            .clone()
            .oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK, "Asset {} failed", uri);
    }

    // 2. All builtin templates parse, analyze, and export to PDF
    let mut sample_pdf_bytes = Vec::new();
    for tpl in builtin_templates() {
        let payload = serde_json::json!({
            "content": tpl.content,
            "options": {
                "paper_size": "letter",
                "script_mode": "screenplay",
                "include_title_page": true,
                "show_scene_numbers": true
            }
        });

        let parse_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/parse")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(payload.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(parse_res.status(), StatusCode::OK);
        let body = to_bytes(parse_res.into_body(), 8 * 1024 * 1024)
            .await
            .unwrap();
        let parsed: ParseResponse = serde_json::from_slice(&body).unwrap();
        assert!(parsed.laid_out.pages.len() >= 2);
        assert!(!parsed.laid_out.outline.is_empty());
        assert!(!parsed.analytics.page_balance.is_empty());

        let pdf_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/export/pdf")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(payload.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(pdf_res.status(), StatusCode::OK);
        let pdf_bytes = to_bytes(pdf_res.into_body(), 8 * 1024 * 1024)
            .await
            .unwrap()
            .to_vec();
        assert!(pdf_bytes.starts_with(b"%PDF-1.4\n"));
        if tpl.id == "feature-film" {
            sample_pdf_bytes = pdf_bytes;
        }
    }

    // 3. Highland-style PDF Melting round-trip (PDF -> Fountain via /api/import)
    let b64_pdf = base64::engine::general_purpose::STANDARD.encode(&sample_pdf_bytes);
    let melt_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/import")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    serde_json::json!({
                        "filename": "the-glass-horizon.pdf",
                        "data_base64": b64_pdf
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(melt_res.status(), StatusCode::OK);
    let melt_json: serde_json::Value = serde_json::from_slice(
        &to_bytes(melt_res.into_body(), 4 * 1024 * 1024)
            .await
            .unwrap(),
    )
    .unwrap();
    let melted_fountain = melt_json["fountain"].as_str().unwrap();
    assert!(melted_fountain.contains("THE GLASS HORIZON"));
    assert!(melted_fountain.contains("ROSS ICE SHELF"));
    assert!(melted_fountain.contains("NADIA"));
    assert!(melted_fountain.contains("TOMAS ^"));

    // 4. Final Draft (.fdx) round-trip
    let orig_doc = parse_fountain(FEATURE_FILM_TEMPLATE);
    let fdx_xml = export_fdx(&orig_doc).unwrap();
    assert!(fdx_xml.contains("<FinalDraft"));
    assert!(fdx_xml.contains("<DualDialogue>"));
    let reimported = import_fdx(&fdx_xml).unwrap();
    let re_doc = parse_fountain(&reimported);
    assert!(re_doc.elements.len() >= 10);

    // 5. Multi-format exports (HTML, RTF, TXT, TextBundle, Batch Watermarked ZIP)
    for fmt in ["fdx", "html", "rtf", "txt", "textbundle", "watermark-batch"] {
        let req_body = serde_json::json!({
            "content": FEATURE_FILM_TEMPLATE,
            "filename": "horizon",
            "recipients": ["Clara Moreau", "Director Copy"]
        });
        let r = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(format!("/api/export/{}", fmt))
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(req_body.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(r.status(), StatusCode::OK, "Export format {} failed", fmt);
        let b = to_bytes(r.into_body(), 8 * 1024 * 1024).await.unwrap();
        assert!(!b.is_empty());
    }

    // 6. Trelby 250k+ Name Database & AST-safe Character Rename
    let names_res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/names?q=Rostova&limit=10")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(names_res.status(), StatusCode::OK);
    let names_val: serde_json::Value =
        serde_json::from_slice(&to_bytes(names_res.into_body(), 1024 * 1024).await.unwrap())
            .unwrap();
    assert!(names_val["total_database_combinations"].as_u64().unwrap() > 250_000);

    let ren_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/refactor/rename-character")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    serde_json::json!({
                        "content": FEATURE_FILM_TEMPLATE,
                        "old_name": "NADIA",
                        "new_name": "ELENA"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(ren_res.status(), StatusCode::OK);
    let ren_val: serde_json::Value =
        serde_json::from_slice(&to_bytes(ren_res.into_body(), 1024 * 1024).await.unwrap()).unwrap();
    assert!(ren_val["replacements"].as_u64().unwrap() >= 5);
    assert!(ren_val["content"].as_str().unwrap().contains("\nELENA\n"));

    // 7. Trelby AD Breakdown Reports (Scene PDF, Location CSV, Character PDF, Dialogue CSV)
    for (kind, fmt) in [
        ("scene", "pdf"),
        ("location", "csv"),
        ("character", "pdf"),
        ("dialogue", "csv"),
    ] {
        let rep = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(format!("/api/reports/{}?format={}", kind, fmt))
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        serde_json::json!({ "content": FEATURE_FILM_TEMPLATE }).to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(rep.status(), StatusCode::OK);
        let bytes = to_bytes(rep.into_body(), 4 * 1024 * 1024).await.unwrap();
        if fmt == "pdf" {
            assert!(bytes.starts_with(b"%PDF-1.4\n"));
        } else {
            assert!(bytes.len() > 20);
        }
    }

    // 8. Git-Backed Snapshot + Live Compare Revision '*' Margin Stars
    let snap_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/scripts/the-glass-horizon/snapshots")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    serde_json::json!({
                        "label": "White Draft",
                        "content": FEATURE_FILM_TEMPLATE
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(snap_res.status(), StatusCode::OK);
    let snap_val: serde_json::Value =
        serde_json::from_slice(&to_bytes(snap_res.into_body(), 1024 * 1024).await.unwrap())
            .unwrap();
    let snap_id = snap_val["id"].as_str().unwrap();

    let revised_script = FEATURE_FILM_TEMPLATE.replace(
        "Then what am I listening to?",
        "Then what on earth is transmitting from four kilometers under the shelf?",
    );
    let cmp_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/parse")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    serde_json::json!({
                        "content": revised_script,
                        "script_id": "the-glass-horizon",
                        "compare_snapshot_id": snap_id,
                        "options": { "revision_color": "blue", "colored_pages": true }
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(cmp_res.status(), StatusCode::OK);
    let cmp_parsed: ParseResponse = serde_json::from_slice(
        &to_bytes(cmp_res.into_body(), 4 * 1024 * 1024)
            .await
            .unwrap(),
    )
    .unwrap();
    assert!(!cmp_parsed.laid_out.changed_lines.is_empty());
    assert!(
        cmp_parsed
            .laid_out
            .pages
            .iter()
            .any(|p| p.runs.iter().any(|r| r.role == "revision_star"))
    );

    // 9. Optional Self-Hosted Auth Token protection
    let mut authed_state = AppState::new(tmp_dir.clone(), PathBuf::from("web"));
    authed_state.auth_token = Some("secret-room-token".into());
    let authed_app = build_router(authed_state);

    let unauth = authed_app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/scripts")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(unauth.status(), StatusCode::UNAUTHORIZED);

    let ok_auth = authed_app
        .oneshot(
            Request::builder()
                .uri("/api/scripts")
                .header(header::AUTHORIZATION, "Bearer secret-room-token")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(ok_auth.status(), StatusCode::OK);

    // 10. Highland Pro parity: Offline /Lookup (definitions, synonyms, rhymes), Grammar POS,
    //     all 14 publishing modes (Times-Roman & Helvetica), and Custom Front/Back Matter PDF Pages
    let lkp_res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/lookup?q=walk")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(lkp_res.status(), StatusCode::OK);
    let lkp_val: serde_json::Value =
        serde_json::from_slice(&to_bytes(lkp_res.into_body(), 1024 * 1024).await.unwrap()).unwrap();
    assert!(!lkp_val["synonyms"].as_array().unwrap().is_empty());

    let all_modes = [
        "screenplay",
        "tv_drama",
        "multicam_sitcom",
        "stageplay",
        "stage_musical",
        "audio_drama",
        "comic",
        "graphic_novel",
        "treatment",
        "novel",
        "manuscript",
        "pitch_deck",
        "mla_paper",
        "general_markdown",
    ];
    for mode in all_modes {
        let req_payload = serde_json::json!({
            "content": FEATURE_FILM_TEMPLATE,
            "options": {
                "script_mode": mode,
                "custom_pages": [
                    { "id": "cp1", "title": "Preface", "position": "before_script", "content": "Director statement." },
                    { "id": "cp2", "title": "Credits", "position": "after_script", "content": "Production notes." }
                ]
            }
        });
        let p_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/parse")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(req_payload.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(p_res.status(), StatusCode::OK, "Mode {} parse failed", mode);
        let parsed: ParseResponse =
            serde_json::from_slice(&to_bytes(p_res.into_body(), 4 * 1024 * 1024).await.unwrap())
                .unwrap();
        assert!(parsed.grammar.is_some());
        assert!(parsed.laid_out.pages.iter().any(|p| p.is_custom_page));

        let pdf_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/export/pdf")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(req_payload.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(pdf_res.status(), StatusCode::OK, "Mode {} PDF failed", mode);
        let pdf_bytes = to_bytes(pdf_res.into_body(), 4 * 1024 * 1024)
            .await
            .unwrap();
        let pdf_text = String::from_utf8_lossy(&pdf_bytes);
        assert!(pdf_text.contains("/BaseFont /Times-Roman"));
        assert!(pdf_text.contains("/BaseFont /Helvetica"));
    }

    let _ = tokio::fs::remove_dir_all(&tmp_dir).await;
}

#[tokio::test]
async fn improvements_1_to_3_typography_wasm_crdt_argon2_end_to_end() {
    let tmp_dir = std::env::temp_dir().join(format!("md2script-imp13-{}", std::process::id()));
    let _ = tokio::fs::remove_dir_all(&tmp_dir).await;
    ensure_scripts_dir(&tmp_dir).await.unwrap();

    let mut state = AppState::new(tmp_dir.clone(), PathBuf::from("web"));
    state.auth_token = None;
    let app = build_router(state);

    // 1. Embedded WASM & CRDT client assets serve cleanly with `\0asm` magic bytes
    let wasm_res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/engine.wasm")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(wasm_res.status(), StatusCode::OK);
    let wasm_bytes = to_bytes(wasm_res.into_body(), 4 * 1024 * 1024)
        .await
        .unwrap();
    assert_eq!(&wasm_bytes[0..4], b"\0asm");

    for uri in ["/crdt_client.js", "/wasm_client.js"] {
        let r = app
            .clone()
            .oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(r.status(), StatusCode::OK);
    }

    // 2. TrueType `glyf`/`loca` binary subsetting shrinks Unicode PDFs dramatically (< 60 KB instead of > 400 KB)
    //    while preserving Times-Roman / Courier family matching & CMap PDF Melter round-trip!
    if md2script::ttf_img::TrueTypeFont::load_system_unicode_monospace().is_some() {
        let unicode_novel = "# Chapter One\n\n\"Привет, мир!\" Nadia whispered across the ice while Elena answered, \"Καλημέρα φίλε.\"\n";
        let pdf_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/export/pdf")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        serde_json::json!({
                            "content": unicode_novel,
                            "options": {
                                "script_mode": "novel",
                                "include_title_page": false
                            }
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(pdf_res.status(), StatusCode::OK);
        let pdf_bytes = to_bytes(pdf_res.into_body(), 4 * 1024 * 1024)
            .await
            .unwrap();
        assert!(
            pdf_bytes.len() < 65_000,
            "Expected subsetted Unicode PDF < 65 KB, got {} bytes",
            pdf_bytes.len()
        );
        let pdf_str = String::from_utf8_lossy(&pdf_bytes);
        assert!(pdf_str.contains("/TimesNR-Subset") || pdf_str.contains("-Subset"));
    }

    // 3. Knuth-Plass line breaking, syllabic soft hyphenation & widow/orphan page-break control
    let syls = md2script::layout::hyphenate_word("subterranean");
    assert!(syls.len() >= 2, "Expected syllabic split, got {:?}", syls);
    assert_eq!(syls.concat(), "subterranean");

    // Construct a Novel page with 40 single-line paragraphs leaving room for just 1 line at bottom of Page 1,
    // followed by a 3-line paragraph: orphan control must push the entire 3-line paragraph to Page 2!
    let mut novel_paras = Vec::new();
    for i in 1..=41 {
        novel_paras.push(format!("Short paragraph {} on page one.", i));
    }
    novel_paras.push(
        "This final multi-line paragraph arrives right at the very bottom margin of the first page and must never leave a lonely single orphan opening line stranded by itself at the bottom of page one while its remaining lines spill onto page two.".to_string(),
    );
    let orphan_test_src = novel_paras.join("\n\n");
    let orphan_doc = parse_fountain(&orphan_test_src);
    let novel_opts = md2script::layout::LayoutOptions {
        script_mode: md2script::layout::ScriptMode::Novel,
        include_title_page: false,
        ..Default::default()
    };
    let laid_novel = md2script::layout::layout_script(&orphan_doc, novel_opts);
    assert!(laid_novel.pages.len() >= 2);
    let p1_last_text: String = laid_novel.pages[0]
        .runs
        .last()
        .unwrap()
        .spans
        .iter()
        .map(|s| s.text.as_str())
        .collect();
    assert!(
        !p1_last_text.contains("This final multi-line paragraph"),
        "Orphan line should have been carried onto Page 2, got P1 last line: {}",
        p1_last_text
    );

    // 4. Character-Level RGA CRDT same-line concurrent convergence
    let mut peer1 = md2script::crdt::CrdtDoc::from_initial_text("ELENA\nHold fire.\n");
    let mut peer2 = md2script::crdt::CrdtDoc::from_initial_text("ELENA\nHold fire.\n");
    let ops1 = peer1.local_edit_to_text("writer_a", "ELENA\nHold your fire.\n");
    let ops2 = peer2.local_edit_to_text("writer_b", "ELENA\nHold fire now!\n");
    peer1.apply_ops(&ops2);
    peer2.apply_ops(&ops1);
    assert_eq!(peer1.text(), peer2.text());
    assert_eq!(peer1.text(), "ELENA\nHold your fire now!\n");

    // 5. Argon2id PHC password hashing + Persistent Expiring Sessions surviving server restart
    //    + Passcode-protected & Expiring Share Links
    let create_u = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/auth/users")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    serde_json::json!({
                        "username": "director",
                        "password": "argon2id-strong-secret",
                        "role": "admin"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(create_u.status(), StatusCode::OK);

    let stored_users = md2script::workspace::load_users(&tmp_dir).await;
    assert!(
        stored_users[0].password_hash.starts_with("$argon2id$v=19$"),
        "Expected RFC 9106 Argon2id PHC hash, got {}",
        stored_users[0].password_hash
    );

    let login_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/auth/login")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    serde_json::json!({
                        "username": "director",
                        "password": "argon2id-strong-secret",
                        "ttl_hours": 24
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(login_res.status(), StatusCode::OK);
    let login_val: serde_json::Value =
        serde_json::from_slice(&to_bytes(login_res.into_body(), 65536).await.unwrap()).unwrap();
    let sess_tok = login_val["token"].as_str().unwrap().to_string();
    assert!(login_val["expires_unix"].as_u64().unwrap() > 0);

    // Simulate full server restart with a brand-new AppState (empty in-memory session cache):
    // persisted session in `_sessions.json` must authenticate seamlessly!
    let mut restarted_state = AppState::new(tmp_dir.clone(), PathBuf::from("web"));
    restarted_state.auth_token = None;
    let restarted_app = build_router(restarted_state);

    let after_restart = restarted_app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/scripts")
                .header(header::AUTHORIZATION, format!("Bearer {}", sess_tok))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(after_restart.status(), StatusCode::OK);

    // Create a passcode-protected share link
    let prot_shr = restarted_app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/scripts/the-glass-horizon/shares")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::AUTHORIZATION, format!("Bearer {}", sess_tok))
                .body(Body::from(
                    serde_json::json!({
                        "label": "VIP Cast Read",
                        "ttl_hours": 48,
                        "passcode": "ice-shelf-42"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(prot_shr.status(), StatusCode::OK);
    let prot_val: serde_json::Value =
        serde_json::from_slice(&to_bytes(prot_shr.into_body(), 65536).await.unwrap()).unwrap();
    assert_eq!(prot_val["has_passcode"].as_bool(), Some(true));
    assert!(prot_val.get("passcode_hash").is_none() || prot_val["passcode_hash"].is_null());
    let prot_tok = prot_val["token"].as_str().unwrap();

    // Without passcode -> 401 on JSON API
    let no_pass = restarted_app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/share/{}", prot_tok))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(no_pass.status(), StatusCode::UNAUTHORIZED);

    // With correct passcode -> 200 OK
    let ok_pass = restarted_app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/share/{}?passcode=ice-shelf-42", prot_tok))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(ok_pass.status(), StatusCode::OK);

    // 6. Security Regression Checks: Path Traversal & Reflected Share XSS Blocking
    assert!(md2script::ttf_img::load_workspace_image(Some(&tmp_dir), "/etc/hosts").is_none());
    assert!(
        md2script::ttf_img::load_workspace_image(Some(&tmp_dir), "/api/assets/../../Cargo.toml")
            .is_none()
    );

    let traversal_pdf_res = restarted_app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/export/pdf")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::AUTHORIZATION, format!("Bearer {}", sess_tok))
                .body(Body::from(
                    serde_json::json!({
                        "content": "# Probe\n\n![probe](/api/assets/../../Cargo.toml)\n\n![host](/etc/hosts)\n",
                        "options": { "script_mode": "novel", "include_title_page": false }
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(traversal_pdf_res.status(), StatusCode::OK);
    let traversal_pdf = to_bytes(traversal_pdf_res.into_body(), 2 * 1024 * 1024)
        .await
        .unwrap();
    assert!(
        !String::from_utf8_lossy(&traversal_pdf).contains("/Subtype /Image"),
        "Traversal image paths must be rejected"
    );

    let xss_shr = restarted_app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/scripts/the-glass-horizon/shares")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::AUTHORIZATION, format!("Bearer {}", sess_tok))
                .body(Body::from(
                    serde_json::json!({
                        "label": "Table Read <script>alert(1)</script> \"quote\"",
                        "passcode": "safe\"onload=\"evil()"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(xss_shr.status(), StatusCode::OK);
    let xss_tok = serde_json::from_slice::<serde_json::Value>(
        &to_bytes(xss_shr.into_body(), 65536).await.unwrap(),
    )
    .unwrap()["token"]
        .as_str()
        .unwrap()
        .to_string();

    let xss_html_res = restarted_app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!(
                    "/share/{}?passcode=safe%22onload%3D%22evil()",
                    xss_tok
                ))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(xss_html_res.status(), StatusCode::OK);
    let xss_html = String::from_utf8_lossy(
        &to_bytes(xss_html_res.into_body(), 2 * 1024 * 1024)
            .await
            .unwrap(),
    )
    .into_owned();
    assert!(!xss_html.contains("<script>alert(1)</script>"));
    assert!(!xss_html.contains("\"onload=\"evil()"));
    assert!(xss_html.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));

    let _ = tokio::fs::remove_dir_all(&tmp_dir).await;
}

fn make_tiny_rgba_png(width: u32, height: u32, rgba: [u8; 4]) -> Vec<u8> {
    use flate2::Compression;
    use flate2::write::ZlibEncoder;
    use std::io::Write;

    fn crc32(bytes: &[u8]) -> u32 {
        let mut crc = 0xffff_ffffu32;
        for &b in bytes {
            crc ^= b as u32;
            for _ in 0..8 {
                crc = if (crc & 1) != 0 {
                    (crc >> 1) ^ 0xedb8_8320
                } else {
                    crc >> 1
                };
            }
        }
        !crc
    }

    fn write_chunk(out: &mut Vec<u8>, tag: &[u8; 4], data: &[u8]) {
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        let start = out.len();
        out.extend_from_slice(tag);
        out.extend_from_slice(data);
        let c = crc32(&out[start..]);
        out.extend_from_slice(&c.to_be_bytes());
    }

    let mut png = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]); // 8-bit RGBA
    write_chunk(&mut png, b"IHDR", &ihdr);

    let mut raw = Vec::new();
    for _y in 0..height {
        raw.push(0); // filter: None
        for _x in 0..width {
            raw.extend_from_slice(&rgba);
        }
    }
    let mut enc = ZlibEncoder::new(Vec::new(), Compression::default());
    enc.write_all(&raw).unwrap();
    let idat = enc.finish().unwrap();
    write_chunk(&mut png, b"IDAT", &idat);
    write_chunk(&mut png, b"IEND", &[]);
    png
}

#[tokio::test]
async fn deep_engineering_upgrades_end_to_end() {
    let tmp_dir = std::env::temp_dir().join(format!("md2script-deep-{}", std::process::id()));
    let _ = tokio::fs::remove_dir_all(&tmp_dir).await;
    ensure_scripts_dir(&tmp_dir).await.unwrap();

    let mut state = AppState::new(tmp_dir.clone(), PathBuf::from("web"));
    state.auth_token = None;
    let app = build_router(state);

    // 1. TrueType /Type0 Identity-H Unicode PDF + /ToUnicode CMap PDF Melter Round-Trip
    let unicode_script =
        "INT. MOSCOW STATION - NIGHT\n\nNADIA\nПривет, мир!\n\nELENA\nΚαλημέρα φίλε.\n";
    let uni_pdf_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/export/pdf")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    serde_json::json!({
                        "content": unicode_script,
                        "options": { "include_title_page": false }
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(uni_pdf_res.status(), StatusCode::OK);
    let uni_pdf_bytes = to_bytes(uni_pdf_res.into_body(), 16 * 1024 * 1024)
        .await
        .unwrap();
    let uni_pdf_lossy = String::from_utf8_lossy(&uni_pdf_bytes);
    if md2script::ttf_img::TrueTypeFont::load_system_unicode_monospace().is_some() {
        assert!(uni_pdf_lossy.contains("/Subtype /Type0"));
        assert!(uni_pdf_lossy.contains("/Identity-H"));
        assert!(uni_pdf_lossy.contains("/ToUnicode"));

        // Melt the Unicode PDF back into Fountain via /ToUnicode CMap decoder!
        let melt_uni_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/import")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        serde_json::json!({
                            "filename": "unicode-scene.pdf",
                            "data_base64": base64::engine::general_purpose::STANDARD.encode(&uni_pdf_bytes)
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(melt_uni_res.status(), StatusCode::OK);
        let melted_val: serde_json::Value = serde_json::from_slice(
            &to_bytes(melt_uni_res.into_body(), 4 * 1024 * 1024)
                .await
                .unwrap(),
        )
        .unwrap();
        let melted_txt = melted_val["fountain"].as_str().unwrap();
        assert!(
            melted_txt.contains("Привет, мир!"),
            "Melted Unicode missing Cyrillic: {}",
            melted_txt
        );
        assert!(
            melted_txt.contains("Καλημέρα"),
            "Melted Unicode missing Greek: {}",
            melted_txt
        );
    }

    // 2. Embedded PNG /XObject Image + Full Book Justification ('Tw') in Prose / Custom PDF Pages
    let png_bytes = make_tiny_rgba_png(16, 12, [229, 169, 60, 255]);
    let up_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/assets")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    serde_json::json!({
                        "filename": "moodboard.png",
                        "data_base64": base64::engine::general_purpose::STANDARD.encode(&png_bytes)
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(up_res.status(), StatusCode::OK);
    let up_json: serde_json::Value =
        serde_json::from_slice(&to_bytes(up_res.into_body(), 1024 * 1024).await.unwrap()).unwrap();
    let asset_url = up_json["url"].as_str().unwrap();

    let novel_content = format!(
        "# Chapter One\n\n![Concept Frame]({})\n\nThe ancient observatory stood atop the frozen ridge where fierce Antarctic winds swept across miles of crystalline blue ice beneath a starless winter sky, forcing the exhausted crew to brace every steel cable before midnight arrived.\n",
        asset_url
    );
    let novel_pdf_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/export/pdf")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    serde_json::json!({
                        "content": novel_content,
                        "options": {
                            "script_mode": "novel",
                            "include_title_page": false,
                            "justify_prose": true
                        }
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(novel_pdf_res.status(), StatusCode::OK);
    let novel_pdf = to_bytes(novel_pdf_res.into_body(), 4 * 1024 * 1024)
        .await
        .unwrap();
    let novel_pdf_str = String::from_utf8_lossy(&novel_pdf);
    assert!(novel_pdf_str.contains("/Subtype /Image"));
    assert!(novel_pdf_str.contains("/SMask"));

    // 3. EPUB 3 (.epub) & Word (.docx) Export + .docx Import Round-Trip
    let epub_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/export/epub")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    serde_json::json!({ "content": FEATURE_FILM_TEMPLATE }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(epub_res.status(), StatusCode::OK);
    let epub_bytes = to_bytes(epub_res.into_body(), 4 * 1024 * 1024)
        .await
        .unwrap();
    assert_eq!(&epub_bytes[0..2], b"PK");
    assert!(String::from_utf8_lossy(&epub_bytes).contains("application/epub+zip"));

    let docx_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/export/docx")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    serde_json::json!({ "content": FEATURE_FILM_TEMPLATE }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(docx_res.status(), StatusCode::OK);
    let docx_bytes = to_bytes(docx_res.into_body(), 4 * 1024 * 1024)
        .await
        .unwrap();
    assert_eq!(&docx_bytes[0..2], b"PK");

    let docx_imp_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/import")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    serde_json::json!({
                        "filename": "horizon.docx",
                        "data_base64": base64::engine::general_purpose::STANDARD.encode(&docx_bytes)
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(docx_imp_res.status(), StatusCode::OK);
    let docx_imp_val: serde_json::Value = serde_json::from_slice(
        &to_bytes(docx_imp_res.into_body(), 4 * 1024 * 1024)
            .await
            .unwrap(),
    )
    .unwrap();
    let reimported_docx = docx_imp_val["fountain"].as_str().unwrap();
    assert!(reimported_docx.contains("ROSS ICE SHELF"));
    assert!(reimported_docx.contains("NADIA"));

    // 4. True Per-Page Production A-Page Locking (1 -> 1A -> 2 anchored!)
    let mut base_lines = vec!["INT. FIRST LOCKED SCENE - DAY".to_string()];
    for i in 1..=26 {
        base_lines.push(format!("Baseline action beat number {} on page one.", i));
    }
    base_lines.push("EXT. SECOND PAGE ANCHOR SCENE - NIGHT".to_string());
    for i in 1..=12 {
        base_lines.push(format!("Page two locked action beat {}.", i));
    }
    let baseline_script = base_lines.join("\n\n");

    let mut inserted_lines = vec!["INT. FIRST LOCKED SCENE - DAY".to_string()];
    for i in 1..=26 {
        inserted_lines.push(format!("Baseline action beat number {} on page one.", i));
    }
    for i in 1..=22 {
        inserted_lines.push(format!(
            "NEW BLUE REVISION INSERTION LINE {} SPILLING TO 1A.",
            i
        ));
    }
    inserted_lines.push("EXT. SECOND PAGE ANCHOR SCENE - NIGHT".to_string());
    for i in 1..=12 {
        inserted_lines.push(format!("Page two locked action beat {}.", i));
    }
    let expanded_script = inserted_lines.join("\n\n");

    let lock_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/parse")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    serde_json::json!({
                        "content": expanded_script,
                        "compare_against": baseline_script,
                        "options": {
                            "include_title_page": false,
                            "lock_pages": true
                        }
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(lock_res.status(), StatusCode::OK);
    let lock_parsed: ParseResponse = serde_json::from_slice(
        &to_bytes(lock_res.into_body(), 4 * 1024 * 1024)
            .await
            .unwrap(),
    )
    .unwrap();
    let disp_nums: Vec<&str> = lock_parsed
        .laid_out
        .pages
        .iter()
        .map(|p| p.display_number.as_str())
        .collect();
    assert!(
        disp_nums.contains(&"1A"),
        "Expected A-page overflow 1A, got {:?}",
        disp_nums
    );
    assert!(
        disp_nums.contains(&"2"),
        "Expected locked page 2 after 1A, got {:?}",
        disp_nums
    );
    let page_two = lock_parsed
        .laid_out
        .pages
        .iter()
        .find(|p| p.display_number == "2")
        .unwrap();
    let p2_text: String = page_two
        .runs
        .iter()
        .flat_map(|r| r.spans.iter().map(|s| s.text.as_str()))
        .collect::<Vec<_>>()
        .join(" ");
    assert!(
        p2_text.contains("EXT. SECOND PAGE ANCHOR SCENE - NIGHT"),
        "Locked page 2 should start at its baseline anchor scene, got: {}",
        p2_text
    );

    // 5. Context-Sensitive POS Tagger & 3-Way Merge Verification
    let pos = md2script::lookup::tag_tokens_in_context("Watch the broken watch.");
    assert!(pos.contains(&("Watch".to_string(), "verb")));
    assert!(pos.contains(&("broken".to_string(), "adjective")));
    assert!(pos.contains(&("watch".to_string(), "noun")));

    let merged = md2script::workspace::three_way_merge_lines(
        "A\nB\nC\n",
        "A_EDIT\nB\nC\n",
        "A\nB\nC_EDIT\n",
    );
    assert_eq!(merged, "A_EDIT\nB\nC_EDIT\n");

    // 6. Multi-User Accounts (Admin / Viewer RBAC) + Public Read-Only /share/{token} Links
    let create_admin = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/auth/users")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    serde_json::json!({
                        "username": "showrunner",
                        "password": "correct-horse-battery",
                        "role": "admin"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(create_admin.status(), StatusCode::OK);

    // Now that a user exists, unauthenticated API access must return 401
    let blocked = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/scripts")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(blocked.status(), StatusCode::UNAUTHORIZED);

    // Login as admin
    let login_admin = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/auth/login")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    serde_json::json!({
                        "username": "showrunner",
                        "password": "correct-horse-battery"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(login_admin.status(), StatusCode::OK);
    let admin_tok = serde_json::from_slice::<serde_json::Value>(
        &to_bytes(login_admin.into_body(), 65536).await.unwrap(),
    )
    .unwrap()["token"]
        .as_str()
        .unwrap()
        .to_string();

    // Create viewer account
    let create_viewer = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/auth/users")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::AUTHORIZATION, format!("Bearer {}", admin_tok))
                .body(Body::from(
                    serde_json::json!({
                        "username": "tablereader",
                        "password": "reader-pass",
                        "role": "viewer"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(create_viewer.status(), StatusCode::OK);

    let login_viewer = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/auth/login")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    serde_json::json!({
                        "username": "tablereader",
                        "password": "reader-pass"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let viewer_tok = serde_json::from_slice::<serde_json::Value>(
        &to_bytes(login_viewer.into_body(), 65536).await.unwrap(),
    )
    .unwrap()["token"]
        .as_str()
        .unwrap()
        .to_string();

    // Viewer can read scripts (200) but cannot overwrite scripts (403)
    let viewer_read = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/scripts")
                .header(header::AUTHORIZATION, format!("Bearer {}", viewer_tok))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(viewer_read.status(), StatusCode::OK);

    let viewer_write = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/scripts")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::AUTHORIZATION, format!("Bearer {}", viewer_tok))
                .body(Body::from(
                    serde_json::json!({ "id": "hack", "content": "NOPE" }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(viewer_write.status(), StatusCode::FORBIDDEN);

    // Admin creates a public read-only share link for 'the-glass-horizon'
    let create_shr = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/scripts/the-glass-horizon/shares")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::AUTHORIZATION, format!("Bearer {}", admin_tok))
                .body(Body::from(
                    serde_json::json!({ "label": "Cast Table Read" }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(create_shr.status(), StatusCode::OK);
    let share_tok = serde_json::from_slice::<serde_json::Value>(
        &to_bytes(create_shr.into_body(), 65536).await.unwrap(),
    )
    .unwrap()["token"]
        .as_str()
        .unwrap()
        .to_string();

    // Anonymous table-read guest accesses /share/{token} HTML and /api/share/{token}/pdf without credentials!
    let public_html = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/share/{}", share_tok))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(public_html.status(), StatusCode::OK);

    let public_pdf = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/share/{}/pdf", share_tok))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(public_pdf.status(), StatusCode::OK);
    let shared_pdf_bytes = to_bytes(public_pdf.into_body(), 4 * 1024 * 1024)
        .await
        .unwrap();
    assert!(shared_pdf_bytes.starts_with(b"%PDF-1.4\n"));

    let _ = tokio::fs::remove_dir_all(&tmp_dir).await;
}

#[tokio::test]
async fn wal_sqlite_migration_concurrency_and_crdt_crash_recovery_end_to_end() {
    let tmp_dir =
        std::env::temp_dir().join(format!("md2script_sqlite_wal_test_{}", std::process::id()));
    let _ = tokio::fs::remove_dir_all(&tmp_dir).await;
    let legacy_ws = tmp_dir.join(".workspace");
    tokio::fs::create_dir_all(&legacy_ws).await.unwrap();

    // 1. Seed legacy JSON stores to verify zero-downtime migration into WAL-mode SQLite
    let legacy_salt = "legacy-salt-99";
    let legacy_hash = md2script::workspace::hash_password_sha256("vintage-pass", legacy_salt);
    tokio::fs::write(
        legacy_ws.join("_users.json"),
        serde_json::json!([{
            "username": "veteran",
            "salt": legacy_salt,
            "password_hash": legacy_hash,
            "role": "admin",
            "created_at": "2026-01-01T00:00:00Z"
        }])
        .to_string(),
    )
    .await
    .unwrap();

    tokio::fs::write(
        legacy_ws.join("_sprints.json"),
        serde_json::json!({
            "daily_word_goal": 1500,
            "daily_page_goal": 6,
            "sessions": [{
                "id": "sp-legacy-1",
                "date": "2026-12-28",
                "script_id": "pilot",
                "duration_minutes": 25,
                "words_delta": 620,
                "total_words": 2400,
                "created_at": "2026-12-28T10:00:00Z"
            }]
        })
        .to_string(),
    )
    .await
    .unwrap();

    tokio::fs::write(
        legacy_ws.join("pilot.meta.json"),
        serde_json::json!({
            "project": "chronos-series",
            "episode_code": "S01E01",
            "lookbook_md": "# Chronos Bible\n"
        })
        .to_string(),
    )
    .await
    .unwrap();

    // First database access triggers WAL initialization + atomic legacy JSON migration
    let migrated_sprints = md2script::workspace::load_sprints(&tmp_dir).await;
    assert_eq!(migrated_sprints.daily_word_goal, 1500);
    assert_eq!(migrated_sprints.sessions.len(), 1);
    assert!(!legacy_ws.join("_users.json").exists());
    assert!(legacy_ws.join("_users.json.migrated").exists());
    assert!(legacy_ws.join("pilot.meta.json.migrated").exists());

    let migrated_meta = md2script::workspace::load_script_meta(&tmp_dir, "pilot").await;
    assert_eq!(migrated_meta.project, "chronos-series");
    assert_eq!(migrated_meta.episode_code.as_deref(), Some("S01E01"));

    // Verify SQLite journal_mode is persistently WAL
    let journal_mode = md2script::store::with_db(&tmp_dir, |conn| {
        let mode: String = conn.query_row("PRAGMA journal_mode;", [], |r| r.get(0))?;
        Ok(mode)
    })
    .await
    .unwrap();
    assert_eq!(journal_mode.to_ascii_lowercase(), "wal");

    // Verify legacy SHA-256 credentials authenticate AND transparently upgrade to Argon2id
    let verified =
        md2script::workspace::verify_user_credentials(&tmp_dir, "veteran", "vintage-pass")
            .await
            .expect("legacy user should verify");
    assert_eq!(verified.role, md2script::workspace::UserRole::Admin);
    let upgraded_users = md2script::workspace::load_users(&tmp_dir).await;
    assert!(
        upgraded_users[0].password_hash.starts_with("$argon2id$"),
        "Legacy SHA-256 hash should upgrade to Argon2id after login"
    );

    // 2. Append-Only CRDT WAL Journaling & Unflushed Server-Crash Recovery
    let app = build_router(AppState::new(tmp_dir.clone(), PathBuf::from("web")));
    let sess = md2script::workspace::create_persisted_session(
        &tmp_dir,
        "veteran",
        md2script::workspace::UserRole::Admin,
        3600,
    )
    .await
    .unwrap();

    let base_script = "INT. COCKPIT - NIGHT\n\nARIA\nHolding steady.\n";
    let save_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("PUT")
                .uri("/api/scripts/pilot")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::AUTHORIZATION, format!("Bearer {}", sess.token))
                .body(Body::from(
                    serde_json::json!({ "content": base_script }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(save_res.status(), StatusCode::OK);

    // Hydrate room and append live CRDT keystrokes WITHOUT flushing `pilot.fountain` on disk
    let hydrated = md2script::workspace::hydrate_crdt_room(&tmp_dir, "pilot", base_script)
        .await
        .unwrap();
    let mut live_crdt = hydrated.crdt;
    let ops = live_crdt.local_edit_to_text(
        "writer-a",
        "INT. COCKPIT - NIGHT\n\nARIA\nHolding steady. Thrusters at max!\n",
    );
    assert!(!ops.is_empty());
    md2script::workspace::append_crdt_journal_ops(
        &tmp_dir,
        "pilot",
        hydrated.revision + 1,
        "writer-a",
        ops,
        live_crdt.clone(),
    )
    .await
    .unwrap();

    assert!(md2script::workspace::pending_crdt_journal_ops(&tmp_dir, "pilot").await > 0);
    let raw_disk_before_crash = tokio::fs::read_to_string(tmp_dir.join("pilot.fountain"))
        .await
        .unwrap();
    assert_eq!(raw_disk_before_crash, base_script);

    // Simulate sudden process crash & cold restart (new AppState with empty in-memory rooms)
    let crashed_restarted_app = build_router(AppState::new(tmp_dir.clone(), PathBuf::from("web")));
    let get_after_crash = crashed_restarted_app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/scripts/pilot")
                .header(header::AUTHORIZATION, format!("Bearer {}", sess.token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(get_after_crash.status(), StatusCode::OK);
    let recovered_json: serde_json::Value = serde_json::from_slice(
        &to_bytes(get_after_crash.into_body(), 1024 * 1024)
            .await
            .unwrap(),
    )
    .unwrap();
    assert_eq!(
        recovered_json["content"].as_str(),
        Some("INT. COCKPIT - NIGHT\n\nARIA\nHolding steady. Thrusters at max!\n")
    );
    assert_eq!(
        md2script::workspace::pending_crdt_journal_ops(&tmp_dir, "pilot").await,
        0,
        "Recovery should compact crdt_op_log into crdt_checkpoints"
    );

    // 3. Three-Way Merge Recovery When BOTH Crash-Journaled Ops AND External Disk Edits Occur
    let post_recovery_base = "INT. COCKPIT - NIGHT\n\nARIA\nHolding steady. Thrusters at max!\n";
    let hydrated_2 = md2script::workspace::hydrate_crdt_room(&tmp_dir, "pilot", post_recovery_base)
        .await
        .unwrap();
    let mut crdt_2 = hydrated_2.crdt;
    let ops_2 = crdt_2.local_edit_to_text(
        "writer-b",
        "INT. COCKPIT - NIGHT\n\nARIA\nHolding steady. Orbit achieved!\n",
    );
    md2script::workspace::append_crdt_journal_ops(
        &tmp_dir,
        "pilot",
        hydrated_2.revision + 1,
        "writer-b",
        ops_2,
        crdt_2,
    )
    .await
    .unwrap();

    // External editor (e.g., Vim / git pull) modifies the slugline on disk while server is down
    tokio::fs::write(
        tmp_dir.join("pilot.fountain"),
        "INT. COCKPIT - DAWN\n\nARIA\nHolding steady. Thrusters at max!\n",
    )
    .await
    .unwrap();

    let merged_get = build_router(AppState::new(tmp_dir.clone(), PathBuf::from("web")))
        .oneshot(
            Request::builder()
                .uri("/api/scripts/pilot")
                .header(header::AUTHORIZATION, format!("Bearer {}", sess.token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(merged_get.status(), StatusCode::OK);
    let merged_val: serde_json::Value =
        serde_json::from_slice(&to_bytes(merged_get.into_body(), 1024 * 1024).await.unwrap())
            .unwrap();
    let merged_content = merged_val["content"].as_str().unwrap();
    assert!(merged_content.contains("INT. COCKPIT - DAWN"));
    assert!(merged_content.contains("Orbit achieved!"));

    // 4. Parallel WAL Multi-Task Contention Check (16 concurrent writers/readers)
    let mut handles = Vec::new();
    for idx in 0..16usize {
        let dir = tmp_dir.clone();
        handles.push(tokio::spawn(async move {
            let sess = md2script::workspace::create_persisted_session(
                &dir,
                "veteran",
                md2script::workspace::UserRole::Editor,
                600,
            )
            .await
            .unwrap();
            let resolved = md2script::workspace::resolve_persisted_session(&dir, &sess.token)
                .await
                .expect("concurrently created session must resolve");
            assert_eq!(resolved.token, sess.token);

            md2script::workspace::record_sprint_session(
                &dir,
                None,
                None,
                Some(md2script::workspace::SprintEntry {
                    id: format!("concurrent-sprint-{}", idx),
                    date: "2026-12-28".to_string(),
                    script_id: "pilot".to_string(),
                    duration_minutes: 10,
                    words_delta: 100,
                    total_words: 2500 + idx * 100,
                    created_at: "2026-12-28T12:00:00Z".to_string(),
                }),
            )
            .await
            .unwrap();
        }));
    }
    for h in handles {
        h.await.unwrap();
    }
    let final_sprints = md2script::workspace::load_sprints(&tmp_dir).await;
    assert_eq!(final_sprints.sessions.len(), 1 + 16);

    // 5. Security & Algorithmic Regression Assertions (CSS Hex Color Sanitizer + Batch CRDT Splice Convergence)
    assert_eq!(md2script::server::sanitize_hex_color("#e5a93c"), "#e5a93c");
    assert_eq!(md2script::server::sanitize_hex_color("#abc"), "#abc");
    assert_eq!(
        md2script::server::sanitize_hex_color("#5cc8ff; position:fixed; inset:0"),
        "#5cc8ff"
    );
    assert_eq!(
        md2script::server::sanitize_hex_color("url(https://evil.example)"),
        "#5cc8ff"
    );

    let seed_doc = "INT. BRIDGE - NIGHT\n\nARIA\nAll systems nominal.\n".repeat(40);
    let mut peer_1 = md2script::crdt::CrdtDoc::from_initial_text(&seed_doc);
    let mut peer_2 = md2script::crdt::CrdtDoc::from_initial_text(&seed_doc);
    let mut peer_3 = md2script::crdt::CrdtDoc::from_initial_text(&seed_doc);

    let pasted_1 = format!(
        "{}\nEXT. HULL - CONTINUOUS\n\nSparks shower into the void.\n{}",
        &seed_doc[..240],
        &seed_doc[260..]
    );
    let pasted_2 = format!(
        "{}\nINT. ENGINE ROOM - CONTINUOUS\n\nCoolant vents hiss loudly.\n{}",
        &seed_doc[..240],
        &seed_doc[240..]
    );
    let batch_1 = peer_1.local_edit_to_text("p1", &pasted_1);
    let batch_2 = peer_2.local_edit_to_text("p2", &pasted_2);
    peer_1.apply_ops(&batch_2);
    peer_2.apply_ops(&batch_1);

    let mut rev_ops: Vec<_> = batch_2.into_iter().rev().collect();
    rev_ops.extend(batch_1.into_iter().rev());
    peer_3.apply_ops(&rev_ops);

    assert_eq!(peer_1.text(), peer_2.text());
    assert_eq!(peer_1.text(), peer_3.text());

    let _ = tokio::fs::remove_dir_all(&tmp_dir).await;
}

#[tokio::test]
async fn session_revocation_upload_bounds_and_lexicon_index_regression() {
    let tmp_dir = std::env::temp_dir().join(format!(
        "md2script_revocation_test_{}",
        uuid::Uuid::new_v4()
    ));
    let _ = tokio::fs::remove_dir_all(&tmp_dir).await;
    ensure_scripts_dir(&tmp_dir).await.unwrap();

    let mut state = AppState::new(tmp_dir.clone(), PathBuf::from("nonexistent_web_override"));
    state.auth_token = None;
    let app = build_router(state);

    // 1. Zero-copy embedded static fallback works when no local override directory exists
    let js_res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/app.js")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(js_res.status(), StatusCode::OK);

    // 2. Create Admin + Editor, cache Editor's active token in memory, then verify immediate
    //    revocation upon role/password update AND upon user deletion without server restart.
    app.clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/auth/users")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    serde_json::json!({
                        "username": "admin_boss",
                        "password": "admin-secret-1",
                        "role": "admin"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();

    let admin_login = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/auth/login")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    serde_json::json!({
                        "username": "admin_boss",
                        "password": "admin-secret-1"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let admin_tok = serde_json::from_slice::<serde_json::Value>(
        &to_bytes(admin_login.into_body(), 65536).await.unwrap(),
    )
    .unwrap()["token"]
        .as_str()
        .unwrap()
        .to_string();

    app.clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/auth/users")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::AUTHORIZATION, format!("Bearer {}", admin_tok))
                .body(Body::from(
                    serde_json::json!({
                        "username": "staff_writer",
                        "password": "writer-pass-1",
                        "role": "editor"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();

    let writer_login = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/auth/login")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    serde_json::json!({
                        "username": "staff_writer",
                        "password": "writer-pass-1"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let writer_tok_1 = serde_json::from_slice::<serde_json::Value>(
        &to_bytes(writer_login.into_body(), 65536).await.unwrap(),
    )
    .unwrap()["token"]
        .as_str()
        .unwrap()
        .to_string();

    // Prime in-memory session cache with an authenticated read
    let ok_before = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/scripts")
                .header(header::AUTHORIZATION, format!("Bearer {}", writer_tok_1))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(ok_before.status(), StatusCode::OK);

    // Admin downgrades staff_writer to Viewer & rotates password -> old token must be 401 immediately
    let downgrade_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/auth/users")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::AUTHORIZATION, format!("Bearer {}", admin_tok))
                .body(Body::from(
                    serde_json::json!({
                        "username": "staff_writer",
                        "password": "writer-pass-2",
                        "role": "viewer"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(downgrade_res.status(), StatusCode::OK);

    let revoked_after_update = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/scripts")
                .header(header::AUTHORIZATION, format!("Bearer {}", writer_tok_1))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(revoked_after_update.status(), StatusCode::UNAUTHORIZED);

    // Re-login with rotated credentials, verify active session works, then delete user -> 401 immediately
    let writer_login_2 = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/auth/login")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    serde_json::json!({
                        "username": "staff_writer",
                        "password": "writer-pass-2"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let writer_tok_2 = serde_json::from_slice::<serde_json::Value>(
        &to_bytes(writer_login_2.into_body(), 65536).await.unwrap(),
    )
    .unwrap()["token"]
        .as_str()
        .unwrap()
        .to_string();

    let del_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("DELETE")
                .uri("/api/auth/users/STAFF_WRITER")
                .header(header::AUTHORIZATION, format!("Bearer {}", admin_tok))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(del_res.status(), StatusCode::OK);

    let revoked_after_delete = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/scripts")
                .header(header::AUTHORIZATION, format!("Bearer {}", writer_tok_2))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(revoked_after_delete.status(), StatusCode::UNAUTHORIZED);

    // 3. Asset upload validation bounds (400 on empty, 413 on >10 MiB)
    let empty_asset = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/assets")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::AUTHORIZATION, format!("Bearer {}", admin_tok))
                .body(Body::from(
                    serde_json::json!({ "filename": "empty.png", "data_base64": "   " })
                        .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(empty_asset.status(), StatusCode::BAD_REQUEST);

    let huge_b64 = "A".repeat(14_000_000);
    let oversized_asset = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/assets")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::AUTHORIZATION, format!("Bearer {}", admin_tok))
                .body(Body::from(
                    serde_json::json!({ "filename": "huge.png", "data_base64": huge_b64 })
                        .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(oversized_asset.status(), StatusCode::PAYLOAD_TOO_LARGE);

    // 4. Pre-indexed Lexicon & Name DB parity checks
    let rev_syn = md2script::lookup::lookup_word("revolver");
    assert!(rev_syn.synonyms.contains(&"gun".to_string()));
    let irr_rhyme = md2script::lookup::lookup_word("through");
    assert!(irr_rhyme.rhymes.contains(&"blue".to_string()));
    let thought_rhyme = md2script::lookup::lookup_word("thought");
    assert!(thought_rhyme.rhymes.contains(&"caught".to_string()));
    let multi_name =
        md2script::names::search_character_names("Rostova", Some("Slavic"), None, 5, 1);
    assert!(!multi_name.results.is_empty());
    assert!(multi_name.results.iter().all(|r| r.surname == "Rostova"));
    let space_name =
        md2script::names::search_character_names("Ada ", Some("English"), Some("F"), 3, 1);
    assert!(!space_name.results.is_empty());
    assert!(space_name.results.iter().all(|r| r.first_name == "Ada"));

    let _ = tokio::fs::remove_dir_all(&tmp_dir).await;
}

#[tokio::test]
async fn sqlite_v1_to_v2_migration_and_script_list_cache_invalidation() {
    let tmp_dir =
        std::env::temp_dir().join(format!("md2script_v2_mig_test_{}", uuid::Uuid::new_v4()));
    let _ = tokio::fs::remove_dir_all(&tmp_dir).await;
    let ws_dir = tmp_dir.join(".workspace");
    tokio::fs::create_dir_all(&ws_dir).await.unwrap();

    // 1. Seed a genuine SCHEMA_VERSION = 1 SQLite database (no idx_sessions_username,
    //    and script_meta without title / size_bytes / mtime_ns columns).
    {
        let db_path = md2script::store::workspace_db_path(&tmp_dir);
        let conn = rusqlite::Connection::open(&db_path).unwrap();
        conn.execute_batch(
            "CREATE TABLE users (
                username      TEXT PRIMARY KEY COLLATE NOCASE,
                salt          TEXT NOT NULL DEFAULT '',
                password_hash TEXT NOT NULL,
                role          TEXT NOT NULL,
                created_at    TEXT NOT NULL
            );
            CREATE TABLE sessions (
                token        TEXT PRIMARY KEY,
                username     TEXT NOT NULL,
                role         TEXT NOT NULL,
                created_unix INTEGER NOT NULL,
                expires_unix INTEGER NOT NULL
            );
            CREATE TABLE script_meta (
                slug         TEXT PRIMARY KEY,
                project      TEXT NOT NULL,
                episode_code TEXT,
                meta_json    TEXT NOT NULL,
                updated_at   TEXT NOT NULL
            );
            CREATE TABLE crdt_checkpoints (
                script_id    TEXT PRIMARY KEY,
                revision     INTEGER NOT NULL,
                disk_sha256  TEXT NOT NULL,
                base_content TEXT NOT NULL,
                crdt_json    TEXT NOT NULL,
                unflushed    INTEGER NOT NULL DEFAULT 0,
                updated_unix INTEGER NOT NULL
            );
            CREATE TABLE crdt_op_log (
                seq          INTEGER PRIMARY KEY AUTOINCREMENT,
                script_id    TEXT NOT NULL,
                revision     INTEGER NOT NULL,
                sender       TEXT NOT NULL,
                op_count     INTEGER NOT NULL,
                ops_json     TEXT NOT NULL,
                created_unix INTEGER NOT NULL
            );
            INSERT INTO script_meta (slug, project, episode_code, meta_json, updated_at)
            VALUES ('episode-two', 'season-one', 'S01E02', '{\"project\":\"season-one\",\"episode_code\":\"S01E02\"}', '2026-12-28T00:00:00Z');
            PRAGMA user_version = 1;",
        )
        .unwrap();
    }

    tokio::fs::write(
        tmp_dir.join("episode-two.fountain"),
        "Title: COLD ORBIT\n\nINT. STATION - NIGHT\n\nSilence.\n",
    )
    .await
    .unwrap();

    // 2. Opening via store::with_db must seamlessly upgrade v1 -> v2 -> v3 while preserving data
    let (user_ver, has_username_idx, has_fts_table) = md2script::store::with_db(&tmp_dir, |conn| {
        let ver: i64 = conn.query_row("PRAGMA user_version;", [], |r| r.get(0))?;
        let idx_exists: i64 = conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'index' AND name = 'idx_sessions_username')",
            [],
            |r| r.get(0),
        )?;
        let fts_exists: i64 = conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'workspace_fts')",
            [],
            |r| r.get(0),
        )?;
        Ok((ver, idx_exists != 0, fts_exists != 0))
    })
    .await
    .unwrap();
    assert_eq!(user_ver, 3);
    assert!(
        has_username_idx,
        "Expected idx_sessions_username index after v2 migration"
    );
    assert!(
        has_fts_table,
        "Expected workspace_fts virtual table after v3 migration"
    );

    // 3. First GET /api/scripts populates cached (title, size_bytes, mtime_ns) while preserving v1 project/episode_code
    let mut state = AppState::new(tmp_dir.clone(), PathBuf::from("nonexistent_web_override"));
    state.auth_token = None;
    let app = build_router(state);

    let list_1 = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/scripts")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(list_1.status(), StatusCode::OK);
    let items_1: serde_json::Value =
        serde_json::from_slice(&to_bytes(list_1.into_body(), 65536).await.unwrap()).unwrap();
    let ep_1 = &items_1.as_array().unwrap()[0];
    assert_eq!(ep_1["id"], "episode-two");
    assert_eq!(ep_1["title"], "COLD ORBIT");
    assert_eq!(ep_1["project"], "season-one");
    assert_eq!(ep_1["episode_code"], "S01E02");

    let index_after_1 = md2script::workspace::load_workspace_script_index(&tmp_dir).await;
    let cached_row = index_after_1
        .rows
        .get("episode-two")
        .expect("cached row exists");
    assert_eq!(cached_row.cached_title.as_deref(), Some("COLD ORBIT"));
    assert!(cached_row.cached_size_bytes.is_some());
    assert!(cached_row.cached_mtime_ns.is_some());

    // 4. External disk edit changing manuscript content invalidates cache and refreshes title & size
    tokio::fs::write(
        tmp_dir.join("episode-two.fountain"),
        "Title: SOLAR FLARE EXPANDED\n\nINT. STATION - NIGHT\n\nAlarms blare across the ring.\n",
    )
    .await
    .unwrap();

    let list_2 = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/scripts")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(list_2.status(), StatusCode::OK);
    let items_2: serde_json::Value =
        serde_json::from_slice(&to_bytes(list_2.into_body(), 65536).await.unwrap()).unwrap();
    let ep_2 = &items_2.as_array().unwrap()[0];
    assert_eq!(ep_2["title"], "SOLAR FLARE EXPANDED");
    assert_eq!(ep_2["project"], "season-one");
    assert_eq!(ep_2["episode_code"], "S01E02");

    let _ = tokio::fs::remove_dir_all(&tmp_dir).await;
}

#[tokio::test]
async fn fts5_workspace_search_etag_gzip_rate_limit_custom_ttf_and_breakdown_end_to_end() {
    use flate2::read::GzDecoder;
    use std::io::Read;

    let tmp_dir =
        std::env::temp_dir().join(format!("md2script_all8_test_{}", uuid::Uuid::new_v4()));
    let _ = tokio::fs::remove_dir_all(&tmp_dir).await;
    ensure_scripts_dir(&tmp_dir).await.unwrap();

    let mut state = AppState::new(tmp_dir.clone(), PathBuf::from("nonexistent_web_override"));
    state.auth_token = None;
    let app = build_router(state);

    // 1. Web Worker asset + Gzip pre-compression + ETag / 304 Not Modified
    let worker_res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/wasm_worker.js")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(worker_res.status(), StatusCode::OK);

    let gz_wasm_res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/engine.wasm")
                .header(header::ACCEPT_ENCODING, "br, gzip;q=0.9")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(gz_wasm_res.status(), StatusCode::OK);
    assert_eq!(
        gz_wasm_res
            .headers()
            .get(header::CONTENT_ENCODING)
            .and_then(|v| v.to_str().ok()),
        Some("gzip")
    );
    let wasm_etag = gz_wasm_res
        .headers()
        .get(header::ETAG)
        .and_then(|v| v.to_str().ok())
        .expect("ETag header present")
        .to_string();
    let gz_bytes = to_bytes(gz_wasm_res.into_body(), 2 * 1024 * 1024)
        .await
        .unwrap();
    assert!(
        gz_bytes.len() < 350_000,
        "Expected gzipped WASM < 350 KB, got {} bytes",
        gz_bytes.len()
    );
    let mut gunzipped = Vec::new();
    GzDecoder::new(&gz_bytes[..])
        .read_to_end(&mut gunzipped)
        .unwrap();
    assert_eq!(&gunzipped[..4], b"\0asm");

    let not_mod_res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/engine.wasm")
                .header(header::IF_NONE_MATCH, &wasm_etag)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(not_mod_res.status(), StatusCode::NOT_MODIFIED);
    let empty_304 = to_bytes(not_mod_res.into_body(), 1024).await.unwrap();
    assert!(empty_304.is_empty());

    // 2. SQLite FTS5 Workspace-Wide Full-Text Search across Scripts, Lookbooks & Shelf Notes
    let ep_script = "Title: SUBGLACIAL PROTOCOL\n\nINT. ICE CORE VAULT - NIGHT\n\n[[prop: Vintage Geiger Counter, Titanium Flare Gun]]\n[[vfx: Aurora Rift]]\n[[wardrobe: Expedition Parka]]\n\nNADIA\nCalibrate the magnetosphere chronometer now!\n";
    let save_ep = app
        .clone()
        .oneshot(
            Request::builder()
                .method("PUT")
                .uri("/api/scripts/ep-101")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    serde_json::json!({
                        "content": ep_script,
                        "project": "Horizon Series"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(save_ep.status(), StatusCode::OK);

    let meta_payload = md2script::workspace::ScriptWorkspaceMeta {
        project: "Horizon Series".to_string(),
        episode_code: Some("S01E01".to_string()),
        lookbook_md: "# Horizon Bible\n\nThe Pelagic Resonator hums at forty hertz.".to_string(),
        shelf: vec![md2script::workspace::ShelfItem {
            id: "sh1".to_string(),
            kind: "cut".to_string(),
            title: "Deleted Submarine Scene".to_string(),
            content: "Bathyscaphe depressurization sequence.".to_string(),
            done: false,
            created_at: "2026-12-29T00:00:00Z".to_string(),
        }],
        ..Default::default()
    };
    let put_meta = app
        .clone()
        .oneshot(
            Request::builder()
                .method("PUT")
                .uri("/api/scripts/ep-101/meta")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(serde_json::to_string(&meta_payload).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(put_meta.status(), StatusCode::OK);

    for (q_term, expected_kind) in [
        ("chronometer", "script"),
        ("Pelagic Resonator", "lookbook"),
        ("Bathyscaphe", "shelf"),
    ] {
        let s_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/api/search?q={}", q_term.replace(' ', "%20")))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(s_res.status(), StatusCode::OK);
        let s_val: serde_json::Value =
            serde_json::from_slice(&to_bytes(s_res.into_body(), 65536).await.unwrap()).unwrap();
        let hits = s_val["results"].as_array().unwrap();
        assert!(
            hits.iter()
                .any(|h| h["slug"] == "ep-101" && h["kind"] == expected_kind),
            "Expected FTS5 hit for '{}' in kind '{}', got {:?}",
            q_term,
            expected_kind,
            hits
        );
    }

    // Punctuation-heavy FTS5 query must never throw a SQLite syntax error
    let punct_res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/search?q=%22INT.%20AND%2FOR%20chronom%3F%21")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(punct_res.status(), StatusCode::OK);

    // 3. Structured AD Department Breakdown Tags & /api/reports/breakdown (CSV & PDF)
    let parse_bd = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/parse")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    serde_json::json!({ "content": ep_script }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(parse_bd.status(), StatusCode::OK);
    let parsed_bd: ParseResponse =
        serde_json::from_slice(&to_bytes(parse_bd.into_body(), 1024 * 1024).await.unwrap())
            .unwrap();
    assert_eq!(parsed_bd.analytics.breakdown_items.len(), 4);

    let bd_csv_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/reports/breakdown?format=csv")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    serde_json::json!({ "content": ep_script }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(bd_csv_res.status(), StatusCode::OK);
    let bd_csv = String::from_utf8_lossy(&to_bytes(bd_csv_res.into_body(), 65536).await.unwrap())
        .into_owned();
    assert!(bd_csv.contains("Props,Vintage Geiger Counter"));
    assert!(bd_csv.contains("VFX,Aurora Rift"));
    assert!(bd_csv.contains("Wardrobe,Expedition Parka"));

    let bd_pdf_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/reports/breakdown?format=pdf")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    serde_json::json!({ "content": ep_script }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(bd_pdf_res.status(), StatusCode::OK);
    let bd_pdf = to_bytes(bd_pdf_res.into_body(), 512 * 1024).await.unwrap();
    assert!(bd_pdf.starts_with(b"%PDF-1.4\n"));

    // 4. Custom Workspace TrueType Font (.workspace/fonts/*.ttf) Discovery & Subsetting
    if let Some(sys_ttf) = md2script::ttf_img::TrueTypeFont::load_system_unicode_monospace() {
        let custom_fonts_dir = tmp_dir.join(".workspace").join("fonts");
        tokio::fs::create_dir_all(&custom_fonts_dir).await.unwrap();
        tokio::fs::write(
            custom_fonts_dir.join("StudioCustomMono.ttf"),
            &sys_ttf.raw_ttf,
        )
        .await
        .unwrap();

        let custom_pdf_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/export/pdf")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        serde_json::json!({
                            "content": "INT. DOME - NIGHT\n\nNADIA\nПривет из студии!\n",
                            "options": { "include_title_page": false }
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(custom_pdf_res.status(), StatusCode::OK);
        let custom_pdf = to_bytes(custom_pdf_res.into_body(), 2 * 1024 * 1024)
            .await
            .unwrap();
        assert!(
            String::from_utf8_lossy(&custom_pdf).contains("/StudioCustomMono-Subset"),
            "Expected custom workspace TTF PostScript name in PDF"
        );
    }

    // 5. Brute-Force Login Rate Limiting (429 Too Many Requests after 8 failed attempts)
    let create_u = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/auth/users")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    serde_json::json!({
                        "username": "shielded_admin",
                        "password": "ultra-strong-pass",
                        "role": "admin"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(create_u.status(), StatusCode::OK);

    for attempt in 1..=8 {
        let bad_login = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/auth/login")
                    .header(header::CONTENT_TYPE, "application/json")
                    .header("x-forwarded-for", "203.0.113.77")
                    .body(Body::from(
                        serde_json::json!({
                            "username": "shielded_admin",
                            "password": format!("wrong-guess-{}", attempt)
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(bad_login.status(), StatusCode::UNAUTHORIZED);
    }

    let throttled_login = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/auth/login")
                .header(header::CONTENT_TYPE, "application/json")
                .header("x-forwarded-for", "203.0.113.77")
                .body(Body::from(
                    serde_json::json!({
                        "username": "shielded_admin",
                        "password": "ultra-strong-pass"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(throttled_login.status(), StatusCode::TOO_MANY_REQUESTS);

    let _ = tokio::fs::remove_dir_all(&tmp_dir).await;
}

#[test]
fn property_fuzz_parser_pdf_melter_truetype_and_n_peer_crdt_convergence() {
    use std::collections::HashMap;

    struct XorShift64(u64);
    impl XorShift64 {
        fn next(&mut self) -> u64 {
            let mut x = self.0;
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            self.0 = x;
            x
        }
        fn range(&mut self, upper: usize) -> usize {
            if upper <= 1 {
                0
            } else {
                (self.next() as usize) % upper
            }
        }
    }

    let mut rng = XorShift64(0x9E37_79B9_7F4A_7C15);

    // 1. Fuzz Fountain parser, layout engine, analytics, and PDF writer across 150 adversarial inputs
    let tokens = [
        "\n",
        "\r\n",
        "INT. ",
        "EXT. VAULT - NIGHT #12A#\n",
        "NADIA (V.O.)\n",
        "TOMAS ^\n",
        "(whispering)\n",
        "[[prop: Geiger, Flare]]",
        "/* unclosed boneyard",
        "*/",
        "**_nested_*_",
        "> CENTERED <\n",
        "=== ",
        "# Act I\n= Synopsis\n",
        "![img](/api/assets/../../etc/passwd)\n",
        "Привет Καλημέρα 🎬 — “… ”\n",
        "Title: Fuzz\nAuthor:\n    Jane\n\n",
    ];
    let empty_groups = HashMap::new();
    for round in 0..150 {
        let piece_count = 1 + rng.range(28);
        let mut fuzz_doc = String::new();
        for _ in 0..piece_count {
            if rng.range(5) == 0 {
                let b = (rng.next() & 0x7f) as u8;
                fuzz_doc.push(b as char);
            } else {
                fuzz_doc.push_str(tokens[rng.range(tokens.len())]);
            }
        }
        let parsed = parse_fountain(&fuzz_doc);
        let mut opts = md2script::layout::LayoutOptions::default();
        if round % 3 == 1 {
            opts.script_mode = md2script::layout::ScriptMode::Novel;
        } else if round % 3 == 2 {
            opts.script_mode = md2script::layout::ScriptMode::MulticamSitcom;
        }
        let laid = md2script::layout::layout_script(&parsed, opts);
        let _analytics = md2script::analytics::analyze_script(&parsed, &laid, &empty_groups);
        if round % 10 == 0 {
            let pdf = md2script::pdf::render_pdf_with_assets(&laid, None);
            assert!(pdf.starts_with(b"%PDF-1.4\n"));
        }
    }

    // 2. Fuzz PDF CMap/stream melter & TrueType SFNT binary parser across malformed byte buffers
    for round in 0..180 {
        let len = rng.range(512);
        let mut buf = Vec::with_capacity(len + 32);
        if round % 2 == 0 {
            buf.extend_from_slice(b"%PDF-1.4\n1 0 obj\n<< /Type /Page /Contents 2 0 R >>\nendobj\n2 0 obj\n<< /Filter /FlateDecode >>\nstream\n");
        }
        for _ in 0..len {
            buf.push((rng.next() & 0xff) as u8);
        }
        if round % 3 == 0 {
            buf.extend_from_slice(b"\nendstream\nendobj\n");
        }
        let _ = md2script::interop::import_any_to_fountain("fuzz.pdf", &buf);
        let _ = md2script::ttf_img::TrueTypeFont::parse(buf);
    }

    // 3. Property test: 4-peer concurrent out-of-order RGA CRDT convergence + compact JSON + tombstone GC
    let alphabet = ['A', 'B', 'C', ' ', '\n', '!', 'x', 'y', 'z', 'Ω'];
    for schedule in 0..35 {
        let base = format!("INT. ROOM {} - NIGHT\n\nARIA\nHold steady.\n", schedule);
        let mut peers: Vec<md2script::crdt::CrdtDoc> = (0..4)
            .map(|_| md2script::crdt::CrdtDoc::from_initial_text(&base))
            .collect();
        let site_names = ["peer_a", "peer_b", "peer_c", "peer_d"];
        let mut all_ops: Vec<md2script::crdt::CrdtOp> = Vec::new();

        // Each peer independently performs 2 local edits (random deletions + insertions)
        for p_idx in 0..4 {
            for _ in 0..2 {
                let cur: Vec<char> = peers[p_idx].text().chars().collect();
                let mut mutated = cur.clone();
                if !mutated.is_empty() && rng.range(2) == 0 {
                    let del_at = rng.range(mutated.len());
                    let del_n = (1 + rng.range(4)).min(mutated.len() - del_at);
                    mutated.drain(del_at..del_at + del_n);
                }
                let ins_at = rng.range(mutated.len() + 1);
                let ins_len = 1 + rng.range(5);
                for k in 0..ins_len {
                    mutated.insert(ins_at + k, alphabet[rng.range(alphabet.len())]);
                }
                let next_str: String = mutated.into_iter().collect();
                let generated = peers[p_idx].local_edit_to_text(site_names[p_idx], &next_str);
                all_ops.extend(generated);
            }
        }

        // Deliver `all_ops` to every peer under a DIFFERENT random permutation + duplicate deliveries!
        for peer in &mut peers {
            let mut shuffled = all_ops.clone();
            for i in (1..shuffled.len()).rev() {
                let j = rng.range(i + 1);
                shuffled.swap(i, j);
            }
            // Duplicate a subset of ops to verify idempotence
            if let Some(first_few) = shuffled.get(..shuffled.len().min(5)).map(|s| s.to_vec()) {
                shuffled.extend(first_few);
            }
            peer.apply_ops(&shuffled);
        }

        let converged = peers[0].text();
        for (idx, peer) in peers.iter_mut().enumerate().skip(1) {
            assert_eq!(
                peer.text(),
                converged,
                "CRDT peer {} diverged on schedule {}",
                idx,
                schedule
            );
            let snap = serde_json::to_string(peer).unwrap();
            let mut restored: md2script::crdt::CrdtDoc = serde_json::from_str(&snap).unwrap();
            assert_eq!(restored.text(), converged);
            let _ = restored.compact_tombstones();
            assert_eq!(restored.tombstone_count(), 0);
            assert_eq!(restored.text(), converged);
        }
    }
}

#[tokio::test]
async fn large_5000_line_paste_parse_and_ws_bulk_sync_converges_and_recovers() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    async fn ws_connect(
        addr: std::net::SocketAddr,
        path: &str,
    ) -> std::io::Result<tokio::net::TcpStream> {
        let mut stream = tokio::net::TcpStream::connect(addr).await?;
        let req = format!(
            "GET {} HTTP/1.1\r\nHost: {}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n",
            path, addr
        );
        stream.write_all(req.as_bytes()).await?;
        let mut hdr = Vec::new();
        let mut byte = [0u8; 1];
        while !hdr.ends_with(b"\r\n\r\n") {
            stream.read_exact(&mut byte).await?;
            hdr.push(byte[0]);
        }
        assert!(
            String::from_utf8_lossy(&hdr).starts_with("HTTP/1.1 101"),
            "WS upgrade failed"
        );
        Ok(stream)
    }

    async fn ws_send_text(stream: &mut tokio::net::TcpStream, payload: &str) {
        let bytes = payload.as_bytes();
        let mut frame = Vec::with_capacity(14 + bytes.len());
        frame.push(0x81); // FIN + Text
        if bytes.len() < 126 {
            frame.push(0x80 | (bytes.len() as u8));
        } else if bytes.len() <= 65535 {
            frame.push(0x80 | 126);
            frame.extend_from_slice(&(bytes.len() as u16).to_be_bytes());
        } else {
            frame.push(0x80 | 127);
            frame.extend_from_slice(&(bytes.len() as u64).to_be_bytes());
        }
        frame.extend_from_slice(&[0, 0, 0, 0]); // 4-byte zero mask key (valid RFC 6455)
        frame.extend_from_slice(bytes);
        stream.write_all(&frame).await.unwrap();
    }

    async fn ws_recv_text(stream: &mut tokio::net::TcpStream) -> String {
        loop {
            let mut h2 = [0u8; 2];
            stream.read_exact(&mut h2).await.unwrap();
            let opcode = h2[0] & 0x0f;
            let masked = (h2[1] & 0x80) != 0;
            let len_code = (h2[1] & 0x7f) as usize;
            let len = if len_code == 126 {
                let mut b = [0u8; 2];
                stream.read_exact(&mut b).await.unwrap();
                u16::from_be_bytes(b) as usize
            } else if len_code == 127 {
                let mut b = [0u8; 8];
                stream.read_exact(&mut b).await.unwrap();
                u64::from_be_bytes(b) as usize
            } else {
                len_code
            };
            let mut mask = [0u8; 4];
            if masked {
                stream.read_exact(&mut mask).await.unwrap();
            }
            let mut buf = vec![0u8; len];
            stream.read_exact(&mut buf).await.unwrap();
            if masked {
                for (i, b) in buf.iter_mut().enumerate() {
                    *b ^= mask[i & 3];
                }
            }
            if opcode == 0x1 {
                return String::from_utf8(buf).unwrap();
            }
        }
    }

    let dir = std::env::temp_dir().join(format!("md2script_5000_lines_{}", uuid::Uuid::new_v4()));
    let _ = tokio::fs::remove_dir_all(&dir).await;
    ensure_scripts_dir(&dir).await.unwrap();

    let scene_block = "\nINT. OBSERVATORY DOME - SUB-BASEMENT RELAY GALLERY - NIGHT\n= Elena checks the telemetry readout while the turbine shudders.\n\nCold starlight slices across the wet steel floor as hydraulic valves hiss in the dark. Elena kneels beside the auxiliary breaker panel and pries open the rusted inspection hatch. [[prop: brass sextant]]\n\nELENA\n(quietly, into headset)\nCut the primary power feed before the upper relay overloads and blows the array!\n\nTOMAS\nIt is mechanically locked from the lower sub-basement junction.\n";
    let mut big_script = String::from("Title: THE GLASS HORIZON\nAuthor: Jane Doe\n\n# Act I\n");
    while big_script.lines().count() < 5000 {
        big_script.push_str(scene_block);
    }
    assert!(big_script.lines().count() >= 5000);
    assert!(big_script.len() > 200_000);

    // 1. Verify `/api/parse` with `include_grammar: false` skips POS tagging and omits default false/null run keys
    let app = build_router(AppState::new(dir.clone(), PathBuf::from("src/web")));
    let parse_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/parse")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    serde_json::json!({
                        "content": big_script,
                        "include_grammar": false
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(parse_res.status(), StatusCode::OK);
    let raw_bytes = to_bytes(parse_res.into_body(), 8 * 1024 * 1024)
        .await
        .unwrap();
    let raw_json = std::str::from_utf8(&raw_bytes).unwrap();
    assert!(
        !raw_json.contains("\"bold\":false"),
        "Compact JSON should omit default false span flags"
    );
    let parsed: ParseResponse = serde_json::from_slice(&raw_bytes).unwrap();
    assert!(parsed.grammar.is_none());
    assert!(parsed.laid_out.stats.page_count >= 120);
    assert!(parsed.laid_out.stats.scene_count >= 400);

    // 2. Verify bulk `content_sync` unflushed CRDT checkpoint + follow-up character-level `crdt_ops`
    //    convergence + WAL SQLite crash recovery (without requiring Ctrl+S disk flush).
    let bulk_crdt = md2script::crdt::CrdtDoc::from_initial_text(&big_script);
    md2script::workspace::checkpoint_unflushed_crdt(&dir, "the-glass-horizon", 2, bulk_crdt)
        .await
        .unwrap();

    let mut peer_b = md2script::crdt::CrdtDoc::from_initial_text(&big_script);
    let mut edited_big = big_script.clone();
    edited_big.push_str("\n> FADE OUT.\n");
    let tail_ops = peer_b.local_edit_to_text("writer_b", &edited_big);
    assert!(!tail_ops.is_empty());

    md2script::workspace::append_crdt_journal_ops(
        &dir,
        "the-glass-horizon",
        3,
        "writer_b",
        tail_ops,
        peer_b,
    )
    .await
    .unwrap();

    // When loopback TCP binding is permitted (e.g. local dev & GitHub Actions CI), also exercise
    // the live `/api/ws/{id}` WebSocket upgrade with a 200+ KB `content_sync` frame + `crdt_ops`.
    if let Ok(listener) = tokio::net::TcpListener::bind("127.0.0.1:0").await {
        let addr = listener.local_addr().unwrap();
        let srv_app = build_router(AppState::new(dir.clone(), PathBuf::from("src/web")));
        let srv_task = tokio::spawn(async move {
            let _ = axum::serve(listener, srv_app).await;
        });

        if let (Ok(mut ws_a), Ok(mut ws_b)) = (
            ws_connect(addr, "/api/ws/the-glass-horizon").await,
            ws_connect(addr, "/api/ws/the-glass-horizon").await,
        ) {
            let _ = ws_recv_text(&mut ws_a).await;
            let _ = ws_recv_text(&mut ws_b).await;

            ws_send_text(
                &mut ws_a,
                &serde_json::json!({
                    "type": "content_sync",
                    "sender": "writer_a",
                    "base_revision": 3,
                    "content": big_script,
                })
                .to_string(),
            )
            .await;

            let mut b_synced = false;
            for _ in 0..8 {
                let txt = ws_recv_text(&mut ws_b).await;
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(&txt)
                    && v.get("type").and_then(|t| t.as_str()) == Some("content_sync")
                {
                    b_synced = true;
                    break;
                }
            }
            assert!(b_synced, "Peer B did not receive 5,000-line content_sync");

            let mut b_live = md2script::crdt::CrdtDoc::from_initial_text(&big_script);
            let live_ops = b_live.local_edit_to_text("writer_b", &edited_big);
            ws_send_text(
                &mut ws_b,
                &serde_json::json!({
                    "type": "crdt_ops",
                    "sender": "writer_b",
                    "ops": live_ops,
                })
                .to_string(),
            )
            .await;

            let mut a_got_ops = false;
            for _ in 0..8 {
                let txt = ws_recv_text(&mut ws_a).await;
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(&txt)
                    && v.get("type").and_then(|t| t.as_str()) == Some("crdt_ops")
                {
                    a_got_ops = true;
                    break;
                }
            }
            assert!(a_got_ops, "Peer A did not receive follow-up crdt_ops");
        }
        srv_task.abort();
    }

    // 3. Simulate server restart before Ctrl+S: a fresh `AppState` must recover all 5,000+ lines + tail ops from WAL SQLite!
    let restarted_app = build_router(AppState::new(dir.clone(), PathBuf::from("src/web")));
    let get_res = restarted_app
        .oneshot(
            Request::builder()
                .uri("/api/scripts/the-glass-horizon")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(get_res.status(), StatusCode::OK);
    let detail: serde_json::Value = serde_json::from_slice(
        &to_bytes(get_res.into_body(), 4 * 1024 * 1024)
            .await
            .unwrap(),
    )
    .unwrap();
    assert_eq!(
        detail.get("content").and_then(|c| c.as_str()),
        Some(edited_big.as_str())
    );

    let _ = tokio::fs::remove_dir_all(&dir).await;
}
