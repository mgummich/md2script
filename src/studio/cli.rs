use crate::analytics::{ReportKind, analyze_script, generate_breakdown_report};
use crate::fountain::parse_fountain;
use crate::interop::{
    export_docx, export_epub, export_fdx, export_formatted_txt, export_html, export_rtf,
    export_textbundle, import_any_to_fountain,
};
use crate::layout::{
    LayoutOptions, PaperSize, ScriptMode, compute_changed_lines, compute_locked_page_anchors,
    layout_script_full, layout_script_with_changed_set,
};
use crate::pdf::render_pdf_with_assets;
use crate::server::{AppState, build_router, ensure_scripts_dir, sanitize_slug};
use crate::studio::history::prepare_history;
use crate::workspace::{ensure_plugins_dir, has_any_users};
use anyhow::{Context, Result};
use clap::{Parser, Subcommand, ValueEnum};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::net::SocketAddr;
use std::path::PathBuf;

#[derive(Parser, Debug)]
#[command(
    name = "md2script",
    version,
    about = "Open-Source Self-Hosted Screenwriting Suite, Melter, Analytics & PDF Studio"
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Copy, Clone, Debug, ValueEnum)]
enum PaperArg {
    Letter,
    A4,
}

impl From<PaperArg> for PaperSize {
    fn from(val: PaperArg) -> Self {
        match val {
            PaperArg::Letter => PaperSize::Letter,
            PaperArg::A4 => PaperSize::A4,
        }
    }
}

#[derive(Copy, Clone, Debug, ValueEnum)]
enum ModeArg {
    Screenplay,
    TvDrama,
    MulticamSitcom,
    Stageplay,
    StageMusical,
    AudioDrama,
    Comic,
    GraphicNovel,
    Treatment,
    Novel,
    Manuscript,
    PitchDeck,
    MlaPaper,
    GeneralMarkdown,
}

impl From<ModeArg> for ScriptMode {
    fn from(val: ModeArg) -> Self {
        match val {
            ModeArg::Screenplay => ScriptMode::Screenplay,
            ModeArg::TvDrama => ScriptMode::TvDrama,
            ModeArg::MulticamSitcom => ScriptMode::MulticamSitcom,
            ModeArg::Stageplay => ScriptMode::Stageplay,
            ModeArg::StageMusical => ScriptMode::StageMusical,
            ModeArg::AudioDrama => ScriptMode::AudioDrama,
            ModeArg::Comic => ScriptMode::Comic,
            ModeArg::GraphicNovel => ScriptMode::GraphicNovel,
            ModeArg::Treatment => ScriptMode::Treatment,
            ModeArg::Novel => ScriptMode::Novel,
            ModeArg::Manuscript => ScriptMode::Manuscript,
            ModeArg::PitchDeck => ScriptMode::PitchDeck,
            ModeArg::MlaPaper => ScriptMode::MlaPaper,
            ModeArg::GeneralMarkdown => ScriptMode::GeneralMarkdown,
        }
    }
}

#[derive(Copy, Clone, Debug, ValueEnum)]
enum ExportFormatArg {
    Pdf,
    Epub,
    Docx,
    Fdx,
    Html,
    Rtf,
    Txt,
    Textbundle,
}

