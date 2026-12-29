use serde::ser::SerializeStruct;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::cmp::Ordering;
use std::collections::HashMap;

/// Unique Lamport identifier for a character inside the RGA CRDT sequence (wire representation).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct OpId {
    pub clock: u64,
    pub site: String,
}

impl PartialOrd for OpId {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for OpId {
    fn cmp(&self, other: &Self) -> Ordering {
        self.clock
            .cmp(&other.clock)
            .then_with(|| self.site.cmp(&other.site))
    }
}

/// Zero-allocation interned `OpId` storing a 16-bit index into `CrdtDoc::sites`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CompactOpId {
    pub clock: u64,
    pub site_idx: u16,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum CrdtOp {
    Insert {
        id: OpId,
        after: Option<OpId>,
        ch: char,
    },
    Delete {
        target: OpId,
    },
}

/// Public materialized node representation (also used for legacy v1/v2 checkpoint deserialization).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CrdtNode {
    pub id: OpId,
    pub ch: char,
    pub deleted: bool,
    pub depth: u32,
}

/// Compact `Copy` in-memory RGA character node (24 bytes, zero heap allocations).
#[derive(Debug, Clone, Copy)]
pub struct CompactCrdtNode {
    pub id: CompactOpId,
    pub ch: char,
    pub deleted: bool,
    pub depth: u32,
}

/// Deterministic Character-Level RGA (Replicated Growable Array) CRDT with interned `Copy` site IDs,
/// `O(1)` amortized `CompactOpId -> index` lookup, out-of-order causal buffering, and quiescent
/// tombstone compaction.
#[derive(Debug, Clone)]
pub struct CrdtDoc {
    pub sites: Vec<String>,
    pub nodes: Vec<CompactCrdtNode>,
    pub clock: u64,
    site_to_idx: HashMap<String, u16>,
    pos_hint: HashMap<CompactOpId, usize>,
    index_dirty: bool,
    pending: Vec<CrdtOp>,
    last_idx: usize,
}

impl Default for CrdtDoc {
    fn default() -> Self {
        let mut site_to_idx = HashMap::with_capacity(4);
        site_to_idx.insert("0".to_string(), 0);
        Self {
            sites: vec!["0".to_string()],
            nodes: Vec::new(),
            clock: 0,
            site_to_idx,
            pos_hint: HashMap::new(),
            index_dirty: false,
            pending: Vec::new(),
            last_idx: 0,
        }
    }
}

struct CompactNodesSerializer<'a>(&'a [CompactCrdtNode]);

impl Serialize for CompactNodesSerializer<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeSeq;
        let mut seq = serializer.serialize_seq(Some(self.0.len()))?;
        for n in self.0 {
            seq.serialize_element(&(
                n.id.clock,
                n.id.site_idx,
                n.ch,
                u8::from(n.deleted),
                n.depth,
            ))?;
        }
        seq.end()
    }
}

impl Serialize for CrdtDoc {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut st = serializer.serialize_struct("CrdtDoc", 3)?;
        st.serialize_field("clock", &self.clock)?;
        st.serialize_field("sites", &self.sites)?;
        st.serialize_field("compact_nodes", &CompactNodesSerializer(&self.nodes))?;
        st.end()
    }
}

type CompactNodeTuple = (u64, u16, char, u8, u32);

#[derive(Deserialize)]
struct CrdtDocWire {
    #[serde(default)]
    clock: u64,
    #[serde(default)]
    sites: Vec<String>,
    #[serde(default)]
    compact_nodes: Option<Vec<CompactNodeTuple>>,
    #[serde(default)]
    nodes: Option<Vec<CrdtNode>>,
}

impl<'de> Deserialize<'de> for CrdtDoc {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let wire = CrdtDocWire::deserialize(deserializer)?;
        let mut doc = CrdtDoc {
            clock: wire.clock,
            ..CrdtDoc::default()
        };

        if let Some(compact) = wire.compact_nodes {
            if !wire.sites.is_empty() {
                doc.sites.clear();
                doc.site_to_idx.clear();
                for s in wire.sites {
                    let _ = doc.intern_site(&s);
                }
            }
            doc.nodes.reserve(compact.len());
            for (clock, site_idx, ch, deleted_flag, depth) in compact {
                let valid_idx = if (site_idx as usize) < doc.sites.len() {
                    site_idx
                } else {
                    0
                };
                if clock > doc.clock {
                    doc.clock = clock;
                }
                doc.nodes.push(CompactCrdtNode {
                    id: CompactOpId {
                        clock,
                        site_idx: valid_idx,
                    },
                    ch,
                    deleted: deleted_flag != 0,
                    depth,
                });
            }
            doc.rebuild_index();
            return Ok(doc);
        }

