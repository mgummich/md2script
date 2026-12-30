// Rust-to-WebAssembly Engine Client (`wasm32-unknown-unknown`)
// Dispatches parse, layout, analytics, lexicon lookup, and PDF rendering to a dedicated
// background Web Worker (`/wasm_worker.js`) with single-flight parse coalescing so rapid
// typing on 5,000+ line manuscripts never builds up a worker backlog.

let wasmExports = null;
let loadingPromise = null;
let wasmWorker = null;
let workerDisabled = false;
let nextReqId = 1;
const pendingWorkerReqs = new Map();

// Single-flight parse gate: at most 1 parse runs in the worker and at most 1 latest parse waits.
let parseInFlight = false;
let queuedParseReq = null;

const enc = new TextEncoder();
const dec = new TextDecoder();

function flushQueuedParseOnError(val) {
  if (queuedParseReq) {
    const q = queuedParseReq;
    queuedParseReq = null;
    q.resolve(val);
  }
  parseInFlight = false;
}

function getOrCreateWorker() {
  if (workerDisabled || typeof Worker === "undefined") return null;
  if (wasmWorker) return wasmWorker;
  try {
    const w = new Worker("/wasm_worker.js");
    w.onmessage = (event) => {
      const { id, ok, result, pdfBuffer } = event.data || {};
      const entry = pendingWorkerReqs.get(id);
      if (!entry) return;
      pendingWorkerReqs.delete(id);
      if (!ok) {
        entry.resolve(null);
      } else if (pdfBuffer) {
        entry.resolve(new Uint8Array(pdfBuffer));
      } else {
        entry.resolve(result ?? null);
      }
    };
    w.onerror = () => {
      workerDisabled = true;
      wasmWorker = null;
      for (const entry of pendingWorkerReqs.values()) {
        entry.resolve(null);
      }
      pendingWorkerReqs.clear();
      flushQueuedParseOnError(null);
    };
    wasmWorker = w;
    return wasmWorker;
  } catch (_) {
    workerDisabled = true;
    return null;
  }
}

function callWorker(action, payload) {
  const w = getOrCreateWorker();
  if (!w) return Promise.resolve(null);
  return new Promise((resolve) => {
    const id = nextReqId++;
    pendingWorkerReqs.set(id, { resolve });
    w.postMessage({ id, action, payload });
  });
}

function callWorkerCoalescedParse(payload) {
  const w = getOrCreateWorker();
  if (!w) return Promise.resolve(null);

  if (parseInFlight) {
    return new Promise((resolve) => {
      if (queuedParseReq) {
        queuedParseReq.resolve({ __superseded: true });
      }
      queuedParseReq = { payload, resolve };
    });
  }

  parseInFlight = true;
  const runNext = (curPayload, curResolve) => {
    callWorker("parse", curPayload).then((res) => {
      curResolve(res);
      if (queuedParseReq) {
        const next = queuedParseReq;
        queuedParseReq = null;
        runNext(next.payload, next.resolve);
      } else {
        parseInFlight = false;
      }
    });
  };

  return new Promise((resolve) => {
    runNext(payload, resolve);
  });
}

async function preloadMainThreadFallback() {
  if (wasmExports) return wasmExports;
  if (loadingPromise) return loadingPromise;

  loadingPromise = (async () => {
    try {
      let instance = null;
      if ("instantiateStreaming" in WebAssembly) {
        try {
          const res = await WebAssembly.instantiateStreaming(window.fetch("/engine.wasm"), {});
          instance = res.instance;
        } catch (_) {
          // Fall back to ArrayBuffer instantiation
        }
      }
      if (!instance) {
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

function callMainThreadWithBytes(fnName, inputBytes) {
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

export async function preloadWasmEngine() {
  const workerOk = await callWorker("preload", null);
  if (workerOk) return true;
  return preloadMainThreadFallback();
}

export async function wasmParseOffline(payload) {
  const workerRes = await callWorkerCoalescedParse(payload);
  if (workerRes) return workerRes;
  const exp = await preloadMainThreadFallback();
  if (!exp) return null;
  const bytes = callMainThreadWithBytes("wasm_parse", enc.encode(JSON.stringify(payload)));
  if (!bytes) return null;
  return JSON.parse(dec.decode(bytes));
}

export async function wasmRenderPdfOffline(payload) {
  const workerRes = await callWorker("render_pdf", payload);
  if (workerRes) return workerRes;
  const exp = await preloadMainThreadFallback();
  if (!exp) return null;
  return callMainThreadWithBytes("wasm_render_pdf", enc.encode(JSON.stringify(payload)));
}

export async function wasmLookupOffline(query) {
  const workerRes = await callWorker("lookup", query);
  if (workerRes) return workerRes;
  const exp = await preloadMainThreadFallback();
  if (!exp) return null;
  const bytes = callMainThreadWithBytes("wasm_lookup", enc.encode(String(query || "")));
  if (!bytes) return null;
  return JSON.parse(dec.decode(bytes));
}