#[derive(Subcommand, Debug)]
enum Commands {
    /// Launch the self-hosted screenplay studio web server (default)
    Serve {
        #[arg(long, default_value = "127.0.0.1")]
        host: String,
        #[arg(short, long, default_value_t = 3000)]
        port: u16,
        #[arg(long, default_value = "scripts")]
        scripts_dir: PathBuf,
        #[arg(long, default_value = "plugins")]
        plugins_dir: PathBuf,
        /// Git history of snapshots, outside the scripts folder [default: per-user data folder]
        #[arg(long)]
        history_dir: Option<PathBuf>,
        /// Optional bearer/query authentication token (overrides MD2SCRIPT_AUTH_TOKEN)
        #[arg(long)]
        auth_token: Option<String>,
    },
    /// Export a Fountain / Markdown screenplay to PDF, EPUB, DOCX, FDX, HTML, RTF, TXT, or TextBundle
    Export {
        input: PathBuf,
        #[arg(short, long)]
        output: Option<PathBuf>,
        #[arg(short, long, value_enum, default_value_t = ExportFormatArg::Pdf)]
        format: ExportFormatArg,
        #[arg(long, value_enum, default_value_t = PaperArg::Letter)]
        paper: PaperArg,
        #[arg(long, value_enum, default_value_t = ModeArg::Screenplay)]
        mode: ModeArg,
        #[arg(long)]
        scene_numbers: bool,
        #[arg(long)]
        scene_continued: bool,
        #[arg(long)]
        no_title_page: bool,
        #[arg(long)]
        no_contd: bool,
        /// Diagonal watermark text across PDF pages
        #[arg(long)]
        watermark: Option<String>,
        /// Previous draft path to compare against for '*' right-margin revision stars & A-page locking
        #[arg(long)]
        compare: Option<PathBuf>,
        /// Lock production page boundaries against --compare baseline (spilling insertions onto 1A, 1B...)
        #[arg(long)]
        lock_pages: bool,
        /// Disable full left-right justification in prose/novel modes
        #[arg(long)]
        no_justify_prose: bool,
        /// Industry revision color (blue, pink, yellow, green, goldenrod, buff, salmon, cherry)
        #[arg(long)]
        revision_color: Option<String>,
        /// Tint PDF page background with the revision color
        #[arg(long)]
        colored_pages: bool,
        /// Export only pages containing revisions
        #[arg(long)]
        changed_pages_only: bool,
        /// Highlight a character's lines in yellow for Actor Sides
        #[arg(long)]
        highlight_character: Option<String>,
        /// Filter to only scenes featuring this character
        #[arg(long)]
        only_character: Option<String>,
    },
    /// Melt a screenplay PDF, Word (.docx), Final Draft (.fdx), Fade In (.fadein), Celtx (.celtx), or TXT into Fountain 1.1
    Melt {
        input: PathBuf,
        #[arg(short, long)]
        output: Option<PathBuf>,
    },
    /// Generate AD Breakdown Reports (scene, location, character, dialogue) in PDF, CSV, or JSON
    Report {
        input: PathBuf,
        #[arg(short, long, default_value = "scene")]
        kind: String,
        #[arg(short, long, default_value = "pdf")]
        format: String,
        #[arg(short, long)]
        output: Option<PathBuf>,
        #[arg(long)]
        character: Option<String>,
    },
    /// Parse a Fountain / Markdown file and output its outline, stats, and analytics as JSON
    Inspect { input: PathBuf },
}

