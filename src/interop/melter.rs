use crate::interop::{assemble_fountain_blocks, import_plain_text};
use anyhow::{Result, anyhow};
use flate2::read::ZlibDecoder;
use regex::Regex;
use std::collections::HashMap;
use std::io::Read;
use std::process::Command;
use std::sync::OnceLock;

struct MelterRegexes {
    tounicode: Regex,
    bfchar_block: Regex,
    pair: Regex,
    bfrange_block: Regex,
    range: Regex,
    page: Regex,
    pages: Regex,
    contents_single: Regex,
    contents_arr: Regex,
    obj_ref: Regex,
    kids: Regex,
    font_bind: Regex,
    obj_stm: Regex,
    obj_stm_n: Regex,
    obj_stm_first: Regex,
}

static MELTER_REGEXES: OnceLock<MelterRegexes> = OnceLock::new();

fn regexes() -> &'static MelterRegexes {
    MELTER_REGEXES.get_or_init(|| MelterRegexes {
        tounicode: Regex::new(r"/ToUnicode\s+(\d+)\s+\d+\s+R").unwrap(),
        bfchar_block: Regex::new(r"(?s)beginbfchar(.*?)endbfchar").unwrap(),
        pair: Regex::new(r"<([0-9A-Fa-f]+)>\s*<([0-9A-Fa-f]+)>").unwrap(),
        bfrange_block: Regex::new(r"(?s)beginbfrange(.*?)endbfrange").unwrap(),
        range: Regex::new(r"<([0-9A-Fa-f]+)>\s*<([0-9A-Fa-f]+)>\s*<([0-9A-Fa-f]+)>").unwrap(),
        page: Regex::new(r"/Type\s*/Page\b").unwrap(),
        pages: Regex::new(r"/Type\s*/Pages\b").unwrap(),
        contents_single: Regex::new(r"/Contents\s+(\d+)\s+\d+\s+R").unwrap(),
        contents_arr: Regex::new(r"/Contents\s*\[([^\]]+)\]").unwrap(),
        obj_ref: Regex::new(r"(\d+)\s+\d+\s+R").unwrap(),
        kids: Regex::new(r"/Kids\s*\[([^\]]+)\]").unwrap(),
        font_bind: Regex::new(r"/([A-Za-z0-9_.+-]+)\s+(\d+)\s+\d+\s+R").unwrap(),
        obj_stm: Regex::new(r"/Type\s*/ObjStm\b").unwrap(),
        obj_stm_n: Regex::new(r"/N\s+(\d+)").unwrap(),
        obj_stm_first: Regex::new(r"/First\s+(\d+)").unwrap(),
    })
}

#[derive(Debug, Clone)]
struct PdfTextFrag {
    x: f32,
    y: f32,
    text: String,
}

#[derive(Debug, Clone)]
struct MergedLine {
    x: f32,
    y: f32,
    text: String,
}

type FontCMap = HashMap<u16, String>;

/// Extract positioned text streams from a screenplay PDF (including `/ToUnicode` CMap
/// glyph-remapped PDFs and external `pdftotext` fallback) and reconstruct Fountain 1.1 text.
pub fn melt_pdf_to_fountain(pdf_bytes: &[u8]) -> Result<String> {
    if !pdf_bytes.starts_with(b"%PDF") {
        return Err(anyhow!("File is not a valid PDF document"));
    }

    let objects = parse_pdf_objects(pdf_bytes);
    let page_streams = collect_page_streams_and_cmaps(&objects);

    let mut title_entries: Vec<(String, String)> = Vec::new();
    let mut body_blocks: Vec<(String, String)> = Vec::new();

    for (page_idx, (stream_data, page_cmaps)) in page_streams.iter().enumerate() {
        let frags = extract_positioned_fragments(stream_data, page_cmaps);
        if frags.is_empty() {
            continue;
        }
        let lines = group_fragments_into_lines(&frags);
        if lines.is_empty() {
            continue;
        }

        if page_idx == 0 && looks_like_title_page(&lines) {
            extract_title_page_entries(&lines, &mut title_entries);
            continue;
        }

        classify_page_lines(&lines, &mut body_blocks);
    }

    // Fallback for compressed `/ObjStm` or scanned `/Image` PDFs via local `pdftotext` when available
    if title_entries.is_empty() && body_blocks.is_empty() {
        let may_need_external = find_subslice(pdf_bytes, b"/ObjStm").is_some()
            || find_subslice(pdf_bytes, b"/Image").is_some()
            || find_subslice(pdf_bytes, b"/Font").is_some();
        if may_need_external && let Some(ocr_fountain) = try_external_ocr_fallback(pdf_bytes) {
            return Ok(ocr_fountain);
        }
        return Err(anyhow!(
            "PDF contains no extractable screenplay text (install tesseract/pdftotext for scanned image OCR)"
        ));
    }

    Ok(assemble_fountain_blocks(&title_entries, &body_blocks))
}

const EXTERNAL_OCR_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);
const MAX_OCR_STDOUT_BYTES: u64 = 16 * 1024 * 1024;

struct TempFileGuard(std::path::PathBuf);