        if let Some(legacy_nodes) = wire.nodes {
            doc.nodes.reserve(legacy_nodes.len());
            for ln in legacy_nodes {
                let site_idx = doc.intern_site(&ln.id.site);
                if ln.id.clock > doc.clock {
                    doc.clock = ln.id.clock;
                }
                doc.nodes.push(CompactCrdtNode {
                    id: CompactOpId {
                        clock: ln.id.clock,
                        site_idx,
                    },
                    ch: ln.ch,
                    deleted: ln.deleted,
                    depth: ln.depth,
                });
            }
            doc.rebuild_index();
        }

        Ok(doc)
    }
}

impl CrdtDoc {
    pub fn new() -> Self {
        Self::default()
    }

    /// Build a deterministic genesis CRDT state from an initial plain-text string
    /// with zero per-character heap allocations.
    pub fn from_initial_text(text: &str) -> Self {
        let char_count = text.chars().count();
        let mut doc = Self::default();
        doc.nodes.reserve(char_count);
        doc.pos_hint.reserve(char_count);
        let mut clock = 0u64;
        for (idx, ch) in text.chars().enumerate() {
            clock += 1;
            let cid = CompactOpId { clock, site_idx: 0 };
            doc.pos_hint.insert(cid, idx);
            doc.nodes.push(CompactCrdtNode {
                id: cid,
                ch,
                deleted: false,
                depth: (idx as u32) + 1,
            });
        }
        doc.clock = clock;
        doc
    }

    fn intern_site(&mut self, site: &str) -> u16 {
        if site == "0"
            && let Some(first) = self.sites.first()
            && first == "0"
        {
            return 0;
        }
        if let Some(&idx) = self.site_to_idx.get(site) {
            return idx;
        }
        let next = self.sites.len().min(u16::MAX as usize) as u16;
        let owned = site.to_string();
        self.sites.push(owned.clone());
        self.site_to_idx.insert(owned, next);
        next
    }

    fn lookup_site_idx(&self, site: &str) -> Option<u16> {
        if site == "0"
            && let Some(first) = self.sites.first()
            && first == "0"
        {
            return Some(0);
        }
        self.site_to_idx.get(site).copied()
    }

    fn site_str(&self, site_idx: u16) -> &str {
        self.sites
            .get(site_idx as usize)
            .map(String::as_str)
            .unwrap_or("0")
    }

    fn to_wire_id(&self, cid: CompactOpId) -> OpId {
        OpId {
            clock: cid.clock,
            site: self.site_str(cid.site_idx).to_string(),
        }
    }

    fn to_compact_existing(&self, id: &OpId) -> Option<CompactOpId> {
        let site_idx = self.lookup_site_idx(&id.site)?;
        Some(CompactOpId {
            clock: id.clock,
            site_idx,
        })
    }

    fn intern_wire_id(&mut self, id: &OpId) -> CompactOpId {
        let site_idx = self.intern_site(&id.site);
        CompactOpId {
            clock: id.clock,
            site_idx,
        }
    }

    fn cmp_compact_id(&self, a: CompactOpId, b: CompactOpId) -> Ordering {
        a.clock.cmp(&b.clock).then_with(|| {
            if a.site_idx == b.site_idx {
                Ordering::Equal
            } else {
                self.site_str(a.site_idx).cmp(self.site_str(b.site_idx))
            }
        })
    }

    fn contains_wire_id(&self, id: &OpId) -> bool {
        self.to_compact_existing(id)
            .is_some_and(|cid| self.pos_hint.contains_key(&cid))
    }

    pub fn rebuild_index(&mut self) {
        self.site_to_idx.clear();
        for (i, s) in self.sites.iter().enumerate() {
            if i <= u16::MAX as usize {
                self.site_to_idx.insert(s.clone(), i as u16);
            }
        }
        self.pos_hint.clear();
        self.pos_hint.reserve(self.nodes.len());
        for (idx, n) in self.nodes.iter().enumerate() {
            if n.id.clock > self.clock {
                self.clock = n.id.clock;
            }
            self.pos_hint.insert(n.id, idx);
        }
        self.index_dirty = false;
    }

    fn ensure_initialized(&mut self) {
        if self.pos_hint.len() != self.nodes.len() {
            self.rebuild_index();
        }
    }

    /// Locate `target` in `self.nodes` in `O(1)` amortized time using cursor locality,
    /// genesis offset prediction, and the `CompactOpId -> index` hash table.
    fn find_node_index(&mut self, target: &OpId) -> Option<usize> {
        let cid = self.to_compact_existing(target)?;
        self.find_compact_index(cid)
    }

