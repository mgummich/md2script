use crate::layout::FontFamily;
use anyhow::{Result, anyhow};
use flate2::read::ZlibDecoder;
use std::borrow::Cow;
use std::collections::{BTreeSet, HashMap};
use std::io::Read;
use std::path::Path;
#[cfg(not(target_arch = "wasm32"))]
use std::path::PathBuf;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::{Mutex, OnceLock};

/// Parsed TrueType (`.ttf`) font metrics, Unicode-to-GlyphID map & binary `glyf`/`loca` subsetter
/// for compact ISO PDF `/Type0` `/Identity-H` embedding across Courier, Times, and Helvetica styles.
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

#[cfg(not(target_arch = "wasm32"))]
static STYLE_TTF_CACHE: [OnceLock<Option<TrueTypeFont>>; 12] = [
    OnceLock::new(),
    OnceLock::new(),
    OnceLock::new(),
    OnceLock::new(),
    OnceLock::new(),
    OnceLock::new(),
    OnceLock::new(),
    OnceLock::new(),
    OnceLock::new(),
    OnceLock::new(),
    OnceLock::new(),
    OnceLock::new(),
];

pub fn style_slot_index(family: FontFamily, bold: bool, italic: bool) -> usize {
    let base = match family {
        FontFamily::Courier => 0,
        FontFamily::Times => 4,
        FontFamily::Helvetica => 8,
    };
    let offset = match (bold, italic) {
        (false, false) => 0,
        (true, false) => 1,
        (false, true) => 2,
        (true, true) => 3,
    };
    base + offset
}

