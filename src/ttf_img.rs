use anyhow::{anyhow, Result};
use flate2::read::ZlibDecoder;
use std::collections::HashMap;
use std::io::Read;
use std::path::Path;
use std::sync::OnceLock;

/// Parsed TrueType (`.ttf`) font metrics & Unicode-to-GlyphID mapping for PDF `/Type0` `/Identity-H` embedding.
#[derive(Clone)]
pub struct TrueTypeFont {
    pub postscript_name: String,
    pub units_per_em: u16,
    pub ascent: i16,
    pub descent: i16,
    pub cmap: HashMap<u32, u16>,
    pub advance_widths: Vec<u16>,
    pub raw_ttf: Vec<u8>,
}

static SYSTEM_UNICODE_TTF: OnceLock<Option<TrueTypeFont>> = OnceLock::new();

impl TrueTypeFont {
    pub fn load_system_unicode_monospace() -> Option<&'static TrueTypeFont> {
        SYSTEM_UNICODE_TTF
            .get_or_init(|| {
                let mut candidates = Vec::new();
                if let Ok(custom) = std::env::var("MD2SCRIPT_TTF_PATH") {
                    candidates.push(custom);
                }
                candidates.extend(
                    [
                        "/System/Library/Fonts/Supplemental/Courier New.ttf",
                        "/System/Library/Fonts/Supplemental/Andale Mono.ttf",
                        "/System/Library/Fonts/Supplemental/Arial Unicode.ttf",
                        "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
                        "/usr/share/fonts/truetype/liberation/LiberationMono-Regular.ttf",
                        "/usr/share/fonts/TTF/DejaVuSansMono.ttf",
                    ]
                    .iter()
                    .map(|s| s.to_string()),
                );
                for p in candidates {
                    if let Ok(bytes) = std::fs::read(&p) {
                        if let Ok(parsed) = Self::parse(bytes) {
                            return Some(parsed);
                        }
                    }
                }
                None
            })
            .as_ref()
    }

    pub fn parse(raw_ttf: Vec<u8>) -> Result<Self> {
        if raw_ttf.len() < 12 {
            return Err(anyhow!("TTF too small"));
        }
        let num_tables = be_u16(&raw_ttf, 4) as usize;
        if raw_ttf.len() < 12 + num_tables * 16 {
            return Err(anyhow!("Invalid TTF table directory"));
        }

        let mut tables: HashMap<[u8; 4], (usize, usize)> = HashMap::new();
        for i in 0..num_tables {
            let off = 12 + i * 16;
            let mut tag = [0u8; 4];
            tag.copy_from_slice(&raw_ttf[off..off + 4]);
            let t_off = be_u32(&raw_ttf, off + 8) as usize;
            let t_len = be_u32(&raw_ttf, off + 12) as usize;
            if t_off + t_len <= raw_ttf.len() {
                tables.insert(tag, (t_off, t_len));
            }
        }

        let (head_off, _) = *tables
            .get(b"head")
            .ok_or_else(|| anyhow!("Missing head table"))?;
        let units_per_em = be_u16(&raw_ttf, head_off + 18).max(1);

        let (hhea_off, _) = *tables
            .get(b"hhea")
            .ok_or_else(|| anyhow!("Missing hhea table"))?;
        let ascent = be_i16(&raw_ttf, hhea_off + 4);
        let descent = be_i16(&raw_ttf, hhea_off + 6);
        let num_hmetrics = be_u16(&raw_ttf, hhea_off + 34) as usize;

        let mut advance_widths = Vec::new();
        if let Some(&(hmtx_off, hmtx_len)) = tables.get(b"hmtx") {
            let count = num_hmetrics.min(hmtx_len / 4);
            for i in 0..count {
                advance_widths.push(be_u16(&raw_ttf, hmtx_off + i * 4));
            }
        }

        let (cmap_off, cmap_len) = *tables
            .get(b"cmap")
            .ok_or_else(|| anyhow!("Missing cmap table"))?;
        let cmap = parse_ttf_cmap(&raw_ttf[cmap_off..cmap_off + cmap_len])?;

        Ok(Self {
            postscript_name: "CourierNewPSMT".to_string(),
            units_per_em,
            ascent,
            descent,
            cmap,
            advance_widths,
            raw_ttf,
        })
    }

    pub fn glyph_id(&self, ch: char) -> u16 {
        self.cmap
            .get(&(ch as u32))
            .copied()
            .or_else(|| self.cmap.get(&(b'?' as u32)).copied())
            .unwrap_or(0)
    }

    pub fn glyph_width_thousandths(&self, gid: u16) -> u16 {
        let raw_w = self
            .advance_widths
            .get(gid as usize)
            .copied()
            .or_else(|| self.advance_widths.last().copied())
            .unwrap_or(self.units_per_em * 3 / 5);
        ((raw_w as u32 * 1000) / self.units_per_em as u32) as u16
    }
}