    fn find_compact_index(&mut self, target: CompactOpId) -> Option<usize> {
        let len = self.nodes.len();
        if len == 0 {
            return None;
        }
        for candidate in [
            self.last_idx,
            self.last_idx.saturating_add(1),
            self.last_idx.saturating_sub(1),
        ] {
            if candidate < len && self.nodes[candidate].id == target {
                self.last_idx = candidate;
                return Some(candidate);
            }
        }
        if target.site_idx == 0 && target.clock >= 1 {
            let genesis_guess = (target.clock as usize - 1).min(len - 1);
            if self.nodes[genesis_guess].id == target {
                self.last_idx = genesis_guess;
                return Some(genesis_guess);
            }
        }
        let hint = *self.pos_hint.get(&target)?;
        if hint < len && self.nodes[hint].id == target {
            self.last_idx = hint;
            return Some(hint);
        }
        // An earlier splice shifted right-hand indices; refresh `pos_hint` once so all
        // subsequent non-local lookups hit in O(1).
        if self.index_dirty {
            self.rebuild_index();
            if let Some(&exact) = self.pos_hint.get(&target) {
                self.last_idx = exact;
                return Some(exact);
            }
        }
        None
    }

    pub fn text(&self) -> String {
        let mut out = String::with_capacity(self.nodes.len());
        for n in &self.nodes {
            if !n.deleted {
                out.push(n.ch);
            }
        }
        out
    }

    pub fn tombstone_count(&self) -> usize {
        self.nodes.iter().filter(|n| n.deleted).count()
    }

    /// Materialize wire-compatible `CrdtNode` records on demand for diagnostics or inspection.
    pub fn materialize_nodes(&self) -> Vec<CrdtNode> {
        self.nodes
            .iter()
            .map(|n| CrdtNode {
                id: self.to_wire_id(n.id),
                ch: n.ch,
                deleted: n.deleted,
                depth: n.depth,
            })
            .collect()
    }

    /// Reclaim deleted tombstone nodes when the document is causally quiescent (`pending` empty),
    /// preserving surviving node IDs and clamping pre-order depths so memory stays `O(Visible)`.
    pub fn compact_tombstones(&mut self) -> usize {
        if !self.pending.is_empty() {
            return 0;
        }
        let before = self.nodes.len();
        self.nodes.retain(|n| !n.deleted);
        let removed = before.saturating_sub(self.nodes.len());
        if removed > 0 {
            let mut prev_depth = 0u32;
            for n in &mut self.nodes {
                n.depth = n.depth.clamp(1, prev_depth.saturating_add(1));
                prev_depth = n.depth;
            }
            self.last_idx = 0;
            self.rebuild_index();
        }
        removed
    }

    pub fn apply_ops(&mut self, ops: &[CrdtOp]) -> usize {
        self.ensure_initialized();
        let mut applied = 0usize;
        let mut i = 0usize;
        while i < ops.len() {
            if self.pending.is_empty()
                && let CrdtOp::Insert {
                    ref id,
                    ref after,
                    ch,
                } = ops[i]
                && !self.contains_wire_id(id)
            {
                let first_op = CrdtOp::Insert {
                    id: id.clone(),
                    after: after.clone(),
                    ch,
                };
                if self.apply_op(first_op) {
                    applied += 1;
                    let mut prev_id = id.clone();
                    let insert_base = self.last_idx + 1;
                    let mut cur_depth = self.nodes[self.last_idx].depth;
                    let mut chain_nodes = Vec::new();
                    i += 1;

                    while i < ops.len() && self.pending.is_empty() {
                        if let CrdtOp::Insert {
                            id: ref next_id,
                            after: Some(ref parent_id),
                            ch: next_ch,
                        } = ops[i]
                            && parent_id == &prev_id
                            && !self.contains_wire_id(next_id)
                        {
                            cur_depth = cur_depth.saturating_add(1);
                            if next_id.clock > self.clock {
                                self.clock = next_id.clock;
                            }
                            let next_cid = self.intern_wire_id(next_id);
                            let provisional_idx = insert_base + chain_nodes.len();
                            self.pos_hint.insert(next_cid, provisional_idx);
                            chain_nodes.push(CompactCrdtNode {
                                id: next_cid,
                                ch: next_ch,
                                deleted: false,
                                depth: cur_depth,
                            });
                            prev_id = next_id.clone();
                            applied += 1;
                            i += 1;
                        } else {
                            break;
                        }
                    }

                    if !chain_nodes.is_empty() {
                        let chain_len = chain_nodes.len();
                        if insert_base < self.nodes.len() {
                            self.index_dirty = true;
                        }
                        self.nodes.splice(insert_base..insert_base, chain_nodes);
                        self.last_idx = insert_base + chain_len - 1;
                    }
                    continue;
                }
                i += 1;
                continue;
            }

            if self.apply_op(ops[i].clone()) {
                applied += 1;
            }
            i += 1;
        }
        applied
    }