impl TrueTypeFont {
    pub fn load_system_unicode_monospace() -> Option<&'static TrueTypeFont> {
        Self::load_for_style(FontFamily::Courier, false, false)
    }

    pub fn load_for_style(
        family: FontFamily,
        bold: bool,
        italic: bool,
    ) -> Option<&'static TrueTypeFont> {
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (family, bold, italic);
            return None;
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let slot = style_slot_index(family, bold, italic);
            STYLE_TTF_CACHE[slot]
                .get_or_init(|| load_ttf_candidates_for_slot(family, bold, italic))
                .as_ref()
        }
    }

    /// Resolve a TrueType font for `(family, bold, italic)`, preferring user-supplied
    /// `<scripts-dir>/.workspace/fonts/*.ttf` or `<scripts-dir>/fonts/*.ttf` before OS fallbacks.
    pub fn load_for_style_in_workspace(
        scripts_dir: Option<&Path>,
        family: FontFamily,
        bold: bool,
        italic: bool,
    ) -> Option<Cow<'static, TrueTypeFont>> {
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (scripts_dir, family, bold, italic);
            return None;
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            if let Some(dir) = scripts_dir
                && let Some(custom) = load_workspace_custom_ttf(dir, family, bold, italic)
            {
                return Some(Cow::Owned(custom));
            }
            Self::load_for_style(family, bold, italic).map(Cow::Borrowed)
        }
    }

    pub fn parse_named(raw_ttf: Vec<u8>, ps_name: &str) -> Result<Self> {
        let mut parsed = Self::parse(raw_ttf)?;
        parsed.postscript_name = ps_name.to_string();
        Ok(parsed)
    }

    pub fn parse(raw_ttf: Vec<u8>) -> Result<Self> {
        if raw_ttf.len() < 12 {
            return Err(anyhow!("TTF too small"));
        }
        let tables = parse_sfnt_directory(&raw_ttf)?;

        let (head_off, head_len) = *tables
            .get(b"head")
            .ok_or_else(|| anyhow!("Missing head table"))?;
        if head_len < 54 {
            return Err(anyhow!("Truncated head table"));
        }
        let units_per_em = be_u16(&raw_ttf, head_off + 18).max(1);

        let (hhea_off, hhea_len) = *tables
            .get(b"hhea")
            .ok_or_else(|| anyhow!("Missing hhea table"))?;
        if hhea_len < 36 {
            return Err(anyhow!("Truncated hhea table"));
        }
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
            postscript_name: "CourierPrime-Subset".to_string(),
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

    pub fn char_width_thousandths(&self, ch: char) -> u16 {
        self.glyph_width_thousandths(self.glyph_id(ch))
    }

    /// Build a binary-subsetted TrueType SFNT containing ONLY `.notdef` (`0`), `used_gids`,
    /// and transitively referenced composite glyph components (`glyf`/`loca` subsetting),
    /// shrinking embedded PDF `/FontFile2` streams by ~95% while preserving GID identity.
    pub fn subset(&self, used_gids: &BTreeSet<u16>) -> Vec<u8> {
        self.try_subset(used_gids)
            .unwrap_or_else(|_| self.raw_ttf.clone())
    }

    fn try_subset(&self, used_gids: &BTreeSet<u16>) -> Result<Vec<u8>> {
        let tables = parse_sfnt_directory(&self.raw_ttf)?;
        let &(head_off, head_len) = tables.get(b"head").ok_or_else(|| anyhow!("Missing head"))?;
        let &(hhea_off, hhea_len) = tables.get(b"hhea").ok_or_else(|| anyhow!("Missing hhea"))?;
        let &(maxp_off, maxp_len) = tables.get(b"maxp").ok_or_else(|| anyhow!("Missing maxp"))?;
        let &(hmtx_off, hmtx_len) = tables.get(b"hmtx").ok_or_else(|| anyhow!("Missing hmtx"))?;
        let &(loca_off, loca_len) = tables.get(b"loca").ok_or_else(|| anyhow!("Missing loca"))?;
        let &(glyf_off, glyf_len) = tables.get(b"glyf").ok_or_else(|| anyhow!("Missing glyf"))?;

        if head_len < 54 || hhea_len < 36 || maxp_len < 6 {
            return Err(anyhow!("Truncated core SFNT tables"));
        }

        let num_glyphs = be_u16(&self.raw_ttf, maxp_off + 4) as usize;
        if num_glyphs == 0 {
            return Err(anyhow!("Zero glyphs"));
        }
        let loc_format = be_i16(&self.raw_ttf, head_off + 50);
        let loca_bytes = &self.raw_ttf[loca_off..loca_off + loca_len];
        let glyf_bytes = &self.raw_ttf[glyf_off..glyf_off + glyf_len];

        let mut orig_offsets = Vec::with_capacity(num_glyphs + 1);
        if loc_format == 0 {
            if loca_bytes.len() < (num_glyphs + 1) * 2 {
                return Err(anyhow!("Short loca truncated"));
            }
            for i in 0..=num_glyphs {
                orig_offsets.push((be_u16(loca_bytes, i * 2) as usize) * 2);
            }
        } else {
            if loca_bytes.len() < (num_glyphs + 1) * 4 {
                return Err(anyhow!("Long loca truncated"));
            }
            for i in 0..=num_glyphs {
                orig_offsets.push(be_u32(loca_bytes, i * 4) as usize);
            }
        }

        // Resolve transitive closure of composite glyph components (`numberOfContours < 0`)
        let mut kept: BTreeSet<u16> = BTreeSet::new();
        let mut queue: Vec<u16> = Vec::new();
        kept.insert(0);
        queue.push(0);
        for &g in used_gids {
            if (g as usize) < num_glyphs && kept.insert(g) {
                queue.push(g);
            }
        }

        while let Some(gid) = queue.pop() {
            let idx = gid as usize;
            let start = orig_offsets[idx];
            let end = orig_offsets[idx + 1];
            if end <= start || end > glyf_bytes.len() {
                continue;
            }
            let gslice = &glyf_bytes[start..end];
            if gslice.len() >= 10 && be_i16(gslice, 0) < 0 {
                let mut pos = 10usize;
                while pos + 4 <= gslice.len() {
                    let flags = be_u16(gslice, pos);
                    let comp_gid = be_u16(gslice, pos + 2);
                    if (comp_gid as usize) < num_glyphs && kept.insert(comp_gid) {
                        queue.push(comp_gid);
                    }
                    pos += 4;
                    pos += if (flags & 0x0001) != 0 { 4 } else { 2 };
                    if (flags & 0x0008) != 0 {
                        pos += 2;
                    } else if (flags & 0x0040) != 0 {
                        pos += 4;
                    } else if (flags & 0x0080) != 0 {
                        pos += 8;
                    }
                    if (flags & 0x0020) == 0 {
                        break;
                    }
                }
            }
        }

        let max_kept = kept.iter().next_back().copied().unwrap_or(0) as usize;
        let new_num_glyphs = (max_kept + 1).min(num_glyphs);

        // Rebuild `glyf` & 32-bit `loca` up to `new_num_glyphs`
        let mut new_glyf: Vec<u8> = Vec::new();
        let mut new_loca: Vec<u8> = Vec::with_capacity((new_num_glyphs + 1) * 4);
        for gid in 0..new_num_glyphs {
            new_loca.extend_from_slice(&(new_glyf.len() as u32).to_be_bytes());
            if kept.contains(&(gid as u16)) {
                let s = orig_offsets[gid];
                let e = orig_offsets[gid + 1];
                if e > s && e <= glyf_bytes.len() {
                    new_glyf.extend_from_slice(&glyf_bytes[s..e]);
                    while !new_glyf.len().is_multiple_of(4) {
                        new_glyf.push(0);
                    }
                }
            }
        }
        new_loca.extend_from_slice(&(new_glyf.len() as u32).to_be_bytes());
        if new_glyf.is_empty() {
            new_glyf.extend_from_slice(&[0u8; 4]);
        }

        // Update `head` (`indexToLocFormat = 1`, zero `checkSumAdjustment` for calculation)
        let mut new_head = self.raw_ttf[head_off..head_off + head_len].to_vec();
        new_head[8..12].copy_from_slice(&[0, 0, 0, 0]);
        new_head[50..52].copy_from_slice(&1i16.to_be_bytes());

        // Update `maxp` (`numGlyphs = new_num_glyphs`)
        let mut new_maxp = self.raw_ttf[maxp_off..maxp_off + maxp_len].to_vec();
        new_maxp[4..6].copy_from_slice(&(new_num_glyphs as u16).to_be_bytes());

        // Update `hhea` & truncate `hmtx` cleanly
        let orig_hmetrics = be_u16(&self.raw_ttf, hhea_off + 34) as usize;
        let new_hmetrics = orig_hmetrics.min(new_num_glyphs).max(1);
        let mut new_hhea = self.raw_ttf[hhea_off..hhea_off + hhea_len].to_vec();
        new_hhea[34..36].copy_from_slice(&(new_hmetrics as u16).to_be_bytes());

        let hmtx_bytes = &self.raw_ttf[hmtx_off..hmtx_off + hmtx_len];
        let mut new_hmtx = Vec::with_capacity(new_num_glyphs * 4);
        let full_bytes = (new_hmetrics * 4).min(hmtx_bytes.len());
        new_hmtx.extend_from_slice(&hmtx_bytes[..full_bytes]);
        if new_num_glyphs > new_hmetrics {
            let lsb_start = orig_hmetrics * 4;
            for extra_idx in 0..(new_num_glyphs - new_hmetrics) {
                let lsb_off = lsb_start + extra_idx * 2;
                if lsb_off + 2 <= hmtx_bytes.len() {
                    new_hmtx.extend_from_slice(&hmtx_bytes[lsb_off..lsb_off + 2]);
                } else {
                    new_hmtx.extend_from_slice(&[0, 0]);
                }
            }
        }

        // Compact 32-byte `post` v3.0 table (strips ~60 KB of PostScript glyph names)
        let mut new_post = vec![0u8; 32];
        if let Some(&(poff, plen)) = tables.get(b"post") {
            let copy_len = plen.min(32);
            new_post[..copy_len].copy_from_slice(&self.raw_ttf[poff..poff + copy_len]);
        }
        new_post[0..4].copy_from_slice(&0x0003_0000u32.to_be_bytes());

        let mut out_tables: Vec<([u8; 4], Vec<u8>)> = vec![
            (*b"glyf", new_glyf),
            (*b"head", new_head),
            (*b"hhea", new_hhea),
            (*b"hmtx", new_hmtx),
            (*b"loca", new_loca),
            (*b"maxp", new_maxp),
            (*b"post", new_post),
        ];

        // Preserve hinting tables when present (tiny & improves rasterization)
        for opt_tag in [b"cvt ", b"fpgm", b"prep"] {
            if let Some(&(toff, tlen)) = tables.get(opt_tag) {
                out_tables.push((*opt_tag, self.raw_ttf[toff..toff + tlen].to_vec()));
            }
        }
        out_tables.sort_by_key(|a| a.0);

        let n_tabs = out_tables.len();
        let entry_sel = (usize::BITS - 1 - n_tabs.leading_zeros()) as u16;
        let search_range = (1u16 << entry_sel) * 16;
        let range_shift = (n_tabs as u16) * 16 - search_range;

        let mut sfnt = Vec::with_capacity(16384);
        sfnt.extend_from_slice(&0x0001_0000u32.to_be_bytes());
        sfnt.extend_from_slice(&(n_tabs as u16).to_be_bytes());
        sfnt.extend_from_slice(&search_range.to_be_bytes());
        sfnt.extend_from_slice(&entry_sel.to_be_bytes());
        sfnt.extend_from_slice(&range_shift.to_be_bytes());

        let dir_start = 12usize;
        let mut cur_offset = dir_start + n_tabs * 16;
        let mut head_out_offset = None;

        // Reserve directory entries
        sfnt.resize(cur_offset, 0);

        for (i, (tag, data)) in out_tables.iter().enumerate() {
            if tag == b"head" {
                head_out_offset = Some(cur_offset);
            }
            let csum = sfnt_checksum(data);
            let rec_off = dir_start + i * 16;
            sfnt[rec_off..rec_off + 4].copy_from_slice(tag);
            sfnt[rec_off + 4..rec_off + 8].copy_from_slice(&csum.to_be_bytes());
            sfnt[rec_off + 8..rec_off + 12].copy_from_slice(&(cur_offset as u32).to_be_bytes());
            sfnt[rec_off + 12..rec_off + 16].copy_from_slice(&(data.len() as u32).to_be_bytes());

            sfnt.extend_from_slice(data);
            while !sfnt.len().is_multiple_of(4) {
                sfnt.push(0);
            }
            cur_offset = sfnt.len();
        }

        if let Some(hoff) = head_out_offset {
            let total_sum = sfnt_checksum(&sfnt);
            let adj = 0xB1B0_AFBAu32.wrapping_sub(total_sum);
            sfnt[hoff + 8..hoff + 12].copy_from_slice(&adj.to_be_bytes());
        }

        Ok(sfnt)
    }
}

