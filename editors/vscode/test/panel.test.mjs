// The page of the panel in Chromium, without the editor. Needs Playwright (`NODE_PATH=<folder>`) and playground/show.wasm.
import assert from 'node:assert/strict';
import { after, before, beforeEach, test } from 'node:test';
import { begin, say, skip } from './editor.mjs';

const options = { skip };
let editor, page;
before(async () => {
  if (!skip) editor = await begin();
});
beforeEach(async () => {
  await page?.context().close();
  page = undefined;
});
after(async () => {
  await editor?.end();
});

/** Waits until something is so in the page. */
const until = (what, value) => page.waitForFunction(what, value, { timeout: 20_000 });
const heard = type => page.evaluate(type => heard.filter(message => message.type === type), type);
/** Waits for the first message of this kind since the last one that was waited for. */
const next = async type => {
  const found = await until(type => {
    const at = heard.findIndex(message => message.type === type);
    return at >= 0 && heard.splice(at, 1)[0];
  }, type);
  return found.jsonValue();
};
const shows = component => until(component => heard.findLast(({ type }) => type === 'shown')?.component === component, component);
const line = () => page.locator('#over .line').first();
const printed = text => until(text => document.querySelector('#printed summary').textContent.includes(text), text);
/** The colors of a point of the picture. */
const pixel = async (x, y) => {
  const picture = await page.screenshot({ clip: { x, y, width: 1, height: 1 } });
  return page.evaluate(async bytes => {
    const bitmap = await createImageBitmap(new Blob([new Uint8Array(bytes)]));
    const context = new OffscreenCanvas(1, 1).getContext('2d');
    context.drawImage(bitmap, 0, 0);
    return [...context.getImageData(0, 0, 1, 1).data.slice(0, 3)];
  }, [...picture]);
};
const isBright = async (...at) => (await pixel(...at)).reduce((a, b) => a + b) > 384;

const COUNTER = `export component Counter {
  state count = 0
  Column {
    Button(on click { count += 1; print("now $count") }, width: 300px, height: 100px) { "$count" }
  }
}

export component Other {
  Button(on click { print("other") }, width: 300px, height: 100px) { "Other" }
}
import std.ui.{Button}
`;

test('a changed program goes on where it was', options, async () => {
  page = await editor.open();
  await say(page, { 'main.mos': COUNTER }, { component: 'main.Counter' });
  await shows('main.Counter');
  await page.mouse.click(100, 80);
  await printed('now 1');
  await say(page, { 'main.mos': COUNTER.replace('now', 'then') }, { component: 'main.Counter', gone: [] });
  await until(() => heard.filter(({ type }) => type === 'shown').length > 1);
  await page.mouse.click(100, 80);
  await printed('then 2');
  assert.equal(await page.locator('#printed li').count(), 1, 'what it printed before is gone with the next line');
  assert.deepEqual(page.problems, []);
});

test('with mistakes, the last picture goes on and a line says so', options, async () => {
  page = await editor.open();
  await say(page, { 'main.mos': COUNTER }, { component: 'main.Counter' });
  await shows('main.Counter');
  const wrong = COUNTER.replace('count += 1', 'cuont += 1');
  await say(page, { 'main.mos': wrong }, { component: 'main.Counter', gone: [] });
  await line().waitFor();
  assert.match(await line().textContent(), /^As it was before (an error|2 errors): .*cuont/);
  await page.mouse.click(100, 80);
  await printed('now 1');
  // The look and the component can change all the same.
  await page.locator('#colors').selectOption('light');
  await until(() => heard.filter(({ type }) => type === 'shown').length > 1);
  await page.waitForTimeout(300);
  assert.ok(await isBright(400, 300));
  assert.match(await line().textContent(), /^As it was before/);
  await line().locator('.words').click();
  const { place } = await next('goto');
  assert.deepEqual(place, { file: 'main.mos', line: 4, from: wrong.indexOf('cuont') });
  await say(page, { 'main.mos': COUNTER }, { component: 'main.Counter', gone: [] });
  await until(() => !document.querySelector('#over .line'));
});

test('a mistake that is corrected at once is never spoken of', options, async () => {
  page = await editor.open();
  await say(page, { 'main.mos': COUNTER }, { component: 'main.Counter' });
  await shows('main.Counter');
  await say(page, { 'main.mos': COUNTER.replace('300px', '300p') }, { component: 'main.Counter', gone: [] });
  await page.waitForTimeout(150);
  await say(page, { 'main.mos': COUNTER.replace('300px', '301px') }, { component: 'main.Counter', gone: [] });
  await page.waitForTimeout(800);
  assert.equal(await line().count(), 0);
});

