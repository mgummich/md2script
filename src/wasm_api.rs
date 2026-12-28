use crate::analytics::{analyze_script, ScreenplayAnalytics};
use crate::fountain::parse_fountain;
use crate::layout::{layout_script_with_changed_set, LaidOutScript, LayoutOptions};
use crate::lookup::{analyze_grammar, lookup_word, GrammarReport};
use crate::pdf::render_pdf_with_assets;
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

thread_local! {
    static WASM_OUT_BUF: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

#[derive(Deserialize)]
struct WasmParseInput {
    content: String,
    #[serde(default)]
    options: LayoutOptions,
    #[serde(default)]
    character_groups: HashMap<String, String>,
}

#[derive(Serialize)]
struct WasmParseOutput {
    #[serde(flatten)]
    laid_out: LaidOutScript,
    analytics: ScreenplayAnalytics,
    grammar: Option<GrammarReport>,
}

#[derive(Deserialize)]
struct WasmPdfInput {
    content: String,
    #[serde(default)]
    options: LayoutOptions,
}

fn set_out_buf(bytes: Vec<u8>) -> usize {
    let len = bytes.len();
    WASM_OUT_BUF.with(|b| {
        *b.borrow_mut() = bytes;
    });
    len
}

/// Allocate `len` bytes inside WASM linear memory so JavaScript can write UTF-8 request payloads.
#[unsafe(no_mangle)]
pub extern "C" fn wasm_alloc(len: usize) -> *mut u8 {
    let mut buf = Vec::with_capacity(len);
    let ptr = buf.as_mut_ptr();
    std::mem::forget(buf);
    ptr
}

/// Free a previously `wasm_alloc`ated buffer of capacity `len`.
#[unsafe(no_mangle)]
pub extern "C" fn wasm_dealloc(ptr: *mut u8, len: usize) {
    if !ptr.is_null() && len > 0 {
        unsafe {
            let _ = Vec::from_raw_parts(ptr, 0, len);
        }
    }
}

/// Pointer to the last serialized response buffer inside WASM linear memory.
#[unsafe(no_mangle)]
pub extern "C" fn wasm_result_ptr() -> *const u8 {
    WASM_OUT_BUF.with(|b| b.borrow().as_ptr())
}

/// Length of the last serialized response buffer.
#[unsafe(no_mangle)]
pub extern "C" fn wasm_result_len() -> usize {
    WASM_OUT_BUF.with(|b| b.borrow().len())
}

/// Parse Fountain 1.1, paginate pages, compute analytics, and tag POS grammar inside WebAssembly.
#[unsafe(no_mangle)]
pub extern "C" fn wasm_parse(ptr: *const u8, len: usize) -> usize {
    if ptr.is_null() {
        return 0;
    }
    let slice = unsafe { std::slice::from_raw_parts(ptr, len) };
    let Ok(req) = serde_json::from_slice::<WasmParseInput>(slice) else {
        return 0;
    };
    let doc = parse_fountain(&req.content);
    let laid = layout_script_with_changed_set(&doc, req.options, &HashSet::new());
    let analytics = analyze_script(&doc, &laid, &req.character_groups);
    let grammar = analyze_grammar(&req.content);
    let out = WasmParseOutput {
        laid_out: laid,
        analytics,
        grammar: Some(grammar),
    };
    match serde_json::to_vec(&out) {
        Ok(json) => set_out_buf(json),
        Err(_) => 0,
    }
}

/// Generate a complete ISO PDF 1.4 screenplay/novel byte buffer offline inside WebAssembly.
#[unsafe(no_mangle)]
pub extern "C" fn wasm_render_pdf(ptr: *const u8, len: usize) -> usize {
    if ptr.is_null() {
        return 0;
    }
    let slice = unsafe { std::slice::from_raw_parts(ptr, len) };
    let Ok(req) = serde_json::from_slice::<WasmPdfInput>(slice) else {
        return 0;
    };
    let doc = parse_fountain(&req.content);
    let laid = layout_script_with_changed_set(&doc, req.options, &HashSet::new());
    let pdf = render_pdf_with_assets(&laid, None);
    set_out_buf(pdf)
}

/// Run offline `/Lookup` dictionary, thesaurus & phonetic rhyme search inside WebAssembly.
#[unsafe(no_mangle)]
pub extern "C" fn wasm_lookup(ptr: *const u8, len: usize) -> usize {
    if ptr.is_null() {
        return 0;
    }
    let slice = unsafe { std::slice::from_raw_parts(ptr, len) };
    let query = String::from_utf8_lossy(slice);
    let resp = lookup_word(&query);
    match serde_json::to_vec(&resp) {
        Ok(json) => set_out_buf(json),
        Err(_) => 0,
    }
}