#[cfg(not(target_arch = "wasm32"))]
type WorkspaceFontCacheKey = (PathBuf, u64, usize);

#[cfg(not(target_arch = "wasm32"))]
fn workspace_ttf_cache() -> &'static Mutex<HashMap<WorkspaceFontCacheKey, TrueTypeFont>> {
    static CACHE: OnceLock<Mutex<HashMap<WorkspaceFontCacheKey, TrueTypeFont>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

#[cfg(not(target_arch = "wasm32"))]
fn load_workspace_custom_ttf(
    scripts_dir: &Path,
    family: FontFamily,
    bold: bool,
    italic: bool,
) -> Option<TrueTypeFont> {
    let slot = style_slot_index(family, bold, italic);
    let candidate_dirs = [
        scripts_dir.join(".workspace").join("fonts"),
        scripts_dir.join("fonts"),
    ];

    let mut best: Option<(i32, PathBuf, u64)> = None;
    for font_dir in &candidate_dirs {
        let Ok(rd) = std::fs::read_dir(font_dir) else {
            continue;
        };
        for entry in rd.flatten() {
            let path = entry.path();
            let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
                continue;
            };
            if !ext.eq_ignore_ascii_case("ttf") {
                continue;
            }
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            if !meta.is_file() || meta.len() < 64 {
                continue;
            }
            let stem_lower = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            let score = score_custom_ttf_name(&stem_lower, family, bold, italic);
            if best.as_ref().is_none_or(|(best_score, best_path, _)| {
                score > *best_score || (score == *best_score && path < *best_path)
            }) {
                best = Some((score, path, meta.len()));
            }
        }
    }

    let (_, chosen_path, file_len) = best?;
    let cache_key = (chosen_path.clone(), file_len, slot);
    if let Ok(guard) = workspace_ttf_cache().lock()
        && let Some(cached) = guard.get(&cache_key)
    {
        return Some(cached.clone());
    }

    let bytes = std::fs::read(&chosen_path).ok()?;
    let raw_stem = chosen_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("WorkspaceFont");
    let clean_ps: String = raw_stem
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .collect();
    let ps_name = if clean_ps.is_empty() {
        "WorkspaceFont-Subset".to_string()
    } else {
        format!("{}-Subset", clean_ps)
    };
    let parsed = TrueTypeFont::parse_named(bytes, &ps_name).ok()?;
    if let Ok(mut guard) = workspace_ttf_cache().lock() {
        if guard.len() >= 32 {
            guard.clear();
        }
        guard.insert(cache_key, parsed.clone());
    }
    Some(parsed)
}