impl Drop for TempFileGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn run_subprocess_with_timeout(
    program: &str,
    args: &[&str],
    timeout: std::time::Duration,
) -> Option<Vec<u8>> {
    use std::process::Stdio;

    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;

    let stdout_pipe = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = stdout_pipe.take(MAX_OCR_STDOUT_BYTES).read_to_end(&mut buf);
        buf
    });

    let start = std::time::Instant::now();
    let mut poll_ms = 2u64;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) => {
                if start.elapsed() >= timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    break None;
                }
                std::thread::sleep(std::time::Duration::from_millis(poll_ms));
                poll_ms = (poll_ms * 2).min(20);
            }
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
        }
    }?;

    if !status.success() {
        return None;
    }
    reader.join().ok()
}

fn try_external_ocr_fallback(pdf_bytes: &[u8]) -> Option<String> {
    let tmp = std::env::temp_dir().join(format!("md2script-melt-{}.pdf", uuid::Uuid::new_v4()));
    std::fs::write(&tmp, pdf_bytes).ok()?;
    let guard = TempFileGuard(tmp);
    let tmp_str = guard.0.to_str()?;
    let stdout = run_subprocess_with_timeout(
        "pdftotext",
        &["-layout", tmp_str, "-"],
        EXTERNAL_OCR_TIMEOUT,
    )?;
    let txt = String::from_utf8_lossy(&stdout);
    if !txt.trim().is_empty() {
        return Some(import_plain_text(&txt));
    }
    None
}

fn parse_pdf_objects(pdf: &[u8]) -> HashMap<usize, Vec<u8>> {
    let mut map = HashMap::new();
    let mut starts: Vec<(usize, usize)> = Vec::new();
    let mut i = 0;
    while i + 8 < pdf.len() {
        if (i == 0 || matches!(pdf[i - 1], b'\n' | b'\r')) && pdf[i].is_ascii_digit() {
            let mut j = i;
            while j < pdf.len() && pdf[j].is_ascii_digit() {
                j += 1;
            }
            if j > i && j < pdf.len() && pdf[j] == b' ' {
                let id_str = std::str::from_utf8(&pdf[i..j]).unwrap_or("0");
                if let Ok(id) = id_str.parse::<usize>() {
                    let mut k = j + 1;
                    while k < pdf.len() && pdf[k].is_ascii_digit() {
                        k += 1;
                    }
                    if k + 4 <= pdf.len() && &pdf[k..k + 4] == b" obj" {
                        starts.push((id, k + 4));
                        i = k + 4;
                        continue;
                    }
                }
            }
        }
        i += 1;
    }

    for (id, body_start) in starts {
        if let Some(rel_end) = find_subslice(&pdf[body_start..], b"endobj") {
            map.insert(id, pdf[body_start..body_start + rel_end].to_vec());
        }
    }
    unpack_pdf_object_streams(&mut map);
    map
}

/// Unpack ISO 32000-1 §7.5.7 PDF 1.5+ `/Type /ObjStm` compressed object streams in pure Rust
/// so modern third-party PDFs melt natively without requiring external `poppler-utils`.
fn unpack_pdf_object_streams(objects: &mut HashMap<usize, Vec<u8>>) {
    let rx = regexes();
    let stm_bodies: Vec<Vec<u8>> = objects
        .values()
        .filter(|body| {
            let hdr_end = find_subslice(body, b"stream").unwrap_or(body.len());
            rx.obj_stm
                .is_match(&String::from_utf8_lossy(&body[..hdr_end]))
        })
        .cloned()
        .collect();

    for body in stm_bodies {
        let Some(hdr_end) = find_subslice(&body, b"stream") else {
            continue;
        };
        let hdr = String::from_utf8_lossy(&body[..hdr_end]);
        let Some(n_count) = rx
            .obj_stm_n
            .captures(&hdr)
            .and_then(|c| c[1].parse::<usize>().ok())
        else {
            continue;
        };
        let Some(first_off) = rx
            .obj_stm_first
            .captures(&hdr)
            .and_then(|c| c[1].parse::<usize>().ok())
        else {
            continue;
        };
        let Some(decoded) = decode_pdf_stream(&body) else {
            continue;
        };
        if n_count == 0 || n_count > 4096 || first_off > decoded.len() {
            continue;
        }
        let header_nums: Vec<usize> = String::from_utf8_lossy(&decoded[..first_off])
            .split_whitespace()
            .filter_map(|tok| tok.parse::<usize>().ok())
            .collect();
        let mut pairs: Vec<(usize, usize)> = Vec::with_capacity(n_count);
        for &[obj_id, rel_off] in header_nums.as_chunks::<2>().0.iter().take(n_count) {
            let abs_off = first_off.saturating_add(rel_off);
            if abs_off <= decoded.len() {
                pairs.push((obj_id, abs_off));
            }
        }
        pairs.sort_by_key(|&(_, off)| off);
        for idx in 0..pairs.len() {
            let (obj_id, start) = pairs[idx];
            let end = pairs
                .get(idx + 1)
                .map(|&(_, next_off)| next_off)
                .unwrap_or(decoded.len());
            if start <= end && end <= decoded.len() {
                objects
                    .entry(obj_id)
                    .or_insert_with(|| decoded[start..end].to_vec());
            }
        }
    }
}

