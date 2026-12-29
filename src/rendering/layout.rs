use crate::fountain::{
    Diagnostic, DialogueBlock, DialoguePart, Document, Element, InlineNote, OutlineNode,
    ScriptStats, TextSpan, TitleEntry, build_outline_and_stats, normalize_newlines,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

pub const FONT_SIZE_PT: f32 = 12.0;
pub const CHAR_WIDTH_PT: f32 = 7.2; // 10 CPI Courier at 12pt
pub const LINE_HEIGHT_PT: f32 = 12.0; // 6 LPI

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum PaperSize {
    #[default]
    Letter,
    A4,
}

impl PaperSize {
    pub fn dimensions_pt(self) -> (f32, f32) {
        match self {
            PaperSize::Letter => (612.0, 792.0),
            PaperSize::A4 => (595.28, 841.89),
        }
    }

    pub fn lines_per_page(self) -> usize {
        match self {
            PaperSize::Letter => 54,
            PaperSize::A4 => 58,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum FontFamily {
    #[default]
    Courier,
    Times,
    Helvetica,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ScriptMode {
    #[default]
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

impl ScriptMode {
    pub fn font_family(self) -> FontFamily {
        match self {
            ScriptMode::Novel | ScriptMode::MlaPaper => FontFamily::Times,
            ScriptMode::Treatment
            | ScriptMode::GraphicNovel
            | ScriptMode::PitchDeck
            | ScriptMode::GeneralMarkdown => FontFamily::Helvetica,
            _ => FontFamily::Courier,
        }
    }

    pub fn is_prose_mode(self) -> bool {
        matches!(
            self,
            ScriptMode::Treatment
                | ScriptMode::Novel
                | ScriptMode::Manuscript
                | ScriptMode::PitchDeck
                | ScriptMode::MlaPaper
                | ScriptMode::GeneralMarkdown
        )
    }

    pub fn base_font_size(self) -> f32 {
        match self {
            ScriptMode::Treatment | ScriptMode::GeneralMarkdown | ScriptMode::PitchDeck => 11.0,
            _ => 12.0,
        }
    }

    pub fn line_leading(self) -> f32 {
        match self {
            ScriptMode::Manuscript | ScriptMode::MlaPaper => 24.0, // Double-spaced submissions
            ScriptMode::Novel => 15.5,
            ScriptMode::Treatment | ScriptMode::GeneralMarkdown | ScriptMode::PitchDeck => 15.0,
            _ => 12.0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustomPdfPage {
    pub id: String,
    pub title: String,
    pub position: String, // "before_script" | "after_script"
    pub content: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct LayoutOptions {
    pub paper_size: PaperSize,
    pub script_mode: ScriptMode,
    pub include_title_page: bool,
    pub show_scene_numbers: bool,
    pub bold_scene_headings: bool,
    pub auto_contd: bool,
    pub scene_continued: bool,
    pub include_sections: bool,
    pub include_synopses: bool,
    pub include_notes: bool,
    pub revision_color: Option<String>,
    pub revision_date: Option<String>,
    pub colored_pages: bool,
    pub changed_pages_only: bool,
    pub locked_pages_threshold: Option<usize>,
    pub watermark: Option<String>,
    pub only_scenes: Vec<String>,
    pub only_character: Option<String>,
    pub highlight_character: Option<String>,
    #[serde(default)]
    pub lock_pages: bool,
    #[serde(default = "default_true_bool")]
    pub justify_prose: bool,
    #[serde(default = "default_true_bool")]
    pub hyphenate_prose: bool,
    #[serde(default)]
    pub custom_pages: Vec<CustomPdfPage>,
}

fn default_true_bool() -> bool {
    true
}

impl Default for LayoutOptions {
    fn default() -> Self {
        Self {
            paper_size: PaperSize::Letter,
            script_mode: ScriptMode::Screenplay,
            include_title_page: true,
            show_scene_numbers: false,
            bold_scene_headings: true,
            auto_contd: true,
            scene_continued: false,
            include_sections: false,
            include_synopses: false,
            include_notes: false,
            revision_color: None,
            revision_date: None,
            colored_pages: false,
            changed_pages_only: bool::default(),
            locked_pages_threshold: None,
            watermark: None,
            only_scenes: Vec::new(),
            only_character: None,
            highlight_character: None,
            lock_pages: false,
            justify_prose: true,
            hyphenate_prose: true,
            custom_pages: Vec::new(),
        }
    }
}

fn is_false_bool(b: &bool) -> bool {
    !*b
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PositionedRun {
    pub x_pt: f32,
    pub y_pt: f32,
    pub role: String,
    pub spans: Vec<TextSpan>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_line: Option<usize>,
    #[serde(default, skip_serializing_if = "is_false_bool")]
    pub revised: bool,
    #[serde(default, skip_serializing_if = "is_false_bool")]
    pub highlighted: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speaker: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_size_pt: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub justify_width_pt: Option<f32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PositionedImage {
    pub x_pt: f32,
    pub y_pt: f32, // top of image from top of page
    pub width_pt: f32,
    pub height_pt: f32,
    pub src: String,
    pub alt: String,
}

impl PositionedRun {
    pub fn basic(
        x_pt: f32,
        y_pt: f32,
        role: impl Into<String>,
        spans: Vec<TextSpan>,
        source_line: Option<usize>,
    ) -> Self {
        Self {
            x_pt,
            y_pt,
            role: role.into(),
            spans,
            source_line,
            revised: false,
            highlighted: false,
            speaker: None,
            font_size_pt: None,
            justify_width_pt: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LaidOutPage {
    pub page_number: usize,
    pub display_number: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub header_label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revision_label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paper_tint: Option<String>,
    #[serde(default, skip_serializing_if = "is_false_bool")]
    pub has_revisions: bool,
    #[serde(default, skip_serializing_if = "is_false_bool")]
    pub is_title_page: bool,
    #[serde(default, skip_serializing_if = "is_false_bool")]
    pub is_custom_page: bool,
    #[serde(default)]
    pub font_family: FontFamily,
    pub width_pt: f32,
    pub height_pt: f32,
    pub runs: Vec<PositionedRun>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub images: Vec<PositionedImage>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BookmarkEntry {
    pub title: String,
    pub pdf_page_index: usize,
    pub y_top_pt: f32,
    pub depth: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LaidOutScript {
    pub title_page: Vec<TitleEntry>,
    pub pages: Vec<LaidOutPage>,
    pub outline: Vec<OutlineNode>,
    pub stats: ScriptStats,
    pub notes: Vec<InlineNote>,
    pub diagnostics: Vec<Diagnostic>,
    pub bookmarks: Vec<BookmarkEntry>,
    pub changed_lines: Vec<usize>,
    pub options: LayoutOptions,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct CharStyle {
    bold: bool,
    italic: bool,
    underline: bool,
}

/// Adobe Standard Type1 AFM glyph width in 1/1000 em units for Courier, Times-Roman, and Helvetica.
pub fn glyph_width_thousandths(ch: char, family: FontFamily, bold: bool) -> u16 {
    if family == FontFamily::Courier {
        return 600;
    }
    let code = ch as u32;
    match family {
        FontFamily::Courier => 600,
        FontFamily::Helvetica => match ch {
            ' ' => 278,
            '!' | 'i' | 'l' | '\'' | '|' => {
                if bold {
                    278
                } else {
                    222
                }
            }
            'I' | 'j' | '.' | ',' | ':' | ';' | '/' => 278,
            'f' | 't' | 'r' | '(' | ')' | '[' | ']' | '-' => {
                if bold {
                    333
                } else {
                    315
                }
            }
            's' | 'c' | 'z' | 'v' | 'x' | 'y' | 'k' | 'J' => 500,
            'a' | 'b' | 'd' | 'e' | 'g' | 'h' | 'n' | 'o' | 'p' | 'q' | 'u' | '0'..='9' => {
                if bold {
                    611
                } else {
                    556
                }
            }
            'F' | 'L' | 'E' | 'P' | 'S' | 'T' | 'Z' => 611,
            'A' | 'B' | 'C' | 'D' | 'H' | 'K' | 'N' | 'R' | 'U' | 'V' | 'X' | 'Y' | 'w' => 700,
            'G' | 'O' | 'Q' | 'M' => 778,
            'm' => {
                if bold {
                    889
                } else {
                    833
                }
            }
            'W' => 944,
            '—' => 1000,
            '–' => 556,
            _ if code < 128 => 556,
            _ => crate::ttf_img::TrueTypeFont::load_for_style(family, bold, false)
                .map(|t| t.char_width_thousandths(ch))
                .unwrap_or(580),
        },
        FontFamily::Times => match ch {
            ' ' | '.' | ',' | ':' | ';' => 250,
            '!' | 'i' | 'l' | 'j' | '\'' | '|' => 278,
            'f' | 't' | '(' | ')' | '[' | ']' | '-' | 'I' => 333,
            'r' | 's' => 389,
            'a' | 'c' | 'e' | 'z' => 444,
            'b'
            | 'd'
            | 'g'
            | 'h'
            | 'k'
            | 'n'
            | 'o'
            | 'p'
            | 'q'
            | 'u'
            | 'v'
            | 'x'
            | 'y'
            | '0'..='9' => 500,
            'E' | 'F' | 'L' | 'P' | 'S' | 'T' | 'Z' => 611,
            'B' | 'C' | 'R' => 667,
            'A' | 'D' | 'G' | 'H' | 'K' | 'N' | 'O' | 'Q' | 'U' | 'V' | 'X' | 'Y' | 'w' => 722,
            'm' => 778,
            'M' => 889,
            'W' => 944,
            '—' => 1000,
            '–' => 500,
            _ if code < 128 => 500,
            _ => crate::ttf_img::TrueTypeFont::load_for_style(family, bold, false)
                .map(|t| t.char_width_thousandths(ch))
                .unwrap_or(520),
        },
    }
}

pub fn span_width_pt(span: &TextSpan, family: FontFamily, font_size_pt: f32) -> f32 {
    span.text
        .chars()
        .map(|c| (glyph_width_thousandths(c, family, span.bold) as f32 / 1000.0) * font_size_pt)
        .sum()
}

pub fn spans_width_pt(spans: &[TextSpan], family: FontFamily, font_size_pt: f32) -> f32 {
    spans
        .iter()
        .map(|s| span_width_pt(s, family, font_size_pt))
        .sum()
}

pub fn compute_changed_lines(old_src: &str, new_src: &str) -> HashSet<usize> {
    let old_norm = normalize_newlines(old_src);
    let new_norm = normalize_newlines(new_src);
    let a: Vec<&str> = old_norm.split('\n').map(str::trim).collect();
    let b: Vec<&str> = new_norm.split('\n').map(str::trim).collect();

    let n = a.len();
    let m = b.len();
    let mut changed = HashSet::new();

    if n == 0 {
        for (i, line) in b.iter().enumerate() {
            if !line.is_empty() {
                changed.insert(i + 1);
            }
        }
        return changed;
    }

    let mut start = 0;
    while start < n && start < m && a[start] == b[start] {
        start += 1;
    }
    let mut end_a = n;
    let mut end_b = m;
    while end_a > start && end_b > start && a[end_a - 1] == b[end_b - 1] {
        end_a -= 1;
        end_b -= 1;
    }

    let sa = &a[start..end_a];
    let sb = &b[start..end_b];

    if sa.len() * sb.len() <= 2_500_000 {
        let la = sa.len();
        let lb = sb.len();
        let mut dp = vec![0u16; (la + 1) * (lb + 1)];
        let stride = lb + 1;
        for i in (0..la).rev() {
            for j in (0..lb).rev() {
                dp[i * stride + j] = if sa[i] == sb[j] {
                    dp[(i + 1) * stride + j + 1].saturating_add(1)
                } else {
                    dp[(i + 1) * stride + j].max(dp[i * stride + j + 1])
                };
            }
        }
        let mut i = 0;
        let mut j = 0;
        while j < lb {
            if i < la && sa[i] == sb[j] {
                i += 1;
                j += 1;
            } else if i < la && dp[(i + 1) * stride + j] >= dp[i * stride + j + 1] {
                i += 1;
            } else {
                if !sb[j].is_empty() {
                    changed.insert(start + j + 1);
                }
                j += 1;
            }
        }
    } else {
        let old_set: HashSet<&str> = sa.iter().copied().collect();
        for (j, &line) in sb.iter().enumerate() {
            if !line.is_empty() && !old_set.contains(line) {
                changed.insert(start + j + 1);
            }
        }
    }

    changed
}

pub fn compute_locked_page_anchors(
    old_src: &str,
    new_src: &str,
    base_options: &LayoutOptions,
) -> BTreeMap<usize, usize> {
    let old_doc = crate::fountain::parse_fountain(old_src);
    let mut base_opts = base_options.clone();
    base_opts.lock_pages = false;
    base_opts.changed_pages_only = false;
    let old_laid = layout_script(&old_doc, base_opts);

    let mut old_anchors: Vec<(usize, usize)> = Vec::new();
    for p in &old_laid.pages {
        if p.is_title_page || p.is_custom_page || p.page_number < 2 {
            continue;
        }
        if let Some(first_ln) = p.runs.iter().filter_map(|r| r.source_line).min() {
            old_anchors.push((first_ln, p.page_number));
        }
    }
    if old_anchors.is_empty() {
        return BTreeMap::new();
    }

    let old_lines: Vec<&str> = old_src.lines().map(|s| s.trim()).collect();
    let new_lines: Vec<&str> = new_src.lines().map(|s| s.trim()).collect();

    let mut anchors = BTreeMap::new();
    let mut search_from = 0usize;
    for (old_ln, page_num) in old_anchors {
        let Some(target_text) = old_lines.get(old_ln.saturating_sub(1)).copied() else {
            continue;
        };
        if target_text.is_empty() {
            continue;
        }
        if let Some(rel) = new_lines[search_from..]
            .iter()
            .position(|&nl| nl == target_text)
        {
            let matched_new_ln = search_from + rel + 1;
            anchors.insert(matched_new_ln, page_num);
            search_from = search_from + rel + 1;
        }
    }
    anchors
}

pub fn layout_script(doc: &Document, options: LayoutOptions) -> LaidOutScript {
    layout_script_with_changed_set(doc, options, &HashSet::new())
}

pub fn layout_script_with_changed_set(
    doc: &Document,
    options: LayoutOptions,
    changed_set: &HashSet<usize>,
) -> LaidOutScript {
    layout_script_full(doc, options, changed_set, &BTreeMap::new())
}

pub fn layout_script_full(
    doc: &Document,
    options: LayoutOptions,
    changed_set: &HashSet<usize>,
    locked_anchors: &BTreeMap<usize, usize>,
) -> LaidOutScript {
    if options.script_mode.is_prose_mode() {
        return layout_prose_document(doc, options, changed_set);
    }

    let (width_pt, height_pt) = options.paper_size.dimensions_pt();
    let max_rows = options.paper_size.lines_per_page();
    let top_margin_pt = 72.0_f32;
    let right_margin_x = width_pt - 72.0_f32;
    let star_x = right_margin_x + 22.0;
    let family = options.script_mode.font_family();

    let rev_stamp = options.revision_color.as_ref().and_then(|c| {
        let t = c.trim();
        if t.is_empty() || t.eq_ignore_ascii_case("none") || t.eq_ignore_ascii_case("white") {
            None
        } else {
            let label = match &options.revision_date {
                Some(d) if !d.trim().is_empty() => {
                    format!("{} REV. ({})", t.to_ascii_uppercase(), d.trim())
                }
                _ => format!("{} REV.", t.to_ascii_uppercase()),
            };
            Some((t.to_ascii_lowercase(), label))
        }
    });

    let highlight_target = options
        .highlight_character
        .as_ref()
        .map(|s| s.trim().to_ascii_uppercase())
        .filter(|s| !s.is_empty());

    let allowed_scene_lines = compute_allowed_scenes(doc, &options);

    let mut pages: Vec<LaidOutPage> = Vec::new();
    let mut bookmarks: Vec<BookmarkEntry> = Vec::new();

    if options.include_title_page
        && !doc.title_page.is_empty()
        && options.only_scenes.is_empty()
        && options.only_character.is_none()
    {
        pages.push(build_title_page(doc, width_pt, height_pt, family));
    }

    // Front-matter custom PDF pages
    let mut front_idx = 0usize;
    for cp in &options.custom_pages {
        if cp.position == "before_script" {
            front_idx += 1;
            pages.extend(build_custom_matter_pages(
                cp,
                &to_roman(front_idx),
                width_pt,
                height_pt,
                family,
            ));
        }
    }

    let title_offset = pages.len();
    let mut body_pages: Vec<LaidOutPage> = Vec::new();
    let mut line_to_page: BTreeMap<usize, usize> = BTreeMap::new();
    let mut scene_rows_map: HashMap<usize, usize> = HashMap::new();

    let format_locked_disp = |base_num: usize, sub_idx: usize| -> String {
        if sub_idx > 0 {
            let letter = (b'A' + ((sub_idx - 1) % 26) as u8) as char;
            return format!("{}{}", base_num, letter);
        }
        if let Some(lock_max) = options.locked_pages_threshold
            && lock_max > 0
            && base_num > lock_max
        {
            let extra = base_num - lock_max - 1;
            let letter = (b'A' + (extra % 26) as u8) as char;
            return format!("{}{}", lock_max, letter);
        }
        base_num.to_string()
    };

    let make_body_page = |base_num: usize, sub_idx: usize| -> LaidOutPage {
        let disp = format_locked_disp(base_num, sub_idx);
        let header_label = if base_num >= 2 || sub_idx > 0 {
            Some(format!("{}.", disp))
        } else {
            None
        };
        let mut runs = Vec::new();
        if let Some(ref lbl) = header_label {
            let x = right_margin_x - (lbl.chars().count() as f32 * CHAR_WIDTH_PT);
            runs.push(PositionedRun::basic(
                x,
                44.0,
                "page_number",
                vec![plain_span(lbl, false, false, false)],
                None,
            ));
        }
        let (tint, r_label) = match &rev_stamp {
            Some((col, lbl)) => (
                if options.colored_pages {
                    Some(col.clone())
                } else {
                    None
                },
                Some(lbl.clone()),
            ),
            None => (None, None),
        };
        if let Some(ref rlbl) = r_label {
            runs.push(PositionedRun::basic(
                108.0,
                44.0,
                "revision_header",
                vec![plain_span(rlbl, false, false, false)],
                None,
            ));
        }
        LaidOutPage {
            page_number: base_num,
            display_number: disp,
            header_label,
            revision_label: r_label,
            paper_tint: tint,
            has_revisions: false,
            is_title_page: false,
            is_custom_page: false,
            font_family: family,
            width_pt,
            height_pt,
            runs,
            images: Vec::new(),
        }
    };

    let pending_anchors: Vec<(usize, usize)> = if options.lock_pages {
        locked_anchors.iter().map(|(&ln, &pg)| (ln, pg)).collect()
    } else {
        Vec::new()
    };
    let mut anchor_cursor = 0usize;

    body_pages.push(make_body_page(1, 0));
    let mut cur_row: usize = 0;
    let mut pending_blank_rows: usize = 0;
    let mut auto_scene_counter: usize = 0;
    let mut audio_cue_counter: usize = 0;
    let mut active_scene_line: Option<usize> = None;
    let mut current_scene_allowed = allowed_scene_lines.is_none();

    let row_y = |row: usize| -> f32 { top_margin_pt + (row as f32 + 0.82) * LINE_HEIGHT_PT };
    let last_starred = std::cell::Cell::new((0usize, -1000.0_f32));

    let push_run = |body_pages: &mut Vec<LaidOutPage>,
                    mut run: PositionedRun,
                    active_scene: Option<usize>,
                    scene_rows: &mut HashMap<usize, usize>| {
        if let Some(sl) = active_scene {
            *scene_rows.entry(sl).or_insert(0) += 1;
        }
        let is_rev = run
            .source_line
            .map(|ln| changed_set.contains(&ln))
            .unwrap_or(false);
        run.revised = is_rev;
        let y = run.y_pt;
        let page_idx = body_pages.len();
        let page = body_pages.last_mut().unwrap();
        if is_rev {
            page.has_revisions = true;
            let (prev_page_idx, prev_y) = last_starred.get();
            let already_starred = prev_page_idx == page_idx && (prev_y - y).abs() < 1.0;
            if !already_starred {
                last_starred.set((page_idx, y));
                let mut star = PositionedRun::basic(
                    star_x,
                    y,
                    "revision_star",
                    vec![plain_span("*", true, false, false)],
                    run.source_line,
                );
                star.revised = true;
                page.runs.push(star);
            }
        }
        page.runs.push(run);
    };

    let locked_mode = !pending_anchors.is_empty();
    let locked_base_cell = std::cell::Cell::new(1usize);
    let locked_sub_cell = std::cell::Cell::new(0usize);

    let start_next_page = |body_pages: &mut Vec<LaidOutPage>,
                           cur_row: &mut usize,
                           pending_blank_rows: &mut usize,
                           in_mid_scene: bool| {
        if in_mid_scene && options.scene_continued && *cur_row > 0 {
            let cont_bot = "(CONTINUED)";
            let bx = right_margin_x - (cont_bot.len() as f32 * CHAR_WIDTH_PT);
            body_pages
                .last_mut()
                .unwrap()
                .runs
                .push(PositionedRun::basic(
                    bx,
                    row_y((*cur_row).min(max_rows)),
                    "continued",
                    vec![plain_span(cont_bot, false, false, false)],
                    None,
                ));
        }

        let (next_base, next_sub) = if locked_mode {
            let b = locked_base_cell.get();
            let s = locked_sub_cell.get() + 1;
            locked_sub_cell.set(s);
            (b, s)
        } else {
            let b = locked_base_cell.get() + 1;
            locked_base_cell.set(b);
            (b, 0)
        };
        body_pages.push(make_body_page(next_base, next_sub));
        *cur_row = 0;
        *pending_blank_rows = 0;

        if in_mid_scene && options.scene_continued {
            body_pages
                .last_mut()
                .unwrap()
                .runs
                .push(PositionedRun::basic(
                    108.0,
                    row_y(0),
                    "continued",
                    vec![plain_span("CONTINUED:", false, false, false)],
                    None,
                ));
            *cur_row = 2;
        }
    };

    let flush_blanks = |body_pages: &mut Vec<LaidOutPage>,
                        cur_row: &mut usize,
                        pending_blank_rows: &mut usize,
                        in_mid_scene: bool| {
        if *cur_row == 0 {
            *pending_blank_rows = 0;
            return;
        }
        if *cur_row + *pending_blank_rows >= max_rows {
            start_next_page(body_pages, cur_row, pending_blank_rows, in_mid_scene);
        } else {
            *cur_row += *pending_blank_rows;
            *pending_blank_rows = 0;
        }
    };

    let mut notes_by_line: HashMap<usize, Vec<&str>> = HashMap::new();
    if options.include_notes {
        for n in &doc.notes {
            notes_by_line
                .entry(n.line)
                .or_default()
                .push(n.text.as_str());
        }
    }

    let mut snap_locked_anchor = |line_no: usize,
                                  body_pages: &mut Vec<LaidOutPage>,
                                  cur_row: &mut usize,
                                  pending_blank_rows: &mut usize| {
        if !locked_mode {
            return;
        }
        let mut jump_to_locked_page = None;
        while let Some(&(anchor_ln, locked_pg)) = pending_anchors.get(anchor_cursor) {
            if line_no >= anchor_ln {
                jump_to_locked_page = Some(locked_pg);
                anchor_cursor += 1;
            } else {
                break;
            }
        }
        if let Some(target_pg) = jump_to_locked_page
            && (target_pg > locked_base_cell.get() || locked_sub_cell.get() > 0)
        {
            locked_base_cell.set(target_pg);
            locked_sub_cell.set(0);
            if *cur_row > 0 {
                body_pages.push(make_body_page(target_pg, 0));
                *cur_row = 0;
                *pending_blank_rows = 0;
            } else if let Some(last) = body_pages.last_mut() {
                *last = make_body_page(target_pg, 0);
                *pending_blank_rows = 0;
            }
        }
    };

    for el in &doc.elements {
        snap_locked_anchor(
            el.line(),
            &mut body_pages,
            &mut cur_row,
            &mut pending_blank_rows,
        );

        if let Element::SceneHeading { line, .. } = el {
            auto_scene_counter += 1;
            active_scene_line = Some(*line);
            if let Some(ref allowed) = allowed_scene_lines {
                current_scene_allowed = allowed.contains(line);
            }
        } else if !current_scene_allowed && !matches!(el, Element::Section { .. }) {
            continue;
        }

        match el {
            Element::PageBreak { line } => {
                let cur_page_num = body_pages.len();
                line_to_page.entry(*line).or_insert(cur_page_num);
                if cur_row > 0 {
                    start_next_page(
                        &mut body_pages,
                        &mut cur_row,
                        &mut pending_blank_rows,
                        false,
                    );
                }
            }
            Element::Section { depth, title, line } => {
                let cur_page_num = body_pages.len();
                line_to_page.entry(*line).or_insert(cur_page_num);
                bookmarks.push(BookmarkEntry {
                    title: title.clone(),
                    pdf_page_index: title_offset + cur_page_num - 1,
                    y_top_pt: row_y(cur_row),
                    depth: (*depth).min(3),
                });

                let force_section = options.include_sections
                    || matches!(
                        options.script_mode,
                        ScriptMode::Comic | ScriptMode::GraphicNovel | ScriptMode::TvDrama
                    );
                if force_section && !title.is_empty() {
                    if matches!(
                        options.script_mode,
                        ScriptMode::Comic | ScriptMode::GraphicNovel | ScriptMode::TvDrama
                    ) && *depth == 1
                        && cur_row > 0
                    {
                        start_next_page(
                            &mut body_pages,
                            &mut cur_row,
                            &mut pending_blank_rows,
                            false,
                        );
                    }
                    if cur_row > 0 {
                        pending_blank_rows = pending_blank_rows.max(1);
                    }
                    flush_blanks(
                        &mut body_pages,
                        &mut cur_row,
                        &mut pending_blank_rows,
                        false,
                    );
                    if cur_row + 2 > max_rows {
                        start_next_page(
                            &mut body_pages,
                            &mut cur_row,
                            &mut pending_blank_rows,
                            false,
                        );
                    }
                    let upper_sec = title.to_ascii_uppercase();
                    let spans = vec![plain_span(&upper_sec, true, false, true)];
                    let x = if options.script_mode == ScriptMode::TvDrama && *depth == 1 {
                        let chars = upper_sec.chars().count().min(60);
                        108.0 + ((60 - chars) as f32 * CHAR_WIDTH_PT) / 2.0
                    } else {
                        108.0
                    };
                    push_run(
                        &mut body_pages,
                        PositionedRun::basic(x, row_y(cur_row), "section", spans, Some(*line)),
                        active_scene_line,
                        &mut scene_rows_map,
                    );
                    cur_row += 1;
                    pending_blank_rows = 1;
                }
            }
            Element::Synopsis { text, line } => {
                let cur_page_num = body_pages.len();
                line_to_page.entry(*line).or_insert(cur_page_num);

                if options.include_synopses && !text.is_empty() {
                    flush_blanks(&mut body_pages, &mut cur_row, &mut pending_blank_rows, true);
                    let wrapped = wrap_spans(
                        &[plain_span(&format!("= {}", text), false, true, false)],
                        60,
                        2,
                    );
                    for wline in wrapped {
                        if cur_row >= max_rows {
                            start_next_page(
                                &mut body_pages,
                                &mut cur_row,
                                &mut pending_blank_rows,
                                true,
                            );
                        }
                        push_run(
                            &mut body_pages,
                            PositionedRun::basic(
                                108.0,
                                row_y(cur_row),
                                "synopsis",
                                wline,
                                Some(*line),
                            ),
                            active_scene_line,
                            &mut scene_rows_map,
                        );
                        cur_row += 1;
                    }
                    pending_blank_rows = 1;
                }
            }
            Element::SceneHeading {
                text,
                scene_number,
                line,
                ..
            } => {
                if !current_scene_allowed {
                    continue;
                }
                if cur_row > 0 {
                    pending_blank_rows = pending_blank_rows.max(2);
                }
                flush_blanks(
                    &mut body_pages,
                    &mut cur_row,
                    &mut pending_blank_rows,
                    false,
                );

                let heading_upper = match options.script_mode {
                    ScriptMode::Comic | ScriptMode::GraphicNovel => {
                        format!(
                            "PANEL {} — {}",
                            auto_scene_counter,
                            text.to_ascii_uppercase()
                        )
                    }
                    _ => text.to_ascii_uppercase(),
                };
                let underline_slug = options.script_mode == ScriptMode::MulticamSitcom;

                let wrapped = wrap_spans(
                    &[plain_span(
                        &heading_upper,
                        options.bold_scene_headings,
                        false,
                        underline_slug,
                    )],
                    60,
                    0,
                );
                if cur_row + wrapped.len() + 2 > max_rows {
                    start_next_page(
                        &mut body_pages,
                        &mut cur_row,
                        &mut pending_blank_rows,
                        false,
                    );
                }

                let cur_page_num = body_pages.len();
                line_to_page.insert(*line, cur_page_num);

                bookmarks.push(BookmarkEntry {
                    title: heading_upper.clone(),
                    pdf_page_index: title_offset + cur_page_num - 1,
                    y_top_pt: row_y(cur_row),
                    depth: 2,
                });

                let num_to_print = if let Some(explicit) = scene_number {
                    Some(explicit.clone())
                } else if options.show_scene_numbers || heading_upper == "OMITTED" {
                    Some(auto_scene_counter.to_string())
                } else {
                    None
                };

                for (idx, wline) in wrapped.into_iter().enumerate() {
                    let y = row_y(cur_row);
                    if idx == 0
                        && let Some(ref snum) = num_to_print
                    {
                        body_pages
                            .last_mut()
                            .unwrap()
                            .runs
                            .push(PositionedRun::basic(
                                54.0,
                                y,
                                "scene_number",
                                vec![plain_span(snum, options.bold_scene_headings, false, false)],
                                Some(*line),
                            ));
                        body_pages
                            .last_mut()
                            .unwrap()
                            .runs
                            .push(PositionedRun::basic(
                                right_margin_x + 14.4,
                                y,
                                "scene_number",
                                vec![plain_span(snum, options.bold_scene_headings, false, false)],
                                Some(*line),
                            ));
                    }
                    push_run(
                        &mut body_pages,
                        PositionedRun::basic(108.0, y, "scene_heading", wline, Some(*line)),
                        active_scene_line,
                        &mut scene_rows_map,
                    );
                    cur_row += 1;
                }
                pending_blank_rows = 1;
            }
            Element::Action {
                text,
                centered,
                line,
                ..
            } => {
                flush_blanks(
                    &mut body_pages,
                    &mut cur_row,
                    &mut pending_blank_rows,
                    active_scene_line.is_some(),
                );
                let sublines: Vec<&str> = text.split('\n').collect();
                for (sub_idx, sub) in sublines.into_iter().enumerate() {
                    let sub_line_no = *line + sub_idx;
                    snap_locked_anchor(
                        sub_line_no,
                        &mut body_pages,
                        &mut cur_row,
                        &mut pending_blank_rows,
                    );
                    if sub.is_empty() {
                        if cur_row > 0 && cur_row < max_rows {
                            cur_row += 1;
                        }
                        continue;
                    }
                    if let Some((alt, src)) = try_parse_md_image(sub.trim()) {
                        let img_rows = 12usize;
                        if cur_row + img_rows > max_rows {
                            start_next_page(
                                &mut body_pages,
                                &mut cur_row,
                                &mut pending_blank_rows,
                                active_scene_line.is_some(),
                            );
                        }
                        let img_h = (img_rows as f32) * LINE_HEIGHT_PT;
                        let img_w = 240.0_f32;
                        body_pages.last_mut().unwrap().images.push(PositionedImage {
                            x_pt: 108.0,
                            y_pt: row_y(cur_row) - 8.0,
                            width_pt: img_w,
                            height_pt: img_h,
                            src,
                            alt,
                        });
                        cur_row += img_rows + 1;
                        continue;
                    }
                    let formatted_sub = match options.script_mode {
                        ScriptMode::MulticamSitcom => sub.to_ascii_uppercase(),
                        ScriptMode::AudioDrama
                            if sub.to_ascii_uppercase().starts_with("SFX:")
                                || sub.to_ascii_uppercase().starts_with("MUSIC:") =>
                        {
                            format!("_{}_", sub.to_ascii_uppercase())
                        }
                        _ => sub.to_string(),
                    };
                    let mut sub_spans = crate::fountain::parse_inline_spans(&formatted_sub);
                    if matches!(
                        options.script_mode,
                        ScriptMode::Stageplay | ScriptMode::StageMusical
                    ) && !*centered
                    {
                        for sp in &mut sub_spans {
                            sp.italic = true;
                        }
                    }
                    let max_cols = if matches!(
                        options.script_mode,
                        ScriptMode::Stageplay | ScriptMode::StageMusical
                    ) && !*centered
                    {
                        50
                    } else {
                        60
                    };
                    let wrapped = wrap_spans(&sub_spans, max_cols, 0);
                    for wline in wrapped {
                        if cur_row >= max_rows {
                            start_next_page(
                                &mut body_pages,
                                &mut cur_row,
                                &mut pending_blank_rows,
                                active_scene_line.is_some(),
                            );
                        }
                        let page_num = body_pages.len();
                        line_to_page.entry(sub_line_no).or_insert(page_num);

                        let x = if *centered {
                            let chars = spans_char_len(&wline).min(60);
                            108.0 + ((60 - chars) as f32 * CHAR_WIDTH_PT) / 2.0
                        } else if matches!(
                            options.script_mode,
                            ScriptMode::Stageplay | ScriptMode::StageMusical
                        ) {
                            144.0
                        } else {
                            108.0
                        };
                        push_run(
                            &mut body_pages,
                            PositionedRun::basic(
                                x,
                                row_y(cur_row),
                                if *centered { "centered" } else { "action" },
                                wline,
                                Some(sub_line_no),
                            ),
                            active_scene_line,
                            &mut scene_rows_map,
                        );
                        cur_row += 1;
                    }
                }
                pending_blank_rows = 1;
            }
            Element::Lyric { spans, line, .. } => {
                flush_blanks(
                    &mut body_pages,
                    &mut cur_row,
                    &mut pending_blank_rows,
                    active_scene_line.is_some(),
                );
                let is_musical = options.script_mode == ScriptMode::StageMusical;
                let lyric_spans: Vec<TextSpan> = spans
                    .iter()
                    .map(|s| TextSpan {
                        text: if is_musical {
                            s.text.to_ascii_uppercase()
                        } else {
                            s.text.clone()
                        },
                        bold: s.bold || is_musical,
                        italic: !is_musical,
                        underline: s.underline,
                    })
                    .collect();
                let wrapped = wrap_spans(&lyric_spans, 42, 0);
                for wline in wrapped {
                    if cur_row >= max_rows {
                        start_next_page(
                            &mut body_pages,
                            &mut cur_row,
                            &mut pending_blank_rows,
                            active_scene_line.is_some(),
                        );
                    }
                    let page_num = body_pages.len();
                    line_to_page.entry(*line).or_insert(page_num);
                    push_run(
                        &mut body_pages,
                        PositionedRun::basic(180.0, row_y(cur_row), "lyric", wline, Some(*line)),
                        active_scene_line,
                        &mut scene_rows_map,
                    );
                    cur_row += 1;
                }
                pending_blank_rows = 1;
            }
            Element::Transition { text, line, .. } => {
                flush_blanks(
                    &mut body_pages,
                    &mut cur_row,
                    &mut pending_blank_rows,
                    false,
                );
                if cur_row + 2 > max_rows {
                    start_next_page(
                        &mut body_pages,
                        &mut cur_row,
                        &mut pending_blank_rows,
                        false,
                    );
                }
                let page_num = body_pages.len();
                line_to_page.entry(*line).or_insert(page_num);

                let upper = text.to_ascii_uppercase();
                let wrapped = wrap_spans(&[plain_span(&upper, false, false, false)], 45, 0);
                for wline in wrapped {
                    if cur_row >= max_rows {
                        start_next_page(
                            &mut body_pages,
                            &mut cur_row,
                            &mut pending_blank_rows,
                            false,
                        );
                    }
                    let chars = spans_char_len(&wline);
                    let x = (right_margin_x - chars as f32 * CHAR_WIDTH_PT).max(108.0);
                    push_run(
                        &mut body_pages,
                        PositionedRun::basic(x, row_y(cur_row), "transition", wline, Some(*line)),
                        active_scene_line,
                        &mut scene_rows_map,
                    );
                    cur_row += 1;
                }
                pending_blank_rows = 1;
            }
            Element::Dialogue(block) => {
                flush_blanks(
                    &mut body_pages,
                    &mut cur_row,
                    &mut pending_blank_rows,
                    active_scene_line.is_some(),
                );
                audio_cue_counter += 1;
                let speaker_key = block.base_name.to_ascii_uppercase();
                let is_hl = highlight_target
                    .as_ref()
                    .map(|t| speaker_key == *t)
                    .unwrap_or(false);

                let (cx, px, sx, cm, pm, sm) = match options.script_mode {
                    ScriptMode::Stageplay | ScriptMode::StageMusical => {
                        (266.4, 200.0, 108.0, 38, 35, 58)
                    }
                    ScriptMode::AudioDrama => (108.0, 180.0, 180.0, 35, 32, 46),
                    _ => (266.4, 223.2, 180.0, 38, 25, 35),
                };
                let row_step = if options.script_mode == ScriptMode::MulticamSitcom {
                    2
                } else {
                    1
                };
                let cue_prefix = if options.script_mode == ScriptMode::AudioDrama {
                    Some(format!("{}. ", audio_cue_counter))
                } else {
                    None
                };

                let dl_lines =
                    expand_dialogue_lines(block, cx, px, sx, cm, pm, sm, cue_prefix.as_deref());
                let total_rows = dl_lines
                    .iter()
                    .map(|l| if l.role == "dialogue" { row_step } else { 1 })
                    .sum::<usize>();
                let remaining = max_rows.saturating_sub(cur_row);

                if total_rows <= remaining {
                    let page_num = body_pages.len();
                    line_to_page.entry(block.line).or_insert(page_num);
                    for dl in dl_lines {
                        if let Some(sl) = dl.source_line {
                            line_to_page.entry(sl).or_insert(page_num);
                        }
                        let step = if dl.role == "dialogue" { row_step } else { 1 };
                        if !dl.is_blank {
                            let mut run = PositionedRun::basic(
                                dl.x_pt,
                                row_y(cur_row),
                                dl.role.clone(),
                                dl.spans,
                                dl.source_line,
                            );
                            run.highlighted = is_hl && dl.role == "dialogue";
                            run.speaker = Some(speaker_key.clone());
                            push_run(&mut body_pages, run, active_scene_line, &mut scene_rows_map);
                        }
                        cur_row += step;
                    }
                } else if remaining < 4 || !options.auto_contd || dl_lines.len() <= 3 {
                    start_next_page(
                        &mut body_pages,
                        &mut cur_row,
                        &mut pending_blank_rows,
                        active_scene_line.is_some(),
                    );
                    for dl in dl_lines {
                        let step = if dl.role == "dialogue" { row_step } else { 1 };
                        if cur_row + step > max_rows {
                            start_next_page(
                                &mut body_pages,
                                &mut cur_row,
                                &mut pending_blank_rows,
                                active_scene_line.is_some(),
                            );
                        }
                        let page_num = body_pages.len();
                        if let Some(sl) = dl.source_line {
                            line_to_page.entry(sl).or_insert(page_num);
                        }
                        if !dl.is_blank {
                            let mut run = PositionedRun::basic(
                                dl.x_pt,
                                row_y(cur_row),
                                dl.role.clone(),
                                dl.spans,
                                dl.source_line,
                            );
                            run.highlighted = is_hl && dl.role == "dialogue";
                            run.speaker = Some(speaker_key.clone());
                            push_run(&mut body_pages, run, active_scene_line, &mut scene_rows_map);
                        }
                        cur_row += step;
                    }
                } else {
                    let mut idx = 0;
                    let mut is_continuation = false;
                    while idx < dl_lines.len() {
                        let rem = max_rows.saturating_sub(cur_row);
                        let needed_header = if is_continuation { 1 } else { 0 };
                        let left_rows: usize = dl_lines[idx..]
                            .iter()
                            .map(|l| if l.role == "dialogue" { row_step } else { 1 })
                            .sum();

                        if needed_header + left_rows <= rem {
                            let page_num = body_pages.len();
                            if is_continuation {
                                let contd = format!("{} (CONT'D)", block.base_name);
                                let mut crun = PositionedRun::basic(
                                    cx,
                                    row_y(cur_row),
                                    "character",
                                    vec![plain_span(&contd, false, false, false)],
                                    Some(block.line),
                                );
                                crun.speaker = Some(speaker_key.clone());
                                push_run(
                                    &mut body_pages,
                                    crun,
                                    active_scene_line,
                                    &mut scene_rows_map,
                                );
                                cur_row += 1;
                            }
                            while idx < dl_lines.len() {
                                let dl = &dl_lines[idx];
                                let step = if dl.role == "dialogue" { row_step } else { 1 };
                                if let Some(sl) = dl.source_line {
                                    line_to_page.entry(sl).or_insert(page_num);
                                }
                                if !dl.is_blank {
                                    let mut run = PositionedRun::basic(
                                        dl.x_pt,
                                        row_y(cur_row),
                                        dl.role.clone(),
                                        dl.spans.clone(),
                                        dl.source_line,
                                    );
                                    run.highlighted = is_hl && dl.role == "dialogue";
                                    run.speaker = Some(speaker_key.clone());
                                    push_run(
                                        &mut body_pages,
                                        run,
                                        active_scene_line,
                                        &mut scene_rows_map,
                                    );
                                }
                                cur_row += step;
                                idx += 1;
                            }
                            break;
                        }

                        if rem < 4 {
                            start_next_page(
                                &mut body_pages,
                                &mut cur_row,
                                &mut pending_blank_rows,
                                active_scene_line.is_some(),
                            );
                            continue;
                        }

                        let page_num = body_pages.len();
                        if is_continuation {
                            let contd = format!("{} (CONT'D)", block.base_name);
                            let mut crun = PositionedRun::basic(
                                cx,
                                row_y(cur_row),
                                "character",
                                vec![plain_span(&contd, false, false, false)],
                                Some(block.line),
                            );
                            crun.speaker = Some(speaker_key.clone());
                            push_run(
                                &mut body_pages,
                                crun,
                                active_scene_line,
                                &mut scene_rows_map,
                            );
                            cur_row += 1;
                        }

                        let mut take = 0usize;
                        let mut used_rows = 0usize;
                        let budget = (max_rows - 1).saturating_sub(cur_row);
                        while idx + take < dl_lines.len() {
                            let step = if dl_lines[idx + take].role == "dialogue" {
                                row_step
                            } else {
                                1
                            };
                            if used_rows + step > budget {
                                break;
                            }
                            used_rows += step;
                            take += 1;
                        }
                        if take == 0 {
                            take = 1;
                        }
                        while take > 2 && dl_lines[idx + take - 1].role == "parenthetical" {
                            take -= 1;
                        }

                        for _ in 0..take {
                            let dl = &dl_lines[idx];
                            let step = if dl.role == "dialogue" { row_step } else { 1 };
                            if let Some(sl) = dl.source_line {
                                line_to_page.entry(sl).or_insert(page_num);
                            }
                            if !dl.is_blank {
                                let mut run = PositionedRun::basic(
                                    dl.x_pt,
                                    row_y(cur_row),
                                    dl.role.clone(),
                                    dl.spans.clone(),
                                    dl.source_line,
                                );
                                run.highlighted = is_hl && dl.role == "dialogue";
                                run.speaker = Some(speaker_key.clone());
                                push_run(
                                    &mut body_pages,
                                    run,
                                    active_scene_line,
                                    &mut scene_rows_map,
                                );
                            }
                            cur_row += step;
                            idx += 1;
                        }

                        body_pages
                            .last_mut()
                            .unwrap()
                            .runs
                            .push(PositionedRun::basic(
                                cx,
                                row_y(cur_row.min(max_rows - 1)),
                                "more",
                                vec![plain_span("(MORE)", false, false, false)],
                                Some(block.line),
                            ));

                        start_next_page(
                            &mut body_pages,
                            &mut cur_row,
                            &mut pending_blank_rows,
                            active_scene_line.is_some(),
                        );
                        is_continuation = true;
                    }
                }
                pending_blank_rows = 1;
            }
            Element::DualDialogue { left, right, line } => {
                flush_blanks(
                    &mut body_pages,
                    &mut cur_row,
                    &mut pending_blank_rows,
                    active_scene_line.is_some(),
                );
                let sp_left = left.base_name.to_ascii_uppercase();
                let sp_right = right.base_name.to_ascii_uppercase();
                let hl_left = highlight_target
                    .as_ref()
                    .map(|t| sp_left == *t)
                    .unwrap_or(false);
                let hl_right = highlight_target
                    .as_ref()
                    .map(|t| sp_right == *t)
                    .unwrap_or(false);

                let left_lines = expand_dialogue_lines(left, 158.4, 136.8, 115.2, 24, 20, 24, None);
                let right_lines =
                    expand_dialogue_lines(right, 388.8, 367.2, 345.6, 24, 20, 24, None);
                let pair_height = left_lines.len().max(right_lines.len());

                if cur_row + pair_height > max_rows && cur_row > 0 {
                    start_next_page(
                        &mut body_pages,
                        &mut cur_row,
                        &mut pending_blank_rows,
                        active_scene_line.is_some(),
                    );
                }

                line_to_page.entry(*line).or_insert(body_pages.len());

                for r in 0..pair_height {
                    if cur_row >= max_rows {
                        start_next_page(
                            &mut body_pages,
                            &mut cur_row,
                            &mut pending_blank_rows,
                            active_scene_line.is_some(),
                        );
                    }
                    let page_num = body_pages.len();
                    let y = row_y(cur_row);
                    if let Some(dl) = left_lines.get(r) {
                        if let Some(sl) = dl.source_line {
                            line_to_page.entry(sl).or_insert(page_num);
                        }
                        if !dl.is_blank {
                            let mut run = PositionedRun::basic(
                                dl.x_pt,
                                y,
                                format!("dual_left_{}", dl.role),
                                dl.spans.clone(),
                                dl.source_line,
                            );
                            run.highlighted = hl_left && dl.role == "dialogue";
                            run.speaker = Some(sp_left.clone());
                            push_run(&mut body_pages, run, active_scene_line, &mut scene_rows_map);
                        }
                    }
                    if let Some(dr) = right_lines.get(r) {
                        if let Some(sl) = dr.source_line {
                            line_to_page.entry(sl).or_insert(page_num);
                        }
                        if !dr.is_blank {
                            let mut run = PositionedRun::basic(
                                dr.x_pt,
                                y,
                                format!("dual_right_{}", dr.role),
                                dr.spans.clone(),
                                dr.source_line,
                            );
                            run.highlighted = hl_right && dr.role == "dialogue";
                            run.speaker = Some(sp_right.clone());
                            push_run(&mut body_pages, run, active_scene_line, &mut scene_rows_map);
                        }
                    }
                    cur_row += 1;
                }
                pending_blank_rows = 1;
            }
        }

        if options.include_notes
            && let Some(nlist) = notes_by_line.remove(&el.line())
        {
            for ntxt in nlist {
                let wrapped = wrap_spans(
                    &[plain_span(
                        &format!("[[NOTE: {}]]", ntxt),
                        false,
                        true,
                        false,
                    )],
                    58,
                    2,
                );
                for w in wrapped {
                    if cur_row >= max_rows {
                        start_next_page(
                            &mut body_pages,
                            &mut cur_row,
                            &mut pending_blank_rows,
                            true,
                        );
                    }
                    body_pages
                        .last_mut()
                        .unwrap()
                        .runs
                        .push(PositionedRun::basic(
                            115.2,
                            row_y(cur_row),
                            "inline_note",
                            w,
                            Some(el.line()),
                        ));
                    cur_row += 1;
                }
            }
        }
    }

    let full_body_page_count = body_pages.len();

    if options.changed_pages_only && !changed_set.is_empty() {
        let filtered: Vec<LaidOutPage> =
            body_pages.into_iter().filter(|p| p.has_revisions).collect();
        if !filtered.is_empty() {
            pages.clear();
            pages.extend(filtered);
        }
    } else {
        pages.extend(body_pages);
        // Back-matter Custom PDF Pages
        let mut back_idx = 0usize;
        for cp in &options.custom_pages {
            if cp.position != "before_script" {
                back_idx += 1;
                pages.extend(build_custom_matter_pages(
                    cp,
                    &format!("App-{}", back_idx),
                    width_pt,
                    height_pt,
                    family,
                ));
            }
        }
    }

    let scene_eighths: HashMap<usize, usize> = scene_rows_map
        .into_iter()
        .map(|(ln, rows)| {
            let e = (rows * 8 + (max_rows / 2)).max(max_rows) / max_rows;
            (ln, e.max(1))
        })
        .collect();

    let (outline, stats) =
        build_outline_and_stats(doc, &line_to_page, &scene_eighths, full_body_page_count);

    let mut changed_lines: Vec<usize> = changed_set.iter().copied().collect();
    changed_lines.sort_unstable();

    LaidOutScript {
        title_page: doc.title_page.clone(),
        pages,
        outline,
        stats,
        notes: doc.notes.clone(),
        diagnostics: doc.diagnostics.clone(),
        bookmarks,
        changed_lines,
        options,
    }
}

/// Prose and publishing layout engine (Novel, Treatment, Manuscript, Pitch Deck, MLA, General Markdown)
/// supporting proportional `Times-Roman` and `Helvetica` AFM typography.
fn layout_prose_document(
    doc: &Document,
    options: LayoutOptions,
    changed_set: &HashSet<usize>,
) -> LaidOutScript {
    let (width_pt, height_pt) = options.paper_size.dimensions_pt();
    let family = options.script_mode.font_family();
    let base_sz = options.script_mode.base_font_size();
    let leading = options.script_mode.line_leading();
    let margin_x = if options.script_mode == ScriptMode::Novel {
        90.0
    } else {
        72.0
    };
    let top_margin = 72.0_f32;
    let bottom_limit = height_pt - 72.0;
    let max_measure_pt = width_pt - margin_x * 2.0;
    let first_line_indent = matches!(
        options.script_mode,
        ScriptMode::Novel | ScriptMode::Manuscript | ScriptMode::MlaPaper
    );

    let mut pages: Vec<LaidOutPage> = Vec::new();
    let mut bookmarks: Vec<BookmarkEntry> = Vec::new();

    if options.include_title_page && !doc.title_page.is_empty() {
        pages.push(build_title_page(doc, width_pt, height_pt, family));
    }

    let mut front_idx = 0usize;
    for cp in &options.custom_pages {
        if cp.position == "before_script" {
            front_idx += 1;
            pages.extend(build_custom_matter_pages(
                cp,
                &to_roman(front_idx),
                width_pt,
                height_pt,
                family,
            ));
        }
    }

    let title_offset = pages.len();
    let author_last = doc
        .title_value("author")
        .and_then(|a| a.split_whitespace().last().map(|s| s.to_string()))
        .unwrap_or_default();

    let make_prose_page = |num: usize| -> LaidOutPage {
        let lbl = if matches!(
            options.script_mode,
            ScriptMode::Manuscript | ScriptMode::MlaPaper
        ) && !author_last.is_empty()
        {
            format!("{} {}", author_last, num)
        } else {
            num.to_string()
        };
        let mut runs = Vec::new();
        if num >= 2 || options.script_mode == ScriptMode::MlaPaper {
            let sp = vec![plain_span(&lbl, false, false, false)];
            let w = spans_width_pt(&sp, family, base_sz);
            runs.push(PositionedRun::basic(
                width_pt - margin_x - w,
                44.0,
                "page_number",
                sp,
                None,
            ));
        }
        LaidOutPage {
            page_number: num,
            display_number: num.to_string(),
            header_label: Some(lbl),
            revision_label: None,
            paper_tint: None,
            has_revisions: false,
            is_title_page: false,
            is_custom_page: false,
            font_family: family,
            width_pt,
            height_pt,
            runs,
            images: Vec::new(),
        }
    };

    let mut body_pages = vec![make_prose_page(1)];
    let mut cur_y = top_margin + base_sz;
    let mut line_to_page: BTreeMap<usize, usize> = BTreeMap::new();
    let mut after_heading = true;

    let ensure_y = |body_pages: &mut Vec<LaidOutPage>, cur_y: &mut f32, needed: f32| {
        if *cur_y + needed > bottom_limit {
            let next_n = body_pages.len() + 1;
            body_pages.push(make_prose_page(next_n));
            *cur_y = top_margin + base_sz;
        }
    };

    for el in &doc.elements {
        match el {
            Element::PageBreak { line } => {
                line_to_page.insert(*line, body_pages.len());
                let next_n = body_pages.len() + 1;
                body_pages.push(make_prose_page(next_n));
                cur_y = top_margin + base_sz;
                after_heading = true;
            }
            Element::Section { depth, title, line } => {
                // Chapter break in Novel / Manuscript on `# Chapter` (`depth == 1`)
                if *depth == 1
                    && matches!(
                        options.script_mode,
                        ScriptMode::Novel | ScriptMode::Manuscript
                    )
                    && cur_y > top_margin + base_sz + 4.0
                {
                    let next_n = body_pages.len() + 1;
                    body_pages.push(make_prose_page(next_n));
                    cur_y = top_margin + 110.0;
                } else if cur_y > top_margin + base_sz + 2.0 {
                    cur_y += leading * 0.8;
                }
                let h_sz = if *depth == 1 {
                    base_sz + 4.0
                } else {
                    base_sz + 1.5
                };
                // Keep-with-next: never strand a section heading at the bottom without >=2 body lines
                ensure_y(&mut body_pages, &mut cur_y, h_sz + leading * 2.4);
                let pnum = body_pages.len();
                line_to_page.insert(*line, pnum);
                bookmarks.push(BookmarkEntry {
                    title: title.clone(),
                    pdf_page_index: title_offset + pnum - 1,
                    y_top_pt: cur_y,
                    depth: (*depth).min(3),
                });

                for wline in wrap_spans_proportional(
                    &[plain_span(title, true, false, false)],
                    max_measure_pt,
                    family,
                    h_sz,
                ) {
                    let x = if *depth == 1
                        && matches!(
                            options.script_mode,
                            ScriptMode::Novel | ScriptMode::Manuscript
                        ) {
                        let lw = spans_width_pt(&wline, family, h_sz);
                        ((width_pt - lw) / 2.0).max(margin_x)
                    } else {
                        margin_x
                    };
                    let mut run = PositionedRun::basic(x, cur_y, "section", wline, Some(*line));
                    run.font_size_pt = Some(h_sz);
                    body_pages.last_mut().unwrap().runs.push(run);
                    cur_y += h_sz + 5.0;
                }
                cur_y += leading * 0.4;
                after_heading = true;
            }
            Element::SceneHeading { text, line, .. } => {
                if cur_y > top_margin + base_sz + 2.0 {
                    cur_y += leading * 0.7;
                }
                ensure_y(&mut body_pages, &mut cur_y, leading * 3.0);
                let pnum = body_pages.len();
                line_to_page.insert(*line, pnum);
                let wrapped = wrap_spans_proportional(
                    &[plain_span(text, true, false, false)],
                    max_measure_pt,
                    family,
                    base_sz,
                );
                for wline in wrapped {
                    body_pages
                        .last_mut()
                        .unwrap()
                        .runs
                        .push(PositionedRun::basic(
                            margin_x,
                            cur_y,
                            "scene_heading",
                            wline,
                            Some(*line),
                        ));
                    cur_y += leading;
                }
                after_heading = true;
            }
            Element::Action {
                text,
                centered,
                line,
                ..
            } => {
                for (s_idx, para) in text.split('\n').enumerate() {
                    let pt = para.trim();
                    if pt.is_empty() {
                        continue;
                    }
                    if let Some((alt, src)) = try_parse_md_image(pt) {
                        let img_h = 165.0_f32;
                        let img_w = 275.0_f32;
                        ensure_y(&mut body_pages, &mut cur_y, img_h + leading);
                        let ix = ((width_pt - img_w) / 2.0).max(margin_x);
                        body_pages.last_mut().unwrap().images.push(PositionedImage {
                            x_pt: ix,
                            y_pt: cur_y,
                            width_pt: img_w,
                            height_pt: img_h,
                            src,
                            alt,
                        });
                        cur_y += img_h + leading;
                        after_heading = true;
                        continue;
                    }
                    let spans = crate::fountain::parse_inline_spans(para);
                    let indent = if first_line_indent && !*centered && !after_heading {
                        24.0
                    } else {
                        0.0
                    };
                    let lines = if !*centered && options.justify_prose {
                        wrap_spans_knuth_plass(
                            &spans,
                            max_measure_pt,
                            indent,
                            family,
                            base_sz,
                            options.hyphenate_prose,
                        )
                    } else {
                        wrap_spans_proportional_indented(
                            &spans,
                            max_measure_pt,
                            indent,
                            family,
                            base_sz,
                        )
                    };
                    let line_count = lines.len();

                    // Widow & Orphan Control:
                    // 1. Orphan prevention: never leave a single opening line of a >=2-line paragraph at page bottom.
                    // 2. Widow prevention: never leave a single trailing line of a >=4-line paragraph alone at next page top.
                    let fit_lines = if cur_y + leading <= bottom_limit + 0.01 {
                        1 + (((bottom_limit - (cur_y + leading)) / leading)
                            .floor()
                            .max(0.0) as usize)
                    } else {
                        0
                    };
                    if line_count >= 2 && fit_lines == 1 {
                        let next_n = body_pages.len() + 1;
                        body_pages.push(make_prose_page(next_n));
                        cur_y = top_margin + base_sz;
                    }
                    let forced_widow_break = if line_count >= 4 && fit_lines == line_count - 1 {
                        Some(line_count - 2)
                    } else {
                        None
                    };

                    for (l_idx, wline) in lines.into_iter().enumerate() {
                        if forced_widow_break == Some(l_idx) {
                            let next_n = body_pages.len() + 1;
                            body_pages.push(make_prose_page(next_n));
                            cur_y = top_margin + base_sz;
                        } else {
                            ensure_y(&mut body_pages, &mut cur_y, leading);
                        }
                        let sl = *line + s_idx;
                        line_to_page.entry(sl).or_insert(body_pages.len());
                        let x = if *centered {
                            let lw = spans_width_pt(&wline, family, base_sz);
                            ((width_pt - lw) / 2.0).max(margin_x)
                        } else if l_idx == 0 {
                            margin_x + indent
                        } else {
                            margin_x
                        };
                        let mut run = PositionedRun::basic(
                            x,
                            cur_y,
                            if *centered { "centered" } else { "action" },
                            wline,
                            Some(sl),
                        );
                        if options.justify_prose && !*centered && l_idx + 1 < line_count {
                            let target_w = if l_idx == 0 {
                                max_measure_pt - indent
                            } else {
                                max_measure_pt
                            };
                            run.justify_width_pt = Some(target_w);
                        }
                        run.revised = changed_set.contains(&sl);
                        body_pages.last_mut().unwrap().runs.push(run);
                        cur_y += leading;
                    }
                    if !first_line_indent {
                        cur_y += leading * 0.45;
                    }
                    after_heading = false;
                }
            }
            Element::Dialogue(d) => {
                // In Prose/Treatment mode, render character + speech cleanly as `"dialogue"` or `CHARACTER: ...`
                let prefix = format!("{}: ", d.character);
                let mut combined = vec![plain_span(&prefix, true, false, false)];
                for p in &d.parts {
                    if let DialoguePart::Speech { spans, .. } = p {
                        combined.extend(spans.clone());
                        combined.push(plain_span(" ", false, false, false));
                    }
                }
                let lines =
                    wrap_spans_proportional(&combined, max_measure_pt - 18.0, family, base_sz);
                for wline in lines {
                    ensure_y(&mut body_pages, &mut cur_y, leading);
                    line_to_page.entry(d.line).or_insert(body_pages.len());
                    let mut run = PositionedRun::basic(
                        margin_x + 12.0,
                        cur_y,
                        "dialogue",
                        wline,
                        Some(d.line),
                    );
                    run.speaker = Some(d.base_name.to_ascii_uppercase());
                    body_pages.last_mut().unwrap().runs.push(run);
                    cur_y += leading;
                }
                cur_y += leading * 0.35;
                after_heading = false;
            }
            _ => {}
        }
    }

    let body_count = body_pages.len();
    pages.extend(body_pages);

    let mut back_idx = 0usize;
    for cp in &options.custom_pages {
        if cp.position != "before_script" {
            back_idx += 1;
            pages.extend(build_custom_matter_pages(
                cp,
                &format!("App-{}", back_idx),
                width_pt,
                height_pt,
                family,
            ));
        }
    }

    let (outline, stats) = build_outline_and_stats(doc, &line_to_page, &HashMap::new(), body_count);
    LaidOutScript {
        title_page: doc.title_page.clone(),
        pages,
        outline,
        stats,
        notes: doc.notes.clone(),
        diagnostics: doc.diagnostics.clone(),
        bookmarks,
        changed_lines: changed_set.iter().copied().collect(),
        options,
    }
}

fn build_custom_matter_pages(
    cp: &CustomPdfPage,
    label_prefix: &str,
    width_pt: f32,
    height_pt: f32,
    family: FontFamily,
) -> Vec<LaidOutPage> {
    let margin_x = 90.0_f32;
    let max_w = width_pt - margin_x * 2.0;
    let sz = 11.5_f32;
    let leading = 15.0_f32;
    let mut pages = Vec::new();

    let make_cp = |idx: usize| -> LaidOutPage {
        let disp = if idx == 0 {
            label_prefix.to_string()
        } else {
            format!("{}.{}", label_prefix, idx + 1)
        };
        LaidOutPage {
            page_number: 0,
            display_number: disp,
            header_label: None,
            revision_label: None,
            paper_tint: None,
            has_revisions: false,
            is_title_page: false,
            is_custom_page: true,
            font_family: family,
            width_pt,
            height_pt,
            runs: Vec::new(),
            images: Vec::new(),
        }
    };

    pages.push(make_cp(0));
    let mut cur_y = 88.0_f32;

    if !cp.title.trim().is_empty() {
        let h_spans = vec![plain_span(
            &cp.title.to_ascii_uppercase(),
            true,
            false,
            true,
        )];
        let hw = spans_width_pt(&h_spans, family, 14.0);
        let mut hrun = PositionedRun::basic(
            ((width_pt - hw) / 2.0).max(margin_x),
            cur_y,
            "custom_title",
            h_spans,
            None,
        );
        hrun.font_size_pt = Some(14.0);
        pages.last_mut().unwrap().runs.push(hrun);
        cur_y += 30.0;
    }

    for raw_line in cp.content.replace("\r\n", "\n").split('\n') {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            cur_y += leading * 0.6;
            continue;
        }
        if let Some((alt, src)) = try_parse_md_image(trimmed) {
            let img_h = 165.0_f32;
            let img_w = 275.0_f32;
            if cur_y + img_h > height_pt - 72.0 {
                let next_i = pages.len();
                pages.push(make_cp(next_i));
                cur_y = 88.0;
            }
            let ix = ((width_pt - img_w) / 2.0).max(margin_x);
            pages.last_mut().unwrap().images.push(PositionedImage {
                x_pt: ix,
                y_pt: cur_y,
                width_pt: img_w,
                height_pt: img_h,
                src,
                alt,
            });
            cur_y += img_h + leading;
            continue;
        }
        let (line_text, is_h) = if let Some(h) = trimmed.strip_prefix("# ") {
            (h.trim(), true)
        } else if let Some(h) = trimmed.strip_prefix("## ") {
            (h.trim(), true)
        } else {
            (trimmed, false)
        };
        let spans = if is_h {
            vec![plain_span(line_text, true, false, false)]
        } else {
            crate::fountain::parse_inline_spans(line_text)
        };
        for wline in wrap_spans_proportional(&spans, max_w, family, sz) {
            if cur_y + leading > height_pt - 72.0 {
                let next_i = pages.len();
                pages.push(make_cp(next_i));
                cur_y = 88.0;
            }
            let mut r = PositionedRun::basic(margin_x, cur_y, "custom_body", wline, None);
            r.font_size_pt = Some(sz);
            pages.last_mut().unwrap().runs.push(r);
            cur_y += leading;
        }
    }

    pages
}

fn to_roman(n: usize) -> String {
    match n {
        1 => "i".into(),
        2 => "ii".into(),
        3 => "iii".into(),
        4 => "iv".into(),
        5 => "v".into(),
        other => format!("i-{}", other),
    }
}

fn try_parse_md_image(trimmed: &str) -> Option<(String, String)> {
    let rest = trimmed.strip_prefix("![")?;
    let close_b = rest.find("](")?;
    let end_p = rest.rfind(')')?;
    if end_p <= close_b + 2 {
        return None;
    }
    let alt = rest[..close_b].trim().to_string();
    let src = rest[close_b + 2..end_p].trim().to_string();
    Some((alt, src))
}

pub fn wrap_spans_proportional(
    spans: &[TextSpan],
    max_width_pt: f32,
    family: FontFamily,
    font_size_pt: f32,
) -> Vec<Vec<TextSpan>> {
    wrap_spans_proportional_indented(spans, max_width_pt, 0.0, family, font_size_pt)
}

/// English morphological + VC-CV syllabic soft hyphenator splitting words of >=7 characters
/// into clean >=3-character syllables for justified book/manuscript typesetting.
pub fn hyphenate_word(word: &str) -> Vec<String> {
    let chars: Vec<char> = word.chars().collect();
    if chars.len() < 7 {
        return vec![word.to_string()];
    }
    // Strip trailing punctuation so we only hyphenate the alphabetic core
    let mut lead_end = 0usize;
    while lead_end < chars.len() && !chars[lead_end].is_alphabetic() {
        lead_end += 1;
    }
    let mut core_end = chars.len();
    while core_end > lead_end && !chars[core_end - 1].is_alphabetic() {
        core_end -= 1;
    }
    let core_len = core_end.saturating_sub(lead_end);
    if core_len < 7
        || !chars[lead_end..core_end]
            .iter()
            .all(|c| c.is_ascii_alphabetic())
    {
        return vec![word.to_string()];
    }

    let core_orig: String = chars[lead_end..core_end].iter().collect();
    let core_low = core_orig.to_ascii_lowercase();
    let is_v = |b: u8| matches!(b, b'a' | b'e' | b'i' | b'o' | b'u' | b'y');
    let has_vowel = |s: &str| s.bytes().any(&is_v);

    let mut cut_points: Vec<usize> = Vec::new();
    let mut stem_start = 0usize;
    let mut stem_end = core_low.len();

    for pref in [
        "electro", "counter", "circum", "under", "inter", "trans", "super", "micro", "multi",
        "over", "anti", "sub", "pre", "pro", "con", "com", "dis", "mis", "non", "out",
    ] {
        if core_low.starts_with(pref) && core_low.len() >= pref.len() + 4 {
            let rem = &core_low[pref.len()..];
            if has_vowel(rem) {
                cut_points.push(pref.len());
                stem_start = pref.len();
                break;
            }
        }
    }

    for suf in [
        "tion", "sion", "ment", "ness", "able", "ible", "ling", "ally", "ence", "ance", "ture",
        "ward", "less", "ship", "hood", "tory", "mory", "ing",
    ] {
        if core_low.ends_with(suf) && stem_end.saturating_sub(stem_start) >= suf.len() + 3 {
            let cand = core_low.len() - suf.len();
            if cand >= stem_start + 3 && has_vowel(&core_low[stem_start..cand]) {
                stem_end = cand;
                break;
            }
        }
    }

    // Internal VC-CV syllable splits inside `[stem_start..stem_end]`
    let bytes = core_low.as_bytes();
    let mut idx = stem_start + 3;
    while idx + 3 <= stem_end {
        let prev_has_v = bytes[stem_start..idx].iter().copied().any(&is_v);
        let next_has_v = bytes[idx..stem_end].iter().copied().any(&is_v);
        let c_left = !is_v(bytes[idx - 1]);
        let c_right = !is_v(bytes[idx]);
        // Do not split common digraphs (`th`, `sh`, `ch`, `ph`, `wh`, `ck`, `qu`, `tr`, `br`, `cr`, `dr`, `gr`, `pr`, `st`)
        let pair = [bytes[idx - 1], bytes[idx]];
        let indivisible = matches!(
            &pair,
            b"th"
                | b"sh"
                | b"ch"
                | b"ph"
                | b"wh"
                | b"ck"
                | b"qu"
                | b"tr"
                | b"br"
                | b"cr"
                | b"dr"
                | b"gr"
                | b"pr"
                | b"st"
                | b"sp"
                | b"pl"
                | b"bl"
                | b"cl"
                | b"fl"
                | b"gl"
        );
        if prev_has_v && next_has_v && c_left && c_right && !indivisible {
            cut_points.push(idx);
            stem_start = idx;
            idx += 3;
        } else {
            idx += 1;
        }
    }

    if stem_end < core_low.len() {
        cut_points.push(stem_end);
    }
    cut_points.sort_unstable();
    cut_points.dedup();

    if cut_points.is_empty() {
        return vec![word.to_string()];
    }

    let mut parts = Vec::with_capacity(cut_points.len() + 1);
    let mut prev = 0usize;
    for cp in cut_points {
        let mut piece = String::new();
        if prev == 0 && lead_end > 0 {
            piece.extend(&chars[..lead_end]);
        }
        piece.push_str(&core_orig[prev..cp]);
        parts.push(piece);
        prev = cp;
    }
    let mut tail = String::from(&core_orig[prev..]);
    if core_end < chars.len() {
        tail.extend(&chars[core_end..]);
    }
    parts.push(tail);
    parts
}

/// Knuth-Plass dynamic-programming optimal paragraph line breaker with optional syllabic soft hyphenation.
pub fn wrap_spans_knuth_plass(
    spans: &[TextSpan],
    max_width_pt: f32,
    first_indent_pt: f32,
    family: FontFamily,
    font_size_pt: f32,
    allow_hyphenation: bool,
) -> Vec<Vec<TextSpan>> {
    #[derive(Clone, Copy)]
    struct KpChunk {
        start: usize,
        end: usize,
        width_pt: f32,
        hyphen_after: bool, // true if breaking after this chunk requires inserting '-'
    }

    let est_chars: usize = spans.iter().map(|s| s.text.len()).sum();
    let mut raw_styled: Vec<(char, CharStyle)> = Vec::with_capacity(est_chars);
    for s in spans {
        let st = CharStyle {
            bold: s.bold,
            italic: s.italic,
            underline: s.underline,
        };
        for ch in s.text.chars() {
            raw_styled.push((ch, st));
        }
    }
    if raw_styled.is_empty() {
        return vec![vec![plain_span("", false, false, false)]];
    }

    let char_w = |ch: char, bold: bool| -> f32 {
        (glyph_width_thousandths(ch, family, bold) as f32 / 1000.0) * font_size_pt
    };
    let space_w = char_w(' ', false);
    let hyphen_w = char_w('-', false);

    // Split into whitespace-delimited words, then optionally split words into syllable KpChunks
    // backed by zero-copy index ranges into `raw_styled`.
    let mut chunks: Vec<KpChunk> = Vec::with_capacity((est_chars / 5).max(8));
    let mut idx = 0usize;
    while idx < raw_styled.len() {
        while idx < raw_styled.len() && raw_styled[idx].0 == ' ' {
            idx += 1;
        }
        if idx >= raw_styled.len() {
            break;
        }
        let start = idx;
        while idx < raw_styled.len() && raw_styled[idx].0 != ' ' {
            idx += 1;
        }
        let word_slice = &raw_styled[start..idx];
        let uniform_style = word_slice.windows(2).all(|w| w[0].1 == w[1].1);

        if allow_hyphenation && uniform_style && word_slice.len() >= 7 {
            let plain_w: String = word_slice.iter().map(|(c, _)| *c).collect();
            let syllables = hyphenate_word(&plain_w);
            if syllables.len() > 1 {
                let mut cur_off = start;
                for (s_i, syl) in syllables.iter().enumerate() {
                    let syl_len = syl.chars().count();
                    let syl_end = cur_off + syl_len;
                    let w: f32 = raw_styled[cur_off..syl_end]
                        .iter()
                        .map(|(c, s)| char_w(*c, s.bold))
                        .sum();
                    chunks.push(KpChunk {
                        start: cur_off,
                        end: syl_end,
                        width_pt: w,
                        hyphen_after: s_i + 1 < syllables.len(),
                    });
                    cur_off = syl_end;
                }
                continue;
            }
        }

        let w: f32 = word_slice.iter().map(|(c, s)| char_w(*c, s.bold)).sum();
        chunks.push(KpChunk {
            start,
            end: idx,
            width_pt: w,
            hyphen_after: false,
        });
    }

    let n = chunks.len();
    if n == 0 {
        return vec![vec![plain_span("", false, false, false)]];
    }

    // DP: dp[i] = optimal badness for chunks[0..i]
    let mut dp = vec![f64::INFINITY; n + 1];
    let mut prev = vec![0usize; n + 1];
    dp[0] = 0.0;

    for start in 0..n {
        if !dp[start].is_finite() {
            continue;
        }
        let budget = (max_width_pt - if start == 0 { first_indent_pt } else { 0.0 }).max(48.0);
        let prev_was_hyphen = start > 0 && chunks[start - 1].hyphen_after;

        let mut acc_w = 0.0_f32;
        let mut spaces_in_line = 0usize;

        for end in (start + 1)..=n {
            if end > start + 1 && !chunks[end - 2].hyphen_after {
                acc_w += space_w;
                spaces_in_line += 1;
            }
            acc_w += chunks[end - 1].width_pt;
            let needs_hyphen = chunks[end - 1].hyphen_after && end < n;
            let line_w = acc_w + if needs_hyphen { hyphen_w } else { 0.0 };

            if line_w > budget && end > start + 1 {
                break;
            }

            let is_last_line = end == n;
            let slack = (budget - line_w).max(0.0);
            let cost = if line_w > budget {
                // Single overlong word fallback
                1_000_000.0 + ((line_w - budget) as f64) * 1000.0
            } else if is_last_line {
                // Last line is ragged-right: zero slack cost, slight penalty only for 1-word runt lines
                if n > 4 && line_w < budget * 0.14 {
                    120.0
                } else {
                    0.0
                }
            } else {
                let stretch_cap = (spaces_in_line.max(1) as f32 * space_w * 0.9).max(8.0);
                let ratio = (slack / stretch_cap) as f64;
                let mut c = ratio * ratio * ratio * 100.0;
                if spaces_in_line == 0 {
                    c += 5000.0;
                }
                if needs_hyphen {
                    c += 75.0;
                    if prev_was_hyphen {
                        c += 220.0;
                    }
                }
                c
            };

            let cand = dp[start] + cost;
            if cand < dp[end] {
                dp[end] = cand;
                prev[end] = start;
            }
        }
    }

    // Reconstruct optimal line ranges
    let mut ranges = Vec::new();
    let mut cur = n;
    while cur > 0 {
        let p = prev[cur];
        ranges.push((p, cur));
        cur = p;
    }
    ranges.reverse();

    let mut out_lines = Vec::with_capacity(ranges.len());
    let mut line_chars: Vec<(char, CharStyle)> = Vec::with_capacity(96);
    let default_style = CharStyle {
        bold: false,
        italic: false,
        underline: false,
    };
    for (s, e) in ranges {
        line_chars.clear();
        for k in s..e {
            if k > s && !chunks[k - 1].hyphen_after {
                let sp_style = raw_styled[chunks[k - 1].start..chunks[k - 1].end]
                    .last()
                    .map(|(_, st)| *st)
                    .unwrap_or(default_style);
                line_chars.push((' ', sp_style));
            }
            line_chars.extend_from_slice(&raw_styled[chunks[k].start..chunks[k].end]);
        }
        if chunks[e - 1].hyphen_after && e < n {
            let hy_style = raw_styled[chunks[e - 1].start..chunks[e - 1].end]
                .last()
                .map(|(_, st)| *st)
                .unwrap_or(default_style);
            line_chars.push(('-', hy_style));
        }
        out_lines.push(coalesce_styled_chars(&line_chars));
    }
    out_lines
}

fn wrap_spans_proportional_indented(
    spans: &[TextSpan],
    max_width_pt: f32,
    first_indent_pt: f32,
    family: FontFamily,
    font_size_pt: f32,
) -> Vec<Vec<TextSpan>> {
    let est_chars: usize = spans.iter().map(|s| s.text.len()).sum();
    let mut styled: Vec<(char, CharStyle)> = Vec::with_capacity(est_chars);
    for s in spans {
        let st = CharStyle {
            bold: s.bold,
            italic: s.italic,
            underline: s.underline,
        };
        for ch in s.text.chars() {
            styled.push((ch, st));
        }
    }
    if styled.is_empty() {
        return vec![vec![plain_span("", false, false, false)]];
    }

    let mut out_lines: Vec<Vec<TextSpan>> = Vec::new();
    let mut pos = 0usize;
    let total = styled.len();

    while pos < total {
        let is_first = out_lines.is_empty();
        if !is_first {
            while pos < total && styled[pos].0 == ' ' {
                pos += 1;
            }
            if pos >= total {
                break;
            }
        }
        let budget = (max_width_pt - if is_first { first_indent_pt } else { 0.0 }).max(48.0);
        let mut acc_w = 0.0_f32;
        let mut end = pos;
        let mut last_space = None;

        while end < total {
            let (ch, st) = styled[end];
            let cw = (glyph_width_thousandths(ch, family, st.bold) as f32 / 1000.0) * font_size_pt;
            if ch == ' ' {
                last_space = Some(end);
            }
            if acc_w + cw > budget && end > pos {
                break;
            }
            acc_w += cw;
            end += 1;
        }

        let actual_end = if end >= total {
            total
        } else {
            last_space.filter(|&sp| sp > pos).unwrap_or(end)
        };

        let mut trimmed_end = actual_end;
        while trimmed_end > pos && styled[trimmed_end - 1].0 == ' ' {
            trimmed_end -= 1;
        }
        out_lines.push(coalesce_styled_chars(&styled[pos..trimmed_end]));
        pos = actual_end;
        if pos < total && styled[pos].0 == ' ' {
            pos += 1;
        }
    }

    out_lines
}

fn compute_allowed_scenes(doc: &Document, options: &LayoutOptions) -> Option<HashSet<usize>> {
    let filter_scenes = !options.only_scenes.is_empty();
    let filter_char = options
        .only_character
        .as_ref()
        .map(|s| s.trim().to_ascii_uppercase())
        .filter(|s| !s.is_empty());

    if !filter_scenes && filter_char.is_none() {
        return None;
    }

    let wanted_nums: HashSet<String> = options
        .only_scenes
        .iter()
        .map(|s| s.trim().trim_matches('#').to_ascii_uppercase())
        .filter(|s| !s.is_empty())
        .collect();

    let mut allowed = HashSet::new();
    let mut cur_scene_line: Option<usize> = None;
    let mut cur_scene_num = 0usize;
    let mut cur_matches_num = false;
    let mut cur_matches_char = filter_char.is_none();

    let flush = |allowed: &mut HashSet<usize>, ln: Option<usize>, ok_num: bool, ok_char: bool| {
        if let Some(l) = ln
            && ok_num
            && ok_char
        {
            allowed.insert(l);
        }
    };

    for el in &doc.elements {
        match el {
            Element::SceneHeading {
                text,
                scene_number,
                line,
                ..
            } => {
                flush(
                    &mut allowed,
                    cur_scene_line,
                    cur_matches_num,
                    cur_matches_char,
                );
                cur_scene_num += 1;
                cur_scene_line = Some(*line);
                let num_str = scene_number
                    .clone()
                    .unwrap_or_else(|| cur_scene_num.to_string())
                    .to_ascii_uppercase();
                cur_matches_num = !filter_scenes
                    || wanted_nums.contains(&num_str)
                    || wanted_nums
                        .iter()
                        .any(|w| text.to_ascii_uppercase().contains(w));
                cur_matches_char = filter_char.is_none();
            }
            Element::Dialogue(d) => {
                if let Some(ref fc) = filter_char
                    && d.base_name.to_ascii_uppercase() == *fc
                {
                    cur_matches_char = true;
                }
            }
            Element::DualDialogue { left, right, .. } => {
                if let Some(ref fc) = filter_char
                    && (left.base_name.to_ascii_uppercase() == *fc
                        || right.base_name.to_ascii_uppercase() == *fc)
                {
                    cur_matches_char = true;
                }
            }
            _ => {}
        }
    }
    flush(
        &mut allowed,
        cur_scene_line,
        cur_matches_num,
        cur_matches_char,
    );
    Some(allowed)
}

struct ExpandedDialogueLine {
    x_pt: f32,
    role: String,
    spans: Vec<TextSpan>,
    source_line: Option<usize>,
    is_blank: bool,
}

#[allow(clippy::too_many_arguments)]
fn expand_dialogue_lines(
    block: &DialogueBlock,
    char_x: f32,
    paren_x: f32,
    speech_x: f32,
    char_max: usize,
    paren_max: usize,
    speech_max: usize,
    cue_prefix: Option<&str>,
) -> Vec<ExpandedDialogueLine> {
    let mut out = Vec::new();
    let char_label = match cue_prefix {
        Some(p) => format!("{}{}", p, block.character),
        None => block.character.clone(),
    };
    let char_wrapped = wrap_spans(
        &[plain_span(&char_label, cue_prefix.is_some(), false, false)],
        char_max,
        0,
    );
    for w in char_wrapped {
        out.push(ExpandedDialogueLine {
            x_pt: char_x,
            role: "character".to_string(),
            spans: w,
            source_line: Some(block.line),
            is_blank: false,
        });
    }

    for part in &block.parts {
        match part {
            DialoguePart::Parenthetical { text, line } => {
                let wrapped = wrap_spans(&[plain_span(text, false, false, false)], paren_max, 1);
                for w in wrapped {
                    out.push(ExpandedDialogueLine {
                        x_pt: paren_x,
                        role: "parenthetical".to_string(),
                        spans: w,
                        source_line: Some(*line),
                        is_blank: false,
                    });
                }
            }
            DialoguePart::Speech { spans, line, .. } => {
                let wrapped = wrap_spans(spans, speech_max, 0);
                for w in wrapped {
                    out.push(ExpandedDialogueLine {
                        x_pt: speech_x,
                        role: "dialogue".to_string(),
                        spans: w,
                        source_line: Some(*line),
                        is_blank: false,
                    });
                }
            }
            DialoguePart::Blank { line } => {
                out.push(ExpandedDialogueLine {
                    x_pt: speech_x,
                    role: "dialogue".to_string(),
                    spans: Vec::new(),
                    source_line: Some(*line),
                    is_blank: true,
                });
            }
        }
    }

    out
}

fn build_title_page(
    doc: &Document,
    width_pt: f32,
    height_pt: f32,
    family: FontFamily,
) -> LaidOutPage {
    let mut runs = Vec::new();
    let center_line =
        |spans: Vec<TextSpan>, row: usize, role: &str, line: Option<usize>| -> PositionedRun {
            let text_w = spans_width_pt(&spans, family, FONT_SIZE_PT);
            let x = ((width_pt - text_w) / 2.0).max(72.0);
            let y = 72.0 + (row as f32 + 0.82) * LINE_HEIGHT_PT;
            PositionedRun::basic(x, y, role, spans, line)
        };

    let mut center_row = 17usize;

    if let Some(entry) = find_title_entry(doc, &["title"]) {
        for val in &entry.values {
            let parsed = crate::fountain::parse_inline_spans(val);
            for w in wrap_spans(&parsed, 52, 0) {
                runs.push(center_line(w, center_row, "title", Some(entry.line)));
                center_row += 1;
            }
        }
        center_row += 2;
    }

    if let Some(entry) = find_title_entry(doc, &["credit"]) {
        for val in &entry.values {
            let parsed = crate::fountain::parse_inline_spans(val);
            for w in wrap_spans(&parsed, 52, 0) {
                runs.push(center_line(w, center_row, "credit", Some(entry.line)));
                center_row += 1;
            }
        }
        center_row += 1;
    }

    if let Some(entry) = find_title_entry(doc, &["author", "authors"]) {
        for val in &entry.values {
            let parsed = crate::fountain::parse_inline_spans(val);
            for w in wrap_spans(&parsed, 52, 0) {
                runs.push(center_line(w, center_row, "author", Some(entry.line)));
                center_row += 1;
            }
        }
        center_row += 2;
    }

    if let Some(entry) = find_title_entry(doc, &["source"]) {
        for val in &entry.values {
            let parsed = crate::fountain::parse_inline_spans(val);
            for w in wrap_spans(&parsed, 52, 0) {
                runs.push(center_line(w, center_row, "source", Some(entry.line)));
                center_row += 1;
            }
        }
    }

    let mut left_lines: Vec<(Vec<TextSpan>, usize)> = Vec::new();
    for key in ["contact", "notes", "copyright"] {
        if let Some(entry) = find_title_entry(doc, &[key]) {
            if !left_lines.is_empty() {
                left_lines.push((Vec::new(), entry.line));
            }
            for val in &entry.values {
                let parsed = crate::fountain::parse_inline_spans(val);
                for w in wrap_spans(&parsed, 30, 0) {
                    left_lines.push((w, entry.line));
                }
            }
        }
    }
    let left_start_row = 52usize.saturating_sub(left_lines.len());
    for (offset, (spans, src_line)) in left_lines.into_iter().enumerate() {
        if !spans.is_empty() {
            runs.push(PositionedRun::basic(
                108.0,
                72.0 + ((left_start_row + offset) as f32 + 0.82) * LINE_HEIGHT_PT,
                "title_meta_left",
                spans,
                Some(src_line),
            ));
        }
    }

    let mut right_lines: Vec<(Vec<TextSpan>, usize)> = Vec::new();
    for key in ["draft date", "date", "revision"] {
        if let Some(entry) = find_title_entry(doc, &[key]) {
            if !right_lines.is_empty() {
                right_lines.push((Vec::new(), entry.line));
            }
            for val in &entry.values {
                let parsed = crate::fountain::parse_inline_spans(val);
                for w in wrap_spans(&parsed, 26, 0) {
                    right_lines.push((w, entry.line));
                }
            }
        }
    }
    let right_start_row = 52usize.saturating_sub(right_lines.len());
    let right_margin_x = width_pt - 72.0;
    for (offset, (spans, src_line)) in right_lines.into_iter().enumerate() {
        if !spans.is_empty() {
            let text_w = spans_width_pt(&spans, family, FONT_SIZE_PT);
            let x = (right_margin_x - text_w).max(340.0);
            runs.push(PositionedRun::basic(
                x,
                72.0 + ((right_start_row + offset) as f32 + 0.82) * LINE_HEIGHT_PT,
                "title_meta_right",
                spans,
                Some(src_line),
            ));
        }
    }

    LaidOutPage {
        page_number: 0,
        display_number: "Title".to_string(),
        header_label: None,
        revision_label: None,
        paper_tint: None,
        has_revisions: false,
        is_title_page: true,
        is_custom_page: false,
        font_family: family,
        width_pt,
        height_pt,
        runs,
        images: Vec::new(),
    }
}

fn find_title_entry<'a>(doc: &'a Document, keys: &[&str]) -> Option<&'a TitleEntry> {
    doc.title_page.iter().find(|e| {
        let lower = e.key.to_ascii_lowercase();
        keys.iter().any(|k| *k == lower)
    })
}

pub fn plain_span(text: &str, bold: bool, italic: bool, underline: bool) -> TextSpan {
    TextSpan {
        text: text.to_string(),
        bold,
        italic,
        underline,
    }
}

pub fn spans_char_len(spans: &[TextSpan]) -> usize {
    spans.iter().map(|s| s.text.chars().count()).sum()
}

pub fn wrap_spans(
    spans: &[TextSpan],
    max_chars: usize,
    hanging_indent: usize,
) -> Vec<Vec<TextSpan>> {
    let max_chars = max_chars.max(8);
    let est_chars: usize = spans.iter().map(|s| s.text.len()).sum();
    let mut styled: Vec<(char, CharStyle)> = Vec::with_capacity(est_chars);
    for s in spans {
        let st = CharStyle {
            bold: s.bold,
            italic: s.italic,
            underline: s.underline,
        };
        for ch in s.text.chars() {
            styled.push((ch, st));
        }
    }

    if styled.is_empty() {
        return vec![vec![plain_span("", false, false, false)]];
    }

    let mut out_lines: Vec<Vec<TextSpan>> = Vec::new();
    let mut padded_scratch: Vec<(char, CharStyle)> = Vec::new();
    let mut pos = 0usize;
    let total = styled.len();

    while pos < total {
        let is_continuation = !out_lines.is_empty();
        let prefix_spaces = if is_continuation {
            hanging_indent.min(max_chars / 2)
        } else {
            0
        };
        let avail = max_chars - prefix_spaces;

        if is_continuation {
            while pos < total && styled[pos].0 == ' ' {
                pos += 1;
            }
            if pos >= total {
                break;
            }
        }

        let end = if pos + avail >= total {
            total
        } else {
            let mut break_at = None;
            for k in (pos + 1..=pos + avail).rev() {
                if styled[k].0 == ' ' {
                    break_at = Some(k);
                    break;
                }
                if styled[k - 1].0 == '-' && k - pos > 3 {
                    break_at = Some(k);
                    break;
                }
            }
            break_at.unwrap_or(pos + avail)
        };

        let mut trimmed_end = end;
        while trimmed_end > pos && styled[trimmed_end - 1].0 == ' ' {
            trimmed_end -= 1;
        }

        if prefix_spaces == 0 {
            out_lines.push(coalesce_styled_chars(&styled[pos..trimmed_end]));
        } else {
            padded_scratch.clear();
            padded_scratch.reserve(prefix_spaces + (trimmed_end - pos));
            let pad_style = styled[pos].1;
            for _ in 0..prefix_spaces {
                padded_scratch.push((' ', pad_style));
            }
            padded_scratch.extend_from_slice(&styled[pos..trimmed_end]);
            out_lines.push(coalesce_styled_chars(&padded_scratch));
        }

        pos = end;
        if pos < total && styled[pos].0 == ' ' {
            pos += 1;
        }
    }

    out_lines
}

fn coalesce_styled_chars(chars: &[(char, CharStyle)]) -> Vec<TextSpan> {
    if chars.is_empty() {
        return vec![plain_span("", false, false, false)];
    }
    let mut out: Vec<TextSpan> = Vec::new();
    let mut cur_style = chars[0].1;
    let mut buf = String::with_capacity(chars.len());

    for &(ch, st) in chars {
        if st != cur_style {
            out.push(TextSpan {
                text: std::mem::take(&mut buf),
                bold: cur_style.bold,
                italic: cur_style.italic,
                underline: cur_style.underline,
            });
            cur_style = st;
        }
        buf.push(ch);
    }
    if !buf.is_empty() {
        out.push(TextSpan {
            text: buf,
            bold: cur_style.bold,
            italic: cur_style.italic,
            underline: cur_style.underline,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fountain::parse_fountain;

    #[test]
    fn paginates_long_dialogue_with_more_and_contd() {
        let mut src =
            String::from("Title: TEST FILM\nAuthor: Jane Doe\n\nINT. STUDIO - DAY\n\nNARRATOR\n");
        for i in 0..65 {
            src.push_str(&format!(
                "This is spoken line number {} inside a very long monologue that must cross pages cleanly.\n",
                i + 1
            ));
        }

        let doc = parse_fountain(&src);
        let laid = layout_script(&doc, LayoutOptions::default());

        assert!(laid.pages[0].is_title_page);
        assert!(laid.pages.len() >= 3);
        assert_eq!(laid.pages[1].header_label, None);
        assert_eq!(laid.pages[2].header_label.as_deref(), Some("2."));

        let p1_has_more = laid.pages[1]
            .runs
            .iter()
            .any(|r| r.role == "more" && r.spans[0].text == "(MORE)");
        let p2_has_contd = laid.pages[2]
            .runs
            .iter()
            .any(|r| r.role == "character" && r.spans[0].text == "NARRATOR (CONT'D)");

        assert!(p1_has_more);
        assert!(p2_has_contd);
    }

    #[test]
    fn diff_adds_revision_stars_and_actor_sides_highlight() {
        let old_src = "INT. ROOM - DAY\n\nALICE\nHello world.\n";
        let new_src = "INT. ROOM - DAY\n\nALICE\nHello brave new world!\n\nBOB\nHi Alice!\n";
        let changed = compute_changed_lines(old_src, new_src);
        assert!(changed.contains(&4));

        let doc = parse_fountain(new_src);
        let opts = LayoutOptions {
            highlight_character: Some("ALICE".to_string()),
            revision_color: Some("blue".to_string()),
            colored_pages: true,
            ..Default::default()
        };
        let laid = layout_script_with_changed_set(&doc, opts, &changed);
        assert!(laid.pages[0].has_revisions);
        assert!(
            laid.pages[0]
                .runs
                .iter()
                .any(|r| r.role == "revision_star" && r.spans[0].text == "*")
        );
        assert!(laid.pages[0].runs.iter().any(|r| r.highlighted));
    }

    #[test]
    fn supports_prose_novel_and_custom_front_back_pages() {
        let src = "Title: THE NORTH SEA\nAuthor: Clara Moreau\n\n# Chapter One\n\nThe fog rolled inland over the slate harbor.\n\n# Chapter Two\n\nDawn broke clear and cold.\n";
        let doc = parse_fountain(src);
        let opts = LayoutOptions {
            script_mode: ScriptMode::Novel,
            custom_pages: vec![
                CustomPdfPage {
                    id: "p1".into(),
                    title: "Epigraph".into(),
                    position: "before_script".into(),
                    content: "*For those who watch the horizon.*".into(),
                },
                CustomPdfPage {
                    id: "p2".into(),
                    title: "Author's Note".into(),
                    position: "after_script".into(),
                    content: "Researched at McMurdo Station.".into(),
                },
            ],
            ..Default::default()
        };
        let laid = layout_script(&doc, opts);
        // Title + Epigraph + Chapter 1 + Chapter 2 + Author's Note = 5 pages, Times font!
        assert_eq!(laid.pages.len(), 5);
        assert_eq!(laid.pages[2].font_family, FontFamily::Times);
        assert!(laid.pages[1].is_custom_page);
        assert!(laid.pages[4].is_custom_page);
    }
}
