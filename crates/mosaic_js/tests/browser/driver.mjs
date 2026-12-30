// Drives Firefox, WebKit and Safari with WebDriver, which all of them have: real input, and what each engine itself says to assistive technology.
// `launch()` gives a browser whose pages have the part of Playwright's interface that the scripts here use. `MOSAIC_ENGINE` says which one, and without it, it is Playwright's Chromium.
// Each needs its driver in the PATH: `geckodriver` with `firefox`, `WebKitWebDriver` with the MiniBrowser of WebKitGTK and a display (`xvfb-run`), or `safaridriver`,
// which has to be allowed once with `safaridriver --enable`. With `MOSAIC_PLAYWRIGHT=1` it is Playwright's own Firefox or WebKit, which needs no driver, and with
// `window` one that isn't headless: on Linux, Firefox has WebGL only there.
import { spawn } from 'node:child_process';
import { existsSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { createServer } from 'node:net';

const MINI = ['/usr/lib/x86_64-linux-gnu', '/usr/lib/aarch64-linux-gnu', '/usr/lib64', '/usr/libexec', '/usr/lib'].flatMap(folder =>
  ['webkitgtk-6.0', 'webkit2gtk-4.1', 'webkit2gtk-4.0'].map(name => `${folder}/${name}/MiniBrowser`));
/** The fonts of `fonts.conf`. The processes of Firefox that show pages may only read files in some folders, and take another font without a word. */
const FONTS = new URL('../../../../assets/fonts/', import.meta.url).pathname;
/** What to start for an engine, and what to ask for. */
const ENGINES = {
  // Several can run at the same time, so each takes a free port for BiDi itself. Otherwise it is 9222 for all of them.
  firefox: port => [['geckodriver', '--port', port, '--websocket-port', '0'], {
    browserName: 'firefox', webSocketUrl: true, 'moz:firefoxOptions': { args: ['-headless'], prefs: { 'security.sandbox.content.read_path_whitelist': FONTS, 'dom.disable_open_during_load': false, 'ui.prefersReducedMotion': 0 } },
  }],
  webkit: port => [['WebKitWebDriver', `--port=${port}`], {
    browserName: 'MiniBrowser', 'webkitgtk:browserOptions': { binary: MINI.find(existsSync), args: ['--automation'] },
  }],
  safari: port => [['safaridriver', '-p', port], { browserName: 'safari' }],
};
export const engine = process.env.MOSAIC_ENGINE || 'chromium';

const free = () => new Promise(done => {
  const server = createServer().listen(0, '127.0.0.1', () => { const { port } = server.address(); server.close(() => done(String(port))) });
});
const later = ms => new Promise(done => setTimeout(done, ms));
/** What WebDriver calls an element in JSON. An object with it is also what a script gets for one. */
const ELEMENT = 'element-6066-11e4-a52e-4f735466cecf';
const KEYS = {
  Enter: '\uE007', Tab: '\uE004', Space: ' ', Escape: '\uE00C', Backspace: '\uE003', Delete: '\uE017', ArrowUp: '\uE013', ArrowDown: '\uE015', ArrowLeft: '\uE012',
  ArrowRight: '\uE014', Home: '\uE011', End: '\uE010', PageUp: '\uE00E', PageDown: '\uE00F', Shift: '\uE008', Control: '\uE009', Alt: '\uE00A', Meta: '\uE03D',
};
KEYS.ControlOrMeta = process.platform === 'darwin' ? KEYS.Meta : KEYS.Control;
/** What a page does first here, because WebDriver doesn't tell what goes wrong in it. */
export const WATCH = engine === 'chromium' ? '' : `<script>{
  const wrong = top.wrong ||= [], say = (kind, list) => wrong.push(kind + list.map(String).join(' '));
  addEventListener('error', e => say('', [e.error?.stack || e.message])), addEventListener('unhandledrejection', e => say('', [e.reason?.stack || e.reason]));
  for (const kind of ['error', 'warn']) { const old = console[kind]; console[kind] = (...list) => { say(kind + ': ', list), old.apply(console, list) } }
}</script>`;

/** Opens the newer way to a browser, WebDriver BiDi. Gives a function that sends a command, and waits for the answer. */
const speak = async url => {
  const socket = new WebSocket(url), waits = new Map();
  let last = 0;
  await new Promise((done, fail) => { socket.onopen = done, socket.onerror = () => fail(Error(`nothing answers at ${url}`)) });
  socket.onmessage = ({ data }) => {
    const { id, result, error, message } = JSON.parse(data), wait = waits.get(id);
    waits.delete(id), wait?.(error ? Promise.reject(Error(`${error}: ${message}`)) : result);
  };
  return (method, params) => new Promise(done => { waits.set(++last, done), socket.send(JSON.stringify({ id: last, method, params })) });
};

/** Runs a driver. Gives what sends something to it, and what ends it. */
const drive = async engine => {
  const port = await free(), [[command, ...args], wanted] = ENGINES[engine](port), root = `http://127.0.0.1:${port}`;
  const driver = spawn(command, args, { stdio: ['ignore', 'ignore', process.env.SHOW ? 'inherit' : 'ignore'] });
  let gone;
  driver.on('error', error => { gone = error }), driver.on('exit', code => { gone ??= Error(`${command} ends with ${code}`) });
  const send = async (method, path, body) => {
    const answer = await fetch(root + path, { method, ...body && { body: JSON.stringify(body), headers: { 'content-type': 'application/json' } } });
    const { value } = await answer.json();
    if (!answer.ok) throw Error(`${value?.error}: ${value?.message}`.slice(0, 500));
    return value;
  };
  for (let i = 0; ; i++) {
    if (gone || i > 200) throw gone || Error(`${command} doesn't answer`);
    if (await send('GET', '/status').catch(() => null)) break;
    await later(50);
  }
  const { sessionId, capabilities } = await send('POST', '/session', { capabilities: { alwaysMatch: wanted } }), own = `/session/${sessionId}`;
  await send('POST', own + '/timeouts', { script: 120000, pageLoad: 60000 });
  const say = capabilities.webSocketUrl && await speak(capabilities.webSocketUrl);
  return {
    // A window of Firefox is at least 450 pixels wide, and a page of a phone isn't.
    resize: say && (async viewport => {
      const { contexts: [{ context }] } = await say('browsingContext.getTree', { maxDepth: 0 });
      await say('browsingContext.setViewport', { context, viewport });
    }),
    about: `${capabilities.browserName} ${capabilities.browserVersion}`,
    get: path => send('GET', own + path), post: (path, body = {}) => send('POST', own + path, body),
    end: async () => { await send('DELETE', own).catch(() => {}), driver.kill() },
  };
};

const pageOf = async ({ get, post, resize }, { viewport: { width, height } }) => {
  const heard = {}, at = { x: 0, y: 0 };
  const act = (type, actions, more) => post('/actions', { actions: [{ type, id: more?.parameters?.pointerType || type, actions, ...more }] });
  const pointer = actions => act('pointer', actions, { parameters: { pointerType: 'mouse' } });
  const page = {
    on: (name, f) => { heard[name] = f },
    // Pages of tests ask for nothing outside of their server.
    route() {},
    goto: url => post('/url', { url }),
    waitForTimeout: later,
    async evaluate(f, ...args) {
      const [value, error, wrong] = await post('/execute/async', {
        script: 'const args = [...arguments], done = args.pop(), end = (value, error) => done([value ?? null, error, (top.wrong || []).splice(0)]);'
          + `Promise.resolve().then(() => (${f})(...args)).then(value => end(value, null), error => end(null, error + '\\n' + (error?.stack || '')))`, args,
      });
      for (const text of wrong) heard.pageerror?.(text);
      if (error) throw Error(error);
      return value;
    },
    /** Makes the window so large that the page has this size. */
    async setViewportSize({ width, height }) {
      if (resize) return resize({ width, height });
      for (let i = 0; i < 6; i++) {
        const [w, h] = await page.evaluate(() => [innerWidth, innerHeight]);
        if (w === width && h === height) return;
        const now = await get('/window/rect');
        await post('/window/rect', { width: now.width + width - w, height: now.height + height - h });
        await later(100);
      }
      throw Error(`the page doesn't get ${width} by ${height}`);
    },
    async screenshot({ path }) { writeFileSync(path, Buffer.from(await get('/screenshot'), 'base64')) },
    mouse: {
      move: async (x, y, { steps = 1 } = {}) => {
        const list = Array.from({ length: steps }, (_, i) => [at.x + (x - at.x) * (i + 1) / steps, at.y + (y - at.y) * (i + 1) / steps].map(Math.round));
        Object.assign(at, { x, y });
        await pointer(list.map(([x, y]) => ({ type: 'pointerMove', x, y, duration: 0, origin: 'viewport' })));
      },
      down: () => pointer([{ type: 'pointerDown', button: 0 }]), up: () => pointer([{ type: 'pointerUp', button: 0 }]),
      async click(x, y, { clickCount = 1 } = {}) {
        await page.mouse.move(x, y);
        await pointer(Array(clickCount).fill([{ type: 'pointerDown', button: 0 }, { type: 'pointerUp', button: 0 }]).flat());
      },
      wheel: (deltaX, deltaY) => act('wheel', [{ type: 'scroll', x: Math.round(at.x), y: Math.round(at.y), deltaX: Math.round(deltaX), deltaY: Math.round(deltaY), duration: 0, origin: 'viewport' }]),
    },
    keyboard: {
      press: keys => {
        const all = keys.split('+').map(key => KEYS[key] || key), down = value => ({ type: 'keyDown', value }), up = value => ({ type: 'keyUp', value });
        return act('key', [...all.map(down), ...all.reverse().map(up)]);
      },
      type: text => act('key', [...text].flatMap(value => [{ type: 'keyDown', value }, { type: 'keyUp', value }])),
    },
    close: () => page.goto('about:blank'),
    /** What the engine itself says about elements that a script gave: `[role, label]` for each. */
    async said(elements) {
      const all = [];
      // Not all at once: WebKitGTK's driver breaks connections off if there are too many.
      for (let i = 0; i < elements.length; i += 50) {
        all.push(...await Promise.all(elements.slice(i, i + 50).map(element => Promise.all(['role', 'label'].map(what => get(`/element/${element[ELEMENT]}/computed${what}`))))));
      }
      return all;
    },
  };
  await page.goto('about:blank');
  await page.setViewportSize({ width, height });
  return page;
};

/** A browser with one page at a time. `about` is its name and version. */
export const launch = async () => {
  const own = process.env.MOSAIC_PLAYWRIGHT;
  if (engine === 'chromium' || own) return createRequire(import.meta.url)('playwright')[engine].launch({ headless: own !== 'window' });
  const driver = await drive(engine);
  return { about: driver.about, newPage: options => pageOf(driver, options), close: driver.end };
};