/// Parse `/ToUnicode` CMap streams (`beginbfchar` & `beginbfrange`) across all PDF font objects.
fn build_font_obj_cmaps(objects: &HashMap<usize, Vec<u8>>) -> HashMap<usize, FontCMap> {
    let rx = regexes();
    let mut by_font_obj = HashMap::new();

    for (&obj_id, body) in objects {
        let s = String::from_utf8_lossy(body);
        if let Some(cap) = rx.tounicode.captures(&s)
            && let Ok(cmap_id) = cap[1].parse::<usize>()
            && let Some(cmap_obj) = objects.get(&cmap_id)
            && let Some(decoded) = decode_pdf_stream(cmap_obj)
        {
            let cmap_str = String::from_utf8_lossy(&decoded);
            let parsed = parse_tounicode_cmap(&cmap_str);
            if !parsed.is_empty() {
                by_font_obj.insert(obj_id, parsed);
            }
        }
    }
    by_font_obj
}

pub fn parse_tounicode_cmap(cmap_str: &str) -> FontCMap {
    let rx = regexes();
    let mut map = HashMap::new();

    for block in rx.bfchar_block.captures_iter(cmap_str) {
        for cap in rx.pair.captures_iter(&block[1]) {
            if let Ok(gid) = u16::from_str_radix(&cap[1], 16)
                && let Some(u_str) = hex_utf16be_to_string(&cap[2])
            {
                map.insert(gid, u_str);
            }
        }
    }

    for block in rx.bfrange_block.captures_iter(cmap_str) {
        for cap in rx.range.captures_iter(&block[1]) {
            if let (Ok(start_g), Ok(end_g), Ok(dst_start)) = (
                u16::from_str_radix(&cap[1], 16),
                u16::from_str_radix(&cap[2], 16),
                u32::from_str_radix(&cap[3], 16),
            ) && end_g >= start_g
                && (end_g - start_g) <= 2048
            {
                for offset in 0..=(end_g - start_g) {
                    if let Some(ch) = char::from_u32(dst_start + offset as u32) {
                        map.insert(start_g + offset, ch.to_string());
                    }
                }
            }
        }
    }

    map
}

fn hex_utf16be_to_string(hex: &str) -> Option<String> {
    let clean: Vec<u8> = hex.bytes().filter(|b| b.is_ascii_hexdigit()).collect();
    if clean.len() == 2 {
        let s = std::str::from_utf8(&clean).ok()?;
        let cp = u8::from_str_radix(s, 16).ok()?;
        return Some((cp as char).to_string());
    }
    let mut u16s = Vec::new();
    for chunk in clean.chunks(4) {
        let s = std::str::from_utf8(chunk).ok()?;
        let v = u16::from_str_radix(s, 16).ok()?;
        u16s.push(v);
    }
    String::from_utf16(&u16s).ok()
}

fn collect_page_streams_and_cmaps(
    objects: &HashMap<usize, Vec<u8>>,
) -> Vec<(Vec<u8>, HashMap<String, FontCMap>)> {
    let font_obj_cmaps = build_font_obj_cmaps(objects);
    let rx = regexes();

    let mut ordered_page_ids: Vec<usize> = Vec::new();
    let mut sorted_ids: Vec<usize> = objects.keys().copied().collect();
    sorted_ids.sort_unstable();

    for &id in &sorted_ids {
        let header_str = String::from_utf8_lossy(&objects[&id]);
        if rx.pages.is_match(&header_str)
            && let Some(cap) = rx.kids.captures(&header_str)
        {
            for r in rx.obj_ref.captures_iter(&cap[1]) {
                if let Ok(kid_id) = r[1].parse::<usize>() {
                    ordered_page_ids.push(kid_id);
                }
            }
        }
    }

    if ordered_page_ids.is_empty() {
        for &id in &sorted_ids {
            let s = String::from_utf8_lossy(&objects[&id]);
            if rx.page.is_match(&s) && !rx.pages.is_match(&s) {
                ordered_page_ids.push(id);
            }
        }
    }

    let mut page_streams = Vec::new();
    for pid in ordered_page_ids {
        let Some(pbody) = objects.get(&pid) else {
            continue;
        };
        let pstr = String::from_utf8_lossy(pbody);
        if !rx.page.is_match(&pstr) || rx.pages.is_match(&pstr) {
            continue;
        }

        let mut page_font_cmaps: HashMap<String, FontCMap> = HashMap::new();
        for cap in rx.font_bind.captures_iter(&pstr) {
            let tag = cap[1].to_string();
            if let Ok(fobj_id) = cap[2].parse::<usize>()
                && let Some(cm) = font_obj_cmaps.get(&fobj_id)
            {
                page_font_cmaps.insert(tag, cm.clone());
            }
        }

        let mut content_ids = Vec::new();
        if let Some(cap) = rx.contents_single.captures(&pstr) {
            if let Ok(cid) = cap[1].parse::<usize>() {
                content_ids.push(cid);
            }
        } else if let Some(cap) = rx.contents_arr.captures(&pstr) {
            for r in rx.obj_ref.captures_iter(&cap[1]) {
                if let Ok(cid) = r[1].parse::<usize>() {
                    content_ids.push(cid);
                }
            }
        }

        let mut combined = Vec::new();
        for cid in content_ids {
            if let Some(cobj) = objects.get(&cid)
                && let Some(decoded) = decode_pdf_stream(cobj)
            {
                combined.extend_from_slice(&decoded);
                combined.push(b'\n');
            }
        }
        if !combined.is_empty() {
            page_streams.push((combined, page_font_cmaps));
        }
    }

    if page_streams.is_empty() {
        for id in sorted_ids {
            if let Some(decoded) = decode_pdf_stream(&objects[&id])
                && find_subslice(&decoded, b"BT").is_some()
            {
                page_streams.push((decoded, HashMap::new()));
            }
        }
    }

    page_streams
}

