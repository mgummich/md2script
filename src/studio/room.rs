//! In-memory state of one live writers' room and the rules for changing its text.
//!
//! Character ids are only meaningful inside one *epoch*. A bulk paste rebuilds the document with
//! fresh ids and starts a new epoch, so every edit names the epoch it was made in. Edits from a
//! recent older epoch are rebased onto the current text instead of hitting unrelated characters.
//!
//! This module does no I/O. Callers persist and broadcast the returned [`RoomUpdate`].

use crate::crdt::{CrdtDoc, CrdtOp};
use crate::store::HydratedCrdtRoom;
use crate::workspace::{rebase_lines, three_way_merge_lines};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::HashMap;
use tokio::sync::broadcast;
use uuid::Uuid;

/// Edits touching more bytes than this replace the document instead of travelling per character.
const BULK_EDIT_BYTES: usize = 4096;
/// Older epochs kept for rebasing. Clients further behind reconnect and merge by text.
const MAX_RETIRED_EPOCHS: usize = 4;
const BROADCAST_CAPACITY: usize = 128;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PeerCursor {
    pub client_id: String,
    pub username: String,
    pub color: String,
    pub line: usize,
    pub col: usize,
}

/// Who caused a change. `connection` is assigned by the server and names the socket whose
/// message the broadcast acknowledges; `sender` is whatever the client calls itself.
#[derive(Clone, Copy)]
pub(crate) struct Author<'a> {
    pub sender: &'a str,
    pub connection: &'a str,
}

impl Author<'static> {
    /// Changes made by the server itself (HTTP saves, files edited on disk) acknowledge nobody.
    pub const SERVER: Self = Self {
        sender: "server",
        connection: "",
    };
}

/// How a change must be journaled so that a crash cannot lose it.
pub(crate) enum Journal {
    Nothing,
    Ops(Vec<CrdtOp>),
    Checkpoint,
}

pub(crate) struct RoomUpdate {
    pub message: String,
    pub journal: Journal,
}

pub struct RoomState {
    pub tx: broadcast::Sender<String>,
    pub revision: u64,
    pub content: String,
    pub crdt: CrdtDoc,
    pub cursors: HashMap<String, PeerCursor>,
    /// Text last read from or written to the script file. A file that differs was edited by
    /// another program.
    pub(crate) saved_content: String,
    epoch: String,
    retired: Vec<(String, CrdtDoc)>,
}

impl RoomState {
    pub(crate) fn new(hydrated: HydratedCrdtRoom, saved_content: String) -> Self {
        Self {
            tx: broadcast::channel(BROADCAST_CAPACITY).0,
            revision: hydrated.revision,
            content: hydrated.content,
            crdt: hydrated.crdt,
            cursors: HashMap::new(),
            saved_content,
            epoch: new_epoch(),
            retired: Vec::new(),
        }
    }

    /// First message for a new connection: everything needed to start editing.
    pub(crate) fn joined_message(
        &self,
        room_id: &str,
        connection: &str,
        can_write: bool,
    ) -> String {
        json!({
            "type": "joined",
            "room": room_id,
            "connection": connection,
            "can_write": can_write,
            "peers": self.tx.receiver_count(),
            "revision": self.revision,
            "epoch": self.epoch,
            "cursors": self.cursors.values().collect::<Vec<_>>(),
            "crdt_state": self.crdt,
        })
        .to_string()
    }

    pub(crate) fn cursors_message(&self) -> String {
        json!({ "type": "cursors", "cursors": self.cursors.values().collect::<Vec<_>>() })
            .to_string()
    }

    /// Apply character edits. Clients that send no epoch are taken to mean the current one.
    /// Returns `None` if the epoch is no longer known; that client has to rejoin.
    pub(crate) fn apply_ops(
        &mut self,
        author: Author<'_>,
        epoch: Option<&str>,
        ops: Vec<CrdtOp>,
    ) -> Option<RoomUpdate> {
        if epoch.is_none_or(|e| e == self.epoch) {
            self.crdt.apply_ops(&ops);
            self.commit(self.crdt.text());
            return Some(self.ops_update(author, ops, false));
        }
        let (_, old_doc) = self.retired.iter_mut().find(|(e, _)| Some(&**e) == epoch)?;
        let before = old_doc.text();
        old_doc.apply_ops(&ops);
        let after = old_doc.text();
        let rebased = rebase_lines(&before, &self.content, &after);
        Some(self.replace_text(author, rebased))
    }

    /// Replace the whole text, as a bulk paste or a reconnecting client does. `base` is the text
    /// the client started from; with it, edits made by others in the meantime are kept.
    pub(crate) fn apply_content(
        &mut self,
        author: Author<'_>,
        epoch: Option<&str>,
        base: Option<&str>,
        content: String,
    ) -> RoomUpdate {
        // The client picks the epoch, so edits it sends before our reply already carry it.
        let client_epoch = epoch
            .filter(|e| (1..=64).contains(&e.len()) && !self.knows_epoch(e))
            .map_or_else(new_epoch, str::to_string);
        let next = match base {
            Some(b) if b != self.content => three_way_merge_lines(b, &self.content, &content),
            _ => content.clone(),
        };
        let merged = next != content;
        self.start_epoch(client_epoch, &content);
        if merged {
            self.start_epoch(new_epoch(), &next);
        }
        self.commit(next);
        self.content_update(author, merged)
    }