#[cfg(not(target_arch = "wasm32"))]
fn score_custom_ttf_name(stem_lower: &str, family: FontFamily, bold: bool, italic: bool) -> i32 {
    let is_mono = stem_lower.contains("courier")
        || stem_lower.contains("mono")
        || stem_lower.contains("prime")
        || stem_lower.contains("code");
    let is_serif = !is_mono
        && (stem_lower.contains("times")
            || stem_lower.contains("serif")
            || stem_lower.contains("garamond")
            || stem_lower.contains("georgia"));
    let is_sans = !is_mono
        && (stem_lower.contains("helvetica")
            || stem_lower.contains("arial")
            || stem_lower.contains("sans")
            || stem_lower.contains("inter"));

    let mut score = match family {
        FontFamily::Courier if is_mono => 12,
        FontFamily::Courier if is_serif || is_sans => -4,
        FontFamily::Times if is_serif => 12,
        FontFamily::Times if is_mono || is_sans => -4,
        FontFamily::Helvetica if is_sans => 12,
        FontFamily::Helvetica if is_mono || is_serif => -4,
        _ => 3,
    };

    let has_bold = stem_lower.contains("bold");
    let has_italic = stem_lower.contains("italic") || stem_lower.contains("oblique");
    if bold == has_bold {
        score += 4;
    }
    if italic == has_italic {
        score += 4;
    }
    score
}