const MAX_PDF_STREAM_BYTES: u64 = 32 * 1024 * 1024;

fn decode_pdf_stream(obj: &[u8]) -> Option<Vec<u8>> {
    let stream_pos = find_subslice(obj, b"stream")?;
    let mut data_start = stream_pos + 6;
    if data_start < obj.len() && obj[data_start] == b'\r' {
        data_start += 1;
    }
    if data_start < obj.len() && obj[data_start] == b'\n' {
        data_start += 1;
    }
    let end_rel = find_subslice(&obj[data_start..], b"endstream")?;
    let mut raw = &obj[data_start..data_start + end_rel];
    while raw.ends_with(b"\n") || raw.ends_with(b"\r") {
        raw = &raw[..raw.len() - 1];
    }

    let dict_str = String::from_utf8_lossy(&obj[..stream_pos]);
    if dict_str.contains("FlateDecode") {
        let decoder = ZlibDecoder::new(raw);
        let mut out = Vec::new();
        if decoder
            .take(MAX_PDF_STREAM_BYTES)
            .read_to_end(&mut out)
            .is_ok()
        {
            return Some(out);
        }
    }
    Some(raw.to_vec())
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

#[derive(Debug, Clone)]
enum PdfTok {
    Name(String),
    Num(f32),
    LiteralBytes(Vec<u8>),
    HexBytes(Vec<u8>),
    Arr(Vec<PdfTok>),
    Op(String),
}

fn extract_positioned_fragments(
    stream: &[u8],
    page_cmaps: &HashMap<String, FontCMap>,
) -> Vec<PdfTextFrag> {
    let tokens = tokenize_content_stream(stream);
    let mut frags = Vec::new();
    let mut args: Vec<PdfTok> = Vec::new();

    let mut in_bt = false;
    let mut lm_x = 0.0_f32;
    let mut lm_y = 0.0_f32;
    let mut cur_x = 0.0_f32;
    let mut cur_y = 0.0_f32;
    let mut leading = 12.0_f32;
    let mut active_font = String::new();

    let decode_tok = |tok: &PdfTok, font_name: &str| -> String {
        let cmap = page_cmaps.get(font_name);
        match tok {
            PdfTok::HexBytes(raw) => {
                if let Some(cm) = cmap {
                    // Try 2-byte big-endian CIDs first (Identity-H), fallback to 1-byte
                    if raw.len().is_multiple_of(2) {
                        let mut out = String::new();
                        let mut all_hit = true;
                        for &pair in raw.as_chunks::<2>().0 {
                            let gid = u16::from_be_bytes(pair);
                            if let Some(u) = cm.get(&gid) {
                                out.push_str(u);
                            } else {
                                all_hit = false;
                                break;
                            }
                        }
                        if all_hit && !out.is_empty() {
                            return out;
                        }
                    }
                    let mut out1 = String::new();
                    for &b in raw {
                        if let Some(u) = cm.get(&(b as u16)) {
                            out1.push_str(u);
                        } else {
                            out1.push(winansi_to_unicode(b));
                        }
                    }
                    out1
                } else {
                    raw.iter()
                        .copied()
                        .filter(|&b| b != 0)
                        .map(winansi_to_unicode)
                        .collect()
                }
            }
            PdfTok::LiteralBytes(raw) => {
                if let Some(cm) = cmap {
                    let mut out = String::new();
                    for &b in raw {
                        if let Some(u) = cm.get(&(b as u16)) {
                            out.push_str(u);
                        } else {
                            out.push(winansi_to_unicode(b));
                        }
                    }
                    out
                } else {
                    raw.iter().copied().map(winansi_to_unicode).collect()
                }
            }
            _ => String::new(),
        }
    };

    for tok in tokens {
        match tok {
            PdfTok::Op(op) => {
                match op.as_str() {
                    "BT" => {
                        in_bt = true;
                        lm_x = 0.0;
                        lm_y = 0.0;
                        cur_x = 0.0;
                        cur_y = 0.0;
                    }
                    "ET" => {
                        in_bt = false;
                    }
                    "Tf" if in_bt && args.len() >= 2 => {
                        if let PdfTok::Name(ref fname) = args[args.len() - 2] {
                            active_font = fname.clone();
                        }
                    }
                    "TL" if in_bt => {
                        if let Some(PdfTok::Num(v)) = args.last() {
                            leading = *v;
                        }
                    }
                    "Tm" if in_bt && args.len() >= 6 => {
                        let n = args.len();
                        if let (PdfTok::Num(e), PdfTok::Num(f)) = (&args[n - 2], &args[n - 1]) {
                            lm_x = *e;
                            lm_y = *f;
                            cur_x = lm_x;
                            cur_y = lm_y;
                        }
                    }
                    "Td" | "TD" if in_bt && args.len() >= 2 => {
                        let n = args.len();
                        if let (PdfTok::Num(tx), PdfTok::Num(ty)) = (&args[n - 2], &args[n - 1]) {
                            if op == "TD" {
                                leading = -(*ty);
                            }
                            lm_x += *tx;
                            lm_y += *ty;
                            cur_x = lm_x;
                            cur_y = lm_y;
                        }
                    }
                    "T*" if in_bt => {
                        lm_y -= leading;
                        cur_x = lm_x;
                        cur_y = lm_y;
                    }
                    "Tj" if in_bt => {
                        if let Some(last) = args.last() {
                            let s = decode_tok(last, &active_font);
                            if !s.is_empty() {
                                frags.push(PdfTextFrag {
                                    x: cur_x,
                                    y: cur_y,
                                    text: s.clone(),
                                });
                                cur_x += s.chars().count() as f32 * 7.2;
                            }
                        }
                    }
                    "'" if in_bt => {
                        lm_y -= leading;
                        cur_x = lm_x;
                        cur_y = lm_y;
                        if let Some(last) = args.last() {
                            let s = decode_tok(last, &active_font);
                            if !s.is_empty() {
                                frags.push(PdfTextFrag {
                                    x: cur_x,
                                    y: cur_y,
                                    text: s,
                                });
                            }
                        }
                    }
                    "TJ" if in_bt => {
                        if let Some(PdfTok::Arr(items)) = args.last() {
                            let mut combined = String::new();
                            for it in items {
                                match it {
                                    PdfTok::LiteralBytes(_) | PdfTok::HexBytes(_) => {
                                        combined.push_str(&decode_tok(it, &active_font));
                                    }
                                    PdfTok::Num(k) if *k < -180.0 => combined.push(' '),
                                    _ => {}
                                }
                            }
                            if !combined.is_empty() {
                                frags.push(PdfTextFrag {
                                    x: cur_x,
                                    y: cur_y,
                                    text: combined.clone(),
                                });
                                cur_x += combined.chars().count() as f32 * 7.2;
                            }
                        }
                    }
                    _ => {}
                }
                args.clear();
            }
            other => args.push(other),
        }
    }

    frags
}

fn tokenize_content_stream(data: &[u8]) -> Vec<PdfTok> {
    tokenize_content_stream_bounded(data, 16)
}

fn tokenize_content_stream_bounded(data: &[u8], remaining_depth: usize) -> Vec<PdfTok> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < data.len() {
        let b = data[i];
        if b.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if b == b'%' {
            while i < data.len() && data[i] != b'\n' && data[i] != b'\r' {
                i += 1;
            }
            continue;
        }
        if b == b'/' {
            i += 1;
            let start = i;
            while i < data.len()
                && !data[i].is_ascii_whitespace()
                && !matches!(data[i], b'/' | b'(' | b')' | b'[' | b']' | b'<' | b'>')
            {
                i += 1;
            }
            out.push(PdfTok::Name(
                String::from_utf8_lossy(&data[start..i]).to_string(),
            ));
            continue;
        }
        if b == b'(' {
            let (raw_bytes, next_i) = read_pdf_literal_bytes(data, i);
            out.push(PdfTok::LiteralBytes(raw_bytes));
            i = next_i.max(i + 1);
            continue;
        }
        if b == b'[' {
            let mut j = i + 1;
            let mut depth = 1usize;
            let mut closed = false;
            while j < data.len() {
                if data[j] == b'(' {
                    let (_, nj) = read_pdf_literal_bytes(data, j);
                    j = nj.max(j + 1);
                    continue;
                }
                if data[j] == b'[' {
                    depth += 1;
                } else if data[j] == b']' {
                    depth -= 1;
                    if depth == 0 {
                        closed = true;
                        j += 1;
                        break;
                    }
                }
                j += 1;
            }
            let inner_end = if closed { j.saturating_sub(1) } else { j };
            let inner = if remaining_depth > 0 && inner_end > i + 1 {
                tokenize_content_stream_bounded(&data[i + 1..inner_end], remaining_depth - 1)
            } else {
                Vec::new()
            };
            out.push(PdfTok::Arr(inner));
            i = j.max(i + 1);
            continue;
        }
        if b == b'<' && i + 1 < data.len() && data[i + 1] != b'<' {
            let mut j = i + 1;
            while j < data.len() && data[j] != b'>' {
                j += 1;
            }
            let hex = &data[i + 1..j];
            out.push(PdfTok::HexBytes(decode_hex_bytes(hex)));
            i = (j + 1).min(data.len()).max(i + 1);
            continue;
        }
        if (b == b'<' && i + 1 < data.len() && data[i + 1] == b'<')
            || (b == b'>' && i + 1 < data.len() && data[i + 1] == b'>')
        {
            i += 2;
            continue;
        }

        let start = i;
        while i < data.len()
            && !data[i].is_ascii_whitespace()
            && !matches!(data[i], b'/' | b'(' | b')' | b'[' | b']' | b'<' | b'>')
        {
            i += 1;
        }
        // Stray delimiter bytes (`')'`, `']'`, single `'>'`, or trailing `'<'`) stop the word
        // scan at `start`; always advance `i` by at least 1 byte to guarantee O(N) progress.
        if i == start {
            i += 1;
            continue;
        }
        let word = String::from_utf8_lossy(&data[start..i]).to_string();
        if let Ok(num) = word.parse::<f32>() {
            out.push(PdfTok::Num(num));
        } else if !word.is_empty() {
            out.push(PdfTok::Op(word));
        }
    }
    out
}

