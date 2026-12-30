// End-to-end check of the editor in a real Chrome: open, type, autosave, undo, import,
// reconnect, two writers. No dependencies: it speaks the DevTools protocol over Node's WebSocket.
//
//   make test-browser            (needs Chrome or Chromium, or CHROME=/path/to/chrome)
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { existsSync } from "node:fs";
import { mkdir, mkdtemp, readFile, readdir, rm, writeFile } from "node:fs/promises";
import { createServer } from "node:net";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, before, test } from "node:test";

const SERVER = process.env.MD2SCRIPT_BIN || "target/debug/md2script";
const CHROME = [
  process.env.CHROME,
  "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
  "/usr/bin/google-chrome",
  "/usr/bin/chromium",
  "/usr/bin/chromium-browser",
].find((path) => path && existsSync(path));
if (!CHROME && process.env.CI) throw new Error("Chrome not found; set CHROME");
const skip = CHROME ? false : "Chrome not found; set CHROME";

/** Login is on, because images, the live room and file events each need the token their own way. */
const TOKEN = "smoke-test-token";

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

async function waitFor(what, check, timeoutMs = 12000) {
  const deadline = Date.now() + timeoutMs;
  let last;
  while (Date.now() < deadline) {
    try {
      last = await check();
      if (last) return last;
    } catch (error) {
      last = error;
    }
    await sleep(50);
  }
  throw new Error(`Timed out waiting for ${what} (last: ${last})`);
}

async function freePort() {
  const probe = createServer().listen(0, "127.0.0.1");
  await new Promise((resolve) => probe.once("listening", resolve));
  const { port } = probe.address();
  await new Promise((resolve) => probe.close(resolve));
  return port;
}

let scripts, history, profile, port, server, chrome, cdp;
const file = (name) => join(scripts, name);
const read = (name) => readFile(file(name), "utf8");

async function startServer() {
  server = spawn(SERVER, ["serve", "--host", "127.0.0.1", "--port", String(port), "--scripts-dir", scripts, "--history-dir", history, "--auth-token", TOKEN], {
    stdio: ["ignore", "ignore", "inherit"],
  });
  await waitFor("server", async () => (await fetch(`http://127.0.0.1:${port}/api/health`)).ok);
}

async function stop(child) {
  if (!child || child.exitCode !== null || child.signalCode !== null) return;
  const exited = new Promise((resolve) => child.once("exit", resolve));
  child.kill("SIGKILL"); // Also proves that an abrupt server stop loses nothing.
  await exited;
}

/** Minimal DevTools client: one socket, one session per tab. */
class Cdp {
  static async launch() {
    chrome = spawn(CHROME, [
      "--headless=new", "--no-first-run", "--no-default-browser-check", "--no-sandbox",
      "--remote-debugging-port=0", `--user-data-dir=${profile}`, "about:blank",
    ], { stdio: ["ignore", "ignore", "pipe"] });
    const url = await new Promise((resolve, reject) => {
      let log = "";
      chrome.stderr.on("data", (chunk) => {
        log += chunk;
        const found = log.match(/DevTools listening on (ws:\S+)/);
        if (found) resolve(found[1]);
      });
      chrome.once("exit", () => reject(new Error(`Chrome exited early:\n${log}`)));
    });
    const client = new Cdp();
    client.calls = new Map();
    client.nextId = 1;
    client.socket = new WebSocket(url);
    client.socket.onmessage = ({ data }) => {
      const { id, result, error } = JSON.parse(data);
      const call = client.calls.get(id);
      client.calls.delete(id);
      if (error) call?.reject(new Error(error.message));
      else call?.resolve(result);
    };
    await new Promise((resolve) => (client.socket.onopen = resolve));
    return client;
  }
  call(method, params = {}, sessionId) {
    const id = this.nextId++;
    this.socket.send(JSON.stringify({ id, method, params, sessionId }));
    return new Promise((resolve, reject) => this.calls.set(id, { resolve, reject }));
  }
}

class Tab {
  static async open() {
    const tab = new Tab();
    const { targetId } = await cdp.call("Target.createTarget", { url: "about:blank" });
    tab.targetId = targetId;
    tab.session = (await cdp.call("Target.attachToTarget", { targetId, flatten: true })).sessionId;
    await cdp.call("Page.enable", {}, tab.session);
    await cdp.call("Page.addScriptToEvaluateOnNewDocument", {
      source: `localStorage.setItem("md2script-auth-token", "${TOKEN}")`,
    }, tab.session);
    await cdp.call("Page.navigate", { url: `http://127.0.0.1:${port}/` }, tab.session);
    // Background tabs would otherwise not receive typed text.
    await cdp.call("Emulation.setFocusEmulationEnabled", { enabled: true }, tab.session);
    await waitFor("editor", () => tab.eval(`document.querySelectorAll("#saved-scripts-list .item-card").length > 0`));
    return tab;
  }
  async eval(expression) {
    const { result, exceptionDetails } = await cdp.call(
      "Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true }, this.session);
    if (exceptionDetails) throw new Error(exceptionDetails.exception?.description || exceptionDetails.text);
    return result.value;
  }
  text() {
    return this.eval(`document.getElementById("editor-textarea").value`);
  }
  slug() {
    return this.eval(`document.getElementById("script-slug-input").value`);
  }
  async openScript(id) {
    await this.eval(`document.querySelector('#saved-scripts-list [data-id="${id}"]').click()`);
    await waitFor(`${id} to open`, async () => (await this.slug()) === id);
    await this.joined();
  }
  joined() {
    return waitFor("live room", () => this.eval(`document.getElementById("collab-pill").title.includes("CRDT live")`));
  }
  async typeAtEnd(text) {
    await this.eval(`{ const e = document.getElementById("editor-textarea"); e.focus(); e.setSelectionRange(e.value.length, e.value.length); }`);
    await cdp.call("Input.insertText", { text }, this.session);
  }
  undo() {
    return this.eval(`document.dispatchEvent(new KeyboardEvent("keydown", { key: "z", ctrlKey: true, bubbles: true }))`);
  }
  importFile(name, content) {
    return this.eval(`{
      const input = document.getElementById("file-import-input");
      const files = new DataTransfer();
      files.items.add(new File([${JSON.stringify(content)}], ${JSON.stringify(name)}));
      input.files = files.files;
      input.dispatchEvent(new Event("change"));
    }`);
  }
  close() {
    return cdp.call("Target.closeTarget", { targetId: this.targetId });
  }
}

before(async () => {
  if (skip) return;
  scripts = await mkdtemp(join(tmpdir(), "md2script-browser-"));
  history = await mkdtemp(join(tmpdir(), "md2script-history-"));
  profile = await mkdtemp(join(tmpdir(), "md2script-chrome-"));
  await writeFile(file("alpha.fountain"), "INT. ALPHA - DAY\n");
  await writeFile(file("bravo.fountain"), "INT. BRAVO - DAY\n");
  port = await freePort();
  await startServer();
  cdp = await Cdp.launch();
});

after(async () => {
  cdp?.socket.close();
  await Promise.all([stop(chrome), stop(server)]);
  for (const dir of [scripts, history, profile]) {
    if (dir) await rm(dir, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 });
  }
});

