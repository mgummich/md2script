// Deterministic Character-Level RGA (Replicated Growable Array) CRDT Client
// Matches `src/collab/crdt.rs` pre-order causal-tree ordering & tombstone semantics 1:1,
// using interned numeric site IDs, stack-safe array splicing, and zero-allocation UTF-16 keystroke diffs.

const MAX_SITES = 65536;

function makeUid(clock, siteIdx) {
  return clock * MAX_SITES + siteIdx;
}

function spliceInsertNodes(arr, index, items) {
  const m = items.length;
  if (m === 0) return;
  if (m === 1) {
    arr.splice(index, 0, items[0]);
    return;
  }
  if (m <= 2048) {
    arr.splice(index, 0, ...items);
    return;
  }
  // Stack-safe in-place shift for large bulk pastes (50k..1M+ characters).
  const origLen = arr.length;
  arr.length = origLen + m;
  for (let i = origLen - 1; i >= index; i--) {
    arr[i + m] = arr[i];
  }
  for (let j = 0; j < m; j++) {
    arr[index + j] = items[j];
  }
}

function splitCodePoints(str) {
  if (!str) return [];
  const len = str.length;
  for (let i = 0; i < len; i++) {
    const c = str.charCodeAt(i);
    if (c >= 0xd800 && c <= 0xdbff) {
      return Array.from(str);
    }
  }
  const out = new Array(len);
  for (let i = 0; i < len; i++) out[i] = str[i];
  return out;
}

export class CrdtClientDoc {
  constructor() {
    this.sites = ["0"];
    this.siteToIdx = new Map([["0", 0]]);
    this.nodes = [];
    this.clock = 0;
    this.uidToIdx = new Map();
    this.genesisMaxClock = 0;
    this.indexDirty = false;
    this.pending = [];
    this.offlineQueue = [];
    this.pendingFullSync = null;
    this.lastIdx = 0;
    this._cachedText = "";
    this._cursorUtf16 = 0;
    this._cursorNodeIdx = -1;
  }

  _internSite(site) {
    const s = String(site ?? "0");
    if (s === "0") return 0;
    let idx = this.siteToIdx.get(s);
    if (idx !== undefined) return idx;
    idx = Math.min(MAX_SITES - 1, this.sites.length);
    this.sites.push(s);
    this.siteToIdx.set(s, idx);
    return idx;
  }

  _lookupSiteIdx(site) {
    const s = String(site ?? "0");
    return s === "0" ? 0 : this.siteToIdx.get(s);
  }

  _hasWireId(id) {
    const sIdx = this._lookupSiteIdx(id.site);
    if (sIdx === undefined) return false;
    const clock = Number(id.clock);
    if (sIdx === 0 && clock >= 1 && clock <= this.genesisMaxClock) return true;
    const uid = makeUid(clock, sIdx);
    if (this.uidToIdx.has(uid)) return true;
    if (this.indexDirty || this.genesisMaxClock > 0) {
      this._rebuildIndex();
      return this.uidToIdx.has(uid);
    }
    return false;
  }

  _cmpNodeWithWire(node, wireClock, wireSite) {
    if (node.clock !== wireClock) return node.clock - wireClock;
    const nodeSite = this.sites[node.siteIdx] || "0";
    return nodeSite < wireSite ? -1 : nodeSite > wireSite ? 1 : 0;
  }

  fromInitialText(text) {
    const str = text || "";
    const chars = splitCodePoints(str);
    const n = chars.length;
    this.sites = ["0"];
    this.siteToIdx = new Map([["0", 0]]);
    this.nodes = new Array(n);
    this.uidToIdx.clear();
    this.genesisMaxClock = n;
    this.indexDirty = false;
    this.pending = [];
    this.clock = n;
    this.lastIdx = 0;
    this._cachedText = str;
    this._cursorUtf16 = 0;
    this._cursorNodeIdx = -1;

    for (let i = 0; i < n; i++) {
      const clock = i + 1;
      this.nodes[i] = {
        clock,
        siteIdx: 0,
        uid: clock * MAX_SITES,
        ch: chars[i],
        deleted: false,
        depth: clock,
      };
    }
  }

  _rebuildIndex() {
    this.uidToIdx.clear();
    for (let i = 0; i < this.nodes.length; i++) {
      this.uidToIdx.set(this.nodes[i].uid, i);
    }
    this.genesisMaxClock = 0;
    this.indexDirty = false;
  }