fn read_pdf_literal_bytes(data: &[u8], start: usize) -> (Vec<u8>, usize) {
    let mut bytes = Vec::new();
    let mut i = start + 1;
    let mut depth = 1i32;

    while i < data.len() && depth > 0 {
        let b = data[i];
        if b == b'\\' && i + 1 < data.len() {
            i += 1;
            match data[i] {
                b'n' => bytes.push(b'\n'),
                b'r' => bytes.push(b'\r'),
                b't' => bytes.push(b'\t'),
                b'(' => bytes.push(b'('),
                b')' => bytes.push(b')'),
                b'\\' => bytes.push(b'\\'),
                d @ b'0'..=b'7' => {
                    let mut oct = (d - b'0') as u32;
                    let mut count = 1;
                    while count < 3 && i + 1 < data.len() && matches!(data[i + 1], b'0'..=b'7') {
                        i += 1;
                        oct = oct * 8 + (data[i] - b'0') as u32;
                        count += 1;
                    }
                    bytes.push((oct & 0xFF) as u8);
                }
                other => bytes.push(other),
            }
            i += 1;
            continue;
        }
        if b == b'(' {
            depth += 1;
            bytes.push(b);
        } else if b == b')' {
            depth -= 1;
            if depth > 0 {
                bytes.push(b);
            }
        } else {
            bytes.push(b);
        }
        i += 1;
    }

    (bytes, i)
}

