use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap};

/// Normalize `\r\n` and bare `\r` to `\n` without allocating when `\r` is absent.
pub fn normalize_newlines(input: &str) -> Cow<'_, str> {
    if input.contains('\r') {
        Cow::Owned(input.replace("\r\n", "\n").replace('\r', "\n"))
    } else {
        Cow::Borrowed(input)
    }
}

fn is_false(b: &bool) -> bool {
    !*b
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct TextSpan {
    pub text: String,
    #[serde(default, skip_serializing_if = "is_false")]
    pub bold: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub italic: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub underline: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct TitleEntry {
    pub key: String,
    pub values: Vec<String>,
    pub line: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DialoguePart {
    Speech {
        text: String,
        spans: Vec<TextSpan>,
        line: usize,
    },
    Parenthetical {
        text: String,
        line: usize,
    },
    Blank {
        line: usize,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DialogueBlock {
    pub character: String,
    pub base_name: String,
    pub extension: Option<String>,
    pub dual: bool,
    pub parts: Vec<DialoguePart>,
    pub line: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Element {
    Section {
        depth: usize,
        title: String,
        line: usize,
    },
    Synopsis {
        text: String,
        line: usize,
    },
    SceneHeading {
        text: String,
        scene_number: Option<String>,
        forced: bool,
        line: usize,
    },
    Action {
        text: String,
        spans: Vec<TextSpan>,
        centered: bool,
        line: usize,
    },
    Dialogue(DialogueBlock),
    DualDialogue {
        left: DialogueBlock,
        right: DialogueBlock,
        line: usize,
    },
    Transition {
        text: String,
        forced: bool,
        line: usize,
    },
    Lyric {
        text: String,
        spans: Vec<TextSpan>,
        line: usize,
    },
    PageBreak {
        line: usize,
    },
}

impl Element {
    pub fn line(&self) -> usize {
        match self {
            Element::Section { line, .. }
            | Element::Synopsis { line, .. }
            | Element::SceneHeading { line, .. }
            | Element::Action { line, .. }
            | Element::DualDialogue { line, .. }
            | Element::Transition { line, .. }
            | Element::Lyric { line, .. }
            | Element::PageBreak { line } => *line,
            Element::Dialogue(d) => d.line,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InlineNote {
    pub text: String,
    pub line: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Diagnostic {
    pub severity: String,
    pub message: String,
    pub line: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutlineNode {
    pub id: String,
    pub kind: String, // "section" | "scene"
    pub depth: usize,
    pub title: String,
    pub scene_number: Option<String>,
    pub location_type: Option<String>, // INT / EXT / I/E / OTHER
    pub time_of_day: Option<String>,
    pub color: Option<String>,
    pub storylines: Vec<String>,
    pub markers: Vec<String>,
    pub reviews: Vec<String>,
    pub omitted: bool,
    pub eighths: usize,
    pub synopses: Vec<String>,
    pub notes: Vec<String>,
    pub characters: Vec<String>,
    pub line: usize,
    pub end_line: usize,
    pub page: usize,
    pub children: Vec<OutlineNode>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct CharacterStat {
    pub name: String,
    pub cues: usize,
    pub lines: usize,
    pub words: usize,
    pub scenes: usize,
    pub first_line: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct ScriptStats {
    pub page_count: usize,
    pub estimated_minutes: usize,
    pub scene_count: usize,
    pub section_count: usize,
    pub word_count: usize,
    pub action_words: usize,
    pub dialogue_words: usize,
    pub int_scenes: usize,
    pub ext_scenes: usize,
    pub other_scenes: usize,
    pub characters: Vec<CharacterStat>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct Document {
    pub title_page: Vec<TitleEntry>,
    pub elements: Vec<Element>,
    pub notes: Vec<InlineNote>,
    pub diagnostics: Vec<Diagnostic>,
    pub total_lines: usize,
}

impl Document {
    pub fn title_value(&self, key_lower: &str) -> Option<String> {
        self.title_page
            .iter()
            .find(|e| e.key.to_ascii_lowercase() == key_lower)
            .map(|e| e.values.join("\n"))
    }
}

#[derive(Debug, Clone)]
struct SourceLine {
    no: usize,
    raw: String,
    /// True if line contains only 2+ spaces (Fountain intentional blank line in dialogue)
    two_space_blank: bool,
}

impl SourceLine {
    fn is_blank(&self) -> bool {
        self.raw.trim().is_empty() && !self.two_space_blank
    }
}

/// Parse a strict Fountain 1.1 document into AST + notes + diagnostics.
pub fn parse_fountain(input: &str) -> Document {
    let normalized = normalize_newlines(input);
    let total_lines = normalized.split('\n').count().max(1);

    let (lines, notes, mut diagnostics) = preprocess_boneyard_and_notes(&normalized);

    let (title_page, body_start) = parse_title_page(&lines);
    let body = &lines[body_start..];

    let mut elements: Vec<Element> = Vec::new();
    let mut i = 0;

    while i < body.len() {
        let line = &body[i];
        if line.is_blank() && !line.two_space_blank {
            i += 1;
            continue;
        }
        if line.two_space_blank {
            // Outside dialogue, a two-space line is treated as blank/empty action spacer
            i += 1;
            continue;
        }

        let prev_blank = if i == 0 { true } else { body[i - 1].is_blank() };
        let next_blank = if i + 1 >= body.len() {
            true
        } else {
            body[i + 1].is_blank()
        };

        let trimmed = line.raw.trim();
        let ltrimmed = line.raw.trim_start();

        // 1. Page Break: === (3 or more '=')
        if trimmed.len() >= 3 && trimmed.chars().all(|c| c == '=') {
            elements.push(Element::PageBreak { line: line.no });
            i += 1;
            continue;
        }

        // 2. Section: starts with 1..=6 '#'
        if ltrimmed.starts_with('#') {
            let depth = ltrimmed.chars().take_while(|&c| c == '#').count();
            if (1..=6).contains(&depth) {
                let title = ltrimmed[depth..].trim().to_string();
                elements.push(Element::Section {
                    depth,
                    title,
                    line: line.no,
                });
                i += 1;
                continue;
            }
        }

        // 3. Synopsis: starts with single '=' (already checked not ===)
        if let Some(rest) = ltrimmed.strip_prefix('=')
            && !rest.starts_with('=')
        {
            elements.push(Element::Synopsis {
                text: rest.trim().to_string(),
                line: line.no,
            });
            i += 1;
            continue;
        }

        // 4. Forced Action: starts with '!' (preserve Markdown image syntax `![alt](url)`)
        if let Some(rest) = ltrimmed.strip_prefix('!') {
            let text =
                if rest.starts_with('[') && rest.contains("](") && rest.trim_end().ends_with(')') {
                    ltrimmed.trim().to_string()
                } else {
                    rest.to_string()
                };
            let spans = parse_inline_spans(&text);
            elements.push(Element::Action {
                text,
                spans,
                centered: false,
                line: line.no,
            });
            i += 1;
            continue;
        }

        // 5. Lyric: starts with '~'
        if let Some(rest) = ltrimmed.strip_prefix('~') {
            let text = rest.trim_start().to_string();
            let spans = parse_inline_spans(&text);
            elements.push(Element::Lyric {
                text,
                spans,
                line: line.no,
            });
            i += 1;
            continue;
        }

        // 6. Centered Text: > ... <
        if trimmed.starts_with('>') && trimmed.ends_with('<') && trimmed.len() >= 2 {
            let inner = trimmed[1..trimmed.len() - 1].trim().to_string();
            let spans = parse_inline_spans(&inner);
            elements.push(Element::Action {
                text: inner,
                spans,
                centered: true,
                line: line.no,
            });
            i += 1;
            continue;
        }

        // 7. Forced Transition: > ... (not ending with <)
        if let Some(rest) = trimmed.strip_prefix('>') {
            elements.push(Element::Transition {
                text: rest.trim().to_string(),
                forced: true,
                line: line.no,
            });
            i += 1;
            continue;
        }

        // 8. Scene Heading (requires prev_blank)
        if prev_blank
            && let Some((heading, scene_number, forced)) = try_parse_scene_heading(ltrimmed)
        {
            elements.push(Element::SceneHeading {
                text: heading,
                scene_number,
                forced,
                line: line.no,
            });
            i += 1;
            continue;
        }

        // 9. Standard Transition: prev_blank && next_blank && ALL CAPS ending in "TO:"
        if prev_blank && next_blank && is_standard_transition(trimmed) {
            elements.push(Element::Transition {
                text: trimmed.to_string(),
                forced: false,
                line: line.no,
            });
            i += 1;
            continue;
        }

        // 10. Character + Dialogue block: prev_blank && !next_blank
        if prev_blank
            && !next_blank
            && let Some((display_char, base_name, extension, dual)) = try_parse_character(ltrimmed)
        {
            let char_line = line.no;
            let mut parts = Vec::new();
            i += 1;

            while i < body.len() {
                let dline = &body[i];
                if dline.two_space_blank {
                    parts.push(DialoguePart::Blank { line: dline.no });
                    i += 1;
                    continue;
                }
                if dline.is_blank() {
                    break;
                }
                let dtrim = dline.raw.trim();
                if dtrim.starts_with('(') && dtrim.ends_with(')') && dtrim.len() >= 2 {
                    parts.push(DialoguePart::Parenthetical {
                        text: dtrim.to_string(),
                        line: dline.no,
                    });
                } else {
                    let text = dtrim.to_string();
                    let spans = parse_inline_spans(&text);
                    parts.push(DialoguePart::Speech {
                        text,
                        spans,
                        line: dline.no,
                    });
                }
                i += 1;
            }

            if parts.is_empty() {
                diagnostics.push(Diagnostic {
                    severity: "warning".to_string(),
                    message: format!("Character '{}' has no dialogue lines", display_char),
                    line: char_line,
                });
            }

            let block = DialogueBlock {
                character: display_char,
                base_name,
                extension,
                dual,
                parts,
                line: char_line,
            };

            if dual {
                if let Some(Element::Dialogue(prev_dialogue)) = elements.last().cloned() {
                    elements.pop();
                    let pair_line = prev_dialogue.line;
                    elements.push(Element::DualDialogue {
                        left: prev_dialogue,
                        right: block,
                        line: pair_line,
                    });
                    continue;
                } else {
                    diagnostics.push(Diagnostic {
                        severity: "warning".to_string(),
                        message: "Dual dialogue '^' has no preceding dialogue block to pair with"
                            .to_string(),
                        line: char_line,
                    });
                }
            }

            elements.push(Element::Dialogue(block));
            continue;
        }

        // 11. Default: Action paragraph (collect consecutive normal action lines or keep line-accurate)
        // Keeping consecutive non-special lines grouped with '\n' preserves Fountain hard line breaks
        // while keeping blank-line paragraph separation exact!
        let start_line = line.no;
        let mut action_lines: Vec<String> = vec![clean_action_line(&line.raw)];
        i += 1;

        while i < body.len() {
            let next = &body[i];
            if next.is_blank() {
                break;
            }
            let nt = next.raw.trim();
            let nlt = next.raw.trim_start();
            // Stop if next line is an explicit single-line construct that doesn't require prev_blank
            if (nt.len() >= 3 && nt.chars().all(|c| c == '='))
                || nlt.starts_with('#')
                || (nlt.starts_with('=') && !nlt.starts_with("=="))
                || nlt.starts_with('!')
                || nlt.starts_with('~')
                || nt.starts_with('>')
            {
                break;
            }
            action_lines.push(clean_action_line(&next.raw));
            i += 1;
        }

        let text = action_lines.join("\n");
        let spans = parse_inline_spans(&text);
        elements.push(Element::Action {
            text,
            spans,
            centered: false,
            line: start_line,
        });
    }

    Document {
        title_page,
        elements,
        notes,
        diagnostics,
        total_lines,
    }
}

fn clean_action_line(raw: &str) -> String {
    raw.trim_end().to_string()
}

/// Strip `/* ... */` boneyards and extract `[[ ... ]]` notes while preserving 1-based line numbers.
fn preprocess_boneyard_and_notes(
    input: &str,
) -> (Vec<SourceLine>, Vec<InlineNote>, Vec<Diagnostic>) {
    // Fast path when neither boneyards nor inline notes appear anywhere in the document.
    if !input.contains("/*") && !input.contains("[[") {
        let source_lines = input
            .split('\n')
            .enumerate()
            .map(|(i, raw)| SourceLine {
                no: i + 1,
                raw: raw.to_string(),
                two_space_blank: raw.len() >= 2 && raw.bytes().all(|b| b == b' '),
            })
            .collect();
        return (source_lines, Vec::new(), Vec::new());
    }

    let mut diagnostics = Vec::new();
    let mut notes = Vec::new();

    // Pass 1: line-aware scan keeping track of line number, stripping boneyard & notes,
    // and remembering which lines originally had content ONLY from boneyard/notes so they vanish cleanly.
    let raw_lines: Vec<&str> = input.split('\n').collect();
    let mut line_had_non_meta = vec![false; raw_lines.len()];
    let mut line_had_meta = vec![false; raw_lines.len()];
    let mut cleaned_per_line: Vec<String> = raw_lines
        .iter()
        .map(|l| String::with_capacity(l.len()))
        .collect();

    let bytes = input.as_bytes();
    let mut idx = 0;
    let mut line_idx = 0;
    let mut in_boneyard: Option<usize> = None;
    let mut in_note: Option<(usize, String)> = None;

    while idx < bytes.len() {
        let ch = input[idx..].chars().next().unwrap();
        let ch_len = ch.len_utf8();

        if let Some(_start_line) = in_boneyard {
            line_had_meta[line_idx] = true;
            if idx + 1 < bytes.len() && bytes[idx] == b'*' && bytes[idx + 1] == b'/' {
                in_boneyard = None;
                idx += 2;
                continue;
            }
            if ch == '\n' {
                line_idx += 1;
            }
            idx += ch_len;
            continue;
        }

        if let Some((note_line, ref mut buf)) = in_note {
            line_had_meta[line_idx] = true;
            if idx + 1 < bytes.len() && bytes[idx] == b']' && bytes[idx + 1] == b']' {
                let text = buf.trim().to_string();
                if !text.is_empty() {
                    notes.push(InlineNote {
                        text,
                        line: note_line,
                    });
                }
                in_note = None;
                idx += 2;
                continue;
            }
            // Per Fountain spec, an empty line terminates an unclosed [[ note
            if ch == '\n' {
                if idx + 1 < bytes.len() && bytes[idx + 1] == b'\n' {
                    diagnostics.push(Diagnostic {
                        severity: "warning".to_string(),
                        message: "Unclosed note '[[' terminated at blank line".to_string(),
                        line: note_line,
                    });
                    let text = buf.trim().to_string();
                    if !text.is_empty() {
                        notes.push(InlineNote {
                            text,
                            line: note_line,
                        });
                    }
                    in_note = None;
                    line_idx += 1;
                    idx += 1;
                    continue;
                }
                buf.push(' ');
                line_idx += 1;
                idx += 1;
                continue;
            }
            buf.push(ch);
            idx += ch_len;
            continue;
        }

        // Check boneyard open /*
        if idx + 1 < bytes.len() && bytes[idx] == b'/' && bytes[idx + 1] == b'*' {
            line_had_meta[line_idx] = true;
            in_boneyard = Some(line_idx + 1);
            idx += 2;
            continue;
        }

        // Check note open [[
        if idx + 1 < bytes.len() && bytes[idx] == b'[' && bytes[idx + 1] == b'[' {
            line_had_meta[line_idx] = true;
            in_note = Some((line_idx + 1, String::new()));
            idx += 2;
            continue;
        }

        if ch == '\n' {
            line_idx += 1;
        } else {
            if !ch.is_whitespace() {
                line_had_non_meta[line_idx] = true;
            }
            cleaned_per_line[line_idx].push(ch);
        }
        idx += ch_len;
    }

    if let Some(start_line) = in_boneyard {
        diagnostics.push(Diagnostic {
            severity: "warning".to_string(),
            message: "Unclosed boneyard comment '/*'".to_string(),
            line: start_line,
        });
    }
    if let Some((note_line, buf)) = in_note {
        diagnostics.push(Diagnostic {
            severity: "warning".to_string(),
            message: "Unclosed note '[['".to_string(),
            line: note_line,
        });
        let text = buf.trim().to_string();
        if !text.is_empty() {
            notes.push(InlineNote {
                text,
                line: note_line,
            });
        }
    }

    let mut source_lines = Vec::with_capacity(raw_lines.len());
    for (i, cleaned) in cleaned_per_line.into_iter().enumerate() {
        // If a line contained ONLY a note or boneyard and zero non-meta characters,
        // omit it so `CHARACTER\n[[note]]\nDialogue` stays one contiguous block!
        if line_had_meta[i] && !line_had_non_meta[i] {
            continue;
        }
        let two_space_blank =
            !line_had_meta[i] && raw_lines[i].len() >= 2 && raw_lines[i].chars().all(|c| c == ' ');
        source_lines.push(SourceLine {
            no: i + 1,
            raw: cleaned,
            two_space_blank,
        });
    }

    (source_lines, notes, diagnostics)
}

fn parse_title_page(lines: &[SourceLine]) -> (Vec<TitleEntry>, usize) {
    // Skip leading blank lines
    let mut start = 0;
    while start < lines.len() && lines[start].is_blank() {
        start += 1;
    }
    if start >= lines.len() {
        return (Vec::new(), 0);
    }

    let first = lines[start].raw.trim();
    let Some((first_key, _)) = split_title_kv(&lines[start].raw) else {
        return (Vec::new(), 0);
    };
    if !is_valid_title_key(first_key, first) {
        return (Vec::new(), 0);
    }

    let mut entries: Vec<TitleEntry> = Vec::new();
    let mut i = start;

    while i < lines.len() {
        let line = &lines[i];
        if line.is_blank() {
            // Blank line terminates Title Page
            return (entries, i + 1);
        }

        // Indented continuation line (3+ spaces or tab)
        if (line.raw.starts_with("   ") || line.raw.starts_with('\t')) && !entries.is_empty() {
            let val = line.raw.trim().to_string();
            if !val.is_empty() {
                entries.last_mut().unwrap().values.push(val);
            }
            i += 1;
            continue;
        }

        if let Some((key, val)) = split_title_kv(&line.raw)
            && is_valid_title_key(key, line.raw.trim())
        {
            let mut values = Vec::new();
            if !val.is_empty() {
                values.push(val.to_string());
            }
            entries.push(TitleEntry {
                key: key.to_string(),
                values,
                line: line.no,
            });
            i += 1;
            continue;
        }

        // If the very top started looking like a key-value but hit a non-indented non-kv line before a blank line,
        // it wasn't a valid Fountain title page after all.
        return (Vec::new(), 0);
    }

    (entries, lines.len())
}

fn split_title_kv(raw: &str) -> Option<(&str, &str)> {
    if raw.starts_with(' ') || raw.starts_with('\t') {
        return None;
    }
    let colon = raw.find(':')?;
    let key = raw[..colon].trim();
    let val = raw[colon + 1..].trim();
    Some((key, val))
}

fn is_valid_title_key(key: &str, full_trimmed: &str) -> bool {
    if key.is_empty() || key.len() > 32 {
        return false;
    }
    // Must not be a transition like `FADE IN:` or `CUT TO:`
    let upper_full = full_trimmed.to_ascii_uppercase();
    if upper_full == "FADE IN:" || upper_full.ends_with(" TO:") {
        return false;
    }
    // Key should only have letters, digits, spaces, hyphens, underscores
    key.chars()
        .all(|c| c.is_alphabetic() || c.is_ascii_digit() || c == ' ' || c == '-' || c == '_')
        && key.chars().any(|c| c.is_alphabetic())
}

fn try_parse_scene_heading(ltrimmed: &str) -> Option<(String, Option<String>, bool)> {
    // Forced scene heading: starts with '.' followed by alphanumeric (not '..')
    if let Some(rest) = ltrimmed.strip_prefix('.') {
        if rest.chars().next().is_some_and(|c| c.is_alphanumeric()) {
            let (clean, num) = extract_scene_number(rest.trim());
            return Some((clean, num, true));
        }
        return None;
    }

    let upper = ltrimmed.to_ascii_uppercase();
    let prefixes = [
        "INT./EXT.",
        "INT./EXT",
        "INT/EXT.",
        "INT/EXT",
        "I/E.",
        "I/E",
        "INT.",
        "EXT.",
        "EST.",
    ];

    for prefix in prefixes {
        if let Some(after) = upper.strip_prefix(prefix) {
            // If prefix didn't end with '.', require space or '.' immediately after so "INTERNAL" doesn't match "INT"
            let valid_boundary = if prefix.ends_with('.') {
                after.is_empty()
                    || after.starts_with(' ')
                    || after.starts_with('\t')
                    || !after.starts_with('.')
            } else {
                after.starts_with(' ') || after.starts_with('.')
            };
            if valid_boundary && ltrimmed.trim().len() > prefix.len() {
                let (clean, num) = extract_scene_number(ltrimmed.trim());
                return Some((clean, num, false));
            }
        }
    }

    None
}

fn extract_scene_number(s: &str) -> (String, Option<String>) {
    let trimmed = s.trim_end();
    if let Some(without_end) = trimmed.strip_suffix('#')
        && let Some(hash_pos) = without_end.rfind('#')
    {
        let candidate = &without_end[hash_pos + 1..];
        if !candidate.is_empty()
            && candidate
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.')
        {
            let heading = without_end[..hash_pos].trim_end().to_string();
            if !heading.is_empty() {
                return (heading, Some(candidate.to_string()));
            }
        }
    }
    (trimmed.to_string(), None)
}

fn is_standard_transition(trimmed: &str) -> bool {
    if !trimmed.ends_with("TO:") {
        return false;
    }
    let has_upper = trimmed.chars().any(|c| c.is_uppercase());
    let has_lower = trimmed.chars().any(|c| c.is_lowercase());
    has_upper && !has_lower
}

fn try_parse_character(ltrimmed: &str) -> Option<(String, String, Option<String>, bool)> {
    let mut work = ltrimmed.trim().to_string();
    if work.is_empty() {
        return None;
    }

    // Check trailing dual-dialogue caret `^`
    let mut dual = false;
    if let Some(stripped) = work.strip_suffix('^') {
        let candidate = stripped.trim_end();
        if !candidate.is_empty() {
            dual = true;
            work = candidate.to_string();
        }
    }

    // Forced character `@McCLANE`
    let forced = work.starts_with('@');
    if forced {
        work = work[1..].trim().to_string();
        if work.is_empty() {
            return None;
        }
    }

    // Split base character name vs parenthetical extension `(V.O.)`, `(O.S.)`, `(CONT'D)`
    let (base_part, ext_part) = if let Some(paren_idx) = work.find('(') {
        (
            work[..paren_idx].trim().to_string(),
            Some(work[paren_idx..].trim().to_string()),
        )
    } else {
        (work.trim().to_string(), None)
    };

    if base_part.is_empty() {
        return None;
    }

    if !forced {
        // Strict Fountain 1.1: Character cue must have at least one uppercase letter and no lowercase letters
        // in the character name portion.
        let has_upper = base_part.chars().any(|c| c.is_uppercase());
        let has_lower = base_part.chars().any(|c| c.is_lowercase());
        if !has_upper || has_lower {
            return None;
        }
    }

    let display = match &ext_part {
        Some(ext) => format!("{} {}", base_part, ext),
        None => base_part.clone(),
    };

    Some((display, base_part, ext_part, dual))
}

/// Tokenize Fountain inline emphasis: `***bold italic***`, `**bold**`, `*italic*`, `_underline_`, and `\` escapes.
pub fn parse_inline_spans(text: &str) -> Vec<TextSpan> {
    if !text.bytes().any(|b| matches!(b, b'*' | b'_' | b'\\')) {
        return vec![TextSpan {
            text: text.to_string(),
            bold: false,
            italic: false,
            underline: false,
        }];
    }
    let chars: Vec<char> = text.chars().collect();
    let n = chars.len();
    let mut spans: Vec<TextSpan> = Vec::new();
    let mut buf = String::new();
    let mut bold = false;
    let mut italic = false;
    let mut underline = false;
    let mut i = 0;

    let flush = |spans: &mut Vec<TextSpan>, buf: &mut String, b: bool, it: bool, u: bool| {
        if !buf.is_empty() {
            spans.push(TextSpan {
                text: std::mem::take(buf),
                bold: b,
                italic: it,
                underline: u,
            });
        }
    };

    while i < n {
        // Backslash escape for Fountain emphasis markers
        if chars[i] == '\\' && i + 1 < n && matches!(chars[i + 1], '*' | '_' | '\\' | '#' | '.') {
            buf.push(chars[i + 1]);
            i += 2;
            continue;
        }

        // Underline `_`
        if chars[i] == '_' {
            let prev_space = i > 0 && chars[i - 1].is_whitespace();
            let next_space = i + 1 >= n || chars[i + 1].is_whitespace();
            let can_open = !underline && !next_space && has_closing(&chars, i + 1, &['_']);
            let can_close = underline && !prev_space;
            if can_open || can_close {
                flush(&mut spans, &mut buf, bold, italic, underline);
                underline = !underline;
                i += 1;
                continue;
            }
        }

        // Triple asterisk `***` (bold + italic)
        if i + 2 < n && chars[i] == '*' && chars[i + 1] == '*' && chars[i + 2] == '*' {
            let prev_space = i > 0 && chars[i - 1].is_whitespace();
            let next_space = i + 3 >= n || chars[i + 3].is_whitespace();
            let can_open =
                (!bold || !italic) && !next_space && has_closing(&chars, i + 3, &['*', '*', '*']);
            let can_close = bold && italic && !prev_space;
            if can_open || can_close {
                flush(&mut spans, &mut buf, bold, italic, underline);
                bold = !bold;
                italic = !italic;
                i += 3;
                continue;
            }
        }

        // Double asterisk `**` (bold)
        if i + 1 < n && chars[i] == '*' && chars[i + 1] == '*' {
            let prev_space = i > 0 && chars[i - 1].is_whitespace();
            let next_space = i + 2 >= n || chars[i + 2].is_whitespace();
            let can_open = !bold && !next_space && has_closing(&chars, i + 2, &['*', '*']);
            let can_close = bold && !prev_space;
            if can_open || can_close {
                flush(&mut spans, &mut buf, bold, italic, underline);
                bold = !bold;
                i += 2;
                continue;
            }
        }

        // Single asterisk `*` (italic)
        if chars[i] == '*' {
            let prev_space = i > 0 && chars[i - 1].is_whitespace();
            let next_space = i + 1 >= n || chars[i + 1].is_whitespace();
            let can_open = !italic && !next_space && has_closing_single_star(&chars, i + 1);
            let can_close = italic && !prev_space;
            if can_open || can_close {
                flush(&mut spans, &mut buf, bold, italic, underline);
                italic = !italic;
                i += 1;
                continue;
            }
        }

        buf.push(chars[i]);
        i += 1;
    }

    flush(&mut spans, &mut buf, bold, italic, underline);
    if spans.is_empty() {
        spans.push(TextSpan {
            text: String::new(),
            bold: false,
            italic: false,
            underline: false,
        });
    }
    spans
}

fn has_closing(chars: &[char], from: usize, needle: &[char]) -> bool {
    let m = needle.len();
    let mut j = from;
    while j + m <= chars.len() {
        if chars[j] == '\n' {
            return false;
        }
        if chars[j] == '\\' {
            j += 2;
            continue;
        }
        if &chars[j..j + m] == needle && j > from && !chars[j - 1].is_whitespace() {
            return true;
        }
        j += 1;
    }
    false
}

fn has_closing_single_star(chars: &[char], from: usize) -> bool {
    let mut j = from;
    while j < chars.len() {
        if chars[j] == '\n' {
            return false;
        }
        if chars[j] == '\\' {
            j += 2;
            continue;
        }
        if chars[j] == '*' {
            // Skip `**` when looking for single `*` unless `***`
            if j + 1 < chars.len() && chars[j + 1] == '*' {
                if j + 2 < chars.len()
                    && chars[j + 2] == '*'
                    && j > from
                    && !chars[j - 1].is_whitespace()
                {
                    return true;
                }
                j += 2;
                continue;
            }
            if j > from && !chars[j - 1].is_whitespace() {
                return true;
            }
        }
        j += 1;
    }
    false
}

/// Build hierarchical structure outline (Sections & Scenes) + script statistics.
/// `line_to_page` maps 1-based source lines to 1-based screenplay body page numbers.
pub fn build_outline_and_stats(
    doc: &Document,
    line_to_page: &BTreeMap<usize, usize>,
    scene_eighths: &HashMap<usize, usize>,
    page_count: usize,
) -> (Vec<OutlineNode>, ScriptStats) {
    #[derive(Clone)]
    struct FlatItem {
        node: OutlineNode,
    }

    let lookup_page = |line: usize| -> usize {
        line_to_page
            .range(..=line)
            .next_back()
            .map(|(_, &p)| p)
            .or_else(|| line_to_page.values().next().copied())
            .unwrap_or(1)
    };

    let mut flat: Vec<FlatItem> = Vec::new();
    let mut auto_scene_idx = 0usize;
    let mut section_count = 0usize;
    let mut int_scenes = 0usize;
    let mut ext_scenes = 0usize;
    let mut other_scenes = 0usize;
    let mut action_words = 0usize;
    let mut dialogue_words = 0usize;

    let mut char_map: HashMap<String, CharacterStat> = HashMap::new();
    let mut current_scene_chars: Vec<String> = Vec::new();

    for el in &doc.elements {
        match el {
            Element::Section { depth, title, line } => {
                if let Some(last) = flat.last_mut() {
                    if last.node.kind == "scene" {
                        last.node.characters = std::mem::take(&mut current_scene_chars);
                    }
                    last.node.end_line = line.saturating_sub(1).max(last.node.line);
                }
                section_count += 1;
                flat.push(FlatItem {
                    node: OutlineNode {
                        id: format!("sec-{}", line),
                        kind: "section".to_string(),
                        depth: *depth,
                        title: if title.is_empty() {
                            format!("Section {}", section_count)
                        } else {
                            title.clone()
                        },
                        scene_number: None,
                        location_type: None,
                        time_of_day: None,
                        color: None,
                        storylines: Vec::new(),
                        markers: Vec::new(),
                        reviews: Vec::new(),
                        omitted: false,
                        eighths: 0,
                        synopses: Vec::new(),
                        notes: Vec::new(),
                        characters: Vec::new(),
                        line: *line,
                        end_line: doc.total_lines,
                        page: lookup_page(*line),
                        children: Vec::new(),
                    },
                });
            }
            Element::SceneHeading {
                text,
                scene_number,
                line,
                ..
            } => {
                if let Some(last) = flat.last_mut() {
                    if last.node.kind == "scene" {
                        last.node.characters = std::mem::take(&mut current_scene_chars);
                    }
                    last.node.end_line = line.saturating_sub(1).max(last.node.line);
                } else {
                    current_scene_chars.clear();
                }

                auto_scene_idx += 1;
                let (loc_type, tod) = classify_scene_heading(text);
                match loc_type.as_deref() {
                    Some("INT") => int_scenes += 1,
                    Some("EXT") => ext_scenes += 1,
                    _ => other_scenes += 1,
                }

                let is_omitted = text.trim().eq_ignore_ascii_case("OMITTED");
                let eighths = if is_omitted {
                    0
                } else {
                    scene_eighths.get(line).copied().unwrap_or(1).max(1)
                };

                flat.push(FlatItem {
                    node: OutlineNode {
                        id: format!("scn-{}", line),
                        kind: "scene".to_string(),
                        depth: 7, // scenes nest inside any active section depth 1..=6
                        title: text.clone(),
                        scene_number: scene_number
                            .clone()
                            .or_else(|| Some(auto_scene_idx.to_string())),
                        location_type: loc_type,
                        time_of_day: tod,
                        color: None,
                        storylines: Vec::new(),
                        markers: Vec::new(),
                        reviews: Vec::new(),
                        omitted: is_omitted,
                        eighths,
                        synopses: Vec::new(),
                        notes: Vec::new(),
                        characters: Vec::new(),
                        line: *line,
                        end_line: doc.total_lines,
                        page: lookup_page(*line),
                        children: Vec::new(),
                    },
                });
            }
            Element::Synopsis { text, .. } => {
                if let Some(last) = flat.last_mut() {
                    last.node.synopses.push(text.clone());
                }
            }
            Element::Action { text, .. } | Element::Lyric { text, .. } => {
                action_words += count_words(text);
            }
            Element::Dialogue(d) => {
                record_dialogue(
                    d,
                    &mut dialogue_words,
                    &mut char_map,
                    &mut current_scene_chars,
                );
            }
            Element::DualDialogue { left, right, .. } => {
                record_dialogue(
                    left,
                    &mut dialogue_words,
                    &mut char_map,
                    &mut current_scene_chars,
                );
                record_dialogue(
                    right,
                    &mut dialogue_words,
                    &mut char_map,
                    &mut current_scene_chars,
                );
            }
            Element::Transition { text, .. } => {
                action_words += count_words(text);
            }
            Element::PageBreak { .. } => {}
        }
    }

    if let Some(last) = flat.last_mut() {
        if last.node.kind == "scene" {
            last.node.characters = std::mem::take(&mut current_scene_chars);
        }
        last.node.end_line = doc.total_lines.max(last.node.line);
    }

    // Attach inline [[ notes ]] and structured tags (color, storyline/beat, marker, review, omitted)
    for note in &doc.notes {
        let insert_pos = flat.partition_point(|item| item.node.line <= note.line);
        if let Some(target) = insert_pos.checked_sub(1).and_then(|i| flat.get_mut(i)) {
            let trimmed = note.text.trim();
            let lower = trimmed.to_ascii_lowercase();
            if let Some(val) = strip_tag_prefix(&lower, trimmed, &["color:", "color "]) {
                target.node.color = Some(val.to_ascii_lowercase());
            } else if let Some(val) =
                strip_tag_prefix(&lower, trimmed, &["storyline:", "beat:", "beat ", "plot:"])
            {
                if !val.is_empty() && !target.node.storylines.contains(&val) {
                    target.node.storylines.push(val);
                }
            } else if let Some(val) = strip_tag_prefix(&lower, trimmed, &["marker:", "mark:"]) {
                if !val.is_empty() {
                    target.node.markers.push(val);
                }
            } else if let Some(val) = strip_tag_prefix(&lower, trimmed, &["review:", "comment:"]) {
                if !val.is_empty() {
                    target.node.reviews.push(val);
                }
            } else if lower == "omitted" || lower == "omit" {
                target.node.omitted = true;
                target.node.eighths = 0;
            } else {
                target.node.notes.push(note.text.clone());
            }
        }
    }

    // Update end_line for section nodes in O(N) using a monotonic depth stack so each section
    // spans all descendants up to the next section of <= depth.
    let mut open_sections: Vec<usize> = Vec::new();
    for idx in 0..flat.len() {
        if flat[idx].node.kind == "section" {
            let cur_depth = flat[idx].node.depth;
            let boundary = flat[idx].node.line.saturating_sub(1);
            while let Some(&prev_idx) = open_sections.last() {
                if flat[prev_idx].node.depth >= cur_depth {
                    open_sections.pop();
                    flat[prev_idx].node.end_line = boundary.max(flat[prev_idx].node.line);
                } else {
                    break;
                }
            }
            open_sections.push(idx);
        }
    }
    for prev_idx in open_sections {
        flat[prev_idx].node.end_line = doc.total_lines.max(flat[prev_idx].node.line);
    }

    // Fold flat items into a proper nested tree by `depth`
    let mut stack: Vec<OutlineNode> = Vec::new();
    let mut roots: Vec<OutlineNode> = Vec::new();

    for item in flat {
        let node = item.node;
        while let Some(top) = stack.last() {
            if top.depth >= node.depth {
                let finished = stack.pop().unwrap();
                if let Some(parent) = stack.last_mut() {
                    parent.children.push(finished);
                } else {
                    roots.push(finished);
                }
            } else {
                break;
            }
        }
        stack.push(node);
    }

    while let Some(finished) = stack.pop() {
        if let Some(parent) = stack.last_mut() {
            parent.children.push(finished);
        } else {
            roots.push(finished);
        }
    }

    // Sum child scene eighths onto parent sections recursively
    for root in &mut roots {
        compute_section_eighths(root);
    }

    let mut characters: Vec<CharacterStat> = char_map.into_values().collect();
    characters.sort_by(|a, b| {
        b.cues
            .cmp(&a.cues)
            .then_with(|| b.words.cmp(&a.words))
            .then_with(|| a.name.cmp(&b.name))
    });

    let stats = ScriptStats {
        page_count,
        estimated_minutes: page_count.max(1),
        scene_count: auto_scene_idx,
        section_count,
        word_count: action_words + dialogue_words,
        action_words,
        dialogue_words,
        int_scenes,
        ext_scenes,
        other_scenes,
        characters,
    };

    (roots, stats)
}

fn record_dialogue(
    d: &DialogueBlock,
    dialogue_words: &mut usize,
    char_map: &mut HashMap<String, CharacterStat>,
    current_scene_chars: &mut Vec<String>,
) {
    let key = d.base_name.to_ascii_uppercase();
    let first_in_scene = !current_scene_chars.contains(&key);
    if first_in_scene {
        current_scene_chars.push(key.clone());
    }

    let mut words = 0usize;
    let mut speech_lines = 0usize;
    for part in &d.parts {
        if let DialoguePart::Speech { text, .. } = part {
            words += count_words(text);
            speech_lines += 1;
        }
    }
    *dialogue_words += words;

    if let Some(entry) = char_map.get_mut(&key) {
        entry.cues += 1;
        entry.lines += speech_lines;
        entry.words += words;
        if first_in_scene {
            entry.scenes += 1;
        }
    } else {
        char_map.insert(
            key.clone(),
            CharacterStat {
                name: key,
                cues: 1,
                lines: speech_lines,
                words,
                scenes: usize::from(first_in_scene),
                first_line: d.line,
            },
        );
    }
}

fn classify_scene_heading(text: &str) -> (Option<String>, Option<String>) {
    let upper = text.to_ascii_uppercase();
    let loc = if upper.starts_with("INT./EXT")
        || upper.starts_with("INT/EXT")
        || upper.starts_with("I/E")
    {
        Some("I/E".to_string())
    } else if upper.starts_with("INT.") || upper.starts_with("INT ") {
        Some("INT".to_string())
    } else if upper.starts_with("EXT.") || upper.starts_with("EXT ") || upper.starts_with("EST.") {
        Some("EXT".to_string())
    } else {
        Some("OTHER".to_string())
    };

    let tod = text
        .rfind(" - ")
        .map(|idx| text[idx + 3..].trim().to_ascii_uppercase())
        .filter(|s| !s.is_empty());

    (loc, tod)
}

fn count_words(s: &str) -> usize {
    s.split_whitespace().count()
}

fn strip_tag_prefix(lower: &str, original: &str, prefixes: &[&str]) -> Option<String> {
    for p in prefixes {
        if lower.starts_with(p) {
            return Some(original[p.len()..].trim().to_string());
        }
    }
    None
}

fn compute_section_eighths(node: &mut OutlineNode) -> usize {
    if node.kind == "scene" {
        return node.eighths;
    }
    let mut sum = 0;
    for ch in &mut node.children {
        sum += compute_section_eighths(ch);
    }
    node.eighths = sum;
    sum
}

/// AST-safe Global Character Rename across all character cues, extensions, dual dialogue, and prose mentions.
pub fn rename_character(input: &str, old_name: &str, new_name: &str) -> (String, usize) {
    let old_clean = old_name.trim().trim_start_matches('@').trim();
    let new_clean = new_name.trim().trim_start_matches('@').trim();
    if old_clean.is_empty() || new_clean.is_empty() || old_clean.eq_ignore_ascii_case(new_clean) {
        return (input.to_string(), 0);
    }

    let doc = parse_fountain(input);
    let mut cue_lines = std::collections::HashSet::new();
    for el in &doc.elements {
        match el {
            Element::Dialogue(d) if d.base_name.eq_ignore_ascii_case(old_clean) => {
                cue_lines.insert(d.line);
            }
            Element::DualDialogue { left, right, .. } => {
                if left.base_name.eq_ignore_ascii_case(old_clean) {
                    cue_lines.insert(left.line);
                }
                if right.base_name.eq_ignore_ascii_case(old_clean) {
                    cue_lines.insert(right.line);
                }
            }
            _ => {}
        }
    }

    let new_has_lower = new_clean.chars().any(|c| c.is_lowercase());
    let new_cue_base = if new_has_lower {
        format!("@{}", new_clean)
    } else {
        new_clean.to_ascii_uppercase()
    };

    let old_upper = old_clean.to_ascii_uppercase();
    let old_title = to_title_case(old_clean);
    let new_upper = new_clean.to_ascii_uppercase();
    let new_title = to_title_case(new_clean);

    let re_upper = regex::Regex::new(&format!(r"\b{}\b", regex::escape(&old_upper))).ok();
    let re_title = regex::Regex::new(&format!(r"\b{}\b", regex::escape(&old_title))).ok();

    let mut total_replacements = 0usize;
    let mut out_lines = Vec::new();

    for (idx, line) in input.split('\n').enumerate() {
        let ln = idx + 1;
        if cue_lines.contains(&ln) {
            // Preserve extension `(V.O.)` and dual caret `^`
            let trimmed = line.trim();
            let dual_suffix = if trimmed.ends_with('^') { " ^" } else { "" };
            let without_caret = trimmed.strip_suffix('^').unwrap_or(trimmed).trim_end();
            let ext = without_caret
                .find('(')
                .map(|p| format!(" {}", without_caret[p..].trim()))
                .unwrap_or_default();
            out_lines.push(format!("{}{}{}", new_cue_base, ext, dual_suffix));
            total_replacements += 1;
        } else {
            let mut updated = line.to_string();
            if let Some(ref re) = re_upper {
                let c = re.find_iter(&updated).count();
                if c > 0 {
                    updated = re.replace_all(&updated, new_upper.as_str()).into_owned();
                    total_replacements += c;
                }
            }
            if old_title != old_upper
                && let Some(ref re) = re_title
            {
                let c = re.find_iter(&updated).count();
                if c > 0 {
                    updated = re.replace_all(&updated, new_title.as_str()).into_owned();
                    total_replacements += c;
                }
            }
            out_lines.push(updated);
        }
    }

    (out_lines.join("\n"), total_replacements)
}

fn to_title_case(s: &str) -> String {
    s.split_whitespace()
        .map(|w| {
            let mut chars = w.chars();
            match chars.next() {
                None => String::new(),
                Some(first) => {
                    first.to_uppercase().collect::<String>() + &chars.as_str().to_lowercase()
                }
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Strip Fountain inline emphasis markers (`**`, `*`, `_`, `\`) and return trimmed plain text.
pub fn plain_text_from_fountain(input: &str) -> String {
    parse_inline_spans(input)
        .into_iter()
        .map(|s| s.text)
        .collect::<String>()
        .trim()
        .to_string()
}

/// Escape `&`, `<`, `>`, `"`, and `'` in a single pass for HTML5, XHTML, EPUB 3, and XML 1.0 output.
pub fn escape_html_or_xml(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            other => out.push(other),
        }
    }
    out
}

/// Lowercase file-name slug. Letters of every script are kept, so titles in Cyrillic or Kanji
/// do not all collapse into the same fallback name.
pub fn sanitize_slug(input: &str) -> String {
    // File systems limit names to 255 bytes; this leaves room for suffixes and extensions.
    const MAX_BYTES: usize = 180;
    let plain = plain_text_from_fountain(input);
    let mut out = String::new();
    let mut prev_dash = false;
    for ch in plain.chars() {
        if out.chars().count() >= 64 || out.len() >= MAX_BYTES {
            break;
        }
        if ch.is_alphanumeric() {
            out.extend(ch.to_lowercase());
            prev_dash = false;
        } else if !prev_dash && !out.is_empty() {
            out.push('-');
            prev_dash = true;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    if out.is_empty() {
        "screenplay".to_string()
    } else {
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slugs_keep_every_alphabet_and_fit_in_a_file_name() {
        assert_eq!(sanitize_slug("The Glass  Horizon!"), "the-glass-horizon");
        assert_eq!(sanitize_slug("Война"), "война");
        assert_ne!(sanitize_slug("羅生門"), sanitize_slug("七人の侍"));
        assert_eq!(sanitize_slug("../../etc/passwd"), "etc-passwd");
        assert!(sanitize_slug(&"羅".repeat(500)).len() <= 180);
        assert!(!sanitize_slug("...").is_empty());
    }

    #[test]
    fn parses_title_page_and_strict_fountain_elements() {
        let src = "\
Title:
    _**THE LAST SIGNAL**_
Credit: Written by
Author: Elena Vance
Draft date: December 2026

# Act I
= Opening sequence on Europa

> FADE IN:

INT. LISTENING POST - NIGHT #1A#
= Elena hears an impossible transmission.

Snow batters the reinforced glass.
...silence hums through the console.

[[Remember to add ambient sonar sound cue]]

ELENA
(whispering)
That frequency's been dead for *twenty* years.
  
Still transmitting.

@McCLANE (V.O.)
Not dead. **Waiting.**

ELENA
Who's out there?

MCCLANE ^
Look at the monitor!

CUT TO:

.SNIPER SCOPE #2#

!FADE IN ON TARGET

~Soft static lullaby...

> THE END <

===

/* Boneyard cut scene
EXT. SURFACE - DAY
*/
";

        let doc = parse_fountain(src);
        assert_eq!(doc.title_page.len(), 4);
        assert_eq!(
            doc.title_value("title").as_deref(),
            Some("_**THE LAST SIGNAL**_")
        );
        assert_eq!(doc.title_value("author").as_deref(), Some("Elena Vance"));
        assert_eq!(doc.notes.len(), 1);
        assert_eq!(doc.notes[0].text, "Remember to add ambient sonar sound cue");

        // Verify key elements
        assert!(
            matches!(&doc.elements[0], Element::Section { depth: 1, title, .. } if title == "Act I")
        );
        assert!(
            matches!(&doc.elements[1], Element::Synopsis { text, .. } if text == "Opening sequence on Europa")
        );
        assert!(
            matches!(&doc.elements[2], Element::Transition { text, forced: true, .. } if text == "FADE IN:")
        );
        assert!(matches!(
            &doc.elements[3],
            Element::SceneHeading { text, scene_number: Some(num), forced: false, .. }
            if text == "INT. LISTENING POST - NIGHT" && num == "1A"
        ));

        assert!(
            matches!(&doc.elements[4], Element::Synopsis { text, .. } if text == "Elena hears an impossible transmission.")
        );
        // '...silence' must remain Action (grouped into the 2-line action paragraph), not forced scene heading!
        assert!(
            matches!(&doc.elements[5], Element::Action { text, .. } if text.contains("...silence"))
        );

        // Dialogue with two-space intentional blank line
        match &doc.elements[6] {
            Element::Dialogue(d) => {
                assert_eq!(d.base_name, "ELENA");
                assert_eq!(d.parts.len(), 4);
                assert!(matches!(d.parts[0], DialoguePart::Parenthetical { .. }));
                assert!(matches!(d.parts[2], DialoguePart::Blank { .. }));
            }
            other => panic!("Expected Elena dialogue, got {:?}", other),
        }

        // Forced character @McCLANE (V.O.)
        match &doc.elements[7] {
            Element::Dialogue(d) => {
                assert_eq!(d.base_name, "McCLANE");
                assert_eq!(d.extension.as_deref(), Some("(V.O.)"));
            }
            other => panic!("Expected McClane dialogue, got {:?}", other),
        }

        // Dual dialogue pair (ELENA + MCCLANE ^)
        assert!(matches!(&doc.elements[8], Element::DualDialogue { .. }));
        // Standard transition CUT TO:
        assert!(
            matches!(&doc.elements[9], Element::Transition { text, forced: false, .. } if text == "CUT TO:")
        );
        // Forced scene heading .SNIPER SCOPE #2#
        assert!(matches!(
            &doc.elements[10],
            Element::SceneHeading { text, scene_number: Some(num), forced: true, .. }
            if text == "SNIPER SCOPE" && num == "2"
        ));
        // Forced action !FADE IN ON TARGET
        assert!(
            matches!(&doc.elements[11], Element::Action { text, .. } if text == "FADE IN ON TARGET")
        );
        // Lyric
        assert!(matches!(&doc.elements[12], Element::Lyric { .. }));
        // Centered
        assert!(
            matches!(&doc.elements[13], Element::Action { centered: true, text, .. } if text == "THE END")
        );
        // PageBreak
        assert!(matches!(&doc.elements[14], Element::PageBreak { .. }));
        // Boneyard scene must be stripped
        assert_eq!(doc.elements.len(), 15);
    }

    #[test]
    fn inline_emphasis_handles_nested_and_escaped_markers() {
        let spans = parse_inline_spans("Say _**hello**_ and \\*literal\\* plus *italic*!");
        assert!(
            spans
                .iter()
                .any(|s| s.text == "hello" && s.bold && s.underline && !s.italic)
        );
        assert!(
            spans
                .iter()
                .any(|s| s.text.contains("*literal*") && !s.italic)
        );
        assert!(
            spans
                .iter()
                .any(|s| s.text == "italic" && s.italic && !s.bold)
        );
    }
}