  loadSnapshot(snap) {
    if (!snap) return;
    if (Array.isArray(snap.compact_nodes)) {
      const rawSites = Array.isArray(snap.sites) && snap.sites.length ? snap.sites : ["0"];
      this.sites = ["0"];
      this.siteToIdx = new Map([["0", 0]]);
      const remap = new Array(rawSites.length);
      for (let s = 0; s < rawSites.length; s++) {
        remap[s] = this._internSite(rawSites[s]);
      }
      this.uidToIdx.clear();
      this.genesisMaxClock = 0;
      this.indexDirty = false;
      this.clock = Number(snap.clock || 0);
      const list = snap.compact_nodes;
      this.nodes = new Array(list.length);
      for (let idx = 0; idx < list.length; idx++) {
        const tuple = list[idx];
        const clock = Number(tuple[0]);
        const siteIdx = remap[Number(tuple[1])] ?? 0;
        const uid = makeUid(clock, siteIdx);
        if (clock > this.clock) this.clock = clock;
        this.uidToIdx.set(uid, idx);
        this.nodes[idx] = {
          clock,
          siteIdx,
          uid,
          ch: String(tuple[2] ?? ""),
          deleted: Boolean(tuple[3]),
          depth: Number(tuple[4] || 1),
        };
      }
      this.pending = [];
      this.lastIdx = 0;
      this._cachedText = null;
      this._cursorUtf16 = 0;
      this._cursorNodeIdx = -1;
      return;
    }
    if (!Array.isArray(snap.nodes)) return;
    this.sites = ["0"];
    this.siteToIdx = new Map([["0", 0]]);
    this.uidToIdx.clear();
    this.genesisMaxClock = 0;
    this.indexDirty = false;
    this.clock = Number(snap.clock || 0);
    this.nodes = snap.nodes.map((n, idx) => {
      const clock = Number(n.id.clock);
      const siteIdx = this._internSite(n.id.site);
      const uid = makeUid(clock, siteIdx);
      if (clock > this.clock) this.clock = clock;
      this.uidToIdx.set(uid, idx);
      return {
        clock,
        siteIdx,
        uid,
        ch: n.ch,
        deleted: Boolean(n.deleted),
        depth: Number(n.depth || 1),
      };
    });
    this.pending = [];
    this.lastIdx = 0;
    this._cachedText = null;
    this._cursorUtf16 = 0;
    this._cursorNodeIdx = -1;
  }

  _findNodeIndex(targetId) {
    const len = this.nodes.length;
    if (len === 0 || !targetId) return -1;
    const siteIdx = this._lookupSiteIdx(targetId.site);
    if (siteIdx === undefined) return -1;
    const clock = Number(targetId.clock);
    const uid = makeUid(clock, siteIdx);

    const c0 = this.lastIdx;
    if (c0 >= 0 && c0 < len && this.nodes[c0].uid === uid) return c0;
    const c1 = c0 + 1;
    if (c1 >= 0 && c1 < len && this.nodes[c1].uid === uid) {
      this.lastIdx = c1;
      return c1;
    }
    const c2 = c0 - 1;
    if (c2 >= 0 && c2 < len && this.nodes[c2].uid === uid) {
      this.lastIdx = c2;
      return c2;
    }

    if (siteIdx === 0 && clock >= 1) {
      const guess = Math.min(len - 1, clock - 1);
      if (this.nodes[guess].uid === uid) {
        this.lastIdx = guess;
        return guess;
      }
    }

    const mapped = this.uidToIdx.get(uid);
    if (mapped !== undefined && mapped < len && this.nodes[mapped].uid === uid) {
      this.lastIdx = mapped;
      return mapped;
    }

    if (this.indexDirty || this.genesisMaxClock > 0) {
      this._rebuildIndex();
      const refreshed = this.uidToIdx.get(uid);
      if (refreshed !== undefined) {
        this.lastIdx = refreshed;
        return refreshed;
      }
    }
    return -1;
  }

  text() {
    if (this._cachedText !== null) return this._cachedText;
    const parts = [];
    for (let i = 0; i < this.nodes.length; i++) {
      if (!this.nodes[i].deleted) parts.push(this.nodes[i].ch);
    }
    this._cachedText = parts.join("");
    return this._cachedText;
  }

  estimateDeltaSize(newText) {
    const oldText = this.text();
    const next = newText || "";
    if (oldText === next) return 0;
    const oldLen = oldText.length;
    const newLen = next.length;
    const minLen = oldLen < newLen ? oldLen : newLen;
    let pre16 = 0;
    while (pre16 < minLen && oldText.charCodeAt(pre16) === next.charCodeAt(pre16)) {
      pre16++;
    }
    let suf16 = 0;
    const maxSuf = minLen - pre16;
    while (
      suf16 < maxSuf &&
      oldText.charCodeAt(oldLen - 1 - suf16) === next.charCodeAt(newLen - 1 - suf16)
    ) {
      suf16++;
    }
    return oldLen - pre16 - suf16 + (newLen - pre16 - suf16);
  }

