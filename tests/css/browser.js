// Opens pages in a browser: in Chromium with Playwright, in Firefox, WebKitGTK and Safari through their WebDrivers, and in the WebKit of macOS and
// Safari of the iOS simulator without one: there the page asks a server in here what to do.
// See README.md in this directory.
const { execFileSync, spawn } = require('child_process');
const fs = require('fs');
const http = require('http');
const net = require('net');

const DRIVERS = {
  firefox: port => ({
    command: process.env.GECKODRIVER || 'geckodriver',
    args: ['--port', String(port), '--websocket-port', '0', '--log', 'fatal'],
    capabilities: { 'moz:firefoxOptions': { args: ['-headless'], ...(process.env.FIREFOX && { binary: process.env.FIREFOX }) } },
  }),
  // Needs a display, for example `xvfb-run`.
  webkit: port => ({
    command: process.env.WEBKIT_DRIVER || 'WebKitWebDriver',
    args: [`--port=${port}`],
    capabilities: { 'webkitgtk:browserOptions': { binary: process.env.MINIBROWSER || '/usr/lib/x86_64-linux-gnu/webkit2gtk-4.1/MiniBrowser', args: ['--automation'] } },
  }),
  safari: port => ({ command: 'safaridriver', args: ['--port', String(port)], capabilities: { browserName: 'safari' } }),
};

// A web view that is in no window, so nothing appears on the screen. It is the WebKit that Safari has, and stores nothing.
const WEB_VIEW = `ObjC.import('Cocoa'); ObjC.import('WebKit');
function run([url]) {
  const app = $.NSApplication.sharedApplication;
  app.setActivationPolicy($.NSApplicationActivationPolicyProhibited);
  const configuration = $.WKWebViewConfiguration.alloc.init;
  configuration.websiteDataStore = $.WKWebsiteDataStore.nonPersistentDataStore;
  // WKInactiveSchedulingPolicyNone. Otherwise the page is suspended after a while, because nobody sees it.
  configuration.preferences.inactiveSchedulingPolicy = 2;
  const view = $.WKWebView.alloc.initWithFrameConfiguration($.NSMakeRect(0, 0, 1280, 900), configuration);
  view.loadRequest($.NSURLRequest.requestWithURL($.NSURL.URLWithString(url)));
  app.run;
}`;

const SYSTEM_WEBKIT = () => execFileSync('defaults', ['read', '/System/Library/Frameworks/WebKit.framework/Resources/Info', 'CFBundleVersion'], { encoding: 'utf8' }).trim();

// Browsers that can only be told to open an address. Each gives a function that ends it.
const OPENERS = {
  wkwebview: url => {
    const host = spawn('osascript', ['-l', 'JavaScript', '-e', WEB_VIEW, url], { stdio: ['ignore', 'ignore', 'inherit'] });
    process.on('exit', () => host.kill());
    return () => host.kill();
  },
  ios: url => {
    execFileSync('xcrun', ['simctl', 'openurl', process.env.SIMULATOR || 'booted', url], { stdio: 'inherit' });
    return () => {};
  },
};

// The WebDriver of Safari has one session, and in the simulator only the tab in front runs.
const ONE_PAGE = ['safari', 'ios'];

const freePort = () => new Promise(done => {
  const server = net.createServer().listen(0, '127.0.0.1', () => {
    const { port } = server.address();
    server.close(() => done(port));
  });
});