#[cfg(not(target_arch = "wasm32"))]
fn load_ttf_candidates_for_slot(
    family: FontFamily,
    bold: bool,
    italic: bool,
) -> Option<TrueTypeFont> {
    let (ps_name, paths): (&str, &[&str]) = match (family, bold, italic) {
        (FontFamily::Courier, false, false) => (
            "CourierPrime-Subset",
            &[
                "fonts/CourierPrime-Regular.ttf",
                "/usr/share/fonts/truetype/courier-prime/CourierPrime-Regular.ttf",
                "/System/Library/Fonts/Supplemental/Courier New.ttf",
                "/usr/share/fonts/liberation/LiberationMono-Regular.ttf",
                "/usr/share/fonts/truetype/liberation/LiberationMono-Regular.ttf",
                "/usr/share/fonts/dejavu/DejaVuSansMono.ttf",
                "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
            ],
        ),
        (FontFamily::Courier, true, false) => (
            "CourierPrime-Bold-Subset",
            &[
                "fonts/CourierPrime-Bold.ttf",
                "/usr/share/fonts/truetype/courier-prime/CourierPrime-Bold.ttf",
                "/System/Library/Fonts/Supplemental/Courier New Bold.ttf",
                "/usr/share/fonts/liberation/LiberationMono-Bold.ttf",
                "/usr/share/fonts/truetype/liberation/LiberationMono-Bold.ttf",
                "/usr/share/fonts/dejavu/DejaVuSansMono-Bold.ttf",
                "/usr/share/fonts/truetype/dejavu/DejaVuSansMono-Bold.ttf",
            ],
        ),
        (FontFamily::Courier, false, true) => (
            "CourierPrime-Italic-Subset",
            &[
                "fonts/CourierPrime-Italic.ttf",
                "/usr/share/fonts/truetype/courier-prime/CourierPrime-Italic.ttf",
                "/System/Library/Fonts/Supplemental/Courier New Italic.ttf",
                "/usr/share/fonts/liberation/LiberationMono-Italic.ttf",
                "/usr/share/fonts/truetype/liberation/LiberationMono-Italic.ttf",
            ],
        ),
        (FontFamily::Courier, true, true) => (
            "CourierPrime-BoldItalic-Subset",
            &[
                "fonts/CourierPrime-BoldItalic.ttf",
                "/usr/share/fonts/truetype/courier-prime/CourierPrime-BoldItalic.ttf",
                "/System/Library/Fonts/Supplemental/Courier New Bold Italic.ttf",
                "/usr/share/fonts/liberation/LiberationMono-BoldItalic.ttf",
                "/usr/share/fonts/truetype/liberation/LiberationMono-BoldItalic.ttf",
            ],
        ),
        (FontFamily::Times, false, false) => (
            "TimesNR-Subset",
            &[
                "fonts/LiberationSerif-Regular.ttf",
                "/System/Library/Fonts/Supplemental/Times New Roman.ttf",
                "/usr/share/fonts/liberation/LiberationSerif-Regular.ttf",
                "/usr/share/fonts/truetype/liberation/LiberationSerif-Regular.ttf",
                "/usr/share/fonts/dejavu/DejaVuSerif.ttf",
            ],
        ),
        (FontFamily::Times, true, false) => (
            "TimesNR-Bold-Subset",
            &[
                "fonts/LiberationSerif-Bold.ttf",
                "/System/Library/Fonts/Supplemental/Times New Roman Bold.ttf",
                "/usr/share/fonts/liberation/LiberationSerif-Bold.ttf",
                "/usr/share/fonts/truetype/liberation/LiberationSerif-Bold.ttf",
            ],
        ),
        (FontFamily::Times, false, true) => (
            "TimesNR-Italic-Subset",
            &[
                "fonts/LiberationSerif-Italic.ttf",
                "/System/Library/Fonts/Supplemental/Times New Roman Italic.ttf",
                "/usr/share/fonts/liberation/LiberationSerif-Italic.ttf",
                "/usr/share/fonts/truetype/liberation/LiberationSerif-Italic.ttf",
            ],
        ),
        (FontFamily::Times, true, true) => (
            "TimesNR-BoldItalic-Subset",
            &[
                "fonts/LiberationSerif-BoldItalic.ttf",
                "/System/Library/Fonts/Supplemental/Times New Roman Bold Italic.ttf",
                "/usr/share/fonts/liberation/LiberationSerif-BoldItalic.ttf",
                "/usr/share/fonts/truetype/liberation/LiberationSerif-BoldItalic.ttf",
            ],
        ),
        (FontFamily::Helvetica, false, false) => (
            "Arial-Subset",
            &[
                "fonts/LiberationSans-Regular.ttf",
                "/System/Library/Fonts/Supplemental/Arial.ttf",
                "/usr/share/fonts/liberation/LiberationSans-Regular.ttf",
                "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
                "/usr/share/fonts/dejavu/DejaVuSans.ttf",
            ],
        ),
        (FontFamily::Helvetica, true, false) => (
            "Arial-Bold-Subset",
            &[
                "fonts/LiberationSans-Bold.ttf",
                "/System/Library/Fonts/Supplemental/Arial Bold.ttf",
                "/usr/share/fonts/liberation/LiberationSans-Bold.ttf",
                "/usr/share/fonts/truetype/liberation/LiberationSans-Bold.ttf",
            ],
        ),
        (FontFamily::Helvetica, false, true) => (
            "Arial-Italic-Subset",
            &[
                "fonts/LiberationSans-Italic.ttf",
                "/System/Library/Fonts/Supplemental/Arial Italic.ttf",
                "/usr/share/fonts/liberation/LiberationSans-Italic.ttf",
                "/usr/share/fonts/truetype/liberation/LiberationSans-Italic.ttf",
            ],
        ),
        (FontFamily::Helvetica, true, true) => (
            "Arial-BoldItalic-Subset",
            &[
                "fonts/LiberationSans-BoldItalic.ttf",
                "/System/Library/Fonts/Supplemental/Arial Bold Italic.ttf",
                "/usr/share/fonts/liberation/LiberationSans-BoldItalic.ttf",
                "/usr/share/fonts/truetype/liberation/LiberationSans-BoldItalic.ttf",
            ],
        ),
    };

    if let Ok(custom) = std::env::var("MD2SCRIPT_TTF_PATH")
        && let Ok(bytes) = std::fs::read(&custom)
        && let Ok(parsed) = TrueTypeFont::parse_named(bytes, ps_name)
    {
        return Some(parsed);
    }

    for p in paths {
        if let Ok(bytes) = std::fs::read(p)
            && let Ok(parsed) = TrueTypeFont::parse_named(bytes, ps_name)
        {
            return Some(parsed);
        }
    }

    // Fallback to regular Courier Unicode font if a specific bold/italic/serif variant is absent
    for fallback in [
        "/System/Library/Fonts/Supplemental/Courier New.ttf",
        "/System/Library/Fonts/Supplemental/Arial Unicode.ttf",
        "/usr/share/fonts/liberation/LiberationMono-Regular.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
    ] {
        if let Ok(bytes) = std::fs::read(fallback)
            && let Ok(parsed) = TrueTypeFont::parse_named(bytes, ps_name)
        {
            return Some(parsed);
        }
    }
    None
}