  applyOps(ops) {
    if (!ops || !ops.length) return 0;
    this._cachedText = null;
    this._cursorUtf16 = 0;
    this._cursorNodeIdx = -1;
    let applied = 0;
    let i = 0;

    while (i < ops.length) {
      const op = ops[i];
      // Fast path: splice contiguous causal-chain insertions in O(N + M) when no ops are pending.
      if (
        this.pending.length === 0 &&
        op &&
        op.op === "insert" &&
        !this._hasWireId(op.id)
      ) {
        if (this.applyOp(op)) {
          applied++;
          let prevClock = Number(op.id.clock);
          let prevSite = String(op.id.site);
          const insertBase = this.lastIdx + 1;
          let curDepth = this.nodes[this.lastIdx].depth;
          const chainNodes = [];
          i++;

          while (i < ops.length && this.pending.length === 0) {
            const nextOp = ops[i];
            if (
              nextOp &&
              nextOp.op === "insert" &&
              nextOp.after &&
              Number(nextOp.after.clock) === prevClock &&
              String(nextOp.after.site) === prevSite
            ) {
              if (this._hasWireId(nextOp.id)) break;
              const nextClock = Number(nextOp.id.clock);
              const nextSite = String(nextOp.id.site);
              const nextSiteIdx = this._internSite(nextSite);
              const nextUid = makeUid(nextClock, nextSiteIdx);
              curDepth += 1;
              if (nextClock > this.clock) this.clock = nextClock;
              this.uidToIdx.set(nextUid, insertBase + chainNodes.length);
              chainNodes.push({
                clock: nextClock,
                siteIdx: nextSiteIdx,
                uid: nextUid,
                ch: nextOp.ch,
                deleted: false,
                depth: curDepth,
              });
              prevClock = nextClock;
              prevSite = nextSite;
              applied++;
              i++;
            } else {
              break;
            }
          }

          if (chainNodes.length > 0) {
            if (insertBase < this.nodes.length) this.indexDirty = true;
            spliceInsertNodes(this.nodes, insertBase, chainNodes);
            this.lastIdx = insertBase + chainNodes.length - 1;
            this._cachedText = null;
          }
          continue;
        }
        i++;
        continue;
      }

      if (this.applyOp(op)) applied++;
      i++;
    }
    return applied;
  }

  applyOp(op) {
    if (!op) return false;
    if (op.op === "insert") {
      if (this._hasWireId(op.id)) return false;

      let startScan = 0;
      let targetDepth = 1;
      if (op.after) {
        const pIdx = this._findNodeIndex(op.after);
        if (pIdx === -1) {
          this.pending.push(op);
          return false;
        }
        startScan = pIdx + 1;
        targetDepth = this.nodes[pIdx].depth + 1;
      }

      const opClock = Number(op.id.clock);
      const opSite = String(op.id.site);
      let idx = startScan;
      while (idx < this.nodes.length) {
        const curD = this.nodes[idx].depth;
        if (curD < targetDepth) break;
        if (curD === targetDepth) {
          if (this._cmpNodeWithWire(this.nodes[idx], opClock, opSite) > 0) idx++;
          else break;
        } else {
          idx++;
        }
      }

      const siteIdx = this._internSite(opSite);
      const uid = makeUid(opClock, siteIdx);
      if (opClock > this.clock) this.clock = opClock;
      if (idx < this.nodes.length) this.indexDirty = true;
      this.uidToIdx.set(uid, idx);
      this.nodes.splice(idx, 0, {
        clock: opClock,
        siteIdx,
        uid,
        ch: op.ch,
        deleted: false,
        depth: targetDepth,
      });
      this.lastIdx = idx;
      this._cachedText = null;
      this._cursorUtf16 = 0;
      this._cursorNodeIdx = -1;
      this._drainPending();
      return true;
    }

    if (op.op === "delete") {
      const idx = this._findNodeIndex(op.target);
      if (idx !== -1) {
        const changed = !this.nodes[idx].deleted;
        if (changed) {
          this.nodes[idx].deleted = true;
          this._cachedText = null;
          this._cursorUtf16 = 0;
          this._cursorNodeIdx = -1;
        }
        return changed;
      }
      this.pending.push(op);
      return false;
    }
    return false;
  }

  _drainPending() {
    if (!this.pending.length) return;
    while (this.pending.length) {
      let progressed = false;
      const batch = this.pending.splice(0, this.pending.length);
      for (const op of batch) {
        if (op.op === "insert" && op.after && !this._hasWireId(op.after)) {
          this.pending.push(op);
        } else if (op.op === "delete" && !this._hasWireId(op.target)) {
          this.pending.push(op);
        } else if (this.applyOp(op)) {
          progressed = true;
        }
      }
      if (!progressed) break;
    }
  }

