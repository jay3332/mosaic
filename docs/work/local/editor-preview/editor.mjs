// Drives a real editor, OpenVSCode Server, with Playwright: the packaged extension and the real `mosaic lsp`. Used by `outside.mjs` and `key.mjs`.
//
// 1. Get OpenVSCode Server (1.109.5 was used). `W` is an empty folder for everything that this makes.
// 2. In `editors/vscode`: `npm run package`, then
//    `openvscode-server --server-data-dir $W/data --extensions-dir $W/ext --install-extension <the .vsix> --force`.
// 3. Write `$W/data/data/Machine/settings.json`: `{ "mosaic.path": "<mosaic>", "workbench.startupEditor": "none", "chat.commandCenter.enabled": false }`.
//    `mosaic.path` is only read there, not from the settings of the user.
// 4. `openvscode-server --host 127.0.0.1 --port 8124 --without-connection-token --accept-server-license-terms --server-data-dir $W/data --extensions-dir $W/ext`
// 5. `W=$W NODE_PATH=$(npm root -g) node outside.mjs`, or `node key.mjs 25 400`: how many keys, and ms between them.
import { cpSync, mkdirSync, rmSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { many } from '../../../../playground/many.mjs';

const { chromium } = createRequire(import.meta.url)('playwright');
const root = fileURLToPath(new URL('../../../../', import.meta.url));
export const out = process.env.W;
if (!out) throw Error('W is missing: a folder for the editor and its files');
const host = '127.0.0.1:8124';

/** A fresh copy of an example, such as `board`. Its folder. */
export function example(name) {
  const folder = join(out, 'work', name);
  rmSync(folder, { recursive: true, force: true });
  cpSync(join(root, 'examples/apps', name), folder, { recursive: true });
  return folder;
}

/** A package of 47 files out of the examples, with a component whose first pixel has the color that is typed. The editor saves by itself, so make it anew for each run. */
export function large() {
  const folder = join(out, 'work', 'many');
  rmSync(folder, { recursive: true, force: true });
  const shown = `import board.columns.{Columns}

export component Shown {
  Column {
    Box(width: 40px, height: 40px, background: #40c080)
    Columns()
  }
}
`;
  for (const [path, text] of Object.entries({ ...many(), 'shown.mos': shown })) {
    mkdirSync(dirname(join(folder, 'src', path)), { recursive: true });
    writeFileSync(join(folder, 'src', path), text);
  }
  writeFileSync(join(folder, 'mosaic.toml'), 'name = "many"\nversion = "0.1.0"\n');
  return folder;
}

// In every page: when the module is asked, and when it has answered.
function note() {
  const Plain = Worker;
  globalThis.times = [];
  globalThis.Worker = class extends Plain {
    constructor(...all) {
      super(...all);
      this.addEventListener('message', ({ data }) => data?.answer?.components && times.push(['shown', Date.now()]));
    }
    postMessage(message, ...rest) {
      if (message?.question?.do === 'show') times.push(['asked', Date.now()]);
      super.postMessage(message, ...rest);
    }
  };
}

/** Opens a folder and a file of its `src`. */
export async function begin(folder, file) {
  // Webviews are on another address of this computer, which Chromium refuses otherwise.
  const off = ['', 'WebSockets', 'WebTransport'].map(of => `LocalNetworkAccessChecks${of}`).join();
  const browser = await chromium.launch({ args: [`--disable-features=${off},PrivateNetworkAccessSendPreflights`] });
  const context = await browser.newContext({ viewport: { width: 1300, height: 800 } });
  await context.addInitScript(note);
  const page = await context.newPage();
  // Without this, webviews are loaded from a host in the internet.
  await page.route(url => url.pathname === '/' && url.host === host, async route => {
    const answer = await route.fetch();
    const own = `http://{{uuid}}.localhost:8124/oss-dev/static/out/vs/workbench/contrib/webview/browser/pre/`;
    const none = '&quot;productConfiguration&quot;:{}';
    const body = (await answer.text()).replace(none, `${none},&quot;webviewEndpoint&quot;:&quot;${own}&quot;`);
    const headers = { ...answer.headers() };
    delete headers['content-security-policy'];
    delete headers['content-length'];
    await route.fulfill({ status: 200, headers, body });
  });
  await page.goto(`http://${host}/?folder=${folder}`);
  await page.waitForSelector('.monaco-workbench', { timeout: 40000 });
  // It may ask whether to trust the folder, some time after it is there.
  await page.getByRole('button', { name: /^Yes/ }).click({ timeout: 12000 }).catch(() => {});
  await page.waitForTimeout(800);
  if (await page.locator('.part.auxiliarybar').isVisible()) await page.keyboard.press('Control+Alt+b');
  const files = page.locator('.explorer-folders-view');
  await files.getByText('src', { exact: true }).click();
  await files.getByText(file, { exact: true }).dblclick();
  await page.waitForSelector('.monaco-editor .view-line', { timeout: 20000 });
  await page.waitForTimeout(500);
  return { browser, page };
}

export async function line(page, number) {
  await page.keyboard.press('Control+g');
  await page.waitForTimeout(250);
  await page.keyboard.type(String(number));
  await page.keyboard.press('Enter');
  await page.waitForTimeout(200);
}

export async function command(page, name) {
  await page.keyboard.press('F1');
  await page.waitForTimeout(400);
  await page.keyboard.type(name);
  await page.waitForTimeout(700);
  await page.keyboard.press('Enter');
}

/** Opens the preview, and gives its frame when there is a picture. */
export async function preview(page) {
  await page.keyboard.press('Control+k');
  await page.keyboard.press('v');
  for (let i = 0; i < 300; i++) {
    for (const frame of page.frames()) {
      if (!await frame.$('#component').catch(() => null)) continue;
      await frame.waitForSelector('#window.is-there', { timeout: 30000 });
      return frame;
    }
    await page.waitForTimeout(100);
  }
  throw Error('there is no panel');
}
