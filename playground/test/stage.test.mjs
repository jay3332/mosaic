// Programs that run in the page, in Chromium: as `browser.test.mjs`, and it needs `show.wasm`, which `node build.mjs --show` makes.
import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { createRequire } from 'node:module';
import { extname, join } from 'node:path';
import { after, before, beforeEach, test } from 'node:test';
import { fileURLToPath } from 'node:url';

let chromium;
try {
  ({ chromium } = createRequire(import.meta.url)('playwright'));
} catch {}

const folder = fileURLToPath(new URL('..', import.meta.url)), types = { '.js': 'text/javascript', '.wasm': 'application/wasm' };
const options = { skip: !chromium ? 'there is no Playwright' : !existsSync(join(folder, 'show.wasm')) && 'there is no show.wasm' };
let server, browser, page;

before(async () => {
  if (options.skip) return;
  server = createServer(({ url }, answer) => {
    if (url === '/') return answer.writeHead(200, { 'content-type': 'text/html' }).end('<!doctype html><title>Test</title><style>body { margin: 0 }</style><div id="place" style="width: 400px; height: 300px"></div><button>After</button>');
    const place = join(folder, url);
    if (existsSync(place)) answer.writeHead(200, { 'content-type': types[extname(url)] ?? 'text/plain' }).end(readFileSync(place));
    else answer.writeHead(404).end();
  });
  await new Promise(done => server.listen(0, '127.0.0.1', done));
  browser = await chromium.launch();
});
beforeEach(async () => {
  if (options.skip) return;
  await page?.close();
  page = await browser.newPage();
  page.on('pageerror', error => assert.fail(error));
  await page.goto(`http://127.0.0.1:${server.address().port}/`);
  await page.evaluate(async () => {
    const { Stage } = await import('/compiler/stage.js');
    globalThis.said = [];
    globalThis.stage = new Stage(document.querySelector('#place'), { heard: what => said.push(what) });
  });
});
after(async () => {
  await browser?.close();
  server?.close();
});

const show = (text, more) => page.evaluate(([text, more]) => stage.show({ 'main.mos': text }, more), [text, more]);
/** Waits until the program has printed this. */
const printed = line => page.waitForFunction(line => said.some(({ printed }) => printed?.includes(line)), line, { timeout: 20_000 });
const heard = name => page.waitForFunction(name => said.find(what => what[name])?.[name], name, { timeout: 20_000 }).then(found => found.jsonValue());

const COUNTER = `component Counter {
  state count = 0
  Column {
    Button(on click { count += 1; print("now $count") }, width: 300px, height: 100px) { "$count" }
  }
}
import std.ui.{Button}
`;

test('a program is painted, and hears clicks and keys', options, async () => {
  const shown = await show(COUNTER);
  assert.deepEqual([shown.ok, shown.component], [true, 'main.Counter']);
  await page.waitForTimeout(300);
  const before = await page.locator('#place').screenshot();
  await page.mouse.click(200, 50);
  await printed('now 1');
  assert.equal(await page.evaluate(() => document.querySelector('canvas').style.cursor), 'pointer');
  await page.keyboard.press('Enter');
  await printed('now 2');
  await page.waitForTimeout(300);
  assert.notDeepEqual(await page.locator('#place').screenshot(), before);
  // Its state stays when the text changes.
  await show(COUNTER.replace('now', 'then'));
  await page.keyboard.press('Space');
  await printed('then 3');
});

test('text is written', options, async () => {
  const shown = await show('component A {\n  state name = ""\n  TextInput(bind name, label: "Name")\n  watch name { print("[$name]") }\n}\n');
  assert.equal(shown.ok, true, JSON.stringify(shown));
  await page.waitForTimeout(200);
  await page.mouse.click(60, 15);
  await page.waitForFunction(() => document.activeElement.inputMode === 'text');
  await page.keyboard.type('Zoé');
  await printed('[Zoé]');
  await page.keyboard.press('Backspace');
  await page.keyboard.insertText('ë 😀');
  await printed('[Zoë 😀]');
  await page.keyboard.press('Control+a');
  await page.keyboard.press('Control+x');
  await printed('[]');
});

