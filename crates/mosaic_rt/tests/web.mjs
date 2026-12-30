// Runs a program in a browser, uses it, and compares it with the picture that the native program makes of the same.
//
//   node tests/web.mjs todo.wasm todo.png [browser [title]]
//
// The program is examples/todo.c of mosaic_c, built for wasm32 with `bundled-fonts`. README.md says how. The picture comes from the native one:
//   MOSAIC_FONTS=assets/fonts MOSAIC_SCRIPT=tests/scripts/web.txt MOSAIC_PICTURE=todo.png ./todo

import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { join } from "node:path";

const [wasm, picture, browser = process.env.BROWSER ?? "chromium", title = "todo"] = process.argv.slice(2);
const page = `<!DOCTYPE html><meta charset="utf-8"><style>body { margin: 0 } canvas { width: 800px; height: 600px; display: block }</style><canvas></canvas>
<script type="module">
  import { start } from "/mosaic.js";
  window.end = await start(document.querySelector("canvas"), fetch("/app.wasm"));
  window.isReady = true;
</script>`;
const files = {
  "/": ["text/html", page],
  "/app.wasm": ["application/wasm", readFileSync(wasm)],
  "/native.png": ["image/png", readFileSync(picture)],
  "/mosaic.js": ["text/javascript", readFileSync(new URL("../web/mosaic.js", import.meta.url))],
};
const server = createServer((request, response) => {
  const [type, body] = files[request.url] ?? [];
  response.writeHead(type ? 200 : 404, { "content-type": type ?? "text/plain" }).end(body);
}).listen(0, "127.0.0.1");
await new Promise((done) => server.on("listening", done));
const address = `http://127.0.0.1:${server.address().port}/`;

