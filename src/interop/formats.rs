use crate::fountain::{
    DialogueBlock, DialoguePart, Document, Element, TextSpan, escape_html_or_xml,
    normalize_newlines, parse_fountain, parse_inline_spans, plain_text_from_fountain,
};
use crate::layout::{LayoutOptions, layout_script};
use anyhow::{Result, anyhow};
use chrono::Utc;
use quick_xml::events::{BytesEnd, BytesStart, BytesText, Event};
use quick_xml::{Reader, Writer};
use regex::Regex;
use std::io::{Cursor, Read, Write};
use std::sync::OnceLock;
use zip::write::SimpleFileOptions;
use zip::{ZipArchive, ZipWriter};

fn celtx_regexes() -> &'static (Regex, Regex) {
    static RE: OnceLock<(Regex, Regex)> = OnceLock::new();
    RE.get_or_init(|| {
        (
            Regex::new(r#"(?is)<p[^>]*class=["']([^"']+)["'][^>]*>(.*?)</p>"#).unwrap(),
            Regex::new(r"(?is)<[^>]+>").unwrap(),
        )
    })
}

/// Detect format by filename extension and convert arbitrary screenplay file bytes into strict Fountain 1.1.
pub fn import_any_to_fountain(filename: &str, bytes: &[u8]) -> Result<String> {
    let lower = filename.to_ascii_lowercase();
    if lower.ends_with(".pdf") {
        return super::melter::melt_pdf_to_fountain(bytes);
    }
    if lower.ends_with(".fdx") {
        let xml = String::from_utf8_lossy(bytes);
        return import_fdx(&xml);
    }
    if lower.ends_with(".fadein") {
        return import_fadein(bytes);
    }
    if lower.ends_with(".celtx") {
        return import_celtx(bytes);
    }
    if lower.ends_with(".astx") {
        let xml = String::from_utf8_lossy(bytes);
        return import_astx(&xml);
    }
    if lower.ends_with(".docx") {
        return import_docx(bytes);
    }
    if lower.ends_with(".textbundle") || lower.ends_with(".highland") || lower.ends_with(".zip") {
        let (fountain, _shelf) = import_textbundle(bytes)?;
        return Ok(fountain);
    }
    if lower.ends_with(".txt") {
        let raw = String::from_utf8_lossy(bytes);
        return Ok(import_plain_text(&raw));
    }
    // Default: already Fountain / Markdown
    Ok(String::from_utf8_lossy(bytes).into_owned())
}

/// Export a Fountain document into Final Draft XML (`.fdx`).
pub fn export_fdx(doc: &Document) -> Result<String> {
    let mut writer = Writer::new_with_indent(Cursor::new(Vec::new()), ' ', 2);
    writer.write_event(Event::Decl(quick_xml::events::BytesDecl::new(
        "1.0",
        Some("UTF-8"),
        Some("no"),
    )))?;

    let mut root = BytesStart::new("FinalDraft");
    root.push_attribute(("DocumentType", "Script"));
    root.push_attribute(("Template", "No"));
    root.push_attribute(("Version", "5"));
    writer.write_event(Event::Start(root))?;

    writer.write_event(Event::Start(BytesStart::new("Content")))?;

    for el in &doc.elements {
        match el {
            Element::SceneHeading {
                text, scene_number, ..
            } => {
                let mut p = BytesStart::new("Paragraph");
                p.push_attribute(("Type", "Scene Heading"));
                if let Some(num) = scene_number {
                    p.push_attribute(("Number", num.as_str()));
                }
                writer.write_event(Event::Start(p))?;
                write_fdx_text(&mut writer, text, false, false, false)?;
                writer.write_event(Event::End(BytesEnd::new("Paragraph")))?;
            }
            Element::Action {
                spans, centered, ..
            } => {
                let mut p = BytesStart::new("Paragraph");
                p.push_attribute(("Type", "Action"));
                if *centered {
                    p.push_attribute(("Alignment", "Center"));
                }
                writer.write_event(Event::Start(p))?;
                write_fdx_spans(&mut writer, spans)?;
                writer.write_event(Event::End(BytesEnd::new("Paragraph")))?;
            }
            Element::Dialogue(d) => {
                write_fdx_dialogue_block(&mut writer, d)?;
            }
            Element::DualDialogue { left, right, .. } => {
                writer.write_event(Event::Start(BytesStart::new("Paragraph")))?;
                writer.write_event(Event::Start(BytesStart::new("DualDialogue")))?;
                write_fdx_dialogue_block(&mut writer, left)?;
                write_fdx_dialogue_block(&mut writer, right)?;
                writer.write_event(Event::End(BytesEnd::new("DualDialogue")))?;
                writer.write_event(Event::End(BytesEnd::new("Paragraph")))?;
            }
            Element::Transition { text, .. } => {
                let mut p = BytesStart::new("Paragraph");
                p.push_attribute(("Type", "Transition"));
                writer.write_event(Event::Start(p))?;
                write_fdx_text(&mut writer, text, false, false, false)?;
                writer.write_event(Event::End(BytesEnd::new("Paragraph")))?;
            }
            Element::Lyric { spans, .. } => {
                let mut p = BytesStart::new("Paragraph");
                p.push_attribute(("Type", "Lyrics"));
                writer.write_event(Event::Start(p))?;
                write_fdx_spans(&mut writer, spans)?;
                writer.write_event(Event::End(BytesEnd::new("Paragraph")))?;
            }
            Element::Section { title, .. } => {
                let mut p = BytesStart::new("Paragraph");
                p.push_attribute(("Type", "General"));
                writer.write_event(Event::Start(p))?;
                writer.write_event(Event::Start(BytesStart::new("ScriptNote")))?;
                writer.write_event(Event::Start(BytesStart::new("Paragraph")))?;
                write_fdx_text(
                    &mut writer,
                    &format!("SECTION: {}", title),
                    false,
                    false,
                    false,
                )?;
                writer.write_event(Event::End(BytesEnd::new("Paragraph")))?;
                writer.write_event(Event::End(BytesEnd::new("ScriptNote")))?;
                writer.write_event(Event::End(BytesEnd::new("Paragraph")))?;
            }
            Element::Synopsis { text, .. } => {
                let mut p = BytesStart::new("Paragraph");
                p.push_attribute(("Type", "General"));
                writer.write_event(Event::Start(p))?;
                writer.write_event(Event::Start(BytesStart::new("ScriptNote")))?;
                writer.write_event(Event::Start(BytesStart::new("Paragraph")))?;
                write_fdx_text(
                    &mut writer,
                    &format!("SYNOPSIS: {}", text),
                    false,
                    false,
                    false,
                )?;
                writer.write_event(Event::End(BytesEnd::new("Paragraph")))?;
                writer.write_event(Event::End(BytesEnd::new("ScriptNote")))?;
                writer.write_event(Event::End(BytesEnd::new("Paragraph")))?;
            }
            Element::PageBreak { .. } => {
                let mut p = BytesStart::new("Paragraph");
                p.push_attribute(("Type", "Action"));
                p.push_attribute(("StartsNewPage", "Yes"));
                writer.write_event(Event::Start(p))?;
                writer.write_event(Event::End(BytesEnd::new("Paragraph")))?;
            }
        }
    }

    writer.write_event(Event::End(BytesEnd::new("Content")))?;

    if !doc.title_page.is_empty() {
        writer.write_event(Event::Start(BytesStart::new("TitlePage")))?;
        writer.write_event(Event::Start(BytesStart::new("Content")))?;
        for entry in &doc.title_page {
            let mut p = BytesStart::new("Paragraph");
            p.push_attribute(("Alignment", "Center"));
            p.push_attribute(("Label", entry.key.as_str()));
            writer.write_event(Event::Start(p))?;
            let joined = entry.values.join("\n");
            let spans = parse_inline_spans(&joined);
            write_fdx_spans(&mut writer, &spans)?;
            writer.write_event(Event::End(BytesEnd::new("Paragraph")))?;
        }
        writer.write_event(Event::End(BytesEnd::new("Content")))?;
        writer.write_event(Event::End(BytesEnd::new("TitlePage")))?;
    }

    writer.write_event(Event::End(BytesEnd::new("FinalDraft")))?;

    let bytes = writer.into_inner().into_inner();
    Ok(String::from_utf8(bytes)?)
}