fn parse_ttf_cmap(data: &[u8]) -> Result<HashMap<u32, u16>> {
    if data.len() < 4 {
        return Err(anyhow!("Empty cmap"));
    }
    let num_sub = be_u16(data, 2) as usize;
    let mut fmt12_off = None;
    let mut fmt4_off = None;

    for i in 0..num_sub {
        let rec = 4 + i * 8;
        if rec + 8 > data.len() {
            break;
        }
        let platform = be_u16(data, rec);
        let encoding = be_u16(data, rec + 2);
        let sub_off = be_u32(data, rec + 4) as usize;
        if sub_off + 4 > data.len() {
            continue;
        }
        let format = be_u16(data, sub_off);
        if (platform == 0 || (platform == 3 && (encoding == 1 || encoding == 10))) && format == 12 {
            fmt12_off = Some(sub_off);
        } else if (platform == 0 || (platform == 3 && encoding == 1)) && format == 4 {
            fmt4_off = Some(sub_off);
        }
    }

    if let Some(off) = fmt12_off {
        return parse_cmap_format12(&data[off..]);
    }
    if let Some(off) = fmt4_off {
        return parse_cmap_format4(&data[off..]);
    }
    Err(anyhow!("No Unicode format 4 or 12 cmap found"))
}

fn parse_cmap_format12(sub: &[u8]) -> Result<HashMap<u32, u16>> {
    if sub.len() < 16 {
        return Err(anyhow!("Invalid cmap format 12"));
    }
    let num_groups = be_u32(sub, 12) as usize;
    let mut map = HashMap::new();
    for g in 0..num_groups {
        let off = 16 + g * 12;
        if off + 12 > sub.len() {
            break;
        }
        let start_char = be_u32(sub, off);
        let end_char = be_u32(sub, off + 4).min(start_char + 0xFFFF);
        let start_gid = be_u32(sub, off + 8);
        for cp in start_char..=end_char {
            let gid = (start_gid + (cp - start_char)) as u16;
            map.insert(cp, gid);
        }
    }
    Ok(map)
}

fn parse_cmap_format4(sub: &[u8]) -> Result<HashMap<u32, u16>> {
    if sub.len() < 16 {
        return Err(anyhow!("Invalid cmap format 4"));
    }
    let seg_count = (be_u16(sub, 6) / 2) as usize;
    let end_code_off = 14;
    let start_code_off = end_code_off + seg_count * 2 + 2;
    let id_delta_off = start_code_off + seg_count * 2;
    let id_range_off = id_delta_off + seg_count * 2;
    if id_range_off + seg_count * 2 > sub.len() {
        return Err(anyhow!("Truncated cmap format 4"));
    }

    let mut map = HashMap::new();
    for s in 0..seg_count {
        let end_c = be_u16(sub, end_code_off + s * 2);
        let start_c = be_u16(sub, start_code_off + s * 2);
        let delta = be_i16(sub, id_delta_off + s * 2) as i32;
        let range_offset = be_u16(sub, id_range_off + s * 2) as usize;
        if start_c == 0xFFFF {
            break;
        }
        for c in start_c..=end_c {
            let gid = if range_offset == 0 {
                ((c as i32 + delta) & 0xFFFF) as u16
            } else {
                let ro_pos = id_range_off + s * 2 + range_offset + ((c - start_c) as usize) * 2;
                if ro_pos + 2 > sub.len() {
                    0
                } else {
                    let g = be_u16(sub, ro_pos);
                    if g == 0 {
                        0
                    } else {
                        ((g as i32 + delta) & 0xFFFF) as u16
                    }
                }
            };
            if gid != 0 {
                map.insert(c as u32, gid);
            }
        }
    }
    Ok(map)
}