test('letters that take several keys are written', options, async () => {
  await show('component A {\n  state name = ""\n  TextInput(bind name, label: "Name")\n  watch name { print("[$name]") }\n}\n');
  await page.waitForTimeout(200);
  await page.mouse.click(60, 15);
  await page.waitForFunction(() => document.activeElement.inputMode === 'text');
  await page.keyboard.type('a');
  const keys = await page.context().newCDPSession(page);
  for (const text of ['n', 'ni', '你']) await keys.send('Input.imeSetComposition', { text, selectionStart: text.length, selectionEnd: text.length });
  await keys.send('Input.insertText', { text: '你好' });
  await printed('[a你好]');
  await page.keyboard.type('!');
  await printed('[a你好!]');
  // What was on the way doesn't stay.
  assert.deepEqual(await page.evaluate(() => said.flatMap(({ printed }) => printed ?? []).filter(line => /你你|ni你/.test(line))), []);
});

test('something is dragged', options, async () => {
  const shown = await show('component A {\n  state n = 0.0\n  Slider(value: n, on change(value) { n = value; print("n is ${value.round()}") }, label: "How many")\n}\nimport std.ui.{Slider}\n');
  assert.equal(shown.ok, true, JSON.stringify(shown));
  await page.waitForTimeout(300);
  for (let y = 5; y < 60; y += 5) {
    await page.mouse.move(8, y);
    await page.mouse.down();
    await page.mouse.move(200, y, { steps: 4 });
    // The end is outside of the place.
    await page.mouse.move(600, y, { steps: 4 });
    await page.mouse.up();
  }
  await printed('n is 100');
});

test('fingers scroll and press', options, async () => {
  await page.close();
  page = await browser.newPage({ hasTouch: true });
  await page.goto(`http://127.0.0.1:${server.address().port}/`);
  await page.evaluate(async () => {
    const { Stage } = await import('/compiler/stage.js');
    globalThis.said = [];
    globalThis.stage = new Stage(document.querySelector('#place'), { heard: what => said.push(what) });
  });
  const shown = await show('component A {\n  Scroll(height: 300px) {\n    for i in 0..<40 {\n      Button(on click { print("pressed $i") }, width: 300px, height: 50px) { "$i" }\n    }\n  }\n}\nimport std.ui.{Button}\n');
  assert.equal(shown.ok, true, JSON.stringify(shown));
  await page.waitForTimeout(300);
  await page.touchscreen.tap(100, 20);
  await printed('pressed 0');
  const fingers = await page.context().newCDPSession(page), touch = (type, y) => fingers.send('Input.dispatchTouchEvent', { type, touchPoints: y === undefined ? [] : [{ x: 100, y }] });
  await touch('touchStart', 280);
  for (let y = 260; y >= 20; y -= 20) await touch('touchMove', y);
  await touch('touchEnd');
  await page.waitForTimeout(1500);
  await page.touchscreen.tap(100, 20);
  await page.waitForFunction(() => said.flatMap(({ printed }) => printed ?? []).length > 1);
  const all = await page.evaluate(() => said.flatMap(({ printed }) => printed ?? []));
  assert.equal(all.length, 2, 'the finger that scrolled pressed nothing');
  assert.ok(+all[1].split(' ')[1] >= 3, all[1]);
});

test('time passes', options, async () => {
  await show('component A {\n  consume clock\n  state n = 0\n  mount { while n < 3 { await clock.sleep(50ms); n += 1; print("tick $n") } }\n  Text("$n")\n}\n');
  await printed('tick 3');
});

test('its size is that of the place', options, async () => {
  await show('component A {\n  Column(on resize(size) { print("${size.width}") }) { "a" }\n}\n');
  await printed('400px');
  await page.evaluate(() => document.querySelector('#place').style.width = '320px');
  await printed('320px');
});

