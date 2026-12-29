// Unit tests for the browser side of live co-editing. Run with `node --test tests/web/`.
import assert from "node:assert/strict";
import { test } from "node:test";
import { CrdtClientDoc, RoomSync } from "../../src/web/crdt_client.js";

class FakeSocket {
  constructor() {
    this.readyState = 1;
    this.sent = [];
  }
  send(raw) {
    this.sent.push(JSON.parse(raw));
  }
  close() {
    this.readyState = 3;
    this.onclose?.();
  }
  receive(msg) {
    this.onmessage({ data: JSON.stringify(msg) });
  }
}

const settle = () => new Promise((resolve) => setTimeout(resolve, 5));

function serverDoc(text) {
  const doc = new CrdtClientDoc();
  doc.fromInitialText(text);
  return doc;
}

function snapshot(text) {
  return { clock: text.length, sites: ["0"], compact_nodes: [...text].map((ch, i) => [i + 1, 0, ch, 0, i + 1]) };
}

function joined(text, extra = {}) {
  return { type: "joined", connection: "me", can_write: true, epoch: "e1", crdt_state: snapshot(text), ...extra };
}

function openRoom(text) {
  const sockets = [];
  const texts = [];
  const events = [];
  const sync = new RoomSync({
    clientId: "anna",
    connect: () => {
      sockets.push(new FakeSocket());
      return sockets.at(-1);
    },
    onText: (t) => texts.push(t),
    onEvent: (m) => events.push(m.type),
    reconnectMs: 1,
  });
  sync.open("script", text);
  return { sync, sockets, texts, events };
}

test("joining adopts the room's text when nothing was typed meanwhile", () => {
  const { sync, sockets, texts } = openRoom("old\n");
  sockets[0].receive(joined("new\n"));
  assert.deepEqual(texts, ["new\n"]);
  assert.equal(sync.base, "new\n");
  assert.equal(sync.live, true);
  assert.deepEqual(sockets[0].sent, []);
});

test("typing sends character edits with the room's epoch", () => {
  const { sync, sockets } = openRoom("ab");
  sockets[0].receive(joined("ab"));
  sync.edit("aXb");
  const [msg] = sockets[0].sent;
  assert.equal(msg.type, "crdt_ops");
  assert.equal(msg.epoch, "e1");
  assert.equal(sync.base, "ab", "not acknowledged yet");
  sockets[0].receive({ ...msg, ack: "me", rebased: false });
  assert.equal(sync.base, "aXb");
});

test("edits made while disconnected are merged on reconnect, not dropped or replayed by id", async () => {
  const { sync, sockets } = openRoom("one\n");
  sockets[0].receive(joined("one\n"));
  sockets[0].close();
  assert.equal(sync.live, false);
  sync.edit("one\ntwo\n");
  await settle();
  assert.equal(sockets.length, 2, "reconnects by itself");
  sockets[1].receive(joined("zero\none\n", { connection: "me2", epoch: "e9" }));
  const [msg] = sockets[1].sent;
  assert.equal(msg.type, "content_sync");
  assert.equal(msg.base_content, "one\n");
  assert.equal(msg.content, "one\ntwo\n");
  sockets[1].receive({ type: "content_sync", ack: "me2", merged: true, epoch: "e10", content: "zero\none\ntwo\n" });
  assert.equal(sync.text, "zero\none\ntwo\n");
  assert.equal(sync.base, sync.text);
});

test("a co-writer's paste waits until our own typing is confirmed", () => {
  const { sync, sockets, texts } = openRoom("ab\n");
  sockets[0].receive(joined("ab\n"));
  sync.edit("abc\n");
  sockets[0].receive({ type: "content_sync", ack: "ben", merged: false, epoch: "e2", content: "PASTE\nab\n" });
  assert.equal(sync.text, "abc\n", "typed text stays on screen");
  const rebased = serverDoc("PASTE\nab\n").localEditToText("server", "PASTE\nabc\n");
  sockets[0].receive({ type: "crdt_ops", ack: "me", rebased: true, epoch: "e2", ops: rebased });
  assert.equal(sync.text, "PASTE\nabc\n");
  assert.equal(texts.at(-1), "PASTE\nabc\n");
  sync.edit("PASTE\nabcd\n");
  assert.equal(sockets[0].sent.at(-1).epoch, "e2");
});

test("edits from an epoch we already left are ignored", () => {
  const { sync, sockets } = openRoom("ab");
  sockets[0].receive(joined("ab"));
  const big = "x".repeat(5000);
  sync.edit(big);
  const paste = sockets[0].sent[0];
  assert.equal(paste.type, "content_sync");
  assert.equal(paste.base_content, "ab");
  const late = serverDoc("ab").localEditToText("ben", "aZb");
  sockets[0].receive({ type: "crdt_ops", ack: "ben", rebased: false, epoch: "e1", ops: late });
  assert.equal(sync.text, big);
  sockets[0].receive({ type: "content_sync", ack: "me", merged: true, epoch: "e3", content: `aZb${big}` });
  assert.equal(sync.text, `aZb${big}`);
});

test("read-only members never send edits", () => {
  const { sync, sockets } = openRoom("a");
  sockets[0].receive(joined("a", { can_write: false }));
  sync.edit("ab");
  assert.deepEqual(sockets[0].sent, []);
});

test("a deleted script is not reconnected", async () => {
  const { sockets, events } = openRoom("a");
  sockets[0].receive(joined("a"));
  sockets[0].receive({ type: "deleted" });
  await settle();
  assert.equal(sockets.length, 1);
  assert.ok(events.includes("deleted"));
});

test("opening another script silences the previous room", async () => {
  const { sync, sockets, texts } = openRoom("a");
  const first = sockets[0];
  sync.open("other", "b");
  first.receive(joined("STALE"));
  await settle();
  assert.equal(sockets.length, 2);
  assert.deepEqual(texts, []);
});

test("an offline save moves the merge base", () => {
  const { sync } = openRoom("a\n");
  sync.edit("a\nmine\n");
  sync.saved("a\nmine\n", "theirs\na\nmine\n");
  assert.equal(sync.text, "theirs\na\nmine\n");
  assert.equal(sync.base, "theirs\na\nmine\n");
});
