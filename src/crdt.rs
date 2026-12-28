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

    pub fn text(&self) -> String {
        self.nodes
            .iter()
            .filter(|n| !n.deleted)
            .map(|n| n.ch)
            .collect()
    }

    pub fn apply_ops(&mut self, ops: &[CrdtOp]) -> usize {
        if self.seen.len() != self.nodes.len() {
            self.rebuild_index();
        }
        let mut applied = 0usize;
        for op in ops {
            if self.apply_op(op.clone()) {
                applied += 1;
            }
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
                        let Some(p_idx) = self.nodes.iter().position(|n| &n.id == parent_id) else {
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
                self.drain_pending();
                true
            }
            CrdtOp::Delete { target } => {
                if let Some(node) = self.nodes.iter_mut().find(|n| n.id == target) {
                    let changed = !node.deleted;
                    node.deleted = true;
                    changed
                } else {
                    if !self.pending.iter().any(|p| p == &CrdtOp::Delete { target: target.clone() }) {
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
                    CrdtOp::Insert { after: Some(pid), .. } if !self.seen.contains(pid) => {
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
            ops.push(CrdtOp::Delete { target });
        }

        let mut prev_id: Option<OpId> = if pre == 0 {
            None
        } else {
            Some(self.nodes[visible_indices[pre - 1]].id.clone())
        };

        for &ch in ins_slice {
            self.clock += 1;
            let id = OpId {
                clock: self.clock,
                site: site.to_string(),
            };
            let op = CrdtOp::Insert {
                id: id.clone(),
                after: prev_id,
                ch,
            };
            self.apply_op(op.clone());
            prev_id = Some(id);
            ops.push(op);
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
