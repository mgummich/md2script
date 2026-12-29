use crate::analytics::{ScreenplayAnalytics, analyze_script};
use crate::fountain::parse_fountain;
use crate::layout::{LaidOutScript, LayoutOptions, layout_script_with_changed_set};
use crate::lookup::{GrammarReport, analyze_grammar, lookup_word};
use crate::pdf::render_pdf_with_assets;
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::ptr::NonNull;

thread_local! {
    static WASM_OUT_BUF: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

fn default_include_grammar() -> bool {
    true
}

#[derive(Deserialize)]
struct WasmParseInput {
    content: String,
    #[serde(default)]
    options: LayoutOptions,
    #[serde(default)]
    character_groups: HashMap<String, String>,
    #[serde(default = "default_include_grammar")]
    include_grammar: bool,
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

unsafe fn read_input_slice<'a>(ptr: *const u8, len: usize) -> Option<&'a [u8]> {
    if len == 0 {
        return Some(&[]);
    }
    if ptr.is_null() {
        return None;
    }
    Some(unsafe { std::slice::from_raw_parts(ptr, len) })
}

/// Allocate `len` bytes inside WASM linear memory for UTF-8 request payloads.
#[unsafe(no_mangle)]
pub extern "C" fn wasm_alloc(len: usize) -> *mut u8 {
    if len == 0 {
        return NonNull::<u8>::dangling().as_ptr();
    }
    let mut buf = Vec::with_capacity(len);
    let ptr = buf.as_mut_ptr();
    std::mem::forget(buf);
    ptr
}

/// Free a buffer previously allocated by [`wasm_alloc`].
///
/// # Safety
/// `ptr` must have been returned by [`wasm_alloc`] with the exact same non-zero `len`
/// and must not be used after deallocation.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wasm_dealloc(ptr: *mut u8, len: usize) {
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

/// Byte length of the last serialized response buffer.
#[unsafe(no_mangle)]
pub extern "C" fn wasm_result_len() -> usize {
    WASM_OUT_BUF.with(|b| b.borrow().len())
}

/// Parse Fountain 1.1, paginate pages, compute analytics, and tag POS grammar in WebAssembly.
///
/// # Safety
/// `ptr` must point to `len` valid initialized bytes in WASM linear memory when `len > 0`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wasm_parse(ptr: *const u8, len: usize) -> usize {
    let Some(slice) = (unsafe { read_input_slice(ptr, len) }) else {
        return 0;
    };
    let Ok(req) = serde_json::from_slice::<WasmParseInput>(slice) else {
        return 0;
    };
    let doc = parse_fountain(&req.content);
    let laid = layout_script_with_changed_set(&doc, req.options, &HashSet::new());
    let analytics = analyze_script(&doc, &laid, &req.character_groups);
    let grammar = req.include_grammar.then(|| analyze_grammar(&req.content));
    let out = WasmParseOutput {
        laid_out: laid,
        analytics,
        grammar,
    };
    serde_json::to_vec(&out).map(set_out_buf).unwrap_or(0)
}

/// Render an ISO PDF 1.4 byte buffer inside WebAssembly.
///
/// # Safety
/// `ptr` must point to `len` valid initialized bytes in WASM linear memory when `len > 0`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wasm_render_pdf(ptr: *const u8, len: usize) -> usize {
    let Some(slice) = (unsafe { read_input_slice(ptr, len) }) else {
        return 0;
    };
    let Ok(req) = serde_json::from_slice::<WasmPdfInput>(slice) else {
        return 0;
    };
    let doc = parse_fountain(&req.content);
    let laid = layout_script_with_changed_set(&doc, req.options, &HashSet::new());
    let pdf = render_pdf_with_assets(&laid, None);
    set_out_buf(pdf)
}

/// Run offline dictionary, thesaurus, and phonetic rhyme search inside WebAssembly.
///
/// # Safety
/// `ptr` must point to `len` valid initialized bytes in WASM linear memory when `len > 0`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wasm_lookup(ptr: *const u8, len: usize) -> usize {
    let Some(slice) = (unsafe { read_input_slice(ptr, len) }) else {
        return 0;
    };
    let query = String::from_utf8_lossy(slice);
    let resp = lookup_word(&query);
    serde_json::to_vec(&resp).map(set_out_buf).unwrap_or(0)
}