const profile = mkdtempSync(join(tmpdir(), "mosaic-web-"));
const child = spawn(browser, ["--headless", "--remote-debugging-port=0", `--user-data-dir=${profile}`, "--no-proxy-server", "about:blank"]);
let failed = true;
try {
  const devtools = await new Promise((done, fail) => {
    let said = "";
    child.stderr.on("data", (data) => {
      said += data;
      const found = said.match(/DevTools listening on (\S+)/);
      if (found) done(found[1]);
    });
    child.on("exit", () => fail(new Error(said)));
  });
  const socket = new WebSocket(devtools);
  await new Promise((done) => (socket.onopen = done));
  const waiting = new Map(), errors = [];
  let count = 0, session;
  socket.onmessage = ({ data }) => {
    const message = JSON.parse(data);
    if (message.method === "Runtime.exceptionThrown") errors.push(message.params.exceptionDetails.exception?.description ?? message.params.exceptionDetails.text);
    if (message.method === "Runtime.consoleAPICalled") console.log("console:", ...message.params.args.map((arg) => arg.value));
    const { done, fail } = waiting.get(message.id) ?? {};
    waiting.delete(message.id);
    if (message.error) fail?.(new Error(message.error.message));
    else done?.(message.result);
  };
  const send = (method, params = {}) => new Promise((done, fail) => {
    waiting.set(++count, { done, fail });
    socket.send(JSON.stringify({ id: count, method, params, sessionId: session }));
  });
  const { targetInfos } = await send("Target.getTargets");
  const target = targetInfos.find(({ type }) => type === "page").targetId;
  session = (await send("Target.attachToTarget", { targetId: target, flatten: true })).sessionId;
  await send("Runtime.enable");
  await send("Page.enable");
  await send("Emulation.setDeviceMetricsOverride", { width: 800, height: 600, deviceScaleFactor: 1, mobile: false });
  await send("Page.navigate", { url: address });
  const ask = async (expression) => {
    const { result, exceptionDetails } = await send("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true });
    if (exceptionDetails) throw new Error(exceptionDetails.exception?.description ?? exceptionDetails.text);
    return result.value;
  };
  const sleep = (ms) => new Promise((done) => setTimeout(done, ms));
  const until = async (what, condition) => {
    for (let i = 0; !(await ask(condition)); i++) {
      assert(i < 600, `waited too long: ${what} ${errors}`);
      await sleep(100);
    }
  };
  const click = async (x, y) => {
    for (const type of ["mouseMoved", "mousePressed", "mouseReleased"]) await send("Input.dispatchMouseEvent", { type, x, y, button: type === "mouseMoved" ? "none" : "left", clickCount: 1 });
  };
  const key = async (name, code, text) => {
    await send("Input.dispatchKeyEvent", { type: "keyDown", key: name, windowsVirtualKeyCode: code, text });
    await send("Input.dispatchKeyEvent", { type: "keyUp", key: name, windowsVirtualKeyCode: code });
  };

  await until("the program", "window.isReady");
  assert.equal(await ask("document.title"), title);
  // The same as in tests/scripts/web.txt.
  await click(300, 135);
  await until("the text field", "document.activeElement.tagName === 'TEXTAREA'");
  await send("Input.insertText", { text: "Buy milk" });
  await key("Enter", 13, "\r");
  await key("x", 88, "x");
  await key("Backspace", 8);
  await send("Input.imeSetComposition", { text: "Grü", selectionStart: 3, selectionEnd: 3 });
  await send("Input.insertText", { text: "Grüße" });
  await key("Enter", 13, "\r");
  await click(40, 260); // the checkbox of the first
  await click(400, 580); // nothing is there, so nothing has the focus
  await until("what is kept", "Object.values(localStorage).join().includes('Buy milk')");
  await sleep(1500);
  const difference = await ask(`(async () => {
    const image = new Image();
    image.src = "/native.png";
    await image.decode();
    const pixels = (source) => {
      const canvas = Object.assign(document.createElement("canvas"), { width: 800, height: 600 });
      const context = canvas.getContext("2d");
      context.drawImage(source, 0, 0);
      return context.getImageData(0, 0, 800, 600).data;
    };
    const [ours, native] = [pixels(document.querySelector("canvas")), pixels(image)];
    let count = 0, most = 0, first;
    for (let i = 0; i < ours.length; i++) {
      const by = Math.abs(ours[i] - native[i]);
      if (by > 0) count++, first ??= [(i >> 2) % 800, Math.floor((i >> 2) / 800)];
      most = Math.max(most, by);
    }
    return { count, most, first };
  })()`);
  const { writeFileSync } = await import("node:fs");
  writeFileSync(`${picture}.web.png`, Buffer.from((await send("Page.captureScreenshot")).data, "base64"));
  console.log("different from the native picture:", difference);
  assert(difference.most <= 2, "the picture is the same as the native one");
  // The native program has no font with emoji, and the browser paints them for this one. If it has none either, there is nothing to see.
  const skin = `(context) => {
    const { data } = context.getImageData(0, 0, context.canvas.width, context.canvas.height);
    let count = 0;
    for (let i = 0; i < data.length; i += 4) count += data[i] > data[i + 2] + 40;
    return count;
  }`;
  const canvas = "document.querySelector('canvas').getContext('2d')";
  const own = await ask(`(() => {
    const context = document.createElement("canvas").getContext("2d");
    context.font = "100px sans-serif";
    context.fillText("👋🏽", 0, 100);
    return (${skin})(context);
  })()`);
  const without = await ask(`(${skin})(${canvas})`);
  await click(300, 135);
  await until("the text field again", "document.activeElement.tagName === 'TEXTAREA'");
  await send("Input.insertText", { text: "👋🏽" });
  await key("Enter", 13, "\r");
  await click(400, 580);
  await sleep(1000);
  const painted = (await ask(`(${skin})(${canvas})`)) - without;
  console.log("pixels of an emoji:", painted, "and in the browser itself:", own);
  assert(own === 0 || painted > 20, "the browser paints emoji for the program");
  // The keyboard goes back to the page when the program has no text field any more, and it can be ended.
  assert.equal(await ask("document.activeElement.tagName"), "CANVAS");
  await ask("window.end()");
  assert.equal(await ask("document.querySelectorAll('textarea').length"), 0);
  assert.deepEqual(errors, []);
  failed = false;
} finally {
  child.removeAllListeners("exit");
  child.kill();
  server.close();
  await new Promise((done) => setTimeout(done, 500));
  rmSync(profile, { recursive: true, force: true });
}
console.log(failed ? "failed" : "ok");
process.exit(failed ? 1 : 0);
