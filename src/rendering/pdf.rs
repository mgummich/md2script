#[cfg(not(target_arch = "wasm32"))]
use crate::fountain::Document;
#[cfg(not(target_arch = "wasm32"))]
use crate::layout::layout_script_with_changed_set;
use crate::layout::{
    BookmarkEntry, CHAR_WIDTH_PT, FONT_SIZE_PT, FontFamily, LaidOutPage, LaidOutScript,
    LayoutOptions, PositionedRun, span_width_pt, spans_width_pt,
};
use crate::ttf_img::{TrueTypeFont, load_workspace_image, style_slot_index};
#[cfg(not(target_arch = "wasm32"))]
use anyhow::Result;
use flate2::Compression;
use flate2::write::ZlibEncoder;
use std::borrow::Cow;
#[cfg(not(target_arch = "wasm32"))]
use std::collections::HashSet;
use std::collections::{BTreeMap, BTreeSet, HashMap};
#[cfg(not(target_arch = "wasm32"))]
use std::io::Cursor;
use std::io::Write;
use std::path::Path;
#[cfg(not(target_arch = "wasm32"))]
use zip::ZipWriter;
#[cfg(not(target_arch = "wasm32"))]
use zip::write::SimpleFileOptions;

pub fn render_pdf(script: &LaidOutScript) -> Vec<u8> {
    render_pdf_with_assets(script, Some(Path::new("scripts")))
}