/// Decoded image ready to embed as a PDF `/XObject /Subtype /Image`.
#[derive(Debug, Clone)]
pub struct PdfEmbeddedImage {
    pub width: u32,
    pub height: u32,
    pub color_space: &'static str, // "/DeviceRGB" | "/DeviceGray"
    pub filter: &'static str,      // "/DCTDecode" (raw JPEG) | "/FlateDecode" (decoded PNG RGB)
    pub data: Vec<u8>,
    pub smask_alpha: Option<Vec<u8>>,
}

/// Load and decode a JPEG or PNG image from disk bytes for PDF `/XObject` embedding.
pub fn decode_image_for_pdf(bytes: &[u8]) -> Result<PdfEmbeddedImage> {
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return decode_jpeg_header(bytes);
    }
    if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        return decode_png_to_rgb(bytes);
    }
    Err(anyhow!("Unsupported image format (expected PNG or JPEG)"))
}

pub fn load_workspace_image(scripts_dir: Option<&Path>, url_or_path: &str) -> Option<PdfEmbeddedImage> {
    let clean = url_or_path.trim();
    if let Some(asset_name) = clean.strip_prefix("/api/assets/") {
        if let Some(dir) = scripts_dir {
            let p = dir.join(".workspace").join("assets").join(asset_name);
            if let Ok(b) = std::fs::read(p) {
                return decode_image_for_pdf(&b).ok();
            }
        }
    }
    if let Ok(b) = std::fs::read(clean) {
        return decode_image_for_pdf(&b).ok();
    }
    None
}

fn decode_jpeg_header(bytes: &[u8]) -> Result<PdfEmbeddedImage> {
    let mut i = 2;
    while i + 9 < bytes.len() {
        if bytes[i] != 0xFF {
            i += 1;
            continue;
        }
        let marker = bytes[i + 1];
        if marker == 0xFF {
            i += 1;
            continue;
        }
        if matches!(marker, 0xC0 | 0xC1 | 0xC2) {
            let height = be_u16(bytes, i + 5) as u32;
            let width = be_u16(bytes, i + 7) as u32;
            let comps = bytes[i + 9];
            let cs = if comps == 1 {
                "/DeviceGray"
            } else {
                "/DeviceRGB"
            };
            return Ok(PdfEmbeddedImage {
                width: width.max(1),
                height: height.max(1),
                color_space: cs,
                filter: "/DCTDecode",
                data: bytes.to_vec(),
                smask_alpha: None,
            });
        }
        if matches!(marker, 0xD8 | 0xD9 | 0x01 | 0xD0..=0xD7) {
            i += 2;
        } else {
            let seg_len = be_u16(bytes, i + 2) as usize;
            if seg_len < 2 {
                break;
            }
            i += 2 + seg_len;
        }
    }
    Err(anyhow!("Could not locate JPEG SOF dimensions"))
}

