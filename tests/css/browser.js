// Opens pages in a browser: in Chromium with Playwright, in Firefox and WebKitGTK through their WebDrivers, `geckodriver` and `WebKitWebDriver`.
// See README.md in this directory.
const { spawn } = require('child_process');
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
};

const freePort = () => new Promise(done => {
  const server = net.createServer().listen(0, '127.0.0.1', () => {
    const { port } = server.address();
    server.close(() => done(port));
  });
});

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
  return {
    version: `${found.browserName} ${found.browserVersion}`,
    goto: url => ask('POST', `${at}/url`, { url }),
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
    },
  };
}

// So that the drivers are stopped too.
for (const signal of ['SIGINT', 'SIGTERM']) process.once(signal, () => process.exit(1));

/** `name` is chromium, firefox or webkit. Gives `newPage`, `version` and `close`. */
exports.launch = async name => {
  if (name in DRIVERS) return { newPage: () => driven(name), close: async () => {} };
  if (name !== 'chromium') throw new Error(`unknown browser ${name}`);
  const browser = await require('playwright').chromium.launch();
  return {
    newPage: async () => {
      const page = await browser.newPage({ viewport: { width: 1280, height: 900 } });
      return {
        version: `chromium ${browser.version()}`,
        goto: url => page.goto(url),
        run: (f, ...args) => page.evaluate(`(${f})(...${JSON.stringify(args)})`),
        close: () => page.close(),
      };
    },
    close: () => browser.close(),
  };
};
