// Offline Rust-to-WebAssembly Engine Loader (`wasm32-unknown-unknown`)
// Executes `fountain.rs` + `layout.rs` + `analytics.rs` + `lookup.rs` + `pdf.rs`
// directly inside the browser PWA whenever the self-hosted server is offline.

let wasmExports = null;
let loadingPromise = null;
const enc = new TextEncoder();
const dec = new TextDecoder();

export async function preloadWasmEngine() {
  if (wasmExports) return wasmExports;
  if (loadingPromise) return loadingPromise;

  loadingPromise = (async () => {
    try {
      let instance;
      if ("instantiateStreaming" in WebAssembly) {
        try {
          const res = await WebAssembly.instantiateStreaming(window.fetch("/engine.wasm"), {});
          instance = res.instance;
        } catch (_) {
          const r = await window.fetch("/engine.wasm");
          if (!r.ok) return null;
          const bytes = await r.arrayBuffer();
          const res = await WebAssembly.instantiate(bytes, {});
          instance = res.instance;
        }
      } else {
        const r = await window.fetch("/engine.wasm");
        if (!r.ok) return null;
        const bytes = await r.arrayBuffer();
        const res = await WebAssembly.instantiate(bytes, {});
        instance = res.instance;
      }
      wasmExports = instance.exports;
      return wasmExports;
    } catch (_) {
      return null;
    } finally {
      loadingPromise = null;
    }
  })();

  return loadingPromise;
}

function callWasmWithBytes(fnName, inputBytes) {
  if (!wasmExports || typeof wasmExports[fnName] !== "function") return null;
  const inLen = inputBytes.length;
  const inPtr = wasmExports.wasm_alloc(Math.max(1, inLen));
  try {
    new Uint8Array(wasmExports.memory.buffer, inPtr, inLen).set(inputBytes);
    const outLen = wasmExports[fnName](inPtr, inLen);
    if (!outLen) return null;
    const outPtr = wasmExports.wasm_result_ptr();
    return new Uint8Array(wasmExports.memory.buffer, outPtr, outLen).slice();
  } finally {
    wasmExports.wasm_dealloc(inPtr, Math.max(1, inLen));
  }
}

export async function wasmParseOffline(payload) {
  const exp = await preloadWasmEngine();
  if (!exp) return null;
  const bytes = callWasmWithBytes("wasm_parse", enc.encode(JSON.stringify(payload)));
  if (!bytes) return null;
  return JSON.parse(dec.decode(bytes));
}

export async function wasmRenderPdfOffline(payload) {
  const exp = await preloadWasmEngine();
  if (!exp) return null;
  return callWasmWithBytes("wasm_render_pdf", enc.encode(JSON.stringify(payload)));
}

export async function wasmLookupOffline(query) {
  const exp = await preloadWasmEngine();
  if (!exp) return null;
  const bytes = callWasmWithBytes("wasm_lookup", enc.encode(String(query || "")));
  if (!bytes) return null;
  return JSON.parse(dec.decode(bytes));
}
