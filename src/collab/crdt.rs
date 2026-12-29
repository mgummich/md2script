use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::collections::HashSet;

/// Unique Lamport identifier for a character inside the RGA CRDT sequence.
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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CrdtNode {
    pub id: OpId,
    pub ch: char,
    pub deleted: bool,
    pub depth: u32,
}

/// Deterministic Character-Level RGA (Replicated Growable Array) CRDT supporting
/// concurrent same-line character insertions, deletions, out-of-order causal buffering,
/// and offline-to-online delta merging.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CrdtDoc {
    pub nodes: Vec<CrdtNode>,
    pub clock: u64,
    #[serde(skip)]
    seen: HashSet<OpId>,
    #[serde(skip)]
    pending: Vec<CrdtOp>,
    #[serde(skip)]
    last_idx: usize,
}

impl CrdtDoc {
    pub fn new() -> Self {
        Self::default()
    }

    /// Build a deterministic genesis CRDT state from an initial plain-text string.
    pub fn from_initial_text(text: &str) -> Self {
        let mut nodes = Vec::with_capacity(text.chars().count());
        let mut seen = HashSet::with_capacity(text.chars().count());
        let mut clock = 0u64;
        for (idx, ch) in text.chars().enumerate() {
            clock += 1;
            let id = OpId {
                clock,
                site: "0".to_string(),
            };
            seen.insert(id.clone());
            nodes.push(CrdtNode {
                id,
                ch,
                deleted: false,
                depth: (idx as u32) + 1,
            });
        }
        Self {
            nodes,
            clock,
            seen,
            pending: Vec::new(),
            last_idx: 0,
        }
    }

    pub fn rebuild_index(&mut self) {
        self.seen.clear();
        for n in &self.nodes {
            if n.id.clock > self.clock {
                self.clock = n.id.clock;
            }
            self.seen.insert(n.id.clone());
        }
    }

    /// Locate `target` in `self.nodes` using `O(1)` locality/genesis probes before scanning.
    fn find_node_index(&mut self, target: &OpId) -> Option<usize> {
        let len = self.nodes.len();
        if len == 0 {
            return None;
        }
        for candidate in [
            self.last_idx,
            self.last_idx.saturating_add(1),
            self.last_idx.saturating_sub(1),
        ] {
            if candidate < len && &self.nodes[candidate].id == target {
                self.last_idx = candidate;
                return Some(candidate);
            }
        }
        if target.site == "0" && target.clock >= 1 {
            let genesis_guess = (target.clock as usize - 1).min(len - 1);
            if &self.nodes[genesis_guess].id == target {
                self.last_idx = genesis_guess;
                return Some(genesis_guess);
            }
        }
        let found = self.nodes.iter().position(|n| &n.id == target)?;
        self.last_idx = found;
        Some(found)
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

    pub fn apply_ops(&mut self, ops: &[CrdtOp]) -> usize {
        if self.seen.len() != self.nodes.len() {
            self.rebuild_index();
        }
        let mut applied = 0usize;
        let mut i = 0usize;
        while i < ops.len() {
            if self.pending.is_empty()
                && let CrdtOp::Insert {
                    ref id,
                    ref after,
                    ch,
                } = ops[i]
                && !self.seen.contains(id)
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
                            && !self.seen.contains(next_id)
                        {
                            cur_depth = cur_depth.saturating_add(1);
                            if next_id.clock > self.clock {
                                self.clock = next_id.clock;
                            }
                            self.seen.insert(next_id.clone());
                            chain_nodes.push(CrdtNode {
                                id: next_id.clone(),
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
        if self.seen.len() != self.nodes.len() {
            self.rebuild_index();
        }
        match op {
            CrdtOp::Insert { id, after, ch } => {
                if self.seen.contains(&id) {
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

                // Pre-order RGA causal-tree scan: skip higher-priority concurrent siblings and their subtrees
                let mut idx = start_scan;
                while idx < self.nodes.len() {
                    let cur_d = self.nodes[idx].depth;
                    if cur_d < target_depth {
                        break;
                    }
                    if cur_d == target_depth {
                        if self.nodes[idx].id > id {
                            idx += 1;
                        } else {
                            break;
                        }
                    } else {
                        // Descendant of a skipped higher-priority sibling
                        idx += 1;
                    }
                }

                if id.clock > self.clock {
                    self.clock = id.clock;
                }
                self.seen.insert(id.clone());
                self.nodes.insert(
                    idx,
                    CrdtNode {
                        id,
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
                    } if !self.seen.contains(pid) => {
                        self.pending.push(op);
                    }
                    CrdtOp::Delete { target } if !self.seen.contains(target) => {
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
        if self.seen.len() != self.nodes.len() {
            self.rebuild_index();
        }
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
            let target = self.nodes[node_idx].id.clone();
            self.nodes[node_idx].deleted = true;
            self.last_idx = node_idx;
            ops.push(CrdtOp::Delete { target });
        }

        if !ins_slice.is_empty() {
            let (insert_at, mut cur_depth, mut prev_id) = if pre == 0 {
                (0usize, 0u32, None)
            } else {
                let p_idx = visible_indices[pre - 1];
                (
                    p_idx + 1,
                    self.nodes[p_idx].depth,
                    Some(self.nodes[p_idx].id.clone()),
                )
            };

            let mut new_nodes = Vec::with_capacity(ins_slice.len());
            for &ch in ins_slice {
                self.clock += 1;
                cur_depth = cur_depth.saturating_add(1);
                let id = OpId {
                    clock: self.clock,
                    site: site.to_string(),
                };
                self.seen.insert(id.clone());
                ops.push(CrdtOp::Insert {
                    id: id.clone(),
                    after: prev_id,
                    ch,
                });
                new_nodes.push(CrdtNode {
                    id: id.clone(),
                    ch,
                    deleted: false,
                    depth: cur_depth,
                });
                prev_id = Some(id);
            }
            let ins_len = new_nodes.len();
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

        // Alice and Bob concurrently edit the EXACT SAME LINE ("Signal locked." -> "Signal fully locked!" vs "Signal locked now.")
        let alice_ops =
            alice.local_edit_to_text("alice", "INT. LAB - DAY\n\nNADIA\nSignal fully locked.\n");
        let bob_ops =
            bob.local_edit_to_text("bob", "INT. LAB - DAY\n\nNADIA\nSignal locked now.\n");

        assert!(!alice_ops.is_empty());
        assert!(!bob_ops.is_empty());

        // Apply Bob's ops to Alice, Alice's ops to Bob, and REVERSE-interleaved out-of-order to Carol!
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
}