/// Render a `LaidOutScript` into a self-contained ISO PDF 1.4 vector byte buffer
/// with TrueType `/Type0` Identity-H Unicode support, embedded PNG/JPEG `/XObject` images,
/// `Tw` book justification, colored revision paper, actor sides highlights, and watermarks.
pub fn render_pdf_with_assets(script: &LaidOutScript, scripts_dir: Option<&Path>) -> Vec<u8> {
    let mut builder = PdfBuilder::new();

    let catalog_id = builder.alloc_id();
    let pages_root_id = builder.alloc_id();

    // Courier (/F1..F4), Times-Roman (/F5..F8), Helvetica (/F9..F12)
    let font_bases = [
        "Courier",
        "Courier-Bold",
        "Courier-Oblique",
        "Courier-BoldOblique",
        "Times-Roman",
        "Times-Bold",
        "Times-Italic",
        "Times-BoldItalic",
        "Helvetica",
        "Helvetica-Bold",
        "Helvetica-Oblique",
        "Helvetica-BoldOblique",
    ];
    let font_ids: Vec<usize> = font_bases
        .iter()
        .map(|base| {
            builder.add_object(
                format!(
                    "<< /Type /Font /Subtype /Type1 /BaseFont /{} /Encoding /WinAnsiEncoding >>",
                    base
                )
                .into_bytes(),
            )
        })
        .collect();

    // Collect per-(FontFamily, bold, italic) TrueType `/Type0` Identity-H Unicode glyphs and embed subsetted SFNT streams!
    let mut unicode_by_slot: BTreeMap<usize, (Cow<'static, TrueTypeFont>, BTreeMap<u16, char>)> =
        BTreeMap::new();
    if script_has_non_winansi(script) {
        for pg in &script.pages {
            for r in &pg.runs {
                for sp in &r.spans {
                    if !is_all_winansi(&sp.text) {
                        let slot = style_slot_index(pg.font_family, sp.bold, sp.italic);
                        if !unicode_by_slot.contains_key(&slot)
                            && let Some(ttf) = TrueTypeFont::load_for_style_in_workspace(
                                scripts_dir,
                                pg.font_family,
                                sp.bold,
                                sp.italic,
                            )
                        {
                            unicode_by_slot.insert(slot, (ttf, BTreeMap::new()));
                        }
                        if let Some((ttf, used_map)) = unicode_by_slot.get_mut(&slot) {
                            for ch in sp.text.chars() {
                                if !is_winansi_char(ch) {
                                    used_map.insert(ttf.glyph_id(ch), ch);
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    let mut font_res_map: String = font_ids
        .iter()
        .enumerate()
        .map(|(idx, obj_id)| format!("/F{} {} 0 R", idx + 1, obj_id))
        .collect::<Vec<_>>()
        .join(" ");

    let mut embedded_unicode_slots: HashMap<usize, &TrueTypeFont> = HashMap::new();
    for (slot, (ttf, used_map)) in &unicode_by_slot {
        if !used_map.is_empty() {
            let uf_id = embed_truetype_type0_font(&mut builder, ttf.as_ref(), used_map);
            font_res_map.push_str(&format!(" /FTU{} {} 0 R", slot, uf_id));
            embedded_unicode_slots.insert(*slot, ttf.as_ref());
        }
    }

    // Deduplicate and embed any PNG/JPEG images referenced on pages
    let mut image_obj_cache: HashMap<String, (usize, u32, u32)> = HashMap::new();
    for pg in &script.pages {
        for img in &pg.images {
            if image_obj_cache.contains_key(&img.src) {
                continue;
            }
            if let Some(decoded) = load_workspace_image(scripts_dir, &img.src) {
                let smask_entry = if let Some(alpha_z) = decoded.smask_alpha {
                    let mut sm = Vec::with_capacity(alpha_z.len() + 140);
                    write!(
                        &mut sm,
                        "<< /Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace /DeviceGray /BitsPerComponent 8 /Filter /FlateDecode /Length {} >>\nstream\n",
                        decoded.width,
                        decoded.height,
                        alpha_z.len()
                    )
                    .unwrap();
                    sm.extend_from_slice(&alpha_z);
                    sm.extend_from_slice(b"\nendstream");
                    let sm_id = builder.add_object(sm);
                    format!(" /SMask {} 0 R", sm_id)
                } else {
                    String::new()
                };

                let mut xobj = Vec::with_capacity(decoded.data.len() + 180);
                write!(
                    &mut xobj,
                    "<< /Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace {} /BitsPerComponent 8 /Filter {}{} /Length {} >>\nstream\n",
                    decoded.width,
                    decoded.height,
                    decoded.color_space,
                    decoded.filter,
                    smask_entry,
                    decoded.data.len()
                )
                .unwrap();
                xobj.extend_from_slice(&decoded.data);
                xobj.extend_from_slice(b"\nendstream");
                let img_id = builder.add_object(xobj);
                image_obj_cache.insert(img.src.clone(), (img_id, decoded.width, decoded.height));
            }
        }
    }

    let watermark = script
        .options
        .watermark
        .as_deref()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty());

    let mut page_obj_ids = Vec::with_capacity(script.pages.len());

    for page in &script.pages {
        let mut page_xobjs = Vec::new();
        for (i_idx, img) in page.images.iter().enumerate() {
            if let Some(&(obj_id, iw, ih)) = image_obj_cache.get(&img.src) {
                page_xobjs.push((format!("Im{}", i_idx + 1), obj_id, iw, ih, img));
            }
        }

        let content_bytes =
            build_page_content_stream(page, watermark, &embedded_unicode_slots, &page_xobjs);
        let compressed = zlib_compress(&content_bytes);

        let mut stream_obj = Vec::with_capacity(compressed.len() + 80);
        write!(
            &mut stream_obj,
            "<< /Length {} /Filter /FlateDecode >>\nstream\n",
            compressed.len()
        )
        .unwrap();
        stream_obj.extend_from_slice(&compressed);
        stream_obj.extend_from_slice(b"\nendstream");
        let content_id = builder.add_object(stream_obj);

        let xobj_res = if page_xobjs.is_empty() {
            String::new()
        } else {
            let entries: String = page_xobjs
                .iter()
                .map(|(tag, oid, _, _, _)| format!("/{} {} 0 R", tag, oid))
                .collect::<Vec<_>>()
                .join(" ");
            format!(" /XObject << {} >>", entries)
        };

        let page_dict = format!(
            "<< /Type /Page /Parent {} 0 R /MediaBox [0 0 {:.2} {:.2}] /Resources << /Font << {} >>{} >> /Contents {} 0 R >>",
            pages_root_id, page.width_pt, page.height_pt, font_res_map, xobj_res, content_id
        );
        let page_id = builder.add_object(page_dict.into_bytes());
        page_obj_ids.push(page_id);
    }

    let kids: String = page_obj_ids
        .iter()
        .map(|id| format!("{} 0 R", id))
        .collect::<Vec<_>>()
        .join(" ");
    let pages_dict = format!(
        "<< /Type /Pages /Kids [{}] /Count {} >>",
        kids,
        page_obj_ids.len()
    );
    builder.set_object(pages_root_id, pages_dict.into_bytes());

    let outlines_id = build_outlines(
        &mut builder,
        &script.bookmarks,
        &page_obj_ids,
        &script.pages,
    );

    let catalog_dict = if let Some(oid) = outlines_id {
        format!(
            "<< /Type /Catalog /Pages {} 0 R /Outlines {} 0 R >>",
            pages_root_id, oid
        )
    } else {
        format!("<< /Type /Catalog /Pages {} 0 R >>", pages_root_id)
    };
    builder.set_object(catalog_id, catalog_dict.into_bytes());

    let title_meta =
        extract_plain_meta(script, &["title"]).unwrap_or_else(|| "Screenplay".to_string());
    let author_meta = extract_plain_meta(script, &["author", "authors"]).unwrap_or_default();

    let mut info_dict = Vec::new();
    info_dict.extend_from_slice(b"<< /Title ");
    write_pdf_string(&mut info_dict, &title_meta);
    if !author_meta.is_empty() {
        info_dict.extend_from_slice(b" /Author ");
        write_pdf_string(&mut info_dict, &author_meta);
    }
    info_dict.extend_from_slice(
        b" /Creator (md2script) /Producer (md2script Open-Source Screenplay PDF Engine) >>",
    );
    let info_id = builder.add_object(info_dict);

    builder.finish(catalog_id, info_id)
}

fn embed_truetype_type0_font(
    builder: &mut PdfBuilder,
    ttf: &TrueTypeFont,
    used_glyphs: &BTreeMap<u16, char>,
) -> usize {
    let gids_set: BTreeSet<u16> = used_glyphs.keys().copied().collect();
    let subset_bytes = ttf.subset(&gids_set);
    let compressed_ttf = zlib_compress(&subset_bytes);
    let mut ff2 = Vec::with_capacity(compressed_ttf.len() + 96);
    write!(
        &mut ff2,
        "<< /Length {} /Length1 {} /Filter /FlateDecode >>\nstream\n",
        compressed_ttf.len(),
        subset_bytes.len()
    )
    .unwrap();
    ff2.extend_from_slice(&compressed_ttf);
    ff2.extend_from_slice(b"\nendstream");
    let font_file_id = builder.add_object(ff2);

    let ascent_1000 = ((ttf.ascent as i32 * 1000) / ttf.units_per_em as i32).max(750);
    let descent_1000 = ((ttf.descent as i32 * 1000) / ttf.units_per_em as i32).min(-200);
    let desc_dict = format!(
        "<< /Type /FontDescriptor /FontName /{} /Flags 33 /FontBBox [-150 {} 1000 {}] /ItalicAngle 0 /Ascent {} /Descent {} /CapHeight 700 /StemV 80 /FontFile2 {} 0 R >>",
        ttf.postscript_name, descent_1000, ascent_1000, ascent_1000, descent_1000, font_file_id
    );
    let descriptor_id = builder.add_object(desc_dict.into_bytes());

    // Build /W glyph widths array for used glyphs so spacing is exact
    let w_entries: String = used_glyphs
        .keys()
        .map(|&gid| format!("{} [{}]", gid, ttf.glyph_width_thousandths(gid)))
        .collect::<Vec<_>>()
        .join(" ");

    let cid_dict = format!(
        "<< /Type /Font /Subtype /CIDFontType2 /BaseFont /{} /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /FontDescriptor {} 0 R /DW 600 /W [{}] /CIDToGIDMap /Identity >>",
        ttf.postscript_name, descriptor_id, w_entries
    );
    let cid_font_id = builder.add_object(cid_dict.into_bytes());

    // Build /ToUnicode CMap so copy-paste & PDF Melting extract exact UTF-8 characters back!
    let mut cmap_txt = String::from(
        "/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n/CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def\n/CMapName /Adobe-Identity-UCS def\n/CMapType 2 def\n1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n",
    );
    let pairs: Vec<(u16, char)> = used_glyphs.iter().map(|(&g, &c)| (g, c)).collect();
    for chunk in pairs.chunks(100) {
        cmap_txt.push_str(&format!("{} beginbfchar\n", chunk.len()));
        for &(gid, ch) in chunk {
            let mut u16_buf = [0u16; 2];
            let encoded = ch.encode_utf16(&mut u16_buf);
            let hex_u: String = encoded.iter().map(|u| format!("{:04X}", u)).collect();
            cmap_txt.push_str(&format!("<{:04X}> <{}>\n", gid, hex_u));
        }
        cmap_txt.push_str("endbfchar\n");
    }
    cmap_txt.push_str("endcmap\nCMapName currentdict /CMap defineresource pop\nend\nend\n");

    let comp_cmap = zlib_compress(cmap_txt.as_bytes());
    let mut cmap_obj = Vec::with_capacity(comp_cmap.len() + 80);
    write!(
        &mut cmap_obj,
        "<< /Length {} /Filter /FlateDecode >>\nstream\n",
        comp_cmap.len()
    )
    .unwrap();
    cmap_obj.extend_from_slice(&comp_cmap);
    cmap_obj.extend_from_slice(b"\nendstream");
    let tounicode_id = builder.add_object(cmap_obj);

    let type0_dict = format!(
        "<< /Type /Font /Subtype /Type0 /BaseFont /{} /Encoding /Identity-H /DescendantFonts [{} 0 R] /ToUnicode {} 0 R >>",
        ttf.postscript_name, cid_font_id, tounicode_id
    );
    builder.add_object(type0_dict.into_bytes())
}

#[cfg(not(target_arch = "wasm32"))]
pub fn render_watermarked_batch_zip(
    doc: &Document,
    base_options: &LayoutOptions,
    changed_set: &HashSet<usize>,
    base_slug: &str,
    recipients: &[String],
) -> Result<Vec<u8>> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let zip_opts =
        SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);

    // Paginate & typeset once; watermarks are stamped at PDF stream emission time without altering pagination.
    let mut laid = layout_script_with_changed_set(doc, base_options.clone(), changed_set);

    for (index, recipient) in recipients.iter().enumerate() {
        let rec = recipient.trim();
        if rec.is_empty() {
            continue;
        }
        laid.options.watermark = Some(rec.to_string());
        let pdf_bytes = render_pdf(&laid);
        let rec_slug = crate::fountain::sanitize_slug(rec);
        // Numbered, because two recipients can share a name and ZIP entries must be unique.
        let fname = format!("{}-{:02}-{}.pdf", base_slug, index + 1, rec_slug);
        zip.start_file(fname, zip_opts)?;
        zip.write_all(&pdf_bytes)?;
    }

    Ok(zip.finish()?.into_inner())
}

pub fn render_report_pdf(title: &str, subtitle: &str, lines: &[String]) -> Vec<u8> {
    let width_pt = 612.0_f32;
    let height_pt = 792.0_f32;
    let lines_per_page = 54usize;
    let chunks: Vec<&[String]> = if lines.is_empty() {
        vec![&[]]
    } else {
        lines.chunks(lines_per_page).collect()
    };

    let mut pages = Vec::with_capacity(chunks.len());
    for (p_idx, chunk) in chunks.into_iter().enumerate() {
        let mut runs = Vec::new();
        runs.push(PositionedRun::basic(
            54.0,
            44.0,
            "report_header",
            vec![crate::layout::plain_span(title, true, false, false)],
            None,
        ));
        let p_lbl = format!("Page {}", p_idx + 1);
        runs.push(PositionedRun::basic(
            width_pt - 54.0 - (p_lbl.len() as f32 * CHAR_WIDTH_PT),
            44.0,
            "page_number",
            vec![crate::layout::plain_span(&p_lbl, false, false, false)],
            None,
        ));
        if p_idx == 0 && !subtitle.is_empty() {
            runs.push(PositionedRun::basic(
                54.0,
                60.0,
                "report_sub",
                vec![crate::layout::plain_span(subtitle, false, true, false)],
                None,
            ));
        }

        for (r_idx, ln) in chunk.iter().enumerate() {
            let is_header = r_idx == 0 || ln.starts_with("===") || ln.starts_with("---");
            runs.push(PositionedRun::basic(
                54.0,
                82.0 + (r_idx as f32) * 12.0,
                "report_line",
                vec![crate::layout::plain_span(ln, is_header, false, false)],
                None,
            ));
        }

        pages.push(LaidOutPage {
            page_number: p_idx + 1,
            display_number: (p_idx + 1).to_string(),
            header_label: Some(p_lbl),
            revision_label: None,
            paper_tint: None,
            has_revisions: false,
            is_title_page: false,
            is_custom_page: false,
            font_family: FontFamily::Courier,
            width_pt,
            height_pt,
            runs,
            images: Vec::new(),
        });
    }

    let dummy = LaidOutScript {
        title_page: vec![crate::fountain::TitleEntry {
            key: "Title".into(),
            values: vec![title.to_string()],
            line: 1,
        }],
        pages,
        outline: Vec::new(),
        stats: Default::default(),
        notes: Vec::new(),
        diagnostics: Vec::new(),
        bookmarks: Vec::new(),
        changed_lines: Vec::new(),
        options: LayoutOptions::default(),
    };
    render_pdf(&dummy)
}

fn revision_paper_rgb(color_name: &str) -> Option<(f32, f32, f32)> {
    match color_name.to_ascii_lowercase().as_str() {
        "blue" => Some((0.88, 0.94, 1.00)),
        "pink" => Some((1.00, 0.90, 0.93)),
        "yellow" => Some((1.00, 0.98, 0.84)),
        "green" => Some((0.88, 0.97, 0.90)),
        "goldenrod" => Some((0.99, 0.92, 0.74)),
        "buff" => Some((0.96, 0.92, 0.84)),
        "salmon" => Some((1.00, 0.88, 0.83)),
        "cherry" => Some((0.98, 0.84, 0.87)),
        _ => None,
    }
}

fn extract_plain_meta(script: &LaidOutScript, keys: &[&str]) -> Option<String> {
    script
        .title_page
        .iter()
        .find(|e| {
            let l = e.key.to_ascii_lowercase();
            keys.iter().any(|k| *k == l)
        })
        .map(|e| {
            let joined = e.values.join(" ");
            crate::fountain::parse_inline_spans(&joined)
                .into_iter()
                .map(|s| s.text)
                .collect::<String>()
        })
        .filter(|s| !s.trim().is_empty())
}

fn build_page_content_stream(
    page: &LaidOutPage,
    watermark: Option<&str>,
    unicode_slots: &HashMap<usize, &TrueTypeFont>,
    page_xobjs: &[(String, usize, u32, u32, &crate::layout::PositionedImage)],
) -> Vec<u8> {
    let mut out = Vec::with_capacity(4096);

    if let Some(ref tint_name) = page.paper_tint
        && let Some((r, g, b)) = revision_paper_rgb(tint_name)
    {
        writeln!(
            &mut out,
            "q {:.3} {:.3} {:.3} rg 0 0 {:.2} {:.2} re f Q",
            r, g, b, page.width_pt, page.height_pt
        )
        .unwrap();
    }

    if let Some(wm) = watermark {
        let wm_upper = wm.to_ascii_uppercase();
        let font_sz = (520.0 / (wm_upper.chars().count().max(6) as f32)).clamp(22.0, 52.0);
        let half_w = (wm_upper.chars().count() as f32 * font_sz * 0.6) / 2.0;
        let cx = page.width_pt / 2.0;
        let cy = page.height_pt / 2.0;
        write!(
            &mut out,
            "q 0.85 0.85 0.85 rg 0.7071 0.7071 -0.7071 0.7071 {:.2} {:.2} cm BT /F2 {:.1} Tf {:.2} {:.2} Td ",
            cx,
            cy,
            font_sz,
            -half_w,
            -font_sz * 0.3
        )
        .unwrap();
        write_pdf_string(&mut out, &wm_upper);
        out.extend_from_slice(b" Tj ET Q\n");
    }

    // Draw embedded PNG/JPEG XObject images preserving natural aspect ratio inside box
    for (tag, _, iw, ih, img) in page_xobjs {
        let aspect = (*iw as f32 / (*ih).max(1) as f32).max(0.1);
        let mut draw_w = img.width_pt;
        let mut draw_h = draw_w / aspect;
        if draw_h > img.height_pt {
            draw_h = img.height_pt;
            draw_w = draw_h * aspect;
        }
        let draw_x = img.x_pt + (img.width_pt - draw_w) / 2.0;
        let pdf_bottom_y = page.height_pt - img.y_pt - draw_h;
        writeln!(
            &mut out,
            "q {:.2} 0 0 {:.2} {:.2} {:.2} cm /{} Do Q",
            draw_w, draw_h, draw_x, pdf_bottom_y, tag
        )
        .unwrap();
    }

    out.extend_from_slice(b"0 0 0 rg 0 0 0 RG 0.6 w\n");

    for run in &page.runs {
        let pdf_y = page.height_pt - run.y_pt;
        let run_sz = run.font_size_pt.unwrap_or(FONT_SIZE_PT);

        if run.highlighted {
            let total_w = spans_width_pt(&run.spans, page.font_family, run_sz);
            if total_w > 0.0 {
                writeln!(
                    &mut out,
                    "q 1.00 0.95 0.52 rg {:.2} {:.2} {:.2} 11.6 re f Q",
                    run.x_pt - 1.5,
                    pdf_y - 2.6,
                    total_w + 3.0
                )
                .unwrap();
            }
        }

        let mut cur_x = run.x_pt;
        let family_base = match page.font_family {
            FontFamily::Courier => 1,
            FontFamily::Times => 5,
            FontFamily::Helvetica => 9,
        };

        let has_non_empty = run.spans.iter().any(|s| !s.text.is_empty());
        if !has_non_empty {
            continue;
        }

        // Optional Book Justification extra word-spacing `Tw`
        let mut applied_tw = false;
        if let Some(target_w) = run.justify_width_pt {
            let natural_w = spans_width_pt(&run.spans, page.font_family, run_sz);
            let space_count: usize = run
                .spans
                .iter()
                .map(|s| s.text.chars().filter(|&c| c == ' ').count())
                .sum();
            let extra = target_w - natural_w;
            if space_count > 0 && extra > 0.5 && extra < 90.0 {
                let tw = extra / space_count as f32;
                write!(&mut out, "BT {:.3} Tw {:.2} {:.2} Td", tw, run.x_pt, pdf_y).unwrap();
                applied_tw = true;
            }
        }
        if !applied_tw {
            write!(&mut out, "BT {:.2} {:.2} Td", run.x_pt, pdf_y).unwrap();
        }

        let mut underlines: Vec<(f32, f32)> = Vec::new();

        for span in &run.spans {
            if span.text.is_empty() {
                continue;
            }
            let span_width = span_width_pt(span, page.font_family, run_sz);
            let style_offset = match (span.bold, span.italic) {
                (false, false) => 0,
                (true, false) => 1,
                (false, true) => 2,
                (true, true) => 3,
            };
            let font_idx = family_base + style_offset;
            let slot = style_slot_index(page.font_family, span.bold, span.italic);

            if let (Some(&ttf), false) = (unicode_slots.get(&slot), is_all_winansi(&span.text)) {
                for (winansi_seg, seg_txt) in split_winansi_segments(&span.text) {
                    if winansi_seg {
                        write!(&mut out, " /F{} {:.2} Tf ", font_idx, run_sz).unwrap();
                        write_pdf_string(&mut out, &seg_txt);
                        out.extend_from_slice(b" Tj");
                    } else {
                        write!(&mut out, " /FTU{} {:.2} Tf <", slot, run_sz).unwrap();
                        for ch in seg_txt.chars() {
                            write!(&mut out, "{:04X}", ttf.glyph_id(ch)).unwrap();
                        }
                        out.extend_from_slice(b"> Tj");
                    }
                }
            } else {
                write!(&mut out, " /F{} {:.1} Tf ", font_idx, run_sz).unwrap();
                write_pdf_string(&mut out, &span.text);
                out.extend_from_slice(b" Tj");
            }

            if span.underline && span_width > 0.0 {
                underlines.push((cur_x, span_width));
            }
            cur_x += span_width;
        }
        if applied_tw {
            out.extend_from_slice(b" 0 Tw");
        }
        out.extend_from_slice(b" ET\n");

        for (ux, uw) in underlines {
            let uy = pdf_y - 1.75;
            writeln!(
                &mut out,
                "{:.2} {:.2} m {:.2} {:.2} l S",
                ux,
                uy,
                ux + uw,
                uy
            )
            .unwrap();
        }
    }

    out
}

fn script_has_non_winansi(script: &LaidOutScript) -> bool {
    script.pages.iter().any(|p| {
        p.runs
            .iter()
            .any(|r| r.spans.iter().any(|s| !is_all_winansi(&s.text)))
    })
}

fn is_all_winansi(s: &str) -> bool {
    s.chars().all(is_winansi_char)
}

fn split_winansi_segments(s: &str) -> Vec<(bool, String)> {
    let mut out: Vec<(bool, String)> = Vec::new();
    for ch in s.chars() {
        let wa = is_winansi_char(ch);
        if let Some(last) = out.last_mut()
            && last.0 == wa
        {
            last.1.push(ch);
            continue;
        }
        out.push((wa, ch.to_string()));
    }
    out
}

fn is_winansi_char(ch: char) -> bool {
    let code = ch as u32;
    matches!(
        code,
        0x09 | 0x0A | 0x0D | 0x20..=0x7E | 0xA0..=0xFF
            | 0x20AC | 0x201A | 0x0192 | 0x201E | 0x2026 | 0x2020 | 0x2021
            | 0x02C6 | 0x2030 | 0x0160 | 0x2039 | 0x0152 | 0x017D | 0x2018
            | 0x2019 | 0x201C | 0x201D | 0x2022 | 0x2013 | 0x2014 | 0x02DC
            | 0x2122 | 0x0161 | 0x203A | 0x0153 | 0x017E | 0x0178
    )
}

fn build_outlines(
    builder: &mut PdfBuilder,
    bookmarks: &[BookmarkEntry],
    page_obj_ids: &[usize],
    pages: &[LaidOutPage],
) -> Option<usize> {
    let valid: Vec<&BookmarkEntry> = bookmarks
        .iter()
        .filter(|b| !b.title.trim().is_empty() && b.pdf_page_index < page_obj_ids.len())
        .collect();

    if valid.is_empty() {
        return None;
    }

    let root_id = builder.alloc_id();
    let item_ids: Vec<usize> = (0..valid.len()).map(|_| builder.alloc_id()).collect();

    for (idx, bm) in valid.iter().enumerate() {
        let page_id = page_obj_ids[bm.pdf_page_index];
        let page_h = pages[bm.pdf_page_index].height_pt;
        let pdf_top = (page_h - bm.y_top_pt + 16.0).min(page_h);

        let mut dict = Vec::new();
        dict.extend_from_slice(b"<< /Title ");
        write_pdf_string(&mut dict, &bm.title);
        write!(&mut dict, " /Parent {} 0 R", root_id).unwrap();
        if idx > 0 {
            write!(&mut dict, " /Prev {} 0 R", item_ids[idx - 1]).unwrap();
        }
        if idx + 1 < item_ids.len() {
            write!(&mut dict, " /Next {} 0 R", item_ids[idx + 1]).unwrap();
        }
        write!(
            &mut dict,
            " /Dest [{} 0 R /XYZ 0 {:.2} null] >>",
            page_id, pdf_top
        )
        .unwrap();
        builder.set_object(item_ids[idx], dict);
    }

    let root_dict = format!(
        "<< /Type /Outlines /First {} 0 R /Last {} 0 R /Count {} >>",
        item_ids[0],
        item_ids[item_ids.len() - 1],
        item_ids.len()
    );
    builder.set_object(root_id, root_dict.into_bytes());

    Some(root_id)
}

fn write_pdf_string(out: &mut Vec<u8>, s: &str) {
    out.push(b'(');
    for ch in s.chars() {
        let byte = unicode_to_winansi(ch);
        match byte {
            b'(' => out.extend_from_slice(b"\\("),
            b')' => out.extend_from_slice(b"\\)"),
            b'\\' => out.extend_from_slice(b"\\\\"),
            b'\n' => out.extend_from_slice(b"\\n"),
            b'\r' => out.extend_from_slice(b"\\r"),
            b'\t' => out.extend_from_slice(b"\\t"),
            0x20..=0x7E => out.push(byte),
            other => {
                write!(out, "\\{:03o}", other).unwrap();
            }
        }
    }
    out.push(b')');
}

fn unicode_to_winansi(ch: char) -> u8 {
    let code = ch as u32;
    match code {
        0x20..=0x7E | 0xA0..=0xFF => code as u8,
        0x20AC => 0x80,
        0x201A => 0x82,
        0x0192 => 0x83,
        0x201E => 0x84,
        0x2026 => 0x85,
        0x2020 => 0x86,
        0x2021 => 0x87,
        0x02C6 => 0x88,
        0x2030 => 0x89,
        0x0160 => 0x8A,
        0x2039 => 0x8B,
        0x0152 => 0x8C,
        0x017D => 0x8E,
        0x2018 => 0x91,
        0x2019 => 0x92,
        0x201C => 0x93,
        0x201D => 0x94,
        0x2022 => 0x95,
        0x2013 => 0x96,
        0x2014 => 0x97,
        0x02DC => 0x98,
        0x2122 => 0x99,
        0x0161 => 0x9A,
        0x203A => 0x9B,
        0x0153 => 0x9C,
        0x017E => 0x9E,
        0x0178 => 0x9F,
        0x09 => b' ',
        _ => b'?',
    }
}

fn zlib_compress(data: &[u8]) -> Vec<u8> {
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(data).unwrap();
    encoder.finish().unwrap()
}

struct PdfBuilder {
    objects: Vec<Option<Vec<u8>>>,
}

impl PdfBuilder {
    fn new() -> Self {
        Self {
            objects: Vec::new(),
        }
    }

    fn alloc_id(&mut self) -> usize {
        self.objects.push(None);
        self.objects.len()
    }

    fn set_object(&mut self, id: usize, body: Vec<u8>) {
        self.objects[id - 1] = Some(body);
    }

    fn add_object(&mut self, body: Vec<u8>) -> usize {
        self.objects.push(Some(body));
        self.objects.len()
    }

    fn finish(self, catalog_id: usize, info_id: usize) -> Vec<u8> {
        let mut buf = Vec::with_capacity(16384);
        buf.extend_from_slice(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n");

        let count = self.objects.len();
        let mut offsets = Vec::with_capacity(count + 1);
        offsets.push(0usize);

        for (i, obj_opt) in self.objects.into_iter().enumerate() {
            let id = i + 1;
            let body = obj_opt.unwrap_or_else(|| b"null".to_vec());
            offsets.push(buf.len());
            writeln!(&mut buf, "{} 0 obj", id).unwrap();
            buf.extend_from_slice(&body);
            buf.extend_from_slice(b"\nendobj\n");
        }

        let xref_offset = buf.len();
        writeln!(&mut buf, "xref\n0 {}", count + 1).unwrap();
        buf.extend_from_slice(b"0000000000 65535 f \n");
        for &off in &offsets[1..] {
            writeln!(&mut buf, "{:010} 00000 n ", off).unwrap();
        }

        write!(
            &mut buf,
            "trailer\n<< /Size {} /Root {} 0 R /Info {} 0 R >>\nstartxref\n{}\n%%EOF\n",
            count + 1,
            catalog_id,
            info_id,
            xref_offset
        )
        .unwrap();

        buf
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fountain::parse_fountain;
    use crate::layout::{LayoutOptions, layout_script};

    #[test]
    fn generates_valid_pdf_with_xref_outlines_and_watermark() {
        let src = "\
Title: _**NIGHT TRAIN**_
Credit: Written by
Author: Mateo Silva

# Act I

INT. SLEEPER CAR - NIGHT

Rain streaks the window — endless, silver.

CLAIRE
“Did you hear that?”

CONDUCTOR
Just the rails, ma'am…
";
        let doc = parse_fountain(src);
        let opts = LayoutOptions {
            watermark: Some("CONFIDENTIAL - TABLE READ".into()),
            ..Default::default()
        };
        let laid = layout_script(&doc, opts);
        let pdf = render_pdf(&laid);

        assert!(pdf.starts_with(b"%PDF-1.4\n"));
        assert!(pdf.ends_with(b"%%EOF\n"));
        let text = String::from_utf8_lossy(&pdf);
        assert!(text.contains("/BaseFont /Courier"));
        assert!(text.contains("/Type /Outlines"));
        assert!(text.contains("NIGHT TRAIN"));
    }

    #[test]
    fn embeds_truetype_type0_unicode_for_cyrillic_and_greek() {
        let src = "INT. MOSCOW STATION - NIGHT\n\nNADIA\nПривет, мир! Καλημέρα!\n";
        let doc = parse_fountain(src);
        let laid = layout_script(&doc, LayoutOptions::default());
        let pdf = render_pdf(&laid);
        let text = String::from_utf8_lossy(&pdf);
        if TrueTypeFont::load_system_unicode_monospace().is_some() {
            assert!(text.contains("/Subtype /Type0"));
            assert!(text.contains("/Encoding /Identity-H"));
            assert!(text.contains("/ToUnicode"));
        }
    }
}