fn parse_sfnt_directory(raw_ttf: &[u8]) -> Result<HashMap<[u8; 4], (usize, usize)>> {
    let num_tables = be_u16(raw_ttf, 4) as usize;
    if raw_ttf.len() < 12 + num_tables * 16 {
        return Err(anyhow!("Invalid TTF table directory"));
    }
    let mut tables = HashMap::with_capacity(num_tables);
    for i in 0..num_tables {
        let off = 12 + i * 16;
        let mut tag = [0u8; 4];
        tag.copy_from_slice(&raw_ttf[off..off + 4]);
        let t_off = be_u32(raw_ttf, off + 8) as usize;
        let t_len = be_u32(raw_ttf, off + 12) as usize;
        if t_off + t_len <= raw_ttf.len() {
            tables.insert(tag, (t_off, t_len));
        }
    }
    Ok(tables)
}

fn sfnt_checksum(data: &[u8]) -> u32 {
    let mut sum = 0u32;
    let (chunks, rem) = data.as_chunks::<4>();
    for &c in chunks {
        sum = sum.wrapping_add(u32::from_be_bytes(c));
    }
    if !rem.is_empty() {
        let mut tail = [0u8; 4];
        tail[..rem.len()].copy_from_slice(rem);
        sum = sum.wrapping_add(u32::from_be_bytes(tail));
    }
    sum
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
        if start_char > 0x10_FFFF {
            continue;
        }
        let end_char = be_u32(sub, off + 4)
            .min(start_char.saturating_add(0xFFFF))
            .min(0x10_FFFF);
        let start_gid = be_u32(sub, off + 8);
        for cp in start_char..=end_char {
            let gid = start_gid.wrapping_add(cp - start_char) as u16;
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
    pub color_space: &'static str,
    pub filter: &'static str,
    pub data: Vec<u8>,
    pub smask_alpha: Option<Vec<u8>>,
}

pub fn decode_image_for_pdf(bytes: &[u8]) -> Result<PdfEmbeddedImage> {
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return decode_jpeg_header(bytes);
    }
    if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        return decode_png_to_rgb(bytes);
    }
    Err(anyhow!("Unsupported image format (expected PNG or JPEG)"))
}