/** A server that shows one file at a time, with what `more` gives for the number of the page behind it. Safari doesn't open every `file:`. */
async function serve(more = () => '', answer = () => false) {
  let file, count = 0;
  const server = http.createServer((request, response) => {
    if (answer(request, response)) return;
    const [, number] = request.url.match(/^\/(\d+)$/) || [];
    if (!number) return response.writeHead(404).end();
    response.writeHead(200, { 'content-type': 'text/html', 'cache-control': 'no-store' });
    response.end((file ? fs.readFileSync(file, 'utf8') : '<!doctype html>') + more(number));
  });
  await new Promise(done => server.listen(0, '127.0.0.1', done));
  const at = `http://127.0.0.1:${server.address().port}/`;
  return {
    first: `${at}0`,
    /** Shows a `file:` address from now on. Gives the number of the page. */
    show: url => { file = url.replace(/^file:\/\//, ''); return ++count; },
    at: number => at + number,
    close: () => { server.close(); server.closeAllConnections(); },
  };
}

/** Runs in the page: fetches scripts, runs them and sends their results. */
async function obey(page) {
  for (;;) {
    try {
      const script = await (await fetch(`/script?${page}`)).text();
      let result;
      try { result = { v: await (0, eval)(script) }; } catch (error) { result = { error: `${error.message}\n${error.stack}` }; }
      await fetch(`/result?${page}`, { method: 'POST', body: JSON.stringify(result) });
    } catch {
      await new Promise(done => setTimeout(done, 200));
    }
  }
}

/** A page in a browser that asks for its scripts. The same as `driven` for the caller. */
async function asking(name) {
  // `asked` is the answer that the page waits for, `next` the script that waits for the page.
  let page = 0, asked, next, finish;
  const give = () => {
    if (!asked || !next) return;
    asked.end(next.script);
    next.given();
    asked = next = undefined;
  };
  const server = await serve(number => `<script>addEventListener('load', () => (${obey})(${number}))</script>`, (request, response) => {
    const [, what, from] = request.url.match(/^\/(script|result)\?(\d+)$/) || [];
    if (!what) return false;
    let text = '';
    request.on('data', part => { text += part; }).on('end', () => {
      // A page that is being left still asks.
      if (Number(from) !== page) return response.end();
      if (what === 'script') { asked = response; return give(); }
      response.end();
      finish(JSON.parse(text));
    });
    return true;
  });
  const send = script => new Promise(given => { next = { script, given }; give(); });
  const run = async script => {
    const result = new Promise(done => { finish = done; });
    await send(script);
    const { v, error } = await result;
    if (error) throw new Error(error);
    return v;
  };
  const end = OPENERS[name](server.first);
  const agent = await run('navigator.userAgent');
  return {
    version: `${name} ${agent.match(/Version\/(\S+)/)?.[1] || SYSTEM_WEBKIT()}`,
    goto: async url => {
      const number = server.show(url);
      await send(`location.href = ${JSON.stringify(server.at(number))}`);
      page = number;
    },
    run: (f, ...args) => run(`(${f})(...${JSON.stringify(args)})`),
    close: async () => {
      await send(`location.href = 'about:blank'`);
      end();
      server.close();
    },
  };
}

/** A page in a browser of its own. `run(f, ...args)` runs a function in the page and gives its result. */
async function driven(name) {
  const port = await freePort();
  const { command, args, capabilities } = DRIVERS[name](port);
  const driver = spawn(command, args, { stdio: ['ignore', 'ignore', 'inherit'] });
  let failure;
  driver.on('error', error => { failure = error; });
  process.on('exit', () => driver.kill());
  const ask = async (method, path, body) => {
    const answer = await fetch(`http://127.0.0.1:${port}${path}`, { method, body: body && JSON.stringify(body), headers: { 'content-type': 'application/json' } });
    const { value } = await answer.json();
    if (value?.error) throw new Error(`${name}: ${value.error}: ${value.message}`);
    return value;
  };
  for (let i = 0; ; i++) {
    try { await ask('GET', '/status'); break; } catch (error) {
      if (failure || i > 100) throw failure || error;
      await new Promise(done => setTimeout(done, 100));
    }
  }
  const { sessionId, capabilities: found } = await ask('POST', '/session', { capabilities: { alwaysMatch: capabilities } });
  const at = `/session/${sessionId}`;
  await ask('POST', `${at}/timeouts`, { script: 600000, pageLoad: 600000 });
  await ask('POST', `${at}/window/rect`, { width: 1280, height: 900 }).catch(() => {});
  const server = name === 'safari' && await serve();
  return {
    version: `${found.browserName} ${found.browserVersion}`,
    goto: url => ask('POST', `${at}/url`, { url: server ? server.at(server.show(url)) : url }),
    run: async (f, ...args) => {
      // Errors and promises are handled here, because drivers differ in it.
      const script = `const done = arguments[arguments.length - 1], given = JSON.parse(arguments[0]);
        (async () => (${f})(...given))().then(v => done(JSON.stringify({ v })), e => done(JSON.stringify({ error: e.message + '\\n' + e.stack })));`;
      const { v, error } = JSON.parse(await ask('POST', `${at}/execute/async`, { script, args: [JSON.stringify(args)] }));
      if (error) throw new Error(error);
      return v;
    },
    close: async () => {
      await ask('DELETE', at).catch(() => {});
      driver.kill();
      if (server) server.close();
    },
  };
}

// So that the drivers are stopped too.
for (const signal of ['SIGINT', 'SIGTERM']) process.once(signal, () => process.exit(1));

/** `name` is chromium, firefox, webkit, safari, wkwebview or ios. Gives `newPage`, `pages`, which is how many there can be, and `close`. */
exports.launch = async name => {
  const pages = ONE_PAGE.includes(name) ? 1 : Infinity;
  if (name in DRIVERS) return { newPage: () => driven(name), pages, close: async () => {} };
  if (name in OPENERS) return { newPage: () => asking(name), pages, close: async () => {} };
  if (name !== 'chromium') throw new Error(`unknown browser ${name}`);
  const browser = await require('playwright').chromium.launch();
  return {
    pages: Infinity,
    newPage: async () => {
      const page = await browser.newPage({ viewport: { width: 1280, height: 900 } });
      return {
        version: `chromium ${browser.version()}`,
        goto: url => page.goto(url, { timeout: 300_000 }), // other programs can keep the machine busy
        run: (f, ...args) => page.evaluate(`(${f})(...${JSON.stringify(args)})`),
        close: () => page.close(),
      };
    },
    close: () => browser.close(),
  };
};