    pub fn apply_op(&mut self, op: CrdtOp) -> bool {
        self.ensure_initialized();
        match op {
            CrdtOp::Insert { id, after, ch } => {
                if self.contains_wire_id(&id) {
                    return false;
                }
                let (start_scan, target_depth) = match &after {
                    None => (0usize, 1u32),
                    Some(parent_id) => {
                        let Some(p_idx) = self.find_node_index(parent_id) else {
                            self.pending.push(CrdtOp::Insert { id, after, ch });
                            return false;
                        };
                        (p_idx + 1, self.nodes[p_idx].depth.saturating_add(1))
                    }
                };

                let cid = self.intern_wire_id(&id);

                // Pre-order RGA causal-tree scan: skip higher-priority concurrent siblings and their subtrees
                let mut idx = start_scan;
                while idx < self.nodes.len() {
                    let cur_d = self.nodes[idx].depth;
                    if cur_d < target_depth {
                        break;
                    }
                    if cur_d == target_depth {
                        if self.cmp_compact_id(self.nodes[idx].id, cid) == Ordering::Greater {
                            idx += 1;
                        } else {
                            break;
                        }
                    } else {
                        idx += 1;
                    }
                }

                if cid.clock > self.clock {
                    self.clock = cid.clock;
                }
                if idx < self.nodes.len() {
                    self.index_dirty = true;
                }
                self.pos_hint.insert(cid, idx);
                self.nodes.insert(
                    idx,
                    CompactCrdtNode {
                        id: cid,
                        ch,
                        deleted: false,
                        depth: target_depth,
                    },
                );
                self.last_idx = idx;
                self.drain_pending();
                true
            }
            CrdtOp::Delete { target } => {
                if let Some(idx) = self.find_node_index(&target) {
                    let changed = !self.nodes[idx].deleted;
                    self.nodes[idx].deleted = true;
                    changed
                } else {
                    if !self.pending.iter().any(|p| {
                        p == &CrdtOp::Delete {
                            target: target.clone(),
                        }
                    }) {
                        self.pending.push(CrdtOp::Delete { target });
                    }
                    false
                }
            }
        }
    }

    fn drain_pending(&mut self) {
        if self.pending.is_empty() {
            return;
        }
        loop {
            let mut progressed = false;
            let batch = std::mem::take(&mut self.pending);
            for op in batch {
                match &op {
                    CrdtOp::Insert {
                        after: Some(pid), ..
                    } if !self.contains_wire_id(pid) => {
                        self.pending.push(op);
                    }
                    CrdtOp::Delete { target } if !self.contains_wire_id(target) => {
                        self.pending.push(op);
                    }
                    _ => {
                        if self.apply_op(op) {
                            progressed = true;
                        }
                    }
                }
            }
            if !progressed || self.pending.is_empty() {
                break;
            }
        }
    }