test("typing is autosaved and can still be undone afterwards", { skip }, async () => {
  const tab = await Tab.open();
  await tab.openScript("alpha");
  await tab.typeAtEnd("Typed line.\n");
  await waitFor("autosave", async () => (await read("alpha.fountain")).includes("Typed line."));
  await sleep(2500); // The file watcher polls and used to reload the editor here.
  await tab.undo();
  assert.equal(await tab.text(), "INT. ALPHA - DAY\n");
  await waitFor("undo to be saved", async () => (await read("alpha.fountain")) === "INT. ALPHA - DAY\n");
  await tab.close();
});

test("importing a file leaves the open script and same-named scripts alone", { skip }, async () => {
  const tab = await Tab.open();
  await tab.openScript("alpha");
  await tab.importFile("bravo.fountain", "INT. IMPORTED - DAY\n");
  await waitFor("import", async () => (await tab.text()).includes("IMPORTED"));
  await waitFor("new file", async () => (await readdir(scripts)).includes("bravo-2.fountain"));
  await sleep(300);
  assert.equal(await read("alpha.fountain"), "INT. ALPHA - DAY\n");
  assert.equal(await read("bravo.fountain"), "INT. BRAVO - DAY\n");
  assert.match(await read("bravo-2.fountain"), /IMPORTED/);
  await tab.close();
});

test("a new script starts from the template, not from the previous script", { skip }, async () => {
  const tab = await Tab.open();
  await tab.openScript("alpha");
  await tab.eval(`document.getElementById("btn-new-script").click()`);
  await waitFor("new script", async () => (await tab.slug()).startsWith("untitled"));
  await tab.joined();
  await sleep(300);
  assert.match(await tab.text(), /UNTITLED/);
  assert.equal(await read("alpha.fountain"), "INT. ALPHA - DAY\n");
  await tab.close();
});

test("edits made while the server is down reach only their own script", { skip }, async () => {
  const tab = await Tab.open();
  await tab.openScript("alpha");
  await stop(server);
  await tab.typeAtEnd("Offline line.\n");
  await writeFile(file("alpha.fountain"), "EXT. ALPHA - NIGHT\n");
  await startServer();
  const merged = "EXT. ALPHA - NIGHT\nOffline line.\n";
  await waitFor("merge", async () => (await tab.text()) === merged && (await read("alpha.fountain")) === merged, 25000);
  await tab.openScript("bravo");
  await sleep(300);
  assert.equal(await tab.text(), "INT. BRAVO - DAY\n");
  assert.equal(await read("bravo.fountain"), "INT. BRAVO - DAY\n");
  await tab.close();
});

test("uploaded images load while login is on", { skip }, async () => {
  const pixel = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
  await mkdir(file(".workspace/assets"), { recursive: true });
  await writeFile(file(".workspace/assets/pixel.png"), Buffer.from(pixel, "base64"));
  const tab = await Tab.open();
  await tab.openScript("alpha");
  await tab.eval(`{
    const lookbook = document.getElementById("lookbook-textarea");
    lookbook.value = "![pixel](/api/assets/pixel.png)";
    lookbook.dispatchEvent(new Event("input"));
  }`);
  await waitFor("image", () => tab.eval(`document.querySelector("#lookbook-rendered img").naturalWidth === 1`));
  await tab.close();
});

test("two writers see each other's text and comments", { skip }, async () => {
  const [anna, ben] = [await Tab.open(), await Tab.open()];
  await anna.openScript("bravo");
  await ben.openScript("bravo");
  await Promise.all([anna.typeAtEnd("From Anna.\n"), ben.typeAtEnd("From Ben.\n")]);
  await waitFor("same text", async () => {
    const [a, b] = [await anna.text(), await ben.text()];
    return a === b && a.includes("From Anna.") && a.includes("From Ben.");
  });
  const comment = (text) => `{
    document.getElementById("review-text").value = "${text}";
    document.getElementById("btn-review-add").click();
  }`;
  await Promise.all([anna.eval(comment("Note one")), ben.eval(comment("Note two"))]);
  for (const tab of [anna, ben]) {
    await waitFor("both comments", () =>
      tab.eval(`["Note one", "Note two"].every((t) => document.getElementById("reviews-list").textContent.includes(t))`));
  }
  await Promise.all([anna.close(), ben.close()]);
});