  localEditToText(site, newText) {
    const oldText = this.text();
    const next = newText || "";
    if (oldText === next) return [];

    const siteStr = String(site ?? "0");
    const siteIdx = this._internSite(siteStr);
    const oldLen = oldText.length;
    const newLen = next.length;
    const minLen = oldLen < newLen ? oldLen : newLen;

    let pre16 = 0;
    while (pre16 < minLen && oldText.charCodeAt(pre16) === next.charCodeAt(pre16)) {
      pre16++;
    }
    if (pre16 > 0) {
      const c = oldText.charCodeAt(pre16 - 1);
      if (c >= 0xd800 && c <= 0xdbff) pre16--;
    }

    let suf16 = 0;
    const maxSuf = minLen - pre16;
    while (
      suf16 < maxSuf &&
      oldText.charCodeAt(oldLen - 1 - suf16) === next.charCodeAt(newLen - 1 - suf16)
    ) {
      suf16++;
    }
    if (suf16 > 0) {
      const c = oldText.charCodeAt(oldLen - suf16);
      if (c >= 0xdc00 && c <= 0xdfff) suf16--;
    }

    const delEnd16 = oldLen - suf16;
    const ops = [];
    const nodesLen = this.nodes.length;
    let utf16Pos = 0;
    let prevVisIdx = -1;
    let scan = 0;

    if (
      this._cursorNodeIdx >= 0 &&
      this._cursorNodeIdx < nodesLen &&
      !this.nodes[this._cursorNodeIdx].deleted &&
      this._cursorUtf16 <= pre16
    ) {
      prevVisIdx = this._cursorNodeIdx;
      utf16Pos = this._cursorUtf16;
      scan = this._cursorNodeIdx + 1;
    }

    while (scan < nodesLen && utf16Pos < pre16) {
      const nd = this.nodes[scan];
      if (!nd.deleted) {
        prevVisIdx = scan;
        utf16Pos += nd.ch.length;
      }
      scan++;
    }

    while (scan < nodesLen && utf16Pos < delEnd16) {
      const nd = this.nodes[scan];
      if (!nd.deleted) {
        utf16Pos += nd.ch.length;
        nd.deleted = true;
        this.lastIdx = scan;
        ops.push({
          op: "delete",
          target: { clock: nd.clock, site: this.sites[nd.siteIdx] || "0" },
        });
      }
      scan++;
    }

    const insSlice = next.slice(pre16, newLen - suf16);
    const insChars = splitCodePoints(insSlice);

    if (insChars.length > 0) {
      let insertAt = 0;
      let curDepth = 0;
      let prevId = null;
      if (prevVisIdx >= 0) {
        const pNode = this.nodes[prevVisIdx];
        insertAt = prevVisIdx + 1;
        curDepth = pNode.depth;
        prevId = { clock: pNode.clock, site: this.sites[pNode.siteIdx] || "0" };
      }

      const newNodes = new Array(insChars.length);
      for (let m = 0; m < insChars.length; m++) {
        this.clock += 1;
        curDepth += 1;
        const clock = this.clock;
        const uid = makeUid(clock, siteIdx);
        const id = { clock, site: siteStr };
        this.uidToIdx.set(uid, insertAt + m);
        ops.push({ op: "insert", id, after: prevId, ch: insChars[m] });
        newNodes[m] = {
          clock,
          siteIdx,
          uid,
          ch: insChars[m],
          deleted: false,
          depth: curDepth,
        };
        prevId = id;
      }
      if (insertAt < this.nodes.length) this.indexDirty = true;
      spliceInsertNodes(this.nodes, insertAt, newNodes);
      this.lastIdx = insertAt + newNodes.length - 1;
    }

    if (this.pending.length > 0) {
      this._cachedText = null;
      this._cursorUtf16 = 0;
      this._cursorNodeIdx = -1;
      this._drainPending();
    } else {
      this._cachedText = next;
      if (insChars.length > 0) {
        this._cursorNodeIdx = this.lastIdx;
        this._cursorUtf16 = pre16 + insSlice.length;
      } else {
        this._cursorNodeIdx = prevVisIdx;
        this._cursorUtf16 = pre16;
      }
    }

    return ops;
  }

  queueOfflineOps(ops) {
    if (ops?.length) spliceInsertNodes(this.offlineQueue, this.offlineQueue.length, ops);
  }

  drainOfflineOps() {
    return this.offlineQueue.splice(0, this.offlineQueue.length);
  }
}