    /// Change the text to `next` with the smallest message that does it.
    pub(crate) fn replace_text(&mut self, author: Author<'_>, next: String) -> RoomUpdate {
        if next == self.content {
            return RoomUpdate {
                message: json!({ "type": "ack", "ack": author.connection }).to_string(),
                journal: Journal::Nothing,
            };
        }
        if changed_bytes(&self.content, &next) > BULK_EDIT_BYTES {
            self.start_epoch(new_epoch(), &next);
            self.commit(next);
            return self.content_update(author, true);
        }
        let ops = self.crdt.local_edit_to_text("server", &next);
        self.commit(next);
        self.ops_update(author, ops, true)
    }

    fn knows_epoch(&self, epoch: &str) -> bool {
        epoch == self.epoch || self.retired.iter().any(|(e, _)| e == epoch)
    }

    fn start_epoch(&mut self, epoch: String, text: &str) {
        let old_epoch = std::mem::replace(&mut self.epoch, epoch);
        let old_doc = std::mem::replace(&mut self.crdt, CrdtDoc::from_initial_text(text));
        self.retired.push((old_epoch, old_doc));
        if self.retired.len() > MAX_RETIRED_EPOCHS {
            self.retired.remove(0);
        }
    }

    fn commit(&mut self, content: String) {
        self.revision += 1;
        self.content = content;
    }

    /// `rebased` ops were produced by the server, so even the acknowledged author must apply them.
    fn ops_update(&self, author: Author<'_>, ops: Vec<CrdtOp>, rebased: bool) -> RoomUpdate {
        RoomUpdate {
            message: json!({
                "type": "crdt_ops",
                "sender": author.sender,
                "ack": author.connection,
                "rebased": rebased,
                "revision": self.revision,
                "epoch": self.epoch,
                "ops": ops,
            })
            .to_string(),
            journal: Journal::Ops(ops),
        }
    }

    fn content_update(&self, author: Author<'_>, merged: bool) -> RoomUpdate {
        RoomUpdate {
            message: json!({
                "type": "content_sync",
                "sender": author.sender,
                "ack": author.connection,
                "merged": merged,
                "revision": self.revision,
                "epoch": self.epoch,
                "content": self.content,
            })
            .to_string(),
            journal: Journal::Checkpoint,
        }
    }
}

fn new_epoch() -> String {
    Uuid::new_v4().simple().to_string()
}

/// Size of the region between the common start and the common end of two texts.
fn changed_bytes(old: &str, new: &str) -> usize {
    let (old, new) = (old.as_bytes(), new.as_bytes());
    let prefix = old.iter().zip(new).take_while(|(a, b)| a == b).count();
    let suffix = old[prefix..]
        .iter()
        .rev()
        .zip(new[prefix..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    old.len().max(new.len()) - prefix - suffix
}

#[cfg(test)]
mod tests {
    use super::*;

    const ANNA: Author<'static> = Author {
        sender: "anna",
        connection: "c1",
    };

    fn room(text: &str) -> RoomState {
        RoomState::new(
            HydratedCrdtRoom {
                revision: 1,
                content: text.to_string(),
                crdt: CrdtDoc::from_initial_text(text),
                recovered_from_journal: false,
            },
            text.to_string(),
        )
    }

    #[test]
    fn paste_with_a_stale_base_keeps_other_edits_and_the_clients_follow_up_typing() {
        let mut room = room("one\ntwo\n");
        room.replace_text(Author::SERVER, "one\ntwo by ben\n".into());

        // Anna pasted without having seen Ben's edit, then typed on before the reply came.
        let pasted = "PASTE\none\ntwo\n";
        room.apply_content(ANNA, Some("anna-1"), Some("one\ntwo\n"), pasted.into());
        assert_eq!(room.content, "PASTE\none\ntwo by ben\n");
        let mut annas_doc = CrdtDoc::from_initial_text(pasted);
        let ops = annas_doc.local_edit_to_text("anna", "PASTE!\none\ntwo\n");
        assert!(room.apply_ops(ANNA, Some("anna-1"), ops).is_some());

        assert_eq!(room.content, "PASTE!\none\ntwo by ben\n");
        assert_eq!(room.crdt.text(), room.content);
    }

    #[test]
    fn stale_typing_never_undoes_a_full_replacement() {
        let mut room = room("old one\nold two\n");
        let mut bens_doc = room.crdt.clone();
        let old_epoch = room.epoch.clone();
        room.apply_content(ANNA, None, None, "new script\n".into());
        let ops = bens_doc.local_edit_to_text("ben", "old one!\nold two\n");
        room.apply_ops(ANNA, Some(&old_epoch), ops);
        assert_eq!(room.content, "new script\n");
    }

    #[test]
    fn forgotten_epochs_ask_the_client_to_rejoin() {
        let mut room = room("a\n");
        let first = room.epoch.clone();
        for i in 0..=MAX_RETIRED_EPOCHS {
            room.apply_content(ANNA, None, None, format!("v{i}\n"));
        }
        assert!(room.apply_ops(ANNA, Some(&first), Vec::new()).is_none());
    }
}