/// Resolve and decode a workspace image strictly contained inside `scripts_dir`
/// (either `/api/assets/<filename>` under `.workspace/assets/` or a relative/canonical path inside `scripts_dir`).
pub fn load_workspace_image(
    scripts_dir: Option<&Path>,
    url_or_path: &str,
) -> Option<PdfEmbeddedImage> {
    #[cfg(target_arch = "wasm32")]
    {
        let _ = (scripts_dir, url_or_path);
        return None;
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let clean = url_or_path.trim();
        if clean.is_empty() {
            return None;
        }
        let root = scripts_dir?;
        let canonical_root = std::fs::canonicalize(root).ok()?;

        let candidate = if let Some(asset_raw) = clean.strip_prefix("/api/assets/") {
            let safe_name = Path::new(asset_raw).file_name()?.to_str()?;
            if safe_name != asset_raw || safe_name.starts_with('.') {
                return None;
            }
            canonical_root
                .join(".workspace")
                .join("assets")
                .join(safe_name)
        } else {
            let rel_or_abs = Path::new(clean);
            if rel_or_abs.is_absolute() {
                rel_or_abs.to_path_buf()
            } else {
                canonical_root.join(rel_or_abs)
            }
        };

        let canonical_target = std::fs::canonicalize(candidate).ok()?;
        if !canonical_target.starts_with(&canonical_root) {
            return None;
        }
        let bytes = std::fs::read(canonical_target).ok()?;
        decode_image_for_pdf(&bytes).ok()
    }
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
        if matches!(marker, 0xC0..=0xC2) {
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
                for &rgb in chunk.as_chunks::<3>().0 {
                    palette.push(rgb);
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
        0 => 1,
        2 => 3,
        3 => 1,
        4 => 2,
        6 => 4,
        _ => return Err(anyhow!("Unsupported PNG color type")),
    };

    // The size comes from the file itself, so bound it before allocating anything from it.
    // Decoding holds up to 8 bytes per pixel (RGBA input, RGB and alpha output): 320 MB at most.
    const MAX_PIXELS: u64 = 40_000_000;
    if u64::from(width) * u64::from(height) > MAX_PIXELS {
        return Err(anyhow!("PNG image is too large"));
    }
    let raw_bytes = (u64::from(width) * bpp as u64 + 1) * u64::from(height);
    let stride = width as usize * bpp;
    let expected = raw_bytes as usize;

    let mut raw = Vec::new();
    ZlibDecoder::new(&idat_compressed[..])
        .take(raw_bytes)
        .read_to_end(&mut raw)?;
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
                for &px in cur_row.as_chunks::<2>().0 {
                    rgb_out.extend_from_slice(&[px[0], px[0], px[0]]);
                    if let Some(ref mut al) = alpha_out {
                        al.push(px[1]);
                    }
                }
            }
            6 => {
                for &px in cur_row.as_chunks::<4>().0 {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn png_with_a_huge_declared_size_is_rejected_before_decoding() {
        let mut png = b"\x89PNG\r\n\x1a\n\x00\x00\x00\x0dIHDR".to_vec();
        png.extend_from_slice(&10_000u32.to_be_bytes());
        png.extend_from_slice(&10_000u32.to_be_bytes());
        png.extend_from_slice(&[8, 0, 0, 0, 0]); // 8-bit grayscale
        png.extend_from_slice(&[0; 4]); // checksum, not verified
        let err = decode_png_to_rgb(&png).err().unwrap().to_string();
        assert!(err.contains("too large"), "{err}");
    }
}