fn decode_hex_bytes(hex: &[u8]) -> Vec<u8> {
    let digits: Vec<u8> = hex
        .iter()
        .copied()
        .filter(|b| b.is_ascii_hexdigit())
        .collect();
    let mut bytes = Vec::new();
    for pair in digits.chunks(2) {
        let s = std::str::from_utf8(pair).unwrap_or("20");
        if let Ok(v) = u8::from_str_radix(s, 16) {
            bytes.push(v);
        }
    }
    bytes
}

fn winansi_to_unicode(b: u8) -> char {
    match b {
        0x80 => '€',
        0x85 => '…',
        0x91 => '‘',
        0x92 => '’',
        0x93 => '“',
        0x94 => '”',
        0x95 => '•',
        0x96 => '–',
        0x97 => '—',
        other => other as char,
    }
}

fn group_fragments_into_lines(frags: &[PdfTextFrag]) -> Vec<MergedLine> {
    let mut buckets: Vec<(f32, Vec<&PdfTextFrag>)> = Vec::new();
    for f in frags {
        if let Some((_, list)) = buckets.iter_mut().find(|(by, _)| (*by - f.y).abs() < 3.2) {
            list.push(f);
        } else {
            buckets.push((f.y, vec![f]));
        }
    }

    buckets.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));

    let mut lines = Vec::new();
    for (y, mut list) in buckets {
        list.sort_by(|a, b| a.x.partial_cmp(&b.x).unwrap_or(std::cmp::Ordering::Equal));
        let mut cur_x = list[0].x;
        let mut cur_end_x = cur_x + list[0].text.chars().count() as f32 * 7.2;
        let mut cur_text = list[0].text.clone();

        for item in list.into_iter().skip(1) {
            let gap = item.x - cur_end_x;
            if gap > 45.0 {
                let t = cur_text.trim_end().to_string();
                if !t.is_empty() {
                    lines.push(MergedLine {
                        x: cur_x,
                        y,
                        text: t,
                    });
                }
                cur_x = item.x;
                cur_text = item.text.clone();
            } else {
                if gap > 3.5 && !cur_text.ends_with(' ') && !item.text.starts_with(' ') {
                    cur_text.push(' ');
                }
                cur_text.push_str(&item.text);
            }
            cur_end_x = item.x + item.text.chars().count() as f32 * 7.2;
        }
        let t = cur_text.trim_end().to_string();
        if !t.is_empty() {
            lines.push(MergedLine {
                x: cur_x,
                y,
                text: t,
            });
        }
    }
    lines
}

fn looks_like_title_page(lines: &[MergedLine]) -> bool {
    let has_slug = lines.iter().any(|l| {
        let u = l.text.trim().to_ascii_uppercase();
        u.starts_with("INT.") || u.starts_with("EXT.") || u == "FADE IN:"
    });
    let has_credit = lines.iter().any(|l| {
        let lo = l.text.trim().to_ascii_lowercase();
        lo == "written by" || lo == "created by" || lo == "screenplay by" || lo == "story by"
    });
    !has_slug && has_credit
}

fn extract_title_page_entries(lines: &[MergedLine], out: &mut Vec<(String, String)>) {
    let mut title_lines = Vec::new();
    let mut credit_line = None;
    let mut author_lines = Vec::new();
    let mut contact_lines = Vec::new();
    let mut draft_lines = Vec::new();

    for l in lines {
        let t = l.text.trim();
        if t.is_empty() {
            continue;
        }
        if l.y < 240.0 {
            if l.x < 280.0 {
                contact_lines.push(t.to_string());
            } else {
                draft_lines.push(t.to_string());
            }
        } else if credit_line.is_none() {
            let lo = t.to_ascii_lowercase();
            if matches!(
                lo.as_str(),
                "written by" | "created by" | "screenplay by" | "teleplay by" | "by"
            ) {
                credit_line = Some(t.to_string());
            } else {
                title_lines.push(t.to_string());
            }
        } else {
            author_lines.push(t.to_string());
        }
    }

    if !title_lines.is_empty() {
        out.push(("Title".into(), title_lines.join("\n")));
    }
    if let Some(c) = credit_line {
        out.push(("Credit".into(), c));
    }
    if !author_lines.is_empty() {
        out.push(("Author".into(), author_lines.join("\n")));
    }
    if !draft_lines.is_empty() {
        out.push(("Draft date".into(), draft_lines.join(" ")));
    }
    if !contact_lines.is_empty() {
        out.push(("Contact".into(), contact_lines.join("\n")));
    }
}