/// Pure-Rust 8-bit PNG (Grayscale, RGB, RGBA, Palette) decoder producing raw RGB + optional Alpha bytes.
fn decode_png_to_rgb(bytes: &[u8]) -> Result<PdfEmbeddedImage> {
    let mut pos = 8usize;
    let mut width = 0u32;
    let mut height = 0u32;
    let mut bit_depth = 0u8;
    let mut color_type = 0u8;
    let mut palette: Vec<[u8; 3]> = Vec::new();
    let mut idat_compressed = Vec::new();

    while pos + 12 <= bytes.len() {
        let len = be_u32(bytes, pos) as usize;
        let tag = &bytes[pos + 4..pos + 8];
        let chunk_start = pos + 8;
        if chunk_start + len + 4 > bytes.len() {
            break;
        }
        let chunk = &bytes[chunk_start..chunk_start + len];
        match tag {
            b"IHDR" if len >= 13 => {
                width = be_u32(chunk, 0);
                height = be_u32(chunk, 4);
                bit_depth = chunk[8];
                color_type = chunk[9];
            }
            b"PLTE" => {
                for rgb in chunk.chunks_exact(3) {
                    palette.push([rgb[0], rgb[1], rgb[2]]);
                }
            }
            b"IDAT" => idat_compressed.extend_from_slice(chunk),
            b"IEND" => break,
            _ => {}
        }
        pos = chunk_start + len + 4;
    }

    if width == 0 || height == 0 || bit_depth != 8 {
        return Err(anyhow!("Only 8-bit non-interlaced PNG images supported"));
    }

    let bpp: usize = match color_type {
        0 => 1, // Gray
        2 => 3, // RGB
        3 => 1, // Indexed palette
        4 => 2, // Gray + Alpha
        6 => 4, // RGBA
        _ => return Err(anyhow!("Unsupported PNG color type")),
    };

    let mut zlib = ZlibDecoder::new(&idat_compressed[..]);
    let mut raw = Vec::new();
    zlib.read_to_end(&mut raw)?;

    let stride = width as usize * bpp;
    let expected = (stride + 1) * height as usize;
    if raw.len() < expected {
        return Err(anyhow!("Truncated PNG IDAT stream"));
    }

    let mut prev_row = vec![0u8; stride];
    let mut cur_row = vec![0u8; stride];
    let mut rgb_out = Vec::with_capacity(width as usize * height as usize * 3);
    let mut alpha_out = if matches!(color_type, 4 | 6) {
        Some(Vec::with_capacity(width as usize * height as usize))
    } else {
        None
    };

    for y in 0..(height as usize) {
        let row_off = y * (stride + 1);
        let filter = raw[row_off];
        let src = &raw[row_off + 1..row_off + 1 + stride];

        for i in 0..stride {
            let a = if i >= bpp { cur_row[i - bpp] } else { 0 };
            let b = prev_row[i];
            let c = if i >= bpp { prev_row[i - bpp] } else { 0 };
            let recon = match filter {
                0 => src[i],
                1 => src[i].wrapping_add(a),
                2 => src[i].wrapping_add(b),
                3 => src[i].wrapping_add(((a as u16 + b as u16) / 2) as u8),
                4 => src[i].wrapping_add(paeth(a, b, c)),
                _ => src[i],
            };
            cur_row[i] = recon;
        }

        match color_type {
            0 => {
                for &g in &cur_row {
                    rgb_out.extend_from_slice(&[g, g, g]);
                }
            }
            2 => rgb_out.extend_from_slice(&cur_row),
            3 => {
                for &idx in &cur_row {
                    let c = palette.get(idx as usize).copied().unwrap_or([0, 0, 0]);
                    rgb_out.extend_from_slice(&c);
                }
            }
            4 => {
                for px in cur_row.chunks_exact(2) {
                    rgb_out.extend_from_slice(&[px[0], px[0], px[0]]);
                    if let Some(ref mut al) = alpha_out {
                        al.push(px[1]);
                    }
                }
            }
            6 => {
                for px in cur_row.chunks_exact(4) {
                    rgb_out.extend_from_slice(&[px[0], px[1], px[2]]);
                    if let Some(ref mut al) = alpha_out {
                        al.push(px[3]);
                    }
                }
            }
            _ => {}
        }

        std::mem::swap(&mut prev_row, &mut cur_row);
    }

    let mut enc_rgb = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    std::io::Write::write_all(&mut enc_rgb, &rgb_out)?;
    let compressed_rgb = enc_rgb.finish()?;

    let smask_alpha = if let Some(al) = alpha_out {
        let mut enc_a = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
        std::io::Write::write_all(&mut enc_a, &al)?;
        Some(enc_a.finish()?)
    } else {
        None
    };

    Ok(PdfEmbeddedImage {
        width,
        height,
        color_space: "/DeviceRGB",
        filter: "/FlateDecode",
        data: compressed_rgb,
        smask_alpha,
    })
}

fn paeth(a: u8, b: u8, c: u8) -> u8 {
    let p = a as i32 + b as i32 - c as i32;
    let pa = (p - a as i32).abs();
    let pb = (p - b as i32).abs();
    let pc = (p - c as i32).abs();
    if pa <= pb && pa <= pc {
        a
    } else if pb <= pc {
        b
    } else {
        c
    }
}

fn be_u16(b: &[u8], off: usize) -> u16 {
    u16::from_be_bytes([b[off], b[off + 1]])
}
fn be_i16(b: &[u8], off: usize) -> i16 {
    i16::from_be_bytes([b[off], b[off + 1]])
}
fn be_u32(b: &[u8], off: usize) -> u32 {
    u32::from_be_bytes([b[off], b[off + 1], b[off + 2], b[off + 3]])
}