test('a mistake while it runs has a place', options, async () => {
  await show('component A {\n  state n = 0\n  Button(on click { n = 1 / n }, width: 300px, height: 200px) { "Go" }\n}\nimport std.ui.{Button}\n');
  await page.waitForTimeout(200);
  await page.mouse.click(100, 100);
  const { message, line } = await heard('stopped');
  assert.equal(line, 3);
  assert.match(message, /zero/);
});

test('a loop that never ends is ended, and the page goes on', options, async () => {
  await show('component A {\n  state n = 0\n  Button(on click { while true { n += 1 } }, width: 300px, height: 200px) { "Go" }\n}\nimport std.ui.{Button}\n');
  await page.waitForTimeout(200);
  await page.mouse.click(100, 100);
  assert.equal(await heard('stuck'), true);
  assert.equal((await show(COUNTER)).ok, true);
  await page.waitForTimeout(300);
  await page.mouse.click(200, 50);
  await printed('now 1');
  assert.equal(await page.evaluate(() => document.querySelectorAll('canvas').length), 1);
});

test('a page that was busy or asleep ends nothing', options, async () => {
  await show(COUNTER);
  await page.evaluate(() => {
    const end = performance.now() + 6000;
    while (performance.now() < end);
  });
  const session = await page.context().newCDPSession(page);
  await session.send('Page.setWebLifecycleState', { state: 'frozen' });
  await new Promise(done => setTimeout(done, 6000));
  await session.send('Page.setWebLifecycleState', { state: 'active' });
  await page.waitForTimeout(1500);
  assert.equal(await page.evaluate(() => said.some(({ stuck }) => stuck)), false);
  await page.mouse.click(200, 50);
  await printed('now 1');
});

test('Tab moves in the program, and after Escape it leaves', options, async () => {
  await show(COUNTER);
  await page.waitForTimeout(200);
  await page.mouse.click(200, 50);
  await page.keyboard.press('Tab');
  assert.equal(await page.evaluate(() => document.activeElement.tagName), 'TEXTAREA');
  await page.keyboard.press('Escape');
  await page.keyboard.press('Tab');
  assert.equal(await page.evaluate(() => document.activeElement.textContent), 'After');
});

test('the rules of the page allow it', options, async () => {
  const rules = /<meta http-equiv="Content-Security-Policy"[^>]*>/.exec(readFileSync(join(folder, 'index.html'), 'utf8'))[0];
  await page.close();
  page = await browser.newPage();
  await page.route('**/strict', route => route.fulfill({ contentType: 'text/html', body: `<!doctype html><title>Test</title>${rules}<div id="place"></div>` }));
  await page.goto(`http://127.0.0.1:${server.address().port}/strict`);
  await page.evaluate(async () => {
    globalThis.said = [];
    document.addEventListener('securitypolicyviolation', event => said.push({ broken: event.violatedDirective }));
    const { Stage } = await import('/compiler/stage.js'), place = document.querySelector('#place');
    Object.assign(place.style, { width: '400px', height: '300px' });
    globalThis.stage = new Stage(place, { heard: what => said.push(what) });
  });
  assert.equal((await show(COUNTER)).ok, true);
  await page.mouse.click(150, 60);
  await printed('now 1');
  assert.deepEqual(await page.evaluate(() => said.filter(what => what.broken)), []);
});

test('an app is shown as a whole', options, async () => {
  const app = `service greeter { func greet() -> string = "hello" }
service Loud for greeter { func greet() -> string = "HELLO" }
component Main {
  consume greeter
  Button(on click { print(greeter.greet()) }, width: 300px, height: 200px) { "Go" }
}
app Harbour {
  provide greeter = Loud()
  window Home { Main() }
}
import std.ui.{Button}
`;
  const shown = await show(app);
  assert.deepEqual([shown.ok, shown.component, shown.components], [true, null, ['main.Main']]);
  await page.waitForTimeout(300);
  await page.mouse.click(200, 100);
  await printed('HELLO');
});