fn classify_page_lines(lines: &[MergedLine], blocks: &mut Vec<(String, String)>) {
    let mut body: Vec<&MergedLine> = Vec::new();
    let mut scene_num_by_y: Vec<(f32, String)> = Vec::new();

    for l in lines {
        let t = l.text.trim();
        if t.is_empty() || t == "*" || t == "(MORE)" || t == "(CONTINUED)" || t == "CONTINUED:" {
            continue;
        }
        if l.y > 732.0 {
            continue;
        }
        if (l.x < 88.0 || l.x > 535.0) && t.len() <= 6 && t.chars().any(|c| c.is_ascii_digit()) {
            scene_num_by_y.push((l.y, t.trim_matches('#').to_string()));
            continue;
        }
        body.push(l);
    }

    let mut idx = 0;
    let mut last_y: Option<f32> = None;
    let mut dual_right_lines: Vec<&MergedLine> = Vec::new();

    while idx < body.len() {
        let l = body[idx];
        let t = l.text.trim();
        let upper = t.to_ascii_uppercase();

        let has_left_peer = body
            .iter()
            .any(|other| (other.y - l.y).abs() < 28.0 && other.x >= 110.0 && other.x < 210.0);
        if l.x >= 335.0 && l.x <= 430.0 && has_left_peer && !t.ends_with("TO:") {
            dual_right_lines.push(l);
            idx += 1;
            continue;
        }

        if !dual_right_lines.is_empty() && !(l.x >= 110.0 && l.x < 210.0 && has_left_peer) {
            emit_dual_right_column(&dual_right_lines, blocks);
            dual_right_lines.clear();
        }

        let same_para_gap = last_y.map(|py| (py - l.y).abs() < 15.5).unwrap_or(false);

        if (l.x >= 350.0 && !has_left_peer) || (upper == t && t.ends_with("TO:")) {
            let tr = if upper == t && t.ends_with("TO:") {
                t.to_string()
            } else {
                format!("> {}", t)
            };
            blocks.push(("Transition".into(), tr));
            last_y = Some(l.y);
            idx += 1;
            continue;
        }

        if has_left_peer && l.x >= 112.0 && l.x < 172.0 {
            if l.x >= 150.0 && upper == t {
                blocks.push(("Character".into(), t.to_string()));
            } else if t.starts_with('(') {
                blocks.push(("Parenthetical".into(), t.to_string()));
            } else if same_para_gap && blocks.last().map(|b| b.0.as_str()) == Some("Dialogue") {
                blocks.last_mut().unwrap().1.push(' ');
                blocks.last_mut().unwrap().1.push_str(t);
            } else {
                blocks.push(("Dialogue".into(), t.to_string()));
            }
            last_y = Some(l.y);
            idx += 1;
            continue;
        }

        if l.x < 145.0 {
            if upper.starts_with("INT.")
                || upper.starts_with("EXT.")
                || upper.starts_with("INT./EXT")
                || upper.starts_with("INT/EXT")
                || upper.starts_with("I/E")
                || upper.starts_with("EST.")
            {
                let mut slug = upper;
                if let Some((_, snum)) = scene_num_by_y
                    .iter()
                    .find(|(sy, _)| (*sy - l.y).abs() < 4.0)
                {
                    slug.push_str(&format!(" #{}#", snum));
                }
                blocks.push(("Scene Heading".into(), slug));
            } else if same_para_gap && blocks.last().map(|b| b.0.as_str()) == Some("Action") {
                blocks.last_mut().unwrap().1.push(' ');
                blocks.last_mut().unwrap().1.push_str(t);
            } else {
                blocks.push(("Action".into(), t.to_string()));
            }
            last_y = Some(l.y);
            idx += 1;
            continue;
        }

        if (245.0..=330.0).contains(&l.x) {
            let clean_cue = t.strip_suffix(" (CONT'D)").unwrap_or(t);
            blocks.push(("Character".into(), clean_cue.to_string()));
            last_y = Some(l.y);
            idx += 1;
            continue;
        }

        if (208.0..245.0).contains(&l.x) || (t.starts_with('(') && t.ends_with(')')) {
            if same_para_gap && blocks.last().map(|b| b.0.as_str()) == Some("Parenthetical") {
                blocks.last_mut().unwrap().1.push(' ');
                blocks.last_mut().unwrap().1.push_str(t);
            } else {
                blocks.push(("Parenthetical".into(), t.to_string()));
            }
            last_y = Some(l.y);
            idx += 1;
            continue;
        }

        if (165.0..208.0).contains(&l.x) {
            if same_para_gap && blocks.last().map(|b| b.0.as_str()) == Some("Dialogue") {
                blocks.last_mut().unwrap().1.push(' ');
                blocks.last_mut().unwrap().1.push_str(t);
            } else {
                blocks.push(("Dialogue".into(), t.to_string()));
            }
            last_y = Some(l.y);
            idx += 1;
            continue;
        }

        blocks.push(("Action".into(), t.to_string()));
        last_y = Some(l.y);
        idx += 1;
    }

    if !dual_right_lines.is_empty() {
        emit_dual_right_column(&dual_right_lines, blocks);
    }
}

