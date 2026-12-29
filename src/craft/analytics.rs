use crate::fountain::{DialoguePart, Document, Element, OutlineNode};
use crate::layout::LaidOutScript;
use crate::pdf::render_report_pdf;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NetworkNode {
    pub id: String,
    pub cues: usize,
    pub words: usize,
    pub scenes: usize,
    pub group: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NetworkEdge {
    pub source: String,
    pub target: String,
    pub shared_scenes: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PageBalancePoint {
    pub page: usize,
    pub action_lines: usize,
    pub dialogue_lines: usize,
    pub heading_lines: usize,
    pub white_space_pct: usize,
    pub tempo_score: usize, // 0..=100 Script Pulse rhythm score
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocationStat {
    pub location: String,
    pub env: String, // INT / EXT / I/E
    pub scene_count: usize,
    pub total_eighths: usize,
    pub formatted_eighths: String,
    pub scene_numbers: Vec<String>,
    pub single_use: bool,
    pub first_line: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocationTypoWarning {
    pub loc_a: String,
    pub loc_b: String,
    pub line_a: usize,
    pub line_b: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SceneColumn {
    pub number: String,
    pub title: String,
    pub page: usize,
    pub eighths: usize,
    pub line: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CharacterMatrixRow {
    pub character: String,
    pub group: String,
    pub presence: Vec<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GroupShare {
    pub group: String,
    pub character_count: usize,
    pub cues: usize,
    pub words: usize,
    pub word_pct: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WriterLint {
    pub kind: String,
    pub message: String,
    pub line: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BreakdownItem {
    pub category: String,
    pub item: String,
    pub scene_number: String,
    pub scene_heading: String,
    pub page: usize,
    pub line: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScreenplayAnalytics {
    pub network_nodes: Vec<NetworkNode>,
    pub network_edges: Vec<NetworkEdge>,
    pub page_balance: Vec<PageBalancePoint>,
    pub locations: Vec<LocationStat>,
    pub location_warnings: Vec<LocationTypoWarning>,
    pub matrix_scenes: Vec<SceneColumn>,
    pub character_matrix: Vec<CharacterMatrixRow>,
    pub representation: Vec<GroupShare>,
    pub writer_lints: Vec<WriterLint>,
    #[serde(default)]
    pub breakdown_items: Vec<BreakdownItem>,
}

pub fn format_eighths(e: usize) -> String {
    if e == 0 {
        return "0".to_string();
    }
    let pages = e / 8;
    let rem = e % 8;
    match (pages, rem) {
        (0, r) => format!("{}/8", r),
        (p, 0) => format!("{}", p),
        (p, r) => format!("{} {}/8", p, r),
    }
}

/// Compute screenplay pacing, dialogue network, location, and representation analytics.
pub fn analyze_script(
    doc: &Document,
    laid: &LaidOutScript,
    character_groups: &HashMap<String, String>,
) -> ScreenplayAnalytics {
    // 1. Flatten all scenes from hierarchical outline
    let mut flat_scenes: Vec<&OutlineNode> = Vec::new();
    collect_scenes(&laid.outline, &mut flat_scenes);

    let matrix_scenes: Vec<SceneColumn> = flat_scenes
        .iter()
        .enumerate()
        .map(|(i, s)| SceneColumn {
            number: s
                .scene_number
                .clone()
                .unwrap_or_else(|| (i + 1).to_string()),
            title: s.title.clone(),
            page: s.page,
            eighths: s.eighths,
            line: s.line,
        })
        .collect();

    // 2. Who Talks With Whom network + Character Presence Matrix + Representation shares
    let mut edge_counts: BTreeMap<(&str, &str), usize> = BTreeMap::new();
    let mut sorted_chars: Vec<&str> = Vec::new();
    for s in &flat_scenes {
        sorted_chars.clear();
        sorted_chars.extend(s.characters.iter().map(String::as_str));
        sorted_chars.sort_unstable();
        sorted_chars.dedup();
        for i in 0..sorted_chars.len() {
            for j in (i + 1)..sorted_chars.len() {
                *edge_counts
                    .entry((sorted_chars[i], sorted_chars[j]))
                    .or_insert(0) += 1;
            }
        }
    }

    let lookup_group = |name: &str| -> String {
        character_groups
            .get(&name.to_ascii_uppercase())
            .cloned()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "Unspecified".to_string())
    };

    let network_nodes: Vec<NetworkNode> = laid
        .stats
        .characters
        .iter()
        .map(|c| NetworkNode {
            id: c.name.clone(),
            cues: c.cues,
            words: c.words,
            scenes: c.scenes,
            group: lookup_group(&c.name),
        })
        .collect();

    let network_edges: Vec<NetworkEdge> = edge_counts
        .into_iter()
        .map(|((source, target), shared_scenes)| NetworkEdge {
            source: source.to_string(),
            target: target.to_string(),
            shared_scenes,
        })
        .collect();

    let scene_char_sets: Vec<HashSet<&str>> = flat_scenes
        .iter()
        .map(|s| s.characters.iter().map(String::as_str).collect())
        .collect();

    let character_matrix: Vec<CharacterMatrixRow> = laid
        .stats
        .characters
        .iter()
        .take(25)
        .map(|c| {
            let presence = scene_char_sets
                .iter()
                .map(|set| set.contains(c.name.as_str()))
                .collect();
            CharacterMatrixRow {
                character: c.name.clone(),
                group: lookup_group(&c.name),
                presence,
            }
        })
        .collect();

    // Representation breakdown by group (Gender / Role tags)
    let total_dial_words = laid
        .stats
        .characters
        .iter()
        .map(|c| c.words)
        .sum::<usize>()
        .max(1);
    let mut group_agg: BTreeMap<String, (usize, usize, usize)> = BTreeMap::new();
    for c in &laid.stats.characters {
        let g = lookup_group(&c.name);
        let entry = group_agg.entry(g).or_insert((0, 0, 0));
        entry.0 += 1;
        entry.1 += c.cues;
        entry.2 += c.words;
    }
    let mut representation: Vec<GroupShare> = group_agg
        .into_iter()
        .map(|(group, (character_count, cues, words))| GroupShare {
            group,
            character_count,
            cues,
            words,
            word_pct: ((words as f32 / total_dial_words as f32) * 1000.0).round() / 10.0,
        })
        .collect();
    representation.sort_by_key(|a| std::cmp::Reverse(a.words));

    // 3. Per-Page Action vs. Dialogue Balance & Script Pulse Tempo
    let max_rows = laid.options.paper_size.lines_per_page().max(1);
    let mut page_balance = Vec::new();
    for page in &laid.pages {
        if page.is_title_page {
            continue;
        }
        let mut action_lines = 0usize;
        let mut dialogue_lines = 0usize;
        let mut heading_lines = 0usize;
        let mut char_cues = 0usize;

        for run in &page.runs {
            match run.role.as_str() {
                "action" | "centered" | "transition" => action_lines += 1,
                "dialogue"
                | "parenthetical"
                | "lyric"
                | "dual_left_dialogue"
                | "dual_right_dialogue" => dialogue_lines += 1,
                "character" | "dual_left_character" | "dual_right_character" => {
                    char_cues += 1;
                    dialogue_lines += 1;
                }
                "scene_heading" => heading_lines += 1,
                _ => {}
            }
        }

        let occupied = (action_lines + dialogue_lines + heading_lines).min(max_rows);
        let white_space_pct = ((max_rows - occupied) * 100) / max_rows;
        // Tempo pulse: higher scene cuts + rapid back-and-forth cues + crisp whitespace = higher pulse
        let raw_tempo =
            35 + (heading_lines * 16) + (char_cues * 5) + (white_space_pct / 3) - (occupied / 3);
        let tempo_score = raw_tempo.clamp(12, 98);

        page_balance.push(PageBalancePoint {
            page: page.page_number,
            action_lines,
            dialogue_lines,
            heading_lines,
            white_space_pct,
            tempo_score,
        });
    }

    // 4. Location Distribution + Fuzzy Near-Duplicate Typo Detector
    let mut loc_map: BTreeMap<String, LocationStat> = BTreeMap::new();
    for (idx, s) in flat_scenes.iter().enumerate() {
        if s.omitted {
            continue;
        }
        let (env, loc_name) = parse_location_base(&s.title);
        let key = format!("{}: {}", env, loc_name);
        let snum = s
            .scene_number
            .clone()
            .unwrap_or_else(|| (idx + 1).to_string());
        let entry = loc_map.entry(key).or_insert_with(|| LocationStat {
            location: loc_name,
            env,
            scene_count: 0,
            total_eighths: 0,
            formatted_eighths: String::new(),
            scene_numbers: Vec::new(),
            single_use: true,
            first_line: s.line,
        });
        entry.scene_count += 1;
        entry.total_eighths += s.eighths;
        entry.scene_numbers.push(snum);
    }

    let mut locations: Vec<LocationStat> = loc_map
        .into_values()
        .map(|mut l| {
            l.single_use = l.scene_count == 1;
            l.formatted_eighths = format_eighths(l.total_eighths);
            l
        })
        .collect();
    locations.sort_by(|a, b| {
        b.total_eighths
            .cmp(&a.total_eighths)
            .then_with(|| b.scene_count.cmp(&a.scene_count))
            .then_with(|| a.location.cmp(&b.location))
    });

    let normalized_locs: Vec<String> = locations
        .iter()
        .map(|l| normalize_loc_for_typo(&l.location))
        .collect();
    let mut location_warnings = Vec::new();
    'outer: for i in 0..locations.len() {
        let a = &locations[i];
        if a.location.len() < 5 {
            continue;
        }
        let norm_a = &normalized_locs[i];
        for j in (i + 1)..locations.len() {
            let b = &locations[j];
            if b.location.len() < 5 || a.location == b.location {
                continue;
            }
            let norm_b = &normalized_locs[j];
            if norm_a.len().abs_diff(norm_b.len()) > 2 {
                continue;
            }
            if norm_a == norm_b || (norm_a.len() >= 7 && levenshtein(norm_a, norm_b) <= 2) {
                location_warnings.push(LocationTypoWarning {
                    loc_a: a.location.clone(),
                    loc_b: b.location.clone(),
                    line_a: a.first_line,
                    line_b: b.first_line,
                });
                if location_warnings.len() >= 15 {
                    break 'outer;
                }
            }
        }
    }

    // 5. Writer Readability, Cliché & Pacing Lints + Department Breakdown Tags
    let writer_lints = collect_writer_lints(doc);
    let breakdown_items = extract_breakdown_items(&flat_scenes);

    ScreenplayAnalytics {
        network_nodes,
        network_edges,
        page_balance,
        locations,
        location_warnings,
        matrix_scenes,
        character_matrix,
        representation,
        writer_lints,
        breakdown_items,
    }
}

fn canonical_breakdown_category(prefix: &str) -> Option<&'static str> {
    match prefix.trim().to_ascii_lowercase().as_str() {
        "prop" | "props" => Some("Props"),
        "vfx" | "visual fx" => Some("VFX"),
        "sfx" | "sound" => Some("SFX"),
        "wardrobe" | "costume" | "costumes" => Some("Wardrobe"),
        "stunt" | "stunts" => Some("Stunts"),
        "makeup" | "hair" => Some("Makeup/Hair"),
        "vehicle" | "vehicles" => Some("Vehicles"),
        "extras" | "bg" | "background" => Some("Extras"),
        "animal" | "animals" => Some("Animals"),
        "set" | "art" | "set dressing" => Some("Set Dressing"),
        _ => None,
    }
}

fn extract_breakdown_items(flat_scenes: &[&OutlineNode]) -> Vec<BreakdownItem> {
    let mut items = Vec::new();
    for (idx, scene) in flat_scenes.iter().enumerate() {
        if scene.omitted {
            continue;
        }
        let snum = scene
            .scene_number
            .clone()
            .unwrap_or_else(|| (idx + 1).to_string());
        for raw_note in &scene.notes {
            let Some((raw_cat, raw_vals)) = raw_note.split_once(':') else {
                continue;
            };
            let Some(category) = canonical_breakdown_category(raw_cat) else {
                continue;
            };
            for piece in raw_vals.split(',') {
                let clean = piece.trim();
                if clean.is_empty() {
                    continue;
                }
                let already = items.iter().any(|b: &BreakdownItem| {
                    b.scene_number == snum
                        && b.category == category
                        && b.item.eq_ignore_ascii_case(clean)
                });
                if !already {
                    items.push(BreakdownItem {
                        category: category.to_string(),
                        item: clean.to_string(),
                        scene_number: snum.clone(),
                        scene_heading: scene.title.clone(),
                        page: scene.page,
                        line: scene.line,
                    });
                }
            }
        }
    }
    items
}

fn collect_scenes<'a>(nodes: &'a [OutlineNode], out: &mut Vec<&'a OutlineNode>) {
    for n in nodes {
        if n.kind == "scene" {
            out.push(n);
        }
        if !n.children.is_empty() {
            collect_scenes(&n.children, out);
        }
    }
}

fn parse_location_base(slug: &str) -> (String, String) {
    let trimmed = slug.trim();
    let upper = trimmed.to_ascii_uppercase();
    let prefixes = [
        ("INT./EXT.", "I/E"),
        ("INT/EXT.", "I/E"),
        ("INT/EXT", "I/E"),
        ("I/E.", "I/E"),
        ("I/E", "I/E"),
        ("INT.", "INT"),
        ("EXT.", "EXT"),
        ("EST.", "EXT"),
    ];
    let mut env = "OTHER".to_string();
    let mut rest = upper.as_str();
    for (p, tag) in prefixes {
        if let Some(stripped) = upper.strip_prefix(p) {
            env = tag.to_string();
            rest = stripped.trim();
            break;
        }
    }
    // Strip trailing ` - DAY` / ` - NIGHT` / ` - CONTINUOUS`
    let loc = match rest.rfind(" - ") {
        Some(idx) => rest[..idx].trim(),
        None => rest.trim(),
    };
    (
        env,
        if loc.is_empty() {
            upper
        } else {
            loc.to_string()
        },
    )
}

fn normalize_loc_for_typo(s: &str) -> String {
    let stripped = s
        .strip_prefix("THE ")
        .or_else(|| s.strip_prefix("A "))
        .unwrap_or(s);
    stripped
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect()
}

fn levenshtein(a: &str, b: &str) -> usize {
    let ca: Vec<char> = a.chars().collect();
    let cb: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=cb.len()).collect();
    let mut curr = vec![0usize; cb.len() + 1];
    for (i, &ach) in ca.iter().enumerate() {
        curr[0] = i + 1;
        for (j, &bch) in cb.iter().enumerate() {
            let cost = usize::from(ach != bch);
            curr[j + 1] = (prev[j + 1] + 1).min(curr[j] + 1).min(prev[j] + cost);
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    prev[cb.len()]
}

fn collect_writer_lints(doc: &Document) -> Vec<WriterLint> {
    let mut lints = Vec::new();
    let weasels = [
        (
            "we see",
            "Camera/audience phrasing ('we see') — consider direct visual action",
        ),
        (
            "we hear",
            "Audience phrasing ('we hear') — describe the sound directly",
        ),
        (
            "suddenly",
            "Filler adverb ('suddenly') weakens immediate action verbs",
        ),
        (
            "begins to",
            "Weak progressive ('begins to') — prefer direct present-tense verb",
        ),
        (
            "starts to",
            "Weak progressive ('starts to') — prefer direct present-tense verb",
        ),
    ];

    for el in &doc.elements {
        match el {
            Element::Action { text, line, .. } => {
                if text.chars().count() > 300 {
                    lints.push(WriterLint {
                        kind: "pacing".into(),
                        message:
                            "Dense action block (>5 lines) — split with a beat for faster read"
                                .into(),
                        line: *line,
                    });
                }
                let lower = text.to_ascii_lowercase();
                for (phrase, msg) in weasels {
                    if lower.contains(phrase) {
                        lints.push(WriterLint {
                            kind: "style".into(),
                            message: msg.into(),
                            line: *line,
                        });
                    }
                }
            }
            Element::Dialogue(d) => {
                let speech_chars: usize = d
                    .parts
                    .iter()
                    .map(|p| match p {
                        DialoguePart::Speech { text, .. } => text.chars().count(),
                        _ => 0,
                    })
                    .sum();
                if speech_chars > 460 {
                    lints.push(WriterLint {
                        kind: "monologue".into(),
                        message: format!(
                            "Long uninterrupted monologue for {} (>13 lines)",
                            d.base_name
                        ),
                        line: d.line,
                    });
                }
            }
            _ => {}
        }
        if lints.len() >= 40 {
            break;
        }
    }
    lints
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReportKind {
    Scene,
    Location,
    Character,
    Dialogue,
    Breakdown,
}

impl ReportKind {
    pub fn from_slug(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "scene" | "scenes" => Some(Self::Scene),
            "location" | "locations" => Some(Self::Location),
            "character" | "characters" | "cast" => Some(Self::Character),
            "dialogue" => Some(Self::Dialogue),
            "breakdown" | "elements" | "props" | "tags" => Some(Self::Breakdown),
            _ => None,
        }
    }
}

pub struct RenderedReport {
    pub content_type: &'static str,
    pub filename: String,
    pub bytes: Vec<u8>,
}

/// Generate Assistant Director and production breakdown reports in PDF, CSV, or JSON.
pub fn generate_breakdown_report(
    kind: ReportKind,
    format: &str,
    doc: &Document,
    laid: &LaidOutScript,
    analytics: &ScreenplayAnalytics,
    character_filter: Option<&str>,
) -> RenderedReport {
    let title = doc
        .title_value("title")
        .map(|t| {
            crate::fountain::parse_inline_spans(&t)
                .into_iter()
                .map(|s| s.text)
                .collect::<String>()
        })
        .unwrap_or_else(|| "Screenplay".to_string());
    let slug = crate::fountain::sanitize_slug(&title);

    let mut flat_scenes: Vec<&OutlineNode> = Vec::new();
    collect_scenes(&laid.outline, &mut flat_scenes);

    match (kind, format.to_ascii_lowercase().as_str()) {
        (ReportKind::Scene, "csv") => {
            let mut csv = String::from("Scene,INT_EXT,Heading,Time,Page,Eighths,Characters\n");
            for (i, s) in flat_scenes.iter().enumerate() {
                let num = s
                    .scene_number
                    .clone()
                    .unwrap_or_else(|| (i + 1).to_string());
                csv.push_str(&format!(
                    "{},{},{},{},{},{},{}\n",
                    csv_cell(&num),
                    csv_cell(s.location_type.as_deref().unwrap_or("")),
                    csv_cell(&s.title),
                    csv_cell(s.time_of_day.as_deref().unwrap_or("")),
                    s.page,
                    csv_cell(&format_eighths(s.eighths)),
                    csv_cell(&s.characters.join("; "))
                ));
            }
            RenderedReport {
                content_type: "text/csv; charset=utf-8",
                filename: format!("{}-scene-report.csv", slug),
                bytes: csv.into_bytes(),
            }
        }
        (ReportKind::Location, "csv") => {
            let mut csv = String::from("Environment,Location,Scenes,Total_Eighths,Scene_Numbers\n");
            for l in &analytics.locations {
                csv.push_str(&format!(
                    "{},{},{},{},{}\n",
                    csv_cell(&l.env),
                    csv_cell(&l.location),
                    l.scene_count,
                    csv_cell(&l.formatted_eighths),
                    csv_cell(&l.scene_numbers.join("; "))
                ));
            }
            RenderedReport {
                content_type: "text/csv; charset=utf-8",
                filename: format!("{}-location-report.csv", slug),
                bytes: csv.into_bytes(),
            }
        }
        (ReportKind::Character, "csv") => {
            let mut csv = String::from("Character,Group,Cues,Speech_Lines,Words,Scenes\n");
            for c in &laid.stats.characters {
                let grp = analytics
                    .network_nodes
                    .iter()
                    .find(|n| n.id == c.name)
                    .map(|n| n.group.as_str())
                    .unwrap_or("Unspecified");
                csv.push_str(&format!(
                    "{},{},{},{},{},{}\n",
                    csv_cell(&c.name),
                    csv_cell(grp),
                    c.cues,
                    c.lines,
                    c.words,
                    c.scenes
                ));
            }
            RenderedReport {
                content_type: "text/csv; charset=utf-8",
                filename: format!("{}-character-report.csv", slug),
                bytes: csv.into_bytes(),
            }
        }
        (ReportKind::Dialogue, "csv") => {
            let want = character_filter.map(|s| s.trim().to_ascii_uppercase());
            let mut csv = String::from("Line,Character,Speech\n");
            for el in &doc.elements {
                let mut push_d = |d: &crate::fountain::DialogueBlock| {
                    if let Some(ref w) = want
                        && !w.is_empty()
                        && d.base_name.to_ascii_uppercase() != *w
                    {
                        return;
                    }
                    let txt: Vec<&str> = d
                        .parts
                        .iter()
                        .filter_map(|p| match p {
                            DialoguePart::Speech { text, .. } => Some(text.as_str()),
                            _ => None,
                        })
                        .collect();
                    csv.push_str(&format!(
                        "{},{},{}\n",
                        d.line,
                        csv_cell(&d.base_name),
                        csv_cell(&txt.join(" "))
                    ));
                };
                match el {
                    Element::Dialogue(d) => push_d(d),
                    Element::DualDialogue { left, right, .. } => {
                        push_d(left);
                        push_d(right);
                    }
                    _ => {}
                }
            }
            RenderedReport {
                content_type: "text/csv; charset=utf-8",
                filename: format!("{}-dialogue-report.csv", slug),
                bytes: csv.into_bytes(),
            }
        }
        (ReportKind::Breakdown, "csv") => {
            let mut csv = String::from("Category,Element,Scene,Heading,Page,Line\n");
            for item in &analytics.breakdown_items {
                csv.push_str(&format!(
                    "{},{},{},{},{},{}\n",
                    csv_cell(&item.category),
                    csv_cell(&item.item),
                    csv_cell(&item.scene_number),
                    csv_cell(&item.scene_heading),
                    item.page,
                    item.line
                ));
            }
            RenderedReport {
                content_type: "text/csv; charset=utf-8",
                filename: format!("{}-breakdown-report.csv", slug),
                bytes: csv.into_bytes(),
            }
        }
        (_, "json") => {
            let json = serde_json::to_vec_pretty(analytics).unwrap_or_default();
            RenderedReport {
                content_type: "application/json",
                filename: format!("{}-analytics.json", slug),
                bytes: json,
            }
        }
        // Default: Printable Vector PDF Breakdown Report
        _ => {
            let (rep_title, lines) = match kind {
                ReportKind::Scene => {
                    let mut rows = vec![
                        format!(
                            "{:<6} {:<5} {:<36} {:>4} {:>7}",
                            "SCN#", "ENV", "SCENE HEADING", "PAGE", "1/8THS"
                        ),
                        "-".repeat(66),
                    ];
                    for (i, s) in flat_scenes.iter().enumerate() {
                        let num = s
                            .scene_number
                            .clone()
                            .unwrap_or_else(|| (i + 1).to_string());
                        let h = truncate_col(&s.title, 36);
                        rows.push(format!(
                            "{:<6} {:<5} {:<36} {:>4} {:>7}",
                            truncate_col(&num, 6),
                            truncate_col(s.location_type.as_deref().unwrap_or("-"), 5),
                            h,
                            s.page,
                            format_eighths(s.eighths)
                        ));
                        if !s.characters.is_empty() {
                            rows.push(format!(
                                "             Cast: {}",
                                truncate_col(&s.characters.join(", "), 48)
                            ));
                        }
                    }
                    (format!("SCENE BREAKDOWN — {}", title), rows)
                }
                ReportKind::Location => {
                    let mut rows = vec![
                        format!(
                            "{:<5} {:<36} {:>6} {:>8} {:<10}",
                            "ENV", "LOCATION SET", "SCENES", "1/8THS", "SCN LIST"
                        ),
                        "-".repeat(68),
                    ];
                    for l in &analytics.locations {
                        rows.push(format!(
                            "{:<5} {:<36} {:>6} {:>8} {:<10}",
                            truncate_col(&l.env, 5),
                            truncate_col(&l.location, 36),
                            l.scene_count,
                            l.formatted_eighths,
                            truncate_col(&l.scene_numbers.join(","), 10)
                        ));
                    }
                    (format!("LOCATION SCHEDULE REPORT — {}", title), rows)
                }
                ReportKind::Character => {
                    let mut rows = vec![
                        format!(
                            "{:<24} {:<14} {:>6} {:>7} {:>7}",
                            "CHARACTER", "GROUP", "CUES", "WORDS", "SCENES"
                        ),
                        "-".repeat(66),
                    ];
                    for c in &laid.stats.characters {
                        let grp = analytics
                            .network_nodes
                            .iter()
                            .find(|n| n.id == c.name)
                            .map(|n| n.group.as_str())
                            .unwrap_or("Unspecified");
                        rows.push(format!(
                            "{:<24} {:<14} {:>6} {:>7} {:>7}",
                            truncate_col(&c.name, 24),
                            truncate_col(grp, 14),
                            c.cues,
                            c.words,
                            c.scenes
                        ));
                    }
                    (format!("CHARACTER BREAKDOWN REPORT — {}", title), rows)
                }
                ReportKind::Dialogue => {
                    let want = character_filter.map(|s| s.trim().to_ascii_uppercase());
                    let mut rows = Vec::new();
                    for el in &doc.elements {
                        let mut push_d = |d: &crate::fountain::DialogueBlock| {
                            if let Some(ref w) = want
                                && !w.is_empty()
                                && d.base_name.to_ascii_uppercase() != *w
                            {
                                return;
                            }
                            rows.push(format!("=== {} (Ln {}) ===", d.character, d.line));
                            for p in &d.parts {
                                if let DialoguePart::Speech { text, .. } = p {
                                    for chunk in wrap_plain(text, 64) {
                                        rows.push(format!("  {}", chunk));
                                    }
                                }
                            }
                            rows.push(String::new());
                        };
                        match el {
                            Element::Dialogue(d) => push_d(d),
                            Element::DualDialogue { left, right, .. } => {
                                push_d(left);
                                push_d(right);
                            }
                            _ => {}
                        }
                    }
                    (format!("DIALOGUE CONTINUITY REPORT — {}", title), rows)
                }
                ReportKind::Breakdown => {
                    let mut rows = vec![
                        format!(
                            "{:<14} {:<24} {:<6} {:>4} {:<16}",
                            "DEPARTMENT", "ELEMENT", "SCN#", "PAGE", "HEADING"
                        ),
                        "-".repeat(68),
                    ];
                    for b in &analytics.breakdown_items {
                        rows.push(format!(
                            "{:<14} {:<24} {:<6} {:>4} {:<16}",
                            truncate_col(&b.category, 14),
                            truncate_col(&b.item, 24),
                            truncate_col(&b.scene_number, 6),
                            b.page,
                            truncate_col(&b.scene_heading, 16)
                        ));
                    }
                    if analytics.breakdown_items.is_empty() {
                        rows.push(
                            "No inline breakdown tags found (use [[prop: ...]], [[vfx: ...]], [[wardrobe: ...]])."
                                .to_string(),
                        );
                    }
                    (format!("DEPARTMENT BREAKDOWN SCHEDULE — {}", title), rows)
                }
            };

            let sub = format!(
                "{} pages · {} scenes · ~{} min est. runtime",
                laid.stats.page_count, laid.stats.scene_count, laid.stats.estimated_minutes
            );
            let pdf = render_report_pdf(&rep_title, &sub, &lines);
            RenderedReport {
                content_type: "application/pdf",
                filename: format!("{}-report.pdf", slug),
                bytes: pdf,
            }
        }
    }
}

fn csv_cell(s: &str) -> String {
    if s.contains(',') || s.contains('"') || s.contains('\n') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

fn truncate_col(s: &str, max: usize) -> String {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() <= max {
        s.to_string()
    } else {
        chars[..max.saturating_sub(1)].iter().collect::<String>() + "…"
    }
}

fn wrap_plain(s: &str, width: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for w in s.split_whitespace() {
        if !cur.is_empty() && cur.len() + 1 + w.len() > width {
            out.push(std::mem::take(&mut cur));
        }
        if !cur.is_empty() {
            cur.push(' ');
        }
        cur.push_str(w);
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}
