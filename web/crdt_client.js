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
    this.pending = [];
    this.offlineQueue = [];
  }

  fromInitialText(text) {
    this.nodes = [];
    this.seen.clear();
    this.pending = [];
    this.clock = 0;
    const chars = Array.from(text || "");
    for (let i = 0; i < chars.length; i++) {
      this.clock += 1;
      const id = { clock: this.clock, site: "0" };
      this.seen.add(opKey(id));
      this.nodes.push({
        id,
        ch: chars[i],
        deleted: false,
        depth: i + 1,
      });
    }
  }

  loadSnapshot(snap) {
    if (!snap || !Array.isArray(snap.nodes)) return;
    this.nodes = snap.nodes.map((n) => ({
      id: { clock: Number(n.id.clock), site: String(n.id.site) },
      ch: n.ch,
      deleted: Boolean(n.deleted),
      depth: Number(n.depth || 1),
    }));
    this.clock = Number(snap.clock || 0);
    this.seen.clear();
    for (const n of this.nodes) {
      if (n.id.clock > this.clock) this.clock = n.id.clock;
      this.seen.add(opKey(n.id));
    }
    this.pending = [];
  }

  text() {
    let out = "";
    for (let i = 0; i < this.nodes.length; i++) {
      if (!this.nodes[i].deleted) out += this.nodes[i].ch;
    }
    return out;
  }

  applyOps(ops) {
    let applied = 0;
    for (const op of ops || []) {
      if (this.applyOp(op)) applied++;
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
        let pIdx = -1;
        for (let i = 0; i < this.nodes.length; i++) {
          if (opKey(this.nodes[i].id) === pKey) {
            pIdx = i;
            break;
          }
        }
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
      this.seen.add(k);
      this.nodes.splice(idx, 0, {
        id: { clock: op.id.clock, site: op.id.site },
        ch: op.ch,
        deleted: false,
        depth: targetDepth,
      });
      this._drainPending();
      return true;
    }

    if (op.op === "delete") {
      const tKey = opKey(op.target);
      for (let i = 0; i < this.nodes.length; i++) {
        if (opKey(this.nodes[i].id) === tKey) {
          const changed = !this.nodes[i].deleted;
          this.nodes[i].deleted = true;
          return changed;
        }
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
      ops.push({ op: "delete", target });
    }

    let prevId = pre === 0 ? null : { ...this.nodes[visIndices[pre - 1]].id };
    for (const ch of insChars) {
      this.clock += 1;
      const id = { clock: this.clock, site };
      const op = { op: "insert", id, after: prevId, ch };
      this.applyOp(op);
      prevId = id;
      ops.push(op);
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
