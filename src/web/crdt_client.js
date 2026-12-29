// Deterministic Character-Level RGA (Replicated Growable Array) CRDT Client
// Matches `src/crdt.rs` pre-order causal-tree ordering & tombstone semantics 1:1.

function opKey(id) {
  return `${id.clock}:${id.site}`;
}

function cmpOpId(a, b) {
  if (a.clock !== b.clock) return a.clock - b.clock;
  return a.site < b.site ? -1 : a.site > b.site ? 1 : 0;
}

export class CrdtClientDoc {
  constructor() {
    this.nodes = [];
    this.clock = 0;
    this.seen = new Set();
    this.keyToIdx = new Map();
    this.indexDirty = false;
    this.pending = [];
    this.offlineQueue = [];
    this.lastIdx = 0;
  }

  fromInitialText(text) {
    const chars = Array.from(text || "");
    this.nodes = new Array(chars.length);
    this.seen.clear();
    this.keyToIdx.clear();
    this.indexDirty = false;
    this.pending = [];
    this.clock = 0;
    this.lastIdx = 0;
    for (let i = 0; i < chars.length; i++) {
      this.clock += 1;
      const id = { clock: this.clock, site: "0" };
      const key = `${this.clock}:0`;
      this.seen.add(key);
      this.keyToIdx.set(key, i);
      this.nodes[i] = {
        id,
        key,
        ch: chars[i],
        deleted: false,
        depth: i + 1,
      };
    }
  }

  _rebuildIndex() {
    this.keyToIdx.clear();
    for (let i = 0; i < this.nodes.length; i++) {
      this.keyToIdx.set(this.nodes[i].key, i);
    }
    this.indexDirty = false;
  }

  loadSnapshot(snap) {
    if (!snap) return;
    if (Array.isArray(snap.compact_nodes)) {
      const sites = Array.isArray(snap.sites) && snap.sites.length ? snap.sites : ["0"];
      this.seen.clear();
      this.keyToIdx.clear();
      this.indexDirty = false;
      this.clock = Number(snap.clock || 0);
      this.nodes = snap.compact_nodes.map((tuple, idx) => {
        const clock = Number(tuple[0]);
        const site = String(sites[Number(tuple[1])] ?? "0");
        const id = { clock, site };
        const key = opKey(id);
        if (clock > this.clock) this.clock = clock;
        this.seen.add(key);
        this.keyToIdx.set(key, idx);
        return {
          id,
          key,
          ch: String(tuple[2] ?? ""),
          deleted: Boolean(tuple[3]),
          depth: Number(tuple[4] || 1),
        };
      });
      this.pending = [];
      this.lastIdx = 0;
      return;
    }
    if (!Array.isArray(snap.nodes)) return;
    this.seen.clear();
    this.keyToIdx.clear();
    this.indexDirty = false;
    this.clock = Number(snap.clock || 0);
    this.nodes = snap.nodes.map((n, idx) => {
      const id = { clock: Number(n.id.clock), site: String(n.id.site) };
      const key = opKey(id);
      if (id.clock > this.clock) this.clock = id.clock;
      this.seen.add(key);
      this.keyToIdx.set(key, idx);
      return {
        id,
        key,
        ch: n.ch,
        deleted: Boolean(n.deleted),
        depth: Number(n.depth || 1),
      };
    });
    this.pending = [];
    this.lastIdx = 0;
  }

  _findNodeIndex(targetKey, targetId) {
    const len = this.nodes.length;
    if (len === 0) return -1;

    const hints = [this.lastIdx, this.lastIdx + 1, this.lastIdx - 1];
    for (let h = 0; h < hints.length; h++) {
      const idx = hints[h];
      if (idx >= 0 && idx < len && this.nodes[idx].key === targetKey) {
        this.lastIdx = idx;
        return idx;
      }
    }
    if (targetId && targetId.site === "0" && targetId.clock >= 1) {
      const guess = Math.min(len - 1, targetId.clock - 1);
      if (this.nodes[guess].key === targetKey) {
        this.lastIdx = guess;
        return guess;
      }
    }
    const mapped = this.keyToIdx.get(targetKey);
    if (mapped !== undefined && mapped < len && this.nodes[mapped].key === targetKey) {
      this.lastIdx = mapped;
      return mapped;
    }
    if (this.indexDirty) {
      this._rebuildIndex();
      const refreshed = this.keyToIdx.get(targetKey);
      if (refreshed !== undefined) {
        this.lastIdx = refreshed;
        return refreshed;
      }
    }
    return -1;
  }

  text() {
    const parts = [];
    for (let i = 0; i < this.nodes.length; i++) {
      if (!this.nodes[i].deleted) parts.push(this.nodes[i].ch);
    }
    return parts.join("");
  }