fn emit_dual_right_column(right_lines: &[&MergedLine], blocks: &mut Vec<(String, String)>) {
    let mut emitted_char = false;
    let mut last_y: Option<f32> = None;
    for rl in right_lines {
        let t = rl.text.trim();
        let same_gap = last_y.map(|py| (py - rl.y).abs() < 15.5).unwrap_or(false);
        if !emitted_char && rl.x >= 375.0 {
            blocks.push(("Character".into(), format!("{} ^", t)));
            emitted_char = true;
        } else if t.starts_with('(') {
            blocks.push(("Parenthetical".into(), t.to_string()));
        } else if same_gap && blocks.last().map(|b| b.0.as_str()) == Some("Dialogue") {
            blocks.last_mut().unwrap().1.push(' ');
            blocks.last_mut().unwrap().1.push_str(t);
        } else {
            blocks.push(("Dialogue".into(), t.to_string()));
        }
        last_y = Some(rl.y);
    }
}

#[cfg(test)]
mod tests {
    use super::{TempFileGuard, run_subprocess_with_timeout, tokenize_content_stream};
    use std::time::{Duration, Instant};

    #[test]
    fn content_stream_tokenizer_never_stalls_on_unmatched_delimiters() {
        let malformed = b"BT ) ] > < [[[[[[[[[[[[[[[[[[[[ (unclosed Tj <41> > ) ] <";
        let toks = tokenize_content_stream(malformed);
        assert!(!toks.is_empty());
    }

    #[test]
    fn temp_file_guard_removes_file_on_drop() {
        let path = std::env::temp_dir().join(format!("md2script-guard-{}", uuid::Uuid::new_v4()));
        std::fs::write(&path, b"%PDF-stub").unwrap();
        assert!(path.exists());
        {
            let _guard = TempFileGuard(path.clone());
        }
        assert!(!path.exists());
    }

    #[cfg(unix)]
    #[test]
    fn subprocess_runner_captures_output_and_enforces_timeout() {
        let ok_out =
            run_subprocess_with_timeout("printf", &["INT. ROOM - DAY"], Duration::from_secs(2))
                .expect("printf should succeed");
        assert_eq!(ok_out, b"INT. ROOM - DAY");

        let t0 = Instant::now();
        let timed_out = run_subprocess_with_timeout("sleep", &["5"], Duration::from_millis(60));
        assert!(timed_out.is_none(), "hung subprocess must return None");
        assert!(
            t0.elapsed() < Duration::from_secs(2),
            "subprocess must be killed promptly on timeout"
        );
    }

    #[test]
    fn melts_pdf_15_compressed_object_stream_without_external_tools() {
        use flate2::Compression;
        use flate2::write::ZlibEncoder;
        use std::io::Write;

        // Pack `/Pages` (obj 1) and `/Page` (obj 2) inside a Flate-compressed `/Type /ObjStm` (obj 10)
        let obj1 = b"<< /Type /Pages /Kids [2 0 R] /Count 1 >>";
        let obj2 = b"<< /Type /Page /Parent 1 0 R /Contents 3 0 R >>";
        let header = format!("1 0 2 {} ", obj1.len());
        let mut stm_plain = Vec::new();
        stm_plain.extend_from_slice(header.as_bytes());
        stm_plain.extend_from_slice(obj1);
        stm_plain.extend_from_slice(obj2);

        let mut enc = ZlibEncoder::new(Vec::new(), Compression::default());
        enc.write_all(&stm_plain).unwrap();
        let stm_compressed = enc.finish().unwrap();

        let content_stream = b"BT /F1 12 Tf 108 700 Td (INT. OBJSTM VAULT - NIGHT) Tj 0 -24 Td 158 0 Td (NADIA) Tj -86 -12 Td (Pure Rust decompression works.) Tj ET";

        let mut pdf = Vec::new();
        pdf.extend_from_slice(b"%PDF-1.5\n10 0 obj\n");
        write!(
            &mut pdf,
            "<< /Type /ObjStm /N 2 /First {} /Filter /FlateDecode /Length {} >>\nstream\n",
            header.len(),
            stm_compressed.len()
        )
        .unwrap();
        pdf.extend_from_slice(&stm_compressed);
        pdf.extend_from_slice(b"\nendstream\nendobj\n3 0 obj\n");
        write!(&mut pdf, "<< /Length {} >>\nstream\n", content_stream.len()).unwrap();
        pdf.extend_from_slice(content_stream);
        pdf.extend_from_slice(b"\nendstream\nendobj\n%%EOF\n");

        let fountain = super::melt_pdf_to_fountain(&pdf).expect("ObjStm PDF 1.5 should melt");
        assert!(fountain.contains("INT. OBJSTM VAULT - NIGHT"));
        assert!(fountain.contains("NADIA"));
        assert!(fountain.contains("Pure Rust decompression works."));
    }
}