    /// Compute minimal character-level diff between current visible CRDT text and `new_text`,
    /// apply mutations locally as `site`, and return the compact delta `Vec<CrdtOp>`.
    pub fn local_edit_to_text(&mut self, site: &str, new_text: &str) -> Vec<CrdtOp> {
        self.ensure_initialized();
        let site_idx = self.intern_site(site);
        let visible_indices: Vec<usize> = self
            .nodes
            .iter()
            .enumerate()
            .filter(|(_, n)| !n.deleted)
            .map(|(i, _)| i)
            .collect();
        let old_chars: Vec<char> = visible_indices.iter().map(|&i| self.nodes[i].ch).collect();
        let new_chars: Vec<char> = new_text.chars().collect();

        let mut pre = 0usize;
        while pre < old_chars.len() && pre < new_chars.len() && old_chars[pre] == new_chars[pre] {
            pre += 1;
        }
        let mut suf = 0usize;
        while pre + suf < old_chars.len()
            && pre + suf < new_chars.len()
            && old_chars[old_chars.len() - 1 - suf] == new_chars[new_chars.len() - 1 - suf]
        {
            suf += 1;
        }

        let del_count = old_chars.len() - pre - suf;
        let ins_slice = &new_chars[pre..new_chars.len() - suf];
        let mut ops = Vec::with_capacity(del_count + ins_slice.len());

        for k in 0..del_count {
            let node_idx = visible_indices[pre + k];
            let target = self.to_wire_id(self.nodes[node_idx].id);
            self.nodes[node_idx].deleted = true;
            self.last_idx = node_idx;
            ops.push(CrdtOp::Delete { target });
        }

        if !ins_slice.is_empty() {
            let (insert_at, mut cur_depth, mut prev_wire_id) = if pre == 0 {
                (0usize, 0u32, None)
            } else {
                let p_idx = visible_indices[pre - 1];
                (
                    p_idx + 1,
                    self.nodes[p_idx].depth,
                    Some(self.to_wire_id(self.nodes[p_idx].id)),
                )
            };

            let mut new_nodes = Vec::with_capacity(ins_slice.len());
            for (offset, &ch) in ins_slice.iter().enumerate() {
                self.clock += 1;
                cur_depth = cur_depth.saturating_add(1);
                let cid = CompactOpId {
                    clock: self.clock,
                    site_idx,
                };
                let wire_id = OpId {
                    clock: self.clock,
                    site: site.to_string(),
                };
                self.pos_hint.insert(cid, insert_at + offset);
                ops.push(CrdtOp::Insert {
                    id: wire_id.clone(),
                    after: prev_wire_id,
                    ch,
                });
                new_nodes.push(CompactCrdtNode {
                    id: cid,
                    ch,
                    deleted: false,
                    depth: cur_depth,
                });
                prev_wire_id = Some(wire_id);
            }
            let ins_len = new_nodes.len();
            if insert_at < self.nodes.len() {
                self.index_dirty = true;
            }
            self.nodes.splice(insert_at..insert_at, new_nodes);
            self.last_idx = insert_at + ins_len - 1;
            self.drain_pending();
        }

        ops
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rga_crdt_converges_on_same_line_concurrent_edits_and_out_of_order_ops() {
        let initial = "INT. LAB - DAY\n\nNADIA\nSignal locked.\n";
        let mut alice = CrdtDoc::from_initial_text(initial);
        let mut bob = CrdtDoc::from_initial_text(initial);
        let mut carol = CrdtDoc::from_initial_text(initial);

        let alice_ops =
            alice.local_edit_to_text("alice", "INT. LAB - DAY\n\nNADIA\nSignal fully locked.\n");
        let bob_ops =
            bob.local_edit_to_text("bob", "INT. LAB - DAY\n\nNADIA\nSignal locked now.\n");

        assert!(!alice_ops.is_empty());
        assert!(!bob_ops.is_empty());

        alice.apply_ops(&bob_ops);
        bob.apply_ops(&alice_ops);

        let mut interleaved: Vec<CrdtOp> = Vec::new();
        for op in bob_ops.iter().rev() {
            interleaved.push(op.clone());
        }
        for op in alice_ops.iter().rev() {
            interleaved.push(op.clone());
        }
        carol.apply_ops(&interleaved);

        let final_text = alice.text();
        assert_eq!(final_text, bob.text());
        assert_eq!(final_text, carol.text());
        assert_eq!(
            final_text,
            "INT. LAB - DAY\n\nNADIA\nSignal fully locked now.\n"
        );
    }

    #[test]
    fn compact_json_roundtrip_legacy_migration_and_tombstone_gc() {
        let mut doc = CrdtDoc::from_initial_text("ABCDEF");
        let _ = doc.local_edit_to_text("writer_1", "ABXYZEF");
        assert_eq!(doc.tombstone_count(), 2);

        let compact_json = serde_json::to_string(&doc).unwrap();
        assert!(compact_json.contains("\"compact_nodes\""));
        let decoded: CrdtDoc = serde_json::from_str(&compact_json).unwrap();
        assert_eq!(decoded.text(), "ABXYZEF");

        // Legacy v1/v2 `nodes` JSON format must still deserialize seamlessly
        let legacy_json = r#"{"clock":3,"nodes":[{"id":{"clock":1,"site":"0"},"ch":"H","deleted":false,"depth":1},{"id":{"clock":2,"site":"0"},"ch":"X","deleted":true,"depth":2},{"id":{"clock":3,"site":"alice"},"ch":"I","deleted":false,"depth":3}]}"#;
        let mut legacy_doc: CrdtDoc = serde_json::from_str(legacy_json).unwrap();
        assert_eq!(legacy_doc.text(), "HI");
        assert_eq!(legacy_doc.tombstone_count(), 1);
        assert_eq!(legacy_doc.compact_tombstones(), 1);
        assert_eq!(legacy_doc.tombstone_count(), 0);
        assert_eq!(legacy_doc.text(), "HI");
    }
}