test('a program that never was right says why there is no picture', options, async () => {
  page = await editor.open();
  await say(page, { 'main.mos': 'component A { cuont }' });
  await until(() => document.querySelector('#over .line'));
  assert.match(await page.locator('#empty').textContent(), /as soon as there are no errors/);
  assert.match(await line().textContent(), /cuont/);
  await page.evaluate(() => postMessage({ type: 'nothing', why: 'words.mos has nothing to show.' }));
  await until(() => document.querySelector('#empty').textContent === 'words.mos has nothing to show.');
  await say(page, { 'main.mos': COUNTER });
  await shows('main.Other');
  assert.equal(await page.locator('#empty').isVisible(), false);
  // Another file without anything is no reason to take the picture away.
  await page.evaluate(() => postMessage({ type: 'nothing', why: 'words.mos has nothing to show.' }));
  await line().waitFor();
  assert.equal(await page.locator('canvas').isVisible(), true);
});

test('it follows the cursor, or stays', options, async () => {
  page = await editor.open();
  await say(page, { 'main.mos': COUNTER }, { component: 'main.Counter' });
  await shows('main.Counter');
  await say(page, {}, { component: 'main.Other', gone: [] });
  await shows('main.Other');
  // A click in the picture has moved the cursor.
  await say(page, {}, { component: 'main.Counter', gone: [], isFromHere: true });
  assert.equal(await page.locator('#component').inputValue(), 'main.Other');
  const stay = page.locator('#stay');
  assert.equal(await stay.getAttribute('aria-pressed'), 'false');
  await stay.click();
  await say(page, {}, { component: 'main.Counter', gone: [] });
  await page.waitForTimeout(200);
  assert.equal(await page.locator('#component').inputValue(), 'main.Other');
  assert.deepEqual((await heard('shown')).at(-1), { type: 'shown', component: 'main.Other', stays: true });
  assert.equal(await page.evaluate(() => kept.stays), 'main.Other');
  await stay.click();
  await shows('main.Counter');
  assert.equal(await page.evaluate(() => 'stays' in kept && kept.stays !== undefined), false);
  // Whoever chooses another one wants to see that.
  await page.locator('#component').selectOption('main.Other');
  await shows('main.Other');
  assert.equal(await stay.getAttribute('aria-pressed'), 'true');
});

test('it stays with the app, wherever the cursor is', options, async () => {
  page = await editor.open();
  const app = `${COUNTER}\napp Small {\n  window Main { Counter() }\n}\n`;
  await say(page, { 'main.mos': app }, { component: 'main.Other' });
  await shows('main.Other');
  await page.locator('#component').selectOption('');
  await shows(null);
  await say(page, { 'main.mos': `${app}\n` }, { component: 'main.Other', gone: [] });
  await until(() => heard.filter(({ type }) => type === 'shown').length > 3);
  assert.deepEqual((await heard('shown')).at(-1), { type: 'shown', component: null, stays: true });
});

test('what it stays with can be gone, also since the editor was closed', options, async () => {
  page = await editor.open({ kept: { stays: 'main.Before' } });
  await say(page, { 'main.mos': COUNTER }, { component: 'main.Counter' });
  await page.locator('#empty button').waitFor();
  assert.match(await page.locator('#empty').textContent(), /no component main\.Before/);
  await page.locator('#empty button').click();
  await shows('main.Counter');
  await page.locator('#stay').click();
  await say(page, { 'main.mos': COUNTER.replace('Counter', 'Count') }, { component: 'main.Count', gone: [] });
  await line().locator('button').click();
  await shows('main.Count');
  assert.equal(await line().count(), 0);
  // The file is gone in which the cursor was when it began to stay.
  await page.locator('#stay').click();
  await page.evaluate(() => postMessage({ type: 'nothing', why: 'main.mos has nothing to show.' }));
  await line().locator('button').click();
  assert.deepEqual((await heard('shown')).at(-1), { type: 'shown', component: 'main.Count', stays: false });
});

