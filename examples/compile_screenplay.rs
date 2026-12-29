use md2script::fountain::parse_fountain;
use md2script::layout::{LayoutOptions, PaperSize, ScriptMode, layout_script};
use md2script::pdf::render_pdf_with_assets;

fn main() {
    let fountain = "\
Title: THE GLASS HORIZON
Credit: Written by
Author: Nadia Chen

INT. OBSERVATORY DOME - NIGHT

Frost feathers the viewport.

NADIA
(whispering)
Signal locked at forty gigahertz.
";

    let doc = parse_fountain(fountain);
    let opts = LayoutOptions {
        paper_size: PaperSize::Letter,
        script_mode: ScriptMode::Screenplay,
        show_scene_numbers: true,
        ..Default::default()
    };
    let laid_out = layout_script(&doc, opts);
    let pdf_bytes = render_pdf_with_assets(&laid_out, None);

    assert!(pdf_bytes.starts_with(b"%PDF-1.4\n"));
    println!(
        "Compiled {} page(s), {} byte ISO PDF 1.4 buffer.",
        laid_out.pages.len(),
        pdf_bytes.len()
    );
}