pub async fn run_cli() -> Result<()> {
    let cli = Cli::parse();

    match cli.command.unwrap_or(Commands::Serve {
        host: "127.0.0.1".to_string(),
        port: 3000,
        scripts_dir: PathBuf::from("scripts"),
        plugins_dir: PathBuf::from("plugins"),
        history_dir: None,
        auth_token: None,
    }) {
        Commands::Serve {
            host,
            port,
            scripts_dir,
            plugins_dir,
            history_dir,
            auth_token,
        } => {
            ensure_scripts_dir(&scripts_dir)
                .await
                .context("Failed to initialize scripts directory")?;
            ensure_plugins_dir(&plugins_dir)
                .await
                .context("Failed to initialize plugins directory")?;

            let mut state = AppState::new(scripts_dir.clone(), PathBuf::from("src/web"));
            state.plugins_dir = plugins_dir;
            if history_dir.is_some() {
                state.history_dir = history_dir;
            }
            // Copying an old history can take a while, so do it before anyone waits for a snapshot.
            match &state.history_dir {
                Some(dir) => match prepare_history(dir, &scripts_dir).await {
                    Ok(()) => println!("Snapshot history: {}", dir.display()),
                    Err(e) => eprintln!("md2script: snapshots stay out of Git history: {e:#}"),
                },
                None => eprintln!("md2script: no home folder; set --history-dir for Git history"),
            }
            if let Some(tok) = auth_token {
                state.auth_token = Some(tok);
            }
            let has_users = has_any_users(&scripts_dir)
                .await
                .context("Failed to read user accounts")?;
            let auth_enabled = state.auth_token.is_some() || has_users;
            let app = build_router(state.with_watcher());

            let addr: SocketAddr = format!("{}:{}", host, port)
                .parse()
                .context("Invalid host:port bind address")?;

            let listener = tokio::net::TcpListener::bind(addr)
                .await
                .with_context(|| format!("Could not bind to http://{}", addr))?;
            let local_addr = listener.local_addr()?;

            println!("md2script studio listening on http://{}", local_addr);
            println!("Workspace folder: {}", scripts_dir.display());
            if auth_enabled {
                println!("Authentication: ENABLED (multi-user accounts / Bearer token)");
            }
            axum::serve(
                listener,
                app.into_make_service_with_connect_info::<SocketAddr>(),
            )
            .await?;
        }
        Commands::Export {
            input,
            output,
            format,
            paper,
            mode,
            scene_numbers,
            scene_continued,
            no_title_page,
            no_contd,
            watermark,
            compare,
            lock_pages,
            no_justify_prose,
            revision_color,
            colored_pages,
            changed_pages_only,
            highlight_character,
            only_character,
        } => {
            let src = tokio::fs::read_to_string(&input)
                .await
                .with_context(|| format!("Failed to read {}", input.display()))?;
            let doc = parse_fountain(&src);

            let (baseline_opt, changed_set) = if let Some(comp_path) = compare {
                let old_src = tokio::fs::read_to_string(&comp_path)
                    .await
                    .with_context(|| format!("Failed to read baseline {}", comp_path.display()))?;
                let ch = compute_changed_lines(&old_src, &src);
                (Some(old_src), ch)
            } else {
                (None, HashSet::new())
            };

            let opts = LayoutOptions {
                paper_size: paper.into(),
                script_mode: mode.into(),
                include_title_page: !no_title_page,
                show_scene_numbers: scene_numbers,
                bold_scene_headings: true,
                auto_contd: !no_contd,
                scene_continued,
                watermark,
                revision_color,
                colored_pages,
                changed_pages_only,
                highlight_character,
                only_character,
                lock_pages,
                justify_prose: !no_justify_prose,
                ..Default::default()
            };

            let (ext, bytes) = match format {
                ExportFormatArg::Pdf => {
                    let anchors = match (&baseline_opt, opts.lock_pages) {
                        (Some(old_src), true) => compute_locked_page_anchors(old_src, &src, &opts),
                        _ => BTreeMap::new(),
                    };
                    let laid = layout_script_full(&doc, opts, &changed_set, &anchors);
                    let pdf = render_pdf_with_assets(&laid, input.parent());
                    println!(
                        "Layout: {} page(s), {} scene(s), ~{} min runtime ({} revised line(s))",
                        laid.stats.page_count,
                        laid.stats.scene_count,
                        laid.stats.estimated_minutes,
                        laid.changed_lines.len()
                    );
                    ("pdf", pdf)
                }
                ExportFormatArg::Epub => ("epub", export_epub(&doc)?),
                ExportFormatArg::Docx => ("docx", export_docx(&doc)?),
                ExportFormatArg::Fdx => ("fdx", export_fdx(&doc)?.into_bytes()),
                ExportFormatArg::Html => ("html", export_html(&src, opts).into_bytes()),
                ExportFormatArg::Rtf => ("rtf", export_rtf(&doc).into_bytes()),
                ExportFormatArg::Txt => ("txt", export_formatted_txt(&src, opts).into_bytes()),
                ExportFormatArg::Textbundle => ("textbundle.zip", export_textbundle(&src, None)?),
            };

            let out_path = output.unwrap_or_else(|| {
                let stem = input
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .map(sanitize_slug)
                    .unwrap_or_else(|| "screenplay".to_string());
                input.with_file_name(format!("{}.{}", stem, ext))
            });

            tokio::fs::write(&out_path, &bytes)
                .await
                .with_context(|| format!("Failed to write {}", out_path.display()))?;
            println!("Exported {} ({} bytes)", out_path.display(), bytes.len());
        }
        Commands::Melt { input, output } => {
            let raw = tokio::fs::read(&input)
                .await
                .with_context(|| format!("Failed to read {}", input.display()))?;
            let fname = input
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("input.pdf");
            let fountain = import_any_to_fountain(fname, &raw)?;

            let out_path = output.unwrap_or_else(|| {
                let stem = input
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .map(sanitize_slug)
                    .unwrap_or_else(|| "melted".to_string());
                input.with_file_name(format!("{}.fountain", stem))
            });
            tokio::fs::write(&out_path, &fountain).await?;
            println!(
                "Melted {} -> {} ({} bytes)",
                input.display(),
                out_path.display(),
                fountain.len()
            );
        }
        Commands::Report {
            input,
            kind,
            format,
            output,
            character,
        } => {
            let src = tokio::fs::read_to_string(&input).await?;
            let doc = parse_fountain(&src);
            let laid =
                layout_script_with_changed_set(&doc, LayoutOptions::default(), &HashSet::new());
            let analytics = analyze_script(&doc, &laid, &HashMap::new());
            let rkind = ReportKind::from_slug(&kind)
                .context("Invalid report kind (expected: scene, location, character, dialogue)")?;
            let rendered = generate_breakdown_report(
                rkind,
                &format,
                &doc,
                &laid,
                &analytics,
                character.as_deref(),
            );
            let out_path = output.unwrap_or_else(|| input.with_file_name(&rendered.filename));
            tokio::fs::write(&out_path, &rendered.bytes).await?;
            println!(
                "Generated report {} ({} bytes)",
                out_path.display(),
                rendered.bytes.len()
            );
        }
        Commands::Inspect { input } => {
            let src = tokio::fs::read_to_string(&input).await?;
            let doc = parse_fountain(&src);
            let laid =
                layout_script_with_changed_set(&doc, LayoutOptions::default(), &HashSet::new());
            let analytics = analyze_script(&doc, &laid, &HashMap::new());
            let summary = serde_json::json!({
                "title_page": laid.title_page,
                "outline": laid.outline,
                "stats": laid.stats,
                "analytics": analytics,
                "notes": laid.notes,
                "diagnostics": laid.diagnostics,
            });
            println!("{}", serde_json::to_string_pretty(&summary)?);
        }
    }

    Ok(())
}