test('a second panel stays with what it begins with, also after the editor was closed', options, async () => {
  page = await editor.open({ start: { stays: true } });
  await say(page, { 'main.mos': COUNTER }, { component: 'main.Counter' });
  await shows('main.Counter');
  await say(page, {}, { component: 'main.Other', gone: [] });
  await page.waitForTimeout(200);
  assert.deepEqual((await heard('shown')).at(-1), { type: 'shown', component: 'main.Counter', stays: true });
  const kept = await page.evaluate(() => globalThis.kept);
  assert.equal(kept.spot.uri, 'file:///main.mos');
  await page.context().close();
  page = await editor.open({ kept });
  await say(page, { 'main.mos': COUNTER }, { component: 'main.Other' });
  await shows('main.Counter');
  // It has another name now, so there is nothing to stay with. The picture goes on.
  await say(page, { 'main.mos': COUNTER.replace('Counter', 'Count') }, { component: 'main.Other', gone: [] });
  await line().waitFor();
  assert.match(await line().textContent(), /no component `?main\.Counter/i);
});

test('sizes and colors', options, async () => {
  page = await editor.open({ theme: 'light' });
  await say(page, { 'main.mos': `component A {\n  "Hello"\n}\n` });
  await shows('main.A');
  await page.waitForTimeout(300);
  assert.ok(await isBright(240, 550));
  await page.evaluate(() => setTheme('dark'));
  await until(() => heard.filter(({ type }) => type === 'shown').length > 1);
  await page.waitForTimeout(300);
  assert.ok(!await isBright(240, 550), 'as the editor');
  await page.locator('#colors').selectOption('light');
  await page.waitForTimeout(500);
  assert.ok(await isBright(240, 550), 'light, whatever the editor is');
  await page.locator('#size').selectOption('phone');
  const box = await page.locator('#window').boundingBox();
  assert.ok(box.height < 600 && Math.abs(box.width / box.height - 390 / 844) < 0.01, JSON.stringify(box));
  assert.match(await page.locator('#zoom').textContent(), /^6\d %$/);
  await page.locator('#size').selectOption('own');
  assert.equal(await page.locator('#own').isVisible(), true);
  await page.locator('#wide').fill('200');
  await page.locator('#high').fill('100');
  await page.waitForTimeout(200);
  assert.deepEqual(await page.locator('#window').boundingBox().then(({ width, height }) => [width, height]), [200, 100]);
  const { chosen } = (await heard('choose')).at(-1);
  assert.deepEqual(chosen, { colors: 'light', size: 'own', own: [200, 100] });
  await page.context().close();
  page = await editor.open({ start: { chosen } });
  assert.deepEqual(await page.locator('#window').boundingBox().then(({ width, height }) => [width, height]), [200, 100], 'as it was chosen before');
});

test('the pointer hits what is under it, also when the picture is smaller', options, async () => {
  page = await editor.open({ start: { chosen: { size: 'own', own: [2000, 1000] } } });
  await say(page, { 'main.mos': `component A {\n  Column {\n    Button(on click => print("one"), width: 2000px, height: 500px) { "One" }\n    Button(on click => print("two"), width: 2000px, height: 500px) { "Two" }\n  }\n}\nimport std.ui.{Button}\n` });
  await shows('main.A');
  await page.waitForTimeout(200);
  const { x, y, width, height } = await page.locator('#window').boundingBox();
  assert.ok(width < 480);
  await page.mouse.click(x + width - 5, y + height * 0.6);
  await printed('two');
  await page.mouse.click(x + 5, y + height * 0.4);
  await printed('one');
});

test('a program that stops says why, and where', options, async () => {
  page = await editor.open();
  const text = 'component A {\n  state list = [1]\n  state at = 0\n  Button(on click { at = 5 }, width: 300px, height: 100px) { "${list[at]}" }\n}\nimport std.ui.{Button}\n';
  await say(page, { 'main.mos': text });
  await shows('main.A');
  await page.mouse.click(100, 80);
  await line().waitFor();
  assert.match(await line().textContent(), /^Stopped: /);
  await line().locator('.words').click();
  assert.equal((await next('goto')).place.line, 4);
  await line().getByRole('button', { name: 'Run again' }).click();
  await until(() => heard.filter(({ type }) => type === 'shown').length > 1);
  await page.waitForTimeout(200);
  await page.mouse.click(100, 80);
  await line().waitFor();
});

test('a loop that never ends is ended, and the next text runs', options, async () => {
  page = await editor.open();
  const loop = COUNTER.replace('count += 1;', 'while true { count += 1 };');
  await say(page, { 'main.mos': loop }, { component: 'main.Counter' });
  await shows('main.Counter');
  await page.mouse.click(100, 80);
  await until(() => document.querySelector('#empty button') || document.querySelector('#over .line'));
  assert.match(await page.evaluate(() => document.querySelector('#empty').textContent + document.querySelector('#over').textContent), /loop|never|long/i);
  await say(page, { 'main.mos': COUNTER }, { component: 'main.Counter', gone: [] });
  await until(() => heard.filter(({ type }) => type === 'shown').length > 1);
  await page.waitForTimeout(200);
  await page.mouse.click(100, 80);
  await printed('now 1');
});

test("a program is somebody else's text, and only ever text", options, async () => {
  page = await editor.open();
  const evil = '<img src=x onerror=alert(1)><script>alert(2)</script>';
  await say(page, { 'main.mos': `export component App {
  consume window
  mount { print("${evil}") }
  Row {
    Button(on click => window.open_url("javascript:alert(3)"), width: 100px, height: 100px) { "a" }
    Button(on click => window.open_url("https://bank.example@evil.example/<b>"), width: 100px, height: 100px) { "b" }
  }
}
import std.ui.{Button}
` });
  await printed('<img');
  await page.mouse.click(50, 80);
  await page.waitForTimeout(300);
  assert.equal(await page.locator('a').count(), 0, 'it leads nowhere but into the web');
  await page.mouse.click(170, 80);
  // Only a click opens it, which the editor asks about, and the name before the `@` doesn't look like another place.
  await printed('It wants to open https://evil.example/');
  assert.equal(await page.locator('#printed a').getAttribute('href'), 'https://evil.example/%3Cb%3E');
  await page.evaluate(why => postMessage({ type: 'nothing', why }), evil);
  await line().waitFor();
  assert.equal(await page.locator('img, script:not([src])').count(), 0);
  assert.match(await line().textContent(), /<script>alert/);
  assert.deepEqual(page.problems, []);
});

test('everything can be done with the keyboard, in 300 px', options, async () => {
  page = await editor.open({ width: 300 });
  await say(page, { 'main.mos': COUNTER }, { component: 'main.Counter' });
  await shows('main.Counter');
  assert.equal(await page.evaluate(() => document.documentElement.scrollWidth), 300);
  const places = [];
  for (let i = 0; i < 5; i++) {
    await page.keyboard.press('Tab');
    places.push(await page.evaluate(() => document.activeElement.id || document.activeElement.localName));
  }
  assert.deepEqual(places, ['component', 'stay', 'size', 'colors', 'textarea']);
  await page.keyboard.press('Tab');
  await page.keyboard.press('Enter');
  await printed('now 1');
  // Escape and Tab leave the program.
  await page.keyboard.press('Escape');
  await page.keyboard.press('Tab');
  assert.notEqual(await page.evaluate(() => document.activeElement.localName), 'textarea');
});

const CARD = `/// How it feels.
export enum Size {
  case small
  case large
}

theme Wood: Base { color { accent = #0a5f7a } }

component Row {
  property name: string
  Text("Row of $name")
}

export component Card {
  property title: string
  property count: int = 1
  property loud: bool = false
  property size: Size = .small
  property done: (string) -> void = name => print(name)
  state pressed = 0
  Column {
    Box(width: 200px, height: 50px, background: raw #ff0000)
    Row(name: title)
    Button(on click { pressed += 1; print("$title $count $loud \${size == .large}, pressed $pressed") }, width: 200px, height: 50px) { "Press" }
  }
}
import std.ui.{Base, Button}
`;

test('properties and theme can be chosen, and the program goes on', options, async () => {
  page = await editor.open({ height: 700 });
  await say(page, { 'main.mos': CARD }, { component: 'main.Card' });
  await shows('main.Card');
  const more = page.locator('#more'), form = page.locator('#choices');
  assert.equal(await form.isVisible(), false);
  await more.click();
  assert.deepEqual(await form.locator('label > span').allTextContents(), ['title', 'count', 'loud', 'size', 'Theme']);
  const box = await page.locator('#window').boundingBox();
  const press = () => page.mouse.click(box.x + 20, box.y + 90);
  await press();
  await printed('1 false false, pressed 1');
  await form.getByLabel('title', { exact: true }).fill('Tea');
  await form.getByLabel('count', { exact: true }).fill('7');
  await form.getByLabel('loud', { exact: true }).check();
  await form.getByLabel('size', { exact: true }).selectOption('large');
  // As soon as the program has them, they can be taken back.
  const given = count => until(count => document.querySelectorAll('#choices button:enabled').length === count, count);
  await given(4);
  await press();
  await printed('Tea 7 true true, pressed 2');
  const { chosen } = (await heard('choose')).at(-1);
  assert.deepEqual(chosen, { isOpen: true, props: { 'main.Card': { title: 'Tea', count: 7, loud: true, size: 'large' } } });
  // Back to what the component says.
  await form.getByRole('button', { name: 'count' }).click();
  await given(3);
  assert.equal(await form.getByLabel('count', { exact: true }).inputValue(), '1');
  assert.equal(await page.evaluate(() => document.activeElement.type), 'number');
  await form.getByLabel('Theme', { exact: true }).selectOption('Wood');
  await until(() => heard.findLast(({ type }) => type === 'choose').chosen.theme === 'Wood');
  // Another package has no such theme, and is shown with its own.
  await say(page, { 'main.mos': COUNTER }, { component: 'main.Counter' });
  await shows('main.Counter');
  assert.equal(await line().isVisible(), false);
});

test('a text that may be missing can be written without quotes', options, async () => {
  page = await editor.open({ start: { chosen: { isOpen: true } } });
  await say(page, { 'main.mos': `export component Card {
  property title: string?
  Text(title ?? "nobody")
}
` }, { component: 'main.Card' });
  await shows('main.Card');
  const field = page.locator('#choices').getByLabel('title', { exact: true });
  const chosen = async text => {
    await field.fill(text);
    return page.evaluate(() => heard.findLast(({ type }) => type === 'choose').chosen.props['main.Card'].title);
  };
  assert.equal(await field.inputValue(), 'null');
  assert.deepEqual([await chosen('12 cups'), await chosen('"null"'), await chosen('null')], ['12 cups', 'null', null]);
  assert.equal(await chosen('"half'), null);
  assert.equal(await field.getAttribute('aria-invalid'), 'true');
});

test('a view leads to its line with Alt, and is marked before', options, async () => {
  page = await editor.open();
  await say(page, { 'main.mos': CARD }, { component: 'main.Card' });
  await shows('main.Card');
  const box = await page.locator('#window').boundingBox(), mark = page.locator('#mark');
  await page.mouse.move(box.x + 20, box.y + 20);
  assert.equal(await mark.isVisible(), false);
  await page.keyboard.down('Alt');
  await mark.waitFor();
  assert.deepEqual(await mark.boundingBox(), { x: box.x, y: box.y, width: 200, height: 50 });
  await page.mouse.click(box.x + 20, box.y + 20);
  const { place } = await next('goto');
  assert.deepEqual([place.file, place.line, CARD.slice(place.from, place.from + 4)], ['main.mos', CARD.split('\n').findIndex(line => line.includes('Box(')) + 1, 'Box(']);
  // The program doesn't hear of it.
  await page.mouse.click(box.x + 20, box.y + 90);
  assert.match(CARD.split('\n')[(await next('goto')).place.line - 1], /Button/);
  await page.keyboard.up('Alt');
  await mark.waitFor({ state: 'hidden' });
  assert.equal(await page.locator('#printed').isVisible(), false);
  await page.mouse.click(box.x + 20, box.y + 90);
  await printed('pressed 1');
  // The same with the keyboard, for the view that has the focus.
  await page.keyboard.press('Alt+Enter');
  assert.match(CARD.split('\n')[(await next('goto')).place.line - 1], /Button/);
});

test('the panel says who plays services', options, async () => {
  page = await editor.open({ width: 800 });
  await say(page, { 'main.mos': `service weather { func now() -> string }
service Sunny for weather { func now() -> string = "sunny" }
service Rainy for weather { func now() -> string = "rainy" }
export component Sky {
  consume weather
  consume http
  async computed page = http.get("https://example.com/sky")
  mount { print(weather.now()) }
  match page {
    case .loading => "Loading"
    case .ready => "There"
    case .failed => "Failed"
  }
}
` });
  await printed('sunny');
  await until(() => document.querySelector('#around').textContent.includes('GET https://example.com/sky'));
  assert.match(await page.locator('#around').textContent(), /^Stand-ins: weather \(Sunny\), http \(nobody answers\)/);
  await page.locator('#more').click();
  await page.getByLabel('weather').selectOption('Rainy');
  await printed('rainy');
});

test('files that the component does not need may have errors', options, async () => {
  page = await editor.open();
  await say(page, { 'a.mos': 'export component A { "a" }', 'b.mos': 'export func b(it: Strange) {}' }, { component: 'a.A' });
  await shows('a.A');
  assert.equal(await page.locator('#around').textContent(), 'Without b.mos, because of errors there');
});