fn write_fdx_dialogue_block<W: Write>(writer: &mut Writer<W>, d: &DialogueBlock) -> Result<()> {
    let mut cp = BytesStart::new("Paragraph");
    cp.push_attribute(("Type", "Character"));
    writer.write_event(Event::Start(cp))?;
    write_fdx_text(writer, &d.character, false, false, false)?;
    writer.write_event(Event::End(BytesEnd::new("Paragraph")))?;

    for part in &d.parts {
        match part {
            DialoguePart::Parenthetical { text, .. } => {
                let mut pp = BytesStart::new("Paragraph");
                pp.push_attribute(("Type", "Parenthetical"));
                writer.write_event(Event::Start(pp))?;
                write_fdx_text(writer, text, false, false, false)?;
                writer.write_event(Event::End(BytesEnd::new("Paragraph")))?;
            }
            DialoguePart::Speech { spans, .. } => {
                let mut dp = BytesStart::new("Paragraph");
                dp.push_attribute(("Type", "Dialogue"));
                writer.write_event(Event::Start(dp))?;
                write_fdx_spans(writer, spans)?;
                writer.write_event(Event::End(BytesEnd::new("Paragraph")))?;
            }
            DialoguePart::Blank { .. } => {
                let mut dp = BytesStart::new("Paragraph");
                dp.push_attribute(("Type", "Dialogue"));
                writer.write_event(Event::Start(dp))?;
                write_fdx_text(writer, "", false, false, false)?;
                writer.write_event(Event::End(BytesEnd::new("Paragraph")))?;
            }
        }
    }
    Ok(())
}

fn write_fdx_spans<W: Write>(writer: &mut Writer<W>, spans: &[TextSpan]) -> Result<()> {
    for sp in spans {
        write_fdx_text(writer, &sp.text, sp.bold, sp.italic, sp.underline)?;
    }
    Ok(())
}

fn write_fdx_text<W: Write>(
    writer: &mut Writer<W>,
    text: &str,
    bold: bool,
    italic: bool,
    underline: bool,
) -> Result<()> {
    let mut t = BytesStart::new("Text");
    let mut styles = Vec::new();
    if bold {
        styles.push("Bold");
    }
    if italic {
        styles.push("Italic");
    }
    if underline {
        styles.push("Underline");
    }
    if !styles.is_empty() {
        let joined = styles.join("+");
        t.push_attribute(("Style", joined.as_str()));
    }
    writer.write_event(Event::Start(t))?;
    writer.write_event(Event::Text(BytesText::new(text)))?;
    writer.write_event(Event::End(BytesEnd::new("Text")))?;
    Ok(())
}

