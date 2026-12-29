// Dedicated Background Web Worker for the Offline Rust-to-WebAssembly Engine (`engine.wasm`).
// Runs Fountain parsing, 14-mode pagination, Knuth-Plass line breaking, analytics, POS grammar,
// phonetic rhyme lookup, and vector PDF rendering off the browser main UI thread.

let wasmExports = null;
let loadingPromise = null;
const enc = new TextEncoder();
const dec = new TextDecoder();

async function ensureWasmLoaded() {
  if (wasmExports) return wasmExports;
  if (loadingPromise) return loadingPromise;

  loadingPromise = (async () => {
    try {
      let instance = null;
      if (typeof WebAssembly.instantiateStreaming === "function") {
        try {
          const res = await WebAssembly.instantiateStreaming(fetch("/engine.wasm"), {});
          instance = res.instance;
        } catch (_) {
          // Fall back to ArrayBuffer instantiation
        }
      }
      if (!instance) {
        const res = await fetch("/engine.wasm");
        if (!res.ok) return null;
        const bytes = await res.arrayBuffer();
        const mod = await WebAssembly.instantiate(bytes, {});
        instance = mod.instance;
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

function invokeWasm(fnName, inputBytes) {
  if (!wasmExports || typeof wasmExports[fnName] !== "function") return null;
  const inLen = inputBytes.length;
  const allocLen = Math.max(1, inLen);
  const inPtr = wasmExports.wasm_alloc(allocLen);
  try {
    if (inLen > 0) {
      new Uint8Array(wasmExports.memory.buffer, inPtr, inLen).set(inputBytes);
    }
    const outLen = wasmExports[fnName](inPtr, inLen);
    if (!outLen) return null;
    const outPtr = wasmExports.wasm_result_ptr();
    return new Uint8Array(wasmExports.memory.buffer, outPtr, outLen).slice();
  } finally {
    wasmExports.wasm_dealloc(inPtr, allocLen);
  }
}

self.onmessage = async (event) => {
  const { id, action, payload } = event.data || {};
  try {
    const exp = await ensureWasmLoaded();
    if (!exp) {
      self.postMessage({ id, ok: false });
      return;
    }
    if (action === "preload") {
      self.postMessage({ id, ok: true, result: true });
      return;
    }
    if (action === "parse") {
      const bytes = invokeWasm("wasm_parse", enc.encode(JSON.stringify(payload)));
      if (!bytes) {
        self.postMessage({ id, ok: false });
        return;
      }
      self.postMessage({ id, ok: true, result: JSON.parse(dec.decode(bytes)) });
      return;
    }
    if (action === "lookup") {
      const bytes = invokeWasm("wasm_lookup", enc.encode(String(payload || "")));
      if (!bytes) {
        self.postMessage({ id, ok: false });
        return;
      }
      self.postMessage({ id, ok: true, result: JSON.parse(dec.decode(bytes)) });
      return;
    }
    if (action === "render_pdf") {
      const bytes = invokeWasm("wasm_render_pdf", enc.encode(JSON.stringify(payload)));
      if (!bytes) {
        self.postMessage({ id, ok: false });
        return;
      }
      self.postMessage({ id, ok: true, pdfBuffer: bytes.buffer }, [bytes.buffer]);
      return;
    }
    self.postMessage({ id, ok: false });
  } catch (_) {
    self.postMessage({ id, ok: false });
  }
};