test('the same module makes pages, while a program is shown', options, async () => {
  await show(COUNTER);
  const make = (text, more) => page.evaluate(([text, more]) => stage.compile({ 'main.mos': text }, more), [text, more]);
  const made = await make('func main() { print("made") }\n', { dev: true });
  assert.equal(made.ok, true, JSON.stringify(made));
  assert.match(made.js, /made/);
  assert.match(made.page, /^<!doctype html>/);
  assert.equal((await make('func main() { print(a) }\n')).diagnostics[0].code, 'name.unknown');
  await page.mouse.click(200, 50);
  await printed('now 1');
});

test('a page with views works by itself in a frame, under its rules', options, async () => {
  await show(COUNTER);
  // Scripts and styles in the HTML, and nothing from the network.
  const rules = `<meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src 'unsafe-inline' data:; worker-src 'none'; style-src 'unsafe-inline'; img-src data: blob:; media-src data: blob:; font-src data: blob:; base-uri 'none'; form-action 'none'">`;
  const open = (text, dev) => page.evaluate(async ([text, dev, rules]) => {
    const made = await stage.compile({ 'main.mos': text }, { dev });
    if (!made.ok) return JSON.stringify(made);
    document.querySelector('iframe')?.remove();
    const frame = document.createElement('iframe');
    frame.setAttribute('sandbox', 'allow-scripts');
    Object.assign(frame.style, { position: 'fixed', inset: '0', width: '400px', height: '300px', border: '0', zIndex: 1 });
    // After the doctype: without that the page would be another one.
    frame.srcdoc = made.page.replace(/^<!doctype html>/, `$&${rules}`);
    document.body.append(frame);
    return made.html;
  }, [text, dev, rules]);
  const inside = page.frameLocator('iframe');
  for (const dev of [true, false]) {
    assert.match(await open(COUNTER, dev), /^<!doctype html>.*(app\.css|<style>).*app\.js/s);
    await inside.getByRole('button', { name: '0' }).click();
    await inside.getByRole('button', { name: '1' }).waitFor();
  }
  const places = `app Two {
  route "/" => Home()
  route "/there/:name" => There(name: route.name)
}
component Home { Link("Go", href: "/there/ana") }
component There {
  property name: string
  Text("Hello $name")
}
import std.ui.{Link}
`;
  await open(places, false);
  await inside.getByRole('link', { name: 'Go' }).click();
  await inside.getByText('Hello ana').waitFor();
  // The program that was shown before is still there.
  await page.evaluate(() => document.querySelector('iframe').remove());
  await page.mouse.click(200, 50);
  await printed('now 1');
});

test('the browser paints emoji', options, async () => {
  assert.equal((await show('component A { Text("👋🏽", font: Font(size: 100px, line: 120px)) }\n')).ok, true);
  await page.waitForTimeout(500);
  const picture = (await page.locator('#place').screenshot()).toString('base64');
  const [shown, own] = await page.evaluate(async picture => {
    // The color of skin, which nothing else has.
    const count = context => {
      const { data } = context.getImageData(0, 0, 400, 300);
      return data.filter((value, i) => i % 4 === 0 && value > data[i + 2] + 40).length;
    };
    const context = () => new OffscreenCanvas(400, 300).getContext('2d');
    const image = await createImageBitmap(await (await fetch(`data:image/png;base64,${picture}`)).blob());
    const [one, other] = [context(), context()];
    one.drawImage(image, 0, 0);
    other.font = '100px sans-serif';
    other.fillText('👋🏽', 0, 100);
    return [count(one), count(other)];
  }, picture);
  // A machine without a font with emoji has nothing to show.
  assert.ok(own === 0 || shown > own / 2, `${shown} pixels, and ${own} by the browser`);
});

test('programs with mistakes, without components, and with several', options, async () => {
  assert.equal((await show('component A { Text(b) }\n')).diagnostics[0].code, 'name.unknown');
  assert.match((await show('func f() { print("a") }\n')).reason, /no component/);
  const two = 'component A { Text("a") }\ncomponent B { Text("b") }\n';
  assert.deepEqual((await show(two)).components, ['main.A', 'main.B']);
  assert.equal((await show(two, { component: 'A' })).component, 'main.A');
  assert.equal((await show(two)).component, 'main.A');
});
