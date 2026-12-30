// What browsers open with a page that is installed. Only a person can install one, so `launchQueue` is made up here.
import * as m from 'mosaic';
import { same, test } from './check.js';
import { program, until } from './page.js';

const { child } = m, home = new URL('.', document.baseURI).href, schemes = ['web+todo'], of = address => home + '#opened=' + encodeURIComponent(address);
const file = (name, text) => ({ kind: 'file', name, getFile: async () => { if (text == null) throw Error('it is gone'); return new File([text], name) } });
/** Starts a program at an address, with a queue in which something waits already, and lets `use` send more. */
const started = async (url, waiting, use, { isReload, hasQueue = true, go = true, take = true } = {}) => {
  const before = location.href, own = Object.getOwnPropertyDescriptor(globalThis, 'launchQueue'), told = [];
  let consumer;
  const queue = { setConsumer: f => { consumer = f, waiting.splice(0).forEach(f) } };
  Object.defineProperty(globalThis, 'launchQueue', { value: hasQueue ? queue : undefined, configurable: true });
  if (isReload) performance.getEntriesByType = () => [{ type: 'reload' }];
  history.replaceState(null, '', url);
  try {
    program(up => {
      m.hearLaunches(schemes, go ? (o, place) => told.push([o === m.top._root, place]) : undefined, take ? (o, paths) => told.push([o === m.top._root, ...paths.map(path => path.replace(/\d+/, 'n'))]) : undefined);
      told.push(location.href.slice(home.length));
      const o = child(up);
      o._n = document.createElement('div');
      return o;
    });
    await use?.(launch => consumer(launch), told);
  } finally {
    delete performance.getEntriesByType;
    if (own) Object.defineProperty(globalThis, 'launchQueue', own);
    else delete globalThis.launchQueue;
    history.replaceState(null, '', before);
  }
  return told;
};
const launch = (targetURL, ...files) => ({ targetURL, files });

test('the place of an address', () => {
  const at = address => m.placeOfAddress(address, [...schemes, 'com.example.todo']) ?? null;
  same(['web+todo:/lists/7', ' Web+ToDo:///lists/7?as=table#end ', 'web+todo://lists/7', 'web+todo:', 'com.example.todo:/a:b'].map(at), ['/lists/7', '/lists/7?as=table#end', '/lists/7', '/', '/a:b']);
  same(['todo:/a', 'web+todo:/a\nb', 'web+todo:/\\example.org', 'web+todo', '/lists/7', 'https://example.org', 'javascript:alert(1)', 'web+todo:/' + 'a'.repeat(65536)].map(at), Array(8).fill(null));
});
test('a page that is loaded with an address shows its place once', async () => {
  const url = of('web+todo:/lists/7?a=%20b');
  // The browser says it a second time, and the program begins without it.
  same(await started(url, [launch(url)]), ['', [true, '/lists/7?a=%20b']]);
  // The same after loading the page again, where it is at another place by then.
  same(await started(home + 'lists/7', [launch(url)], undefined, { isReload: true }), ['lists/7']);
  // It can be opened once more.
  same(await started(url, [launch(url)], send => send(launch(url))), ['', [true, '/lists/7?a=%20b'], [true, '/lists/7?a=%20b']]);
  same(await started(home, [], send => send(launch(url)), { isReload: true }), ['']);
});
test('an address that leads nowhere is not shown', async () => {
  for (const address of ['todo:/a', 'https://example.org/', 'javascript:alert(1)', 'web+todo:/\\example.org', 'web+todo:/a\nb']) same(await started(of(address), []), [''], address);
  same(await started(home + '#opened=%E0%A4%A', []), ['']);
  same(await started(home + '#prices', []), ['#prices']);
  same(await started(home, [], send => send(launch(of('todo:/a')))), ['']);
});
test('a page that is there hears of addresses', async () => {
  same(await started(home, [launch(home)], send => {
    send(launch(of('web+todo:/lists/7'))), send(launch(of('web+todo:/lists/7')));
    // Another window was wanted, and a link of the site.
    send(launch(home)), send(launch(home + 'lists/8?q#end'));
  }), ['', [true, '/lists/7'], [true, '/lists/7'], [true, '/lists/8?q#end']]);
  // What the page was loaded for isn't new, also if the server has added a slash.
  same(await started(home + 'lists/7/', [launch(home + 'lists/7')]), ['lists/7/']);
});
test('files are opened together, and again after loading the page anew', async () => {
  for (const isReload of [false, true]) same(await started(home, [launch(home, file('a.todo', 'Tea'), file('gone.todo'), file('b.todo', 'Milk'))], async (send, told) => {
    await until(() => told.length > 1);
    send(launch(home, file('c.todo', ''))), send(launch(home, file('gone.todo')));
    await until(() => told.length > 2);
  }, { isReload }), ['', [true, 'chosen/n/a.todo', 'chosen/n/b.todo'], [true, 'chosen/n/c.todo']]);
  same(await started(home, [launch(home, file('a.todo', 'Tea'))], undefined, { take: false }), ['']);
});
test('a browser without a queue, or a program without places', async () => {
  same(await started(of('web+todo:/a'), [], undefined, { hasQueue: false }), ['', [true, '/a']]);
  same(await started(of('web+todo:/a'), [], undefined, { go: false }), ['']);
  // Older ones only tell of files.
  same(await started(home, [], send => send({ files: [] })), ['']);
});