/// Import Final Draft XML (`.fdx`) into strict Fountain 1.1.
pub fn import_fdx(xml: &str) -> Result<String> {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(false);

    let mut in_title_page = false;
    let mut in_dual = false;
    let mut dual_char_count = 0usize;
    let mut in_script_note = false;

    let mut cur_para_type = String::new();
    let mut cur_para_number: Option<String> = None;
    let mut cur_para_align = String::new();
    let mut cur_para_label: Option<String> = None;
    let mut cur_starts_page = false;
    let mut cur_text_style = String::new();
    let mut in_text_tag = false;

    let mut cur_para_buf = String::new();
    let mut cur_note_buf = String::new();

    let mut title_entries: Vec<(String, String)> = Vec::new();
    let mut body_blocks: Vec<(String, String)> = Vec::new(); // (para_type, formatted_line)

    loop {
        match reader.read_event() {
            Ok(Event::Start(ref e)) => {
                let name = e.name().as_ref().to_string();
                match name.as_str() {
                    "TitlePage" => in_title_page = true,
                    "DualDialogue" => {
                        in_dual = true;
                        dual_char_count = 0;
                    }
                    "ScriptNote" => {
                        in_script_note = true;
                        cur_note_buf.clear();
                    }
                    "Paragraph" if !in_script_note => {
                        cur_para_type.clear();
                        cur_para_number = None;
                        cur_para_align.clear();
                        cur_para_label = None;
                        cur_starts_page = false;
                        cur_para_buf.clear();
                        for attr in e.attributes().flatten() {
                            let k = attr.key.as_ref();
                            let v = attr
                                .normalized_value(quick_xml::XmlVersion::Explicit1_0)
                                .unwrap_or_default()
                                .to_string();
                            match k {
                                "Type" => cur_para_type = v,
                                "Number" => cur_para_number = Some(v),
                                "Alignment" => cur_para_align = v,
                                "Label" => cur_para_label = Some(v),
                                "StartsNewPage" if v.eq_ignore_ascii_case("yes") => {
                                    cur_starts_page = true;
                                }
                                _ => {}
                            }
                        }
                    }
                    "Text" => {
                        in_text_tag = true;
                        cur_text_style.clear();
                        for attr in e.attributes().flatten() {
                            if attr.key.as_ref() == "Style" {
                                cur_text_style = attr
                                    .normalized_value(quick_xml::XmlVersion::Explicit1_0)
                                    .unwrap_or_default()
                                    .to_string();
                            }
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Text(ref t)) => {
                if in_text_tag {
                    let raw = t.xml10_content().into_owned();
                    if in_script_note {
                        cur_note_buf.push_str(&raw);
                    } else {
                        let styled = wrap_fountain_style(&raw, &cur_text_style);
                        cur_para_buf.push_str(&styled);
                    }
                }
            }
            Ok(Event::GeneralRef(ref r)) => {
                if in_text_tag {
                    let resolved = resolve_xml_ref(r.as_ref());
                    if in_script_note {
                        cur_note_buf.push_str(&resolved);
                    } else {
                        cur_para_buf.push_str(&resolved);
                    }
                }
            }
            Ok(Event::End(ref e)) => match e.name().as_ref() {
                "TitlePage" => in_title_page = false,
                "DualDialogue" => in_dual = false,
                "Text" => in_text_tag = false,
                "ScriptNote" => {
                    in_script_note = false;
                    let note_trim = cur_note_buf.trim();
                    if let Some(sec) = note_trim.strip_prefix("SECTION:") {
                        body_blocks.push(("Section".into(), format!("# {}", sec.trim())));
                    } else if let Some(syn) = note_trim.strip_prefix("SYNOPSIS:") {
                        body_blocks.push(("Synopsis".into(), format!("= {}", syn.trim())));
                    } else if !note_trim.is_empty() {
                        cur_para_buf.push_str(&format!(" [[{}]]", note_trim));
                    }
                }
                "Paragraph" if !in_script_note => {
                    if cur_starts_page {
                        body_blocks.push(("PageBreak".into(), "===".into()));
                    }
                    let text = cur_para_buf.trim().to_string();
                    if in_title_page {
                        if !text.is_empty() {
                            let key = cur_para_label.take().unwrap_or_else(|| match title_entries
                                .len()
                            {
                                0 => "Title".into(),
                                1 => "Credit".into(),
                                2 => "Author".into(),
                                _ => "Notes".into(),
                            });
                            title_entries.push((key, text));
                        }
                    } else if !text.is_empty() {
                        match cur_para_type.as_str() {
                            "Scene Heading" => {
                                let upper = text.to_ascii_uppercase();
                                let needs_dot = !(upper.starts_with("INT.")
                                    || upper.starts_with("EXT.")
                                    || upper.starts_with("INT/EXT")
                                    || upper.starts_with("INT./EXT")
                                    || upper.starts_with("I/E")
                                    || upper.starts_with("EST."));
                                let mut line = if needs_dot {
                                    format!(".{}", text)
                                } else {
                                    text
                                };
                                if let Some(ref n) = cur_para_number
                                    && !n.is_empty()
                                {
                                    line.push_str(&format!(" #{}#", n));
                                }
                                body_blocks.push(("Scene Heading".into(), line));
                            }
                            "Character" => {
                                if in_dual {
                                    dual_char_count += 1;
                                }
                                let has_lower = text
                                    .split('(')
                                    .next()
                                    .unwrap_or("")
                                    .chars()
                                    .any(|c| c.is_lowercase());
                                let mut cue = if has_lower && !text.starts_with('@') {
                                    format!("@{}", text)
                                } else {
                                    text
                                };
                                if in_dual && dual_char_count >= 2 {
                                    cue.push_str(" ^");
                                }
                                body_blocks.push(("Character".into(), cue));
                            }
                            "Parenthetical" => {
                                let p = if text.starts_with('(') {
                                    text
                                } else {
                                    format!("({})", text)
                                };
                                body_blocks.push(("Parenthetical".into(), p));
                            }
                            "Dialogue" => {
                                body_blocks.push(("Dialogue".into(), text));
                            }
                            "Transition" => {
                                let line = if text.ends_with("TO:")
                                    && !text.chars().any(|c| c.is_lowercase())
                                {
                                    text
                                } else {
                                    format!("> {}", text)
                                };
                                body_blocks.push(("Transition".into(), line));
                            }
                            "Lyrics" => {
                                body_blocks.push(("Lyrics".into(), format!("~{}", text)));
                            }
                            _ => {
                                if cur_para_align.eq_ignore_ascii_case("Center") {
                                    body_blocks.push(("Centered".into(), format!("> {} <", text)));
                                } else {
                                    body_blocks.push(("Action".into(), text));
                                }
                            }
                        }
                    }
                }
                _ => {}
            },
            Ok(Event::Eof) => break,
            Err(e) => return Err(anyhow!("Invalid FDX XML: {}", e)),
            _ => {}
        }
    }

    Ok(assemble_fountain_blocks(&title_entries, &body_blocks))
}

fn resolve_xml_ref(entity: &str) -> String {
    match entity {
        "amp" => "&".into(),
        "lt" => "<".into(),
        "gt" => ">".into(),
        "quot" => "\"".into(),
        "apos" => "'".into(),
        s if s.starts_with("#x") || s.starts_with("#X") => u32::from_str_radix(&s[2..], 16)
            .ok()
            .and_then(char::from_u32)
            .map(|c| c.to_string())
            .unwrap_or_default(),
        s if s.starts_with('#') => s[1..]
            .parse::<u32>()
            .ok()
            .and_then(char::from_u32)
            .map(|c| c.to_string())
            .unwrap_or_default(),
        other => format!("&{};", other),
    }
}

fn wrap_fountain_style(raw: &str, style: &str) -> String {
    if raw.is_empty() || style.is_empty() {
        return raw.to_string();
    }
    let b = style.contains("Bold");
    let i = style.contains("Italic");
    let u = style.contains("Underline");
    let mut s = raw.to_string();
    if b && i {
        s = format!("***{}***", s);
    } else if b {
        s = format!("**{}**", s);
    } else if i {
        s = format!("*{}*", s);
    }
    if u {
        s = format!("_{}_", s);
    }
    s
}

pub fn assemble_fountain_blocks(
    title_entries: &[(String, String)],
    body_blocks: &[(String, String)],
) -> String {
    let mut out = String::new();
    if !title_entries.is_empty() {
        for (k, v) in title_entries {
            if v.contains('\n') {
                out.push_str(&format!("{}:\n", k));
                for ln in v.lines() {
                    out.push_str(&format!("    {}\n", ln.trim()));
                }
            } else {
                out.push_str(&format!("{}: {}\n", k, v));
            }
        }
        out.push('\n');
    }

    for (idx, (kind, text)) in body_blocks.iter().enumerate() {
        if idx > 0 {
            let prev_kind = &body_blocks[idx - 1].0;
            let tight = matches!(
                (prev_kind.as_str(), kind.as_str()),
                ("Character", "Dialogue" | "Parenthetical")
                    | ("Parenthetical", "Dialogue" | "Parenthetical")
                    | ("Dialogue", "Dialogue" | "Parenthetical")
                    | ("Section", "Synopsis")
                    | ("Scene Heading", "Synopsis")
            );
            if tight {
                out.push('\n');
            } else {
                out.push_str("\n\n");
            }
        }
        out.push_str(text);
    }
    out.push('\n');
    out
}

/// Unpacked text allowed per imported archive. Uploads are limited, but zeros compress 1000:1.
const MAX_ARCHIVE_TEXT_BYTES: u64 = 32 * 1024 * 1024;

/// Append one archive entry to `out`, charging its unpacked size to the archive's `budget`.
fn read_archive_text(entry: impl Read, budget: &mut u64, out: &mut String) -> Result<()> {
    let read = entry.take(*budget + 1).read_to_string(out)? as u64;
    *budget = budget
        .checked_sub(read)
        .ok_or_else(|| anyhow!("Archive text exceeds the 32 MiB import limit"))?;
    Ok(())
}

/// Import Fade In Pro `.fadein` (ZIP containing `document.xml` OSF screenplay format).
pub fn import_fadein(bytes: &[u8]) -> Result<String> {
    let mut archive = ZipArchive::new(Cursor::new(bytes))?;
    let mut budget = MAX_ARCHIVE_TEXT_BYTES;
    let mut xml = String::new();
    for i in 0..archive.len() {
        let f = archive.by_index(i)?;
        if f.name().ends_with(".xml") {
            read_archive_text(f, &mut budget, &mut xml)?;
            if xml.contains("<paragraphs") || xml.contains("<document") {
                break;
            }
        }
    }
    if xml.is_empty() {
        return Err(anyhow!("No screenplay XML found in .fadein archive"));
    }
    import_osf_or_astx_xml(&xml)
}

/// Import Adobe Story `.astx` or Open Screenplay Format XML.
pub fn import_astx(xml: &str) -> Result<String> {
    import_osf_or_astx_xml(xml)
}

fn import_osf_or_astx_xml(xml: &str) -> Result<String> {
    let mut reader = Reader::from_str(xml);
    let mut body_blocks: Vec<(String, String)> = Vec::new();
    let mut cur_style = String::new();
    let mut cur_buf = String::new();
    let mut in_para = false;

    loop {
        match reader.read_event() {
            Ok(Event::Start(ref e)) | Ok(Event::Empty(ref e)) => {
                let tag = e.name().as_ref().to_ascii_lowercase();
                if tag == "para" || tag == "p" || tag == "paragraph" {
                    in_para = true;
                    cur_buf.clear();
                    cur_style = "Action".into();
                    for attr in e.attributes().flatten() {
                        let k = attr.key.as_ref().to_ascii_lowercase();
                        if matches!(k.as_str(), "element" | "type" | "style" | "basestyle") {
                            cur_style = attr
                                .normalized_value(quick_xml::XmlVersion::Explicit1_0)
                                .unwrap_or_default()
                                .to_string();
                        }
                    }
                } else if tag == "style" && in_para {
                    for attr in e.attributes().flatten() {
                        let k = attr.key.as_ref().to_ascii_lowercase();
                        if k == "basestyle" || k == "name" {
                            cur_style = attr
                                .normalized_value(quick_xml::XmlVersion::Explicit1_0)
                                .unwrap_or_default()
                                .to_string();
                        }
                    }
                }
            }
            Ok(Event::Text(ref t)) if in_para => {
                cur_buf.push_str(&t.xml10_content());
            }
            Ok(Event::GeneralRef(ref r)) if in_para => {
                cur_buf.push_str(&resolve_xml_ref(r.as_ref()));
            }
            Ok(Event::End(ref e)) => {
                let tag = e.name().as_ref().to_ascii_lowercase();
                if tag == "para" || tag == "p" || tag == "paragraph" {
                    in_para = false;
                    let text = cur_buf.trim().to_string();
                    if !text.is_empty() {
                        push_mapped_block(&mut body_blocks, &cur_style, &text);
                    }
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(anyhow!("XML parse error: {}", e)),
            _ => {}
        }
    }

    Ok(assemble_fountain_blocks(&[], &body_blocks))
}

/// Import Celtx `.celtx` (ZIP archive containing `script*.html`).
pub fn import_celtx(bytes: &[u8]) -> Result<String> {
    let mut archive = ZipArchive::new(Cursor::new(bytes))?;
    let mut budget = MAX_ARCHIVE_TEXT_BYTES;
    let mut html = String::new();
    for i in 0..archive.len() {
        let f = archive.by_index(i)?;
        let n = f.name().to_ascii_lowercase();
        if n.contains("script") && (n.ends_with(".html") || n.ends_with(".htm")) {
            read_archive_text(f, &mut budget, &mut html)?;
            break;
        }
    }
    if html.is_empty() {
        return Err(anyhow!("No script HTML found inside .celtx archive"));
    }

    let (p_re, tag_re) = celtx_regexes();
    let mut body_blocks = Vec::new();

    for cap in p_re.captures_iter(&html) {
        let cls = cap[1].trim();
        let inner = tag_re.replace_all(&cap[2], "");
        let clean = decode_basic_html_entities(inner.trim());
        if !clean.is_empty() {
            push_mapped_block(&mut body_blocks, cls, &clean);
        }
    }
    Ok(assemble_fountain_blocks(&[], &body_blocks))
}

fn decode_basic_html_entities(s: &str) -> String {
    s.replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
}

fn push_mapped_block(blocks: &mut Vec<(String, String)>, raw_style: &str, text: &str) {
    let st = raw_style.to_ascii_lowercase();
    if st.contains("scene") || st.contains("slug") {
        let upper = text.to_ascii_uppercase();
        let line =
            if upper.starts_with("INT") || upper.starts_with("EXT") || upper.starts_with("I/E") {
                upper
            } else {
                format!(".{}", upper)
            };
        blocks.push(("Scene Heading".into(), line));
    } else if st.contains("char") {
        blocks.push(("Character".into(), text.to_ascii_uppercase()));
    } else if st.contains("paren") {
        let p = if text.starts_with('(') {
            text.to_string()
        } else {
            format!("({})", text)
        };
        blocks.push(("Parenthetical".into(), p));
    } else if st.contains("dial") {
        blocks.push(("Dialogue".into(), text.to_string()));
    } else if st.contains("trans") {
        let t = if text.ends_with("TO:") {
            text.to_ascii_uppercase()
        } else {
            format!("> {}", text)
        };
        blocks.push(("Transition".into(), t));
    } else {
        blocks.push(("Action".into(), text.to_string()));
    }
}

/// Heuristic importer for indented / plain-text screenplays (`.txt`).
pub fn import_plain_text(raw: &str) -> String {
    let normalized = normalize_newlines(raw);
    let mut blocks: Vec<(String, String)> = Vec::new();
    for line in normalized.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let leading = line.chars().take_while(|&c| c == ' ').count();
        let upper = trimmed.to_ascii_uppercase();
        if upper.starts_with("INT.")
            || upper.starts_with("EXT.")
            || upper.starts_with("INT./EXT.")
            || upper.starts_with("I/E.")
        {
            blocks.push(("Scene Heading".into(), upper));
        } else if leading >= 18
            && !trimmed.chars().any(|c| c.is_lowercase())
            && !trimmed.ends_with("TO:")
        {
            blocks.push(("Character".into(), trimmed.to_string()));
        } else if leading >= 12 && trimmed.starts_with('(') && trimmed.ends_with(')') {
            blocks.push(("Parenthetical".into(), trimmed.to_string()));
        } else if leading >= 8
            && matches!(
                blocks.last().map(|b| b.0.as_str()),
                Some("Character" | "Parenthetical" | "Dialogue")
            )
        {
            blocks.push(("Dialogue".into(), trimmed.to_string()));
        } else if leading >= 30 || (upper == trimmed && trimmed.ends_with("TO:")) {
            let tr = if trimmed.ends_with("TO:") {
                upper
            } else {
                format!("> {}", trimmed)
            };
            blocks.push(("Transition".into(), tr));
        } else {
            blocks.push(("Action".into(), trimmed.to_string()));
        }
    }
    assemble_fountain_blocks(&[], &blocks)
}

/// Export standalone print-ready semantic HTML screenplay.
pub fn export_html(fountain_src: &str, options: LayoutOptions) -> String {
    let doc = parse_fountain(fountain_src);
    let laid = layout_script(&doc, options);
    let title = doc
        .title_value("title")
        .unwrap_or_else(|| "Screenplay".to_string());

    let mut html = format!(
        r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="UTF-8">
<title>{}</title>
<style>
  body {{ background: #e8e6e1; margin: 24px; font-family: 'Courier Prime', 'Courier New', Courier, monospace; }}
  .page {{ position: relative; background: #fff; margin: 0 auto 28px; box-shadow: 0 4px 18px rgba(0,0,0,0.16); page-break-after: always; }}
  .run {{ position: absolute; white-space: pre; font-size: 12pt; line-height: 12pt; color: #111; }}
  .b {{ font-weight: bold; }} .i {{ font-style: italic; }} .u {{ text-decoration: underline; }}
  @media print {{ body {{ background: #fff; margin: 0; }} .page {{ box-shadow: none; margin: 0; }} }}
</style>
</head>
<body>
"#,
        escape_html_or_xml(&title)
    );

    for page in &laid.pages {
        html.push_str(&format!(
            r#"<div class="page" style="width:{:.2}pt;height:{:.2}pt;">"#,
            page.width_pt, page.height_pt
        ));
        for run in &page.runs {
            html.push_str(&format!(
                r#"<div class="run" style="left:{:.2}pt;top:{:.2}pt;">"#,
                run.x_pt,
                (run.y_pt - 9.8).max(0.0)
            ));
            for sp in &run.spans {
                let mut cls = Vec::new();
                if sp.bold {
                    cls.push("b");
                }
                if sp.italic {
                    cls.push("i");
                }
                if sp.underline {
                    cls.push("u");
                }
                if cls.is_empty() {
                    html.push_str(&escape_html_or_xml(&sp.text));
                } else {
                    html.push_str(&format!(
                        r#"<span class="{}">{}</span>"#,
                        cls.join(" "),
                        escape_html_or_xml(&sp.text)
                    ));
                }
            }
            html.push_str("</div>");
        }
        html.push_str("</div>\n");
    }

    html.push_str("</body></html>\n");
    html
}

/// Export Rich Text Format (`.rtf`) with standard WGA twip margins and 12pt Courier New.
pub fn export_rtf(doc: &Document) -> String {
    let mut rtf = String::from(
        "{\\rtf1\\ansi\\deff0{\\fonttbl{\\f0\\fmodern\\fcharset0 Courier New;}}\n\\paperw12240\\paperh15840\\margl2160\\margr1440\\margt1440\\margb1440\\f0\\fs24\n",
    );

    for el in &doc.elements {
        match el {
            Element::SceneHeading { text, .. } => {
                rtf.push_str(&format!(
                    "\\pard\\sb240\\sa120\\b {}\\b0\\par\n",
                    rtf_escape(&text.to_ascii_uppercase())
                ));
            }
            Element::Action {
                spans, centered, ..
            } => {
                let align = if *centered { "\\qc" } else { "\\ql" };
                rtf.push_str(&format!("\\pard{}\\sa120 ", align));
                write_rtf_spans(&mut rtf, spans);
                rtf.push_str("\\par\n");
            }
            Element::Dialogue(d) => {
                write_rtf_dialogue(&mut rtf, d);
            }
            Element::DualDialogue { left, right, .. } => {
                write_rtf_dialogue(&mut rtf, left);
                write_rtf_dialogue(&mut rtf, right);
            }
            Element::Transition { text, .. } => {
                rtf.push_str(&format!(
                    "\\pard\\qr\\sb120\\sa120 {}\\par\n",
                    rtf_escape(&text.to_ascii_uppercase())
                ));
            }
            Element::Lyric { spans, .. } => {
                rtf.push_str("\\pard\\li1440\\sa120\\i ");
                write_rtf_spans(&mut rtf, spans);
                rtf.push_str("\\i0\\par\n");
            }
            Element::PageBreak { .. } => {
                rtf.push_str("\\page\n");
            }
            Element::Section { .. } | Element::Synopsis { .. } => {}
        }
    }

    rtf.push_str("}\n");
    rtf
}

fn write_rtf_dialogue(rtf: &mut String, d: &DialogueBlock) {
    rtf.push_str(&format!(
        "\\pard\\li3168\\sb120 {}\\par\n",
        rtf_escape(&d.character)
    ));
    for part in &d.parts {
        match part {
            DialoguePart::Parenthetical { text, .. } => {
                rtf.push_str(&format!(
                    "\\pard\\li2304\\ri2000 {}\\par\n",
                    rtf_escape(text)
                ));
            }
            DialoguePart::Speech { spans, .. } => {
                rtf.push_str("\\pard\\li1440\\ri1440 ");
                write_rtf_spans(rtf, spans);
                rtf.push_str("\\par\n");
            }
            DialoguePart::Blank { .. } => {
                rtf.push_str("\\pard\\li1440 \\par\n");
            }
        }
    }
}

fn write_rtf_spans(rtf: &mut String, spans: &[TextSpan]) {
    for sp in spans {
        if sp.bold {
            rtf.push_str("\\b ");
        }
        if sp.italic {
            rtf.push_str("\\i ");
        }
        if sp.underline {
            rtf.push_str("\\ul ");
        }
        rtf.push_str(&rtf_escape(&sp.text));
        if sp.underline {
            rtf.push_str("\\ulnone ");
        }
        if sp.italic {
            rtf.push_str("\\i0 ");
        }
        if sp.bold {
            rtf.push_str("\\b0 ");
        }
    }
}

fn rtf_escape(s: &str) -> String {
    let mut out = String::new();
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '{' => out.push_str("\\{"),
            '}' => out.push_str("\\}"),
            '\n' => out.push_str("\\line "),
            c if (c as u32) <= 0x7E => out.push(c),
            c => out.push_str(&format!("\\u{}?", c as i32)),
        }
    }
    out
}

/// Export 10-CPI formatted plain-text manuscript matching exact screenplay column positions.
pub fn export_formatted_txt(fountain_src: &str, options: LayoutOptions) -> String {
    let doc = parse_fountain(fountain_src);
    let laid = layout_script(&doc, options);
    let mut out = String::new();

    for (p_idx, page) in laid.pages.iter().enumerate() {
        if p_idx > 0 {
            out.push_str("\n\x0C\n");
        }
        let mut rows: std::collections::BTreeMap<i32, Vec<(usize, String)>> =
            std::collections::BTreeMap::new();
        for run in &page.runs {
            let row_key = (run.y_pt / 6.0).round() as i32;
            let col = ((run.x_pt / 7.2).round() as usize).saturating_sub(5);
            let txt: String = run.spans.iter().map(|s| s.text.as_str()).collect();
            rows.entry(row_key).or_default().push((col, txt));
        }

        let mut last_row: Option<i32> = None;
        for (rk, mut items) in rows {
            if let Some(prev) = last_row {
                let gap = ((rk - prev) / 2).max(1);
                for _ in 0..gap {
                    out.push('\n');
                }
            }
            last_row = Some(rk);
            items.sort_by_key(|(c, _)| *c);
            let mut line_buf = String::new();
            for (col, txt) in items {
                let cur_len = line_buf.chars().count();
                if col > cur_len {
                    for _ in 0..(col - cur_len) {
                        line_buf.push(' ');
                    }
                } else if cur_len > 0 {
                    line_buf.push(' ');
                }
                line_buf.push_str(&txt);
            }
            out.push_str(line_buf.trim_end());
        }
        out.push('\n');
    }
    out
}

/// Export portable `.textbundle` / `.highland` ZIP archive with script, Shelf items, and metadata.
pub fn export_textbundle(fountain_src: &str, shelf_json: Option<&str>) -> Result<Vec<u8>> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);

    let info = serde_json::json!({
        "version": 2,
        "type": "io.fountain.screenplay",
        "transient": false,
        "creatorIdentifier": "org.md2script.studio"
    });
    zip.start_file("info.json", opts)?;
    zip.write_all(serde_json::to_string_pretty(&info)?.as_bytes())?;

    zip.start_file("text.fountain", opts)?;
    zip.write_all(fountain_src.as_bytes())?;

    if let Some(sh) = shelf_json {
        zip.start_file("shelf.json", opts)?;
        zip.write_all(sh.as_bytes())?;
    }

    Ok(zip.finish()?.into_inner())
}

/// Import `.textbundle` or `.highland` ZIP archive, returning `(fountain_text, optional_shelf_json)`.
pub fn import_textbundle(bytes: &[u8]) -> Result<(String, Option<String>)> {
    let mut archive = ZipArchive::new(Cursor::new(bytes))?;
    let mut fountain = None;
    let mut shelf = None;

    let mut budget = MAX_ARCHIVE_TEXT_BYTES;
    for i in 0..archive.len() {
        let f = archive.by_index(i)?;
        let name = f.name().to_string();
        if name.ends_with(".fountain") || name.ends_with(".md") || name.ends_with("text.txt") {
            let mut s = String::new();
            read_archive_text(f, &mut budget, &mut s)?;
            fountain = Some(s);
        } else if name.ends_with("shelf.json") {
            let mut s = String::new();
            read_archive_text(f, &mut budget, &mut s)?;
            shelf = Some(s);
        }
    }

    let script = fountain.ok_or_else(|| anyhow!("No .fountain or .md file in bundle"))?;
    Ok((script, shelf))
}

/// Export EPUB 3.0 e-book (`.epub`) suitable for Apple Books, Kindle, and Kobo.
pub fn export_epub(doc: &Document) -> Result<Vec<u8>> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let stored = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    let deflated =
        SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);

    // 1. Mandatory first uncompressed `mimetype` entry
    zip.start_file("mimetype", stored)?;
    zip.write_all(b"application/epub+zip")?;

    // 2. META-INF/container.xml
    zip.start_file("META-INF/container.xml", deflated)?;
    zip.write_all(
        br#"<?xml version="1.0" encoding="UTF-8"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
  <rootfiles>
    <rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/>
  </rootfiles>
</container>"#,
    )?;

    // 3. OEBPS/styles.css
    zip.start_file("OEBPS/styles.css", deflated)?;
    zip.write_all(
        br#"body { font-family: Georgia, "Times New Roman", serif; line-height: 1.6; margin: 1.2em; color: #151515; }
h1, h2, h3 { font-family: Helvetica, Arial, sans-serif; page-break-after: avoid; margin-top: 1.6em; }
.slug { font-family: "Courier New", monospace; font-weight: bold; text-transform: uppercase; margin-top: 1.4em; }
.char { font-family: "Courier New", monospace; font-weight: bold; margin: 1em 0 0 28%; }
.paren { font-family: "Courier New", monospace; font-style: italic; margin: 0 0 0 22%; }
.dial { margin: 0.15em 15% 0.6em 15%; }
.trans { font-family: "Courier New", monospace; text-align: right; text-transform: uppercase; margin: 1em 0; }
.center { text-align: center; }
.title-block { text-align: center; margin: 22% 0 18%; page-break-after: always; }
"#,
    )?;

    let title = doc
        .title_value("title")
        .map(|t| plain_text_from_fountain(&t))
        .unwrap_or_else(|| "Untitled".to_string());
    let author = doc
        .title_value("author")
        .or_else(|| doc.title_value("authors"))
        .map(|a| plain_text_from_fountain(&a))
        .unwrap_or_else(|| "Unknown Author".to_string());

    let mut toc_items: Vec<(String, String)> = Vec::new();
    let mut body_xhtml = String::new();

    if !doc.title_page.is_empty() {
        body_xhtml.push_str(&format!(
            r#"<div class="title-block"><h1>{}</h1><p>{}</p></div>"#,
            escape_xml(&title),
            escape_xml(&author)
        ));
    }

    let mut anchor_idx = 0usize;
    for el in &doc.elements {
        match el {
            Element::Section { depth, title, .. } => {
                anchor_idx += 1;
                let id = format!("sec-{}", anchor_idx);
                let tag = match depth {
                    1 => "h1",
                    2 => "h2",
                    _ => "h3",
                };
                toc_items.push((id.clone(), title.clone()));
                body_xhtml.push_str(&format!(
                    r#"<{} id="{}">{}</{}>"#,
                    tag,
                    id,
                    escape_xml(title),
                    tag
                ));
            }
            Element::SceneHeading { text, .. } => {
                anchor_idx += 1;
                let id = format!("scn-{}", anchor_idx);
                if toc_items.len() < 120 {
                    toc_items.push((id.clone(), text.clone()));
                }
                body_xhtml.push_str(&format!(
                    r#"<p id="{}" class="slug">{}</p>"#,
                    id,
                    escape_xml(text)
                ));
            }
            Element::Action {
                spans, centered, ..
            } => {
                let cls = if *centered { r#" class="center""# } else { "" };
                body_xhtml.push_str(&format!("<p{}>{}</p>\n", cls, spans_to_xhtml(spans)));
            }
            Element::Dialogue(d) => {
                write_epub_dialogue(&mut body_xhtml, d);
            }
            Element::DualDialogue { left, right, .. } => {
                write_epub_dialogue(&mut body_xhtml, left);
                write_epub_dialogue(&mut body_xhtml, right);
            }
            Element::Transition { text, .. } => {
                body_xhtml.push_str(&format!(r#"<p class="trans">{}</p>"#, escape_xml(text)));
            }
            Element::Lyric { spans, .. } => {
                body_xhtml.push_str(&format!(r#"<p><em>{}</em></p>"#, spans_to_xhtml(spans)));
            }
            Element::PageBreak { .. } => {
                body_xhtml.push_str(r#"<hr style="page-break-after:always;border:0"/>"#);
            }
            Element::Synopsis { .. } => {}
        }
    }

    if toc_items.is_empty() {
        toc_items.push(("top".into(), title.clone()));
    }

    // 4. OEBPS/content.xhtml
    let content_doc = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE html>
<html xmlns="http://www.w3.org/1999/xhtml" xml:lang="en">
<head><meta charset="UTF-8"/><title>{}</title><link rel="stylesheet" type="text/css" href="styles.css"/></head>
<body id="top">
{}
</body></html>"#,
        escape_xml(&title),
        body_xhtml
    );
    zip.start_file("OEBPS/content.xhtml", deflated)?;
    zip.write_all(content_doc.as_bytes())?;

    // 5. OEBPS/nav.xhtml
    let nav_lis: String = toc_items
        .iter()
        .map(|(id, lbl)| {
            format!(
                r#"<li><a href="content.xhtml#{}">{}</a></li>"#,
                id,
                escape_xml(lbl)
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    let nav_doc = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE html>
<html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops" xml:lang="en">
<head><meta charset="UTF-8"/><title>Contents</title></head>
<body>
<nav epub:type="toc" id="toc"><h1>Contents</h1><ol>{}</ol></nav>
</body></html>"#,
        nav_lis
    );
    zip.start_file("OEBPS/nav.xhtml", deflated)?;
    zip.write_all(nav_doc.as_bytes())?;

    // 6. OEBPS/content.opf
    let modified_iso = Utc::now().format("%Y-%m-%dT%H:%M:%SZ");
    let opf = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="uid">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:identifier id="uid">urn:uuid:{}</dc:identifier>
    <dc:title>{}</dc:title>
    <dc:creator>{}</dc:creator>
    <dc:language>en</dc:language>
    <meta property="dcterms:modified">{}</meta>
  </metadata>
  <manifest>
    <item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/>
    <item id="css" href="styles.css" media-type="text/css"/>
    <item id="content" href="content.xhtml" media-type="application/xhtml+xml"/>
  </manifest>
  <spine>
    <itemref idref="content"/>
  </spine>
</package>"#,
        uuid::Uuid::new_v4(),
        escape_xml(&title),
        escape_xml(&author),
        modified_iso
    );
    zip.start_file("OEBPS/content.opf", deflated)?;
    zip.write_all(opf.as_bytes())?;

    Ok(zip.finish()?.into_inner())
}

fn write_epub_dialogue(out: &mut String, d: &DialogueBlock) {
    out.push_str(&format!(
        r#"<p class="char">{}</p>"#,
        escape_xml(&d.character)
    ));
    for p in &d.parts {
        match p {
            DialoguePart::Parenthetical { text, .. } => {
                out.push_str(&format!(r#"<p class="paren">{}</p>"#, escape_xml(text)));
            }
            DialoguePart::Speech { spans, .. } => {
                out.push_str(&format!(r#"<p class="dial">{}</p>"#, spans_to_xhtml(spans)));
            }
            DialoguePart::Blank { .. } => {}
        }
    }
}

fn spans_to_xhtml(spans: &[TextSpan]) -> String {
    let mut out = String::new();
    for sp in spans {
        let mut s = escape_xml(&sp.text).replace('\n', "<br/>");
        if sp.bold {
            s = format!("<strong>{}</strong>", s);
        }
        if sp.italic {
            s = format!("<em>{}</em>", s);
        }
        if sp.underline {
            s = format!("<u>{}</u>", s);
        }
        out.push_str(&s);
    }
    out
}

fn escape_xml(s: &str) -> String {
    escape_html_or_xml(s)
}

/// Export Microsoft Word OpenXML (`.docx`) with screenplay & prose paragraph styles.
pub fn export_docx(doc: &Document) -> Result<Vec<u8>> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let deflated =
        SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);

    zip.start_file("[Content_Types].xml", deflated)?;
    zip.write_all(
        br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="xml" ContentType="application/xml"/>
  <Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>
  <Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/>
</Types>"#,
    )?;

    zip.start_file("_rels/.rels", deflated)?;
    zip.write_all(
        br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/>
</Relationships>"#,
    )?;

    zip.start_file("word/_rels/document.xml.rels", deflated)?;
    zip.write_all(
        br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/>
</Relationships>"#,
    )?;

    zip.start_file("word/styles.xml", deflated)?;
    zip.write_all(
        br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:docDefaults>
    <w:rPrDefault><w:rPr><w:rFonts w:ascii="Courier New" w:hAnsi="Courier New"/><w:sz w:val="24"/></w:rPr></w:rPrDefault>
  </w:docDefaults>
  <w:style w:type="paragraph" w:styleId="Heading1"><w:name w:val="heading 1"/><w:pPr><w:spacing w:before="240" w:after="120"/></w:pPr><w:rPr><w:b/><w:sz w:val="28"/></w:rPr></w:style>
  <w:style w:type="paragraph" w:styleId="SceneHeading"><w:name w:val="Scene Heading"/><w:pPr><w:spacing w:before="240" w:after="120"/></w:pPr><w:rPr><w:b/></w:rPr></w:style>
  <w:style w:type="paragraph" w:styleId="Action"><w:name w:val="Action"/><w:pPr><w:spacing w:after="120"/></w:pPr></w:style>
  <w:style w:type="paragraph" w:styleId="Character"><w:name w:val="Character"/><w:pPr><w:ind w:left="3168"/><w:spacing w:before="120"/></w:pPr></w:style>
  <w:style w:type="paragraph" w:styleId="Parenthetical"><w:name w:val="Parenthetical"/><w:pPr><w:ind w:left="2304" w:right="2000"/></w:pPr></w:style>
  <w:style w:type="paragraph" w:styleId="Dialogue"><w:name w:val="Dialogue"/><w:pPr><w:ind w:left="1440" w:right="1440"/></w:pPr></w:style>
  <w:style w:type="paragraph" w:styleId="Transition"><w:name w:val="Transition"/><w:pPr><w:jc w:val="right"/><w:spacing w:before="120" w:after="120"/></w:pPr></w:style>
</w:styles>"#,
    )?;

    let mut body = String::from(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>"#,
    );

    if let Some(title) = doc.title_value("title") {
        let pt = plain_text_from_fountain(&title);
        body.push_str(&docx_para(
            "Heading1",
            Some("center"),
            &[TextSpan {
                text: pt,
                bold: true,
                italic: false,
                underline: true,
            }],
        ));
    }

    for el in &doc.elements {
        match el {
            Element::Section { title, .. } => {
                body.push_str(&docx_para(
                    "Heading1",
                    None,
                    &[TextSpan {
                        text: title.clone(),
                        bold: true,
                        italic: false,
                        underline: false,
                    }],
                ));
            }
            Element::SceneHeading { text, .. } => {
                body.push_str(&docx_para(
                    "SceneHeading",
                    None,
                    &[TextSpan {
                        text: text.to_ascii_uppercase(),
                        bold: true,
                        italic: false,
                        underline: false,
                    }],
                ));
            }
            Element::Action {
                spans, centered, ..
            } => {
                body.push_str(&docx_para(
                    "Action",
                    if *centered { Some("center") } else { None },
                    spans,
                ));
            }
            Element::Dialogue(d) => {
                write_docx_dialogue(&mut body, d);
            }
            Element::DualDialogue { left, right, .. } => {
                write_docx_dialogue(&mut body, left);
                write_docx_dialogue(&mut body, right);
            }
            Element::Transition { text, .. } => {
                body.push_str(&docx_para(
                    "Transition",
                    Some("right"),
                    &[TextSpan {
                        text: text.to_ascii_uppercase(),
                        bold: false,
                        italic: false,
                        underline: false,
                    }],
                ));
            }
            Element::Lyric { spans, .. } => {
                body.push_str(&docx_para("Dialogue", None, spans));
            }
            Element::PageBreak { .. } => {
                body.push_str(r#"<w:p><w:r><w:br w:type="page"/></w:r></w:p>"#);
            }
            Element::Synopsis { .. } => {}
        }
    }

    body.push_str(
        r#"<w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="2160"/></w:sectPr></w:body></w:document>"#,
    );
    zip.start_file("word/document.xml", deflated)?;
    zip.write_all(body.as_bytes())?;

    Ok(zip.finish()?.into_inner())
}

fn write_docx_dialogue(body: &mut String, d: &DialogueBlock) {
    body.push_str(&docx_para(
        "Character",
        None,
        &[TextSpan {
            text: d.character.clone(),
            bold: false,
            italic: false,
            underline: false,
        }],
    ));
    for p in &d.parts {
        match p {
            DialoguePart::Parenthetical { text, .. } => {
                body.push_str(&docx_para(
                    "Parenthetical",
                    None,
                    &[TextSpan {
                        text: text.clone(),
                        bold: false,
                        italic: false,
                        underline: false,
                    }],
                ));
            }
            DialoguePart::Speech { spans, .. } => {
                body.push_str(&docx_para("Dialogue", None, spans));
            }
            DialoguePart::Blank { .. } => {}
        }
    }
}

fn docx_para(style_id: &str, align: Option<&str>, spans: &[TextSpan]) -> String {
    let jc = align
        .map(|a| format!(r#"<w:jc w:val="{}"/>"#, a))
        .unwrap_or_default();
    let mut runs = String::new();
    for sp in spans {
        let mut rpr = String::new();
        if sp.bold {
            rpr.push_str("<w:b/>");
        }
        if sp.italic {
            rpr.push_str("<w:i/>");
        }
        if sp.underline {
            rpr.push_str(r#"<w:u w:val="single"/>"#);
        }
        let rpr_wrap = if rpr.is_empty() {
            String::new()
        } else {
            format!("<w:rPr>{}</w:rPr>", rpr)
        };
        runs.push_str(&format!(
            r#"<w:r>{}<w:t xml:space="preserve">{}</w:t></w:r>"#,
            rpr_wrap,
            escape_xml(&sp.text)
        ));
    }
    format!(
        r#"<w:p><w:pPr><w:pStyle w:val="{}"/>{}</w:pPr>{}</w:p>"#,
        style_id, jc, runs
    )
}

/// Import Word OpenXML (`.docx`) back into strict Fountain 1.1.
pub fn import_docx(bytes: &[u8]) -> Result<String> {
    let mut archive = ZipArchive::new(Cursor::new(bytes))?;
    let mut budget = MAX_ARCHIVE_TEXT_BYTES;
    let mut xml = String::new();
    read_archive_text(archive.by_name("word/document.xml")?, &mut budget, &mut xml)?;

    let mut reader = Reader::from_str(&xml);
    let mut blocks: Vec<(String, String)> = Vec::new();
    let mut cur_style = String::new();
    let mut cur_buf = String::new();
    let mut in_t = false;

    loop {
        match reader.read_event() {
            Ok(Event::Start(ref e)) | Ok(Event::Empty(ref e)) => match e.name().as_ref() {
                "w:p" | "p" => {
                    cur_style = "Action".into();
                    cur_buf.clear();
                }
                "w:pStyle" | "pStyle" => {
                    for attr in e.attributes().flatten() {
                        if attr.key.as_ref().ends_with("val") {
                            cur_style = attr
                                .normalized_value(quick_xml::XmlVersion::Explicit1_0)
                                .unwrap_or_default()
                                .to_string();
                        }
                    }
                }
                "w:t" | "t" => in_t = true,
                _ => {}
            },
            Ok(Event::Text(ref t)) if in_t => {
                cur_buf.push_str(&t.xml10_content());
            }
            Ok(Event::GeneralRef(ref r)) if in_t => {
                cur_buf.push_str(&resolve_xml_ref(r.as_ref()));
            }
            Ok(Event::End(ref e)) => match e.name().as_ref() {
                "w:t" | "t" => in_t = false,
                "w:p" | "p" => {
                    let trimmed = cur_buf.trim().to_string();
                    if !trimmed.is_empty() {
                        if cur_style == "Heading1" {
                            blocks.push(("Section".into(), format!("# {}", trimmed)));
                        } else {
                            push_mapped_block(&mut blocks, &cur_style, &trimmed);
                        }
                    }
                }
                _ => {}
            },
            Ok(Event::Eof) => break,
            Err(e) => return Err(anyhow!("DOCX XML parse error: {}", e)),
            _ => {}
        }
    }

    Ok(assemble_fountain_blocks(&[], &blocks))
}