  applyOps(ops) {
    if (!ops || !ops.length) return 0;
    let applied = 0;
    let i = 0;

    while (i < ops.length) {
      const op = ops[i];
      // Fast path: splice contiguous causal-chain insertions in O(N + M) when no ops are pending.
      if (
        this.pending.length === 0 &&
        op &&
        op.op === "insert" &&
        !this.seen.has(opKey(op.id))
      ) {
        if (this.applyOp(op)) {
          applied++;
          let prevKey = opKey(op.id);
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
              opKey(nextOp.after) === prevKey
            ) {
              const nextKey = opKey(nextOp.id);
              if (this.seen.has(nextKey)) break;
              curDepth += 1;
              if (nextOp.id.clock > this.clock) this.clock = nextOp.id.clock;
              this.seen.add(nextKey);
              this.keyToIdx.set(nextKey, insertBase + chainNodes.length);
              chainNodes.push({
                id: { clock: nextOp.id.clock, site: nextOp.id.site },
                key: nextKey,
                ch: nextOp.ch,
                deleted: false,
                depth: curDepth,
              });
              prevKey = nextKey;
              applied++;
              i++;
            } else {
              break;
            }
          }

          if (chainNodes.length > 0) {
            if (insertBase < this.nodes.length) this.indexDirty = true;
            this.nodes.splice(insertBase, 0, ...chainNodes);
            this.lastIdx = insertBase + chainNodes.length - 1;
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
      const k = opKey(op.id);
      if (this.seen.has(k)) return false;

      let startScan = 0;
      let targetDepth = 1;
      if (op.after) {
        const pKey = opKey(op.after);
        const pIdx = this._findNodeIndex(pKey, op.after);
        if (pIdx === -1) {
          this.pending.push(op);
          return false;
        }
        startScan = pIdx + 1;
        targetDepth = this.nodes[pIdx].depth + 1;
      }

      let idx = startScan;
      while (idx < this.nodes.length) {
        const curD = this.nodes[idx].depth;
        if (curD < targetDepth) break;
        if (curD === targetDepth) {
          if (cmpOpId(this.nodes[idx].id, op.id) > 0) idx++;
          else break;
        } else {
          idx++;
        }
      }

      if (op.id.clock > this.clock) this.clock = op.id.clock;
      if (idx < this.nodes.length) this.indexDirty = true;
      this.seen.add(k);
      this.keyToIdx.set(k, idx);
      this.nodes.splice(idx, 0, {
        id: { clock: op.id.clock, site: op.id.site },
        key: k,
        ch: op.ch,
        deleted: false,
        depth: targetDepth,
      });
      this.lastIdx = idx;
      this._drainPending();
      return true;
    }

    if (op.op === "delete") {
      const tKey = opKey(op.target);
      const idx = this._findNodeIndex(tKey, op.target);
      if (idx !== -1) {
        const changed = !this.nodes[idx].deleted;
        this.nodes[idx].deleted = true;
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
        if (op.op === "insert" && op.after && !this.seen.has(opKey(op.after))) {
          this.pending.push(op);
        } else if (op.op === "delete" && !this.seen.has(opKey(op.target))) {
          this.pending.push(op);
        } else if (this.applyOp(op)) {
          progressed = true;
        }
      }
      if (!progressed) break;
    }
  }

  localEditToText(site, newText) {
    const visIndices = [];
    const oldChars = [];
    for (let i = 0; i < this.nodes.length; i++) {
      if (!this.nodes[i].deleted) {
        visIndices.push(i);
        oldChars.push(this.nodes[i].ch);
      }
    }
    const newChars = Array.from(newText || "");

    let pre = 0;
    while (pre < oldChars.length && pre < newChars.length && oldChars[pre] === newChars[pre]) {
      pre++;
    }
    let suf = 0;
    while (
      pre + suf < oldChars.length &&
      pre + suf < newChars.length &&
      oldChars[oldChars.length - 1 - suf] === newChars[newChars.length - 1 - suf]
    ) {
      suf++;
    }

    const delCount = oldChars.length - pre - suf;
    const insChars = newChars.slice(pre, newChars.length - suf);
    const ops = [];

    for (let k = 0; k < delCount; k++) {
      const nIdx = visIndices[pre + k];
      const target = { ...this.nodes[nIdx].id };
      this.nodes[nIdx].deleted = true;
      this.lastIdx = nIdx;
      ops.push({ op: "delete", target });
    }

    if (insChars.length > 0) {
      let insertAt = 0;
      let curDepth = 0;
      let prevId = null;
      if (pre > 0) {
        const pIdx = visIndices[pre - 1];
        insertAt = pIdx + 1;
        curDepth = this.nodes[pIdx].depth;
        prevId = { ...this.nodes[pIdx].id };
      }

      const newNodes = new Array(insChars.length);
      for (let m = 0; m < insChars.length; m++) {
        this.clock += 1;
        curDepth += 1;
        const id = { clock: this.clock, site };
        const key = opKey(id);
        this.seen.add(key);
        this.keyToIdx.set(key, insertAt + m);
        ops.push({ op: "insert", id, after: prevId, ch: insChars[m] });
        newNodes[m] = {
          id,
          key,
          ch: insChars[m],
          deleted: false,
          depth: curDepth,
        };
        prevId = id;
      }
      if (insertAt < this.nodes.length) this.indexDirty = true;
      this.nodes.splice(insertAt, 0, ...newNodes);
      this.lastIdx = insertAt + newNodes.length - 1;
      this._drainPending();
    }

    return ops;
  }

  queueOfflineOps(ops) {
    if (ops?.length) this.offlineQueue.push(...ops);
  }

  drainOfflineOps() {
    return this.offlineQueue.splice(0, this.offlineQueue.length);
  }
}
