// What the page says while somebody writes, in Chromium: hover, definitions, completion and signatures. `NODE_PATH=<folder with playwright> node --test
// test/ask.test.mjs`. Most of it needs a `mosaic.wasm` that has the request `ask`. For slow answers and rare ones, the page gets made up ones.
import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { after, before, test } from 'node:test';
import { open } from '../compiler/module.js';
import { serve } from '../serve.mjs';

let chromium;
try {
  ({ chromium } = createRequire(import.meta.url)('playwright'));
} catch {}
const file = new URL('../mosaic.wasm', import.meta.url), options = { skip: !chromium && 'there is no Playwright' || !existsSync(file) && 'there is no mosaic.wasm' };
const real = { skip: options.skip || !open(new WebAssembly.Module(readFileSync(file))).ask({ do: 'version' }).requests.includes('ask') && 'mosaic.wasm has no `ask`' };

let site, browser;
before(async () => {
  if (options.skip) return;
  site = await serve();
  browser = await chromium.launch();
});
after(async () => {
  await browser?.close();
  site?.close();
});

/**
 * Opens the page. `answer` gets a message for the language server in place of the module, and runs in the page.
 * @param {any} [options]
 */
const visit = async ({ answer, wait = 0, ...how } = {}) => {
  const context = await browser.newContext({ viewport: { width: 1280, height: 800 }, ...how }), page = await context.newPage(), wrong = [];
  page.on('pageerror', error => wrong.push(error.stack || error.message));
  if (answer !== undefined) await page.addInitScript(`{
    const answer = ${answer}, Real = Worker;
    window.asked = [];
    window.Worker = class extends Real {
      set onmessage(hear) {
        super.onmessage = event => {
          const { answer: said } = event.data;
          if (said?.requests && !said.requests.includes('ask')) said.requests.push('ask');
          if (said?.requests && !answer) said.requests = said.requests.filter(name => name !== 'ask');
          hear(event);
        };
        this.hear = hear;
      }
      postMessage(data) {
        const message = data.question?.message;
        if (!message) return super.postMessage(data);
        window.asked.push(message.method);
        setTimeout(() => this.hear({ data: { id: data.id, answer: { ok: true, said: [{ id: message.id, result: answer(message, data.question.files[0].text) ?? null }] } } }), ${wait});
      }
    };
  }`);
  await page.goto(site.address);
  await page.waitForFunction(() => /^(No problems|\d+ (error|warning|note))/.test(document.getElementById('problems-text')?.textContent ?? ''));
  return Object.assign(page, { done: async () => {
    await context.close();
    assert.deepEqual(wrong, []);
  } });
};
/** Puts a text there, with the caret at `|`, as pasting does. */
const put = (page, text) => page.evaluate(text => {
  const area = document.getElementById('text'), at = text.indexOf('|');
  area.focus();
  area.select();
  document.execCommand('insertText', false, text.replace('|', ''));
  area.setSelectionRange(at, at);
}, text);
const textOf = page => page.inputValue('#text');
/** The text with `|` at the caret. */
const withCaret = page => page.evaluate(() => {
  const { value, selectionStart, selectionEnd } = document.getElementById('text');
  return `${value.slice(0, selectionStart)}|${selectionEnd > selectionStart ? `${value.slice(selectionStart, selectionEnd)}|` : ''}${value.slice(selectionEnd)}`;
});
const names = (page, place = '#suggestions') => page.$$eval(`${place}:not([hidden]) .name`, all => all.map(name => name.textContent));
const listed = (page, name, place = '#suggestions') => page.waitForFunction(([place, name]) => [...document.querySelectorAll(`${place}:not([hidden]) .name`)].some(entry => entry.textContent === name), [place, name]);
const gone = (page, id) => page.waitForSelector(id, { state: 'hidden' });
/** Where a word is on the screen, in the editor that can be seen. */
const spot = (page, word, line = '') => page.evaluate(([word, line]) => {
  const library = document.getElementById('library');
  for (const row of (library.hidden ? document.getElementById('editor') : library).querySelectorAll('.row')) {
    if (!row.textContent.includes(line)) continue;
    const walker = document.createTreeWalker(row, NodeFilter.SHOW_TEXT), range = document.createRange();
    for (let node; node = walker.nextNode();) {
      const at = node.data.indexOf(word);
      if (at < 0) continue;
      range.setStart(node, at);
      range.setEnd(node, at + word.length);
      const { x, y, width, height } = range.getBoundingClientRect();
      return { x: x + width / 2, y: y + height / 2, top: y, bottom: y + height };
    }
  }
}, [word, line]);
const boxOf = (page, id) => page.locator(id).boundingBox();

const program = `/// Says hello.
func hello(name: string, times: int = 1) -> string = "Hi $name"

export component App {
  state name = ""
  Column(gap: space.md) {
    Button(icon: .plus, on click => name = hello("a")) { "Go" }
    Text(name, color: color.danger)
    |
  }
}
import std.ui.{Button}
`;

// ---- Completion

test('a word gets a list, and only what was chosen is inserted', real, async () => {
  const page = await visit();
  await put(page, program);
  await page.keyboard.type('Col', { delay: 20 });
  await listed(page, 'Column');
  assert.equal(await page.textContent('#suggestions .entry b'), 'Col');
  assert.equal(await page.locator('#suggestions [aria-selected=true]').count(), 0);
  assert.equal(await page.getAttribute('#text', 'aria-activedescendant'), null);
  // Enter is a line break as long as nobody has chosen anything.
  await page.keyboard.press('Enter');
  assert.equal(await textOf(page), program.replace('|', 'Col\n    '));
  await gone(page, '#suggestions');
  await page.keyboard.press('Control+z');
  await page.keyboard.press('Backspace');
  await page.keyboard.press('Control+Space');
  await listed(page, 'Column');
  // Whoever asks for the list has chosen its first entry.
  await page.waitForSelector('#suggestions [aria-selected=true]');
  const now = await page.getAttribute('#text', 'aria-activedescendant');
  assert.equal(await page.getAttribute(`#${now}`, 'aria-selected'), 'true');
  await page.keyboard.press('Escape');
  await gone(page, '#suggestions');
  assert.equal(await textOf(page), program.replace('|', 'Co'));
  await page.done();
});

test('Tab takes the first, the arrows and Enter another one, and one undo takes it back', real, async () => {
  const page = await visit();
  await put(page, program);
  await page.keyboard.type('Bu', { delay: 20 });
  await listed(page, 'Button');
  await page.keyboard.press('Tab');
  assert.equal(await withCaret(page), program.replace('|', 'Button(|)'));
  await page.keyboard.press('Escape');
  await page.keyboard.press('Control+z');
  assert.equal(await withCaret(page), program.replace('|', 'Bu|'));
  await page.keyboard.press('Control+Space');
  await listed(page, 'IconButton');
  const all = await names(page);
  for (let i = 0; i < all.indexOf('IconButton'); i++) await page.keyboard.press('ArrowDown');
  await page.keyboard.press('Enter');
  // What isn't imported yet comes with its import, and both go together.
  assert.equal(await withCaret(page), program.replace('|', 'IconButton(|)').replace('{Button}', '{Button, IconButton}'));
  await page.keyboard.press('Escape');
  await page.keyboard.press('Control+z');
  assert.equal(await withCaret(page), program.replace('|', 'Bu|'));
  await page.done();
});

test('somebody who types quickly gets what they type', real, async () => {
  const page = await visit(), typed = ['Row {', 'Text("Hi $name", color: color.text)', '}', 'Text("b")', 'if name == "a" {', 'Text("c")', '}', ''];
  for (const delay of [0, 15, 60]) {
    await put(page, program);
    for (const line of typed) {
      await page.keyboard.type(line, { delay });
      await page.keyboard.press('Enter');
    }
    const text = await textOf(page), wanted = 'Row {\n      Text("Hi $name", color: color.text)\n    }\n    Text("b")\n    if name == "a" {\n      Text("c")\n    }';
    assert.ok(text.includes(wanted), text);
  }
  await page.done();
});

test('after a point there are members, with colors, and going on in the middle of a word replaces it', real, async () => {
  const page = await visit();
  await put(page, program.replace('color.danger', 'color|.danger').replace('    |\n', ''));
  await page.keyboard.press('ArrowRight');
  await page.keyboard.press('Control+Space');
  await listed(page, 'surface');
  assert.match(await page.$eval('#suggestions .swatch', swatch => swatch.style.getPropertyValue('--is')), /^#[\da-f]{6}/);
  await page.keyboard.press('Escape');
  await page.keyboard.type('text_m', { delay: 20 });
  await listed(page, 'text_muted');
  await page.keyboard.press('Tab');
  assert.match(await withCaret(page), /color: color\.text_muted\|\)/);
  // Icons are there as what they are.
  await put(page, program.replace('.plus', '|'));
  await page.keyboard.type('.arr', { delay: 20 });
  await listed(page, 'arrow_up');
  await page.waitForFunction(() => [...document.querySelectorAll('#suggestions .entry')].every(entry => entry.querySelector('.drawing path')));
  await page.done();
});

test('documentation is beside the chosen one, and nothing leaves the window', real, async () => {
  for (const width of [1280, 700, 390]) {
    const page = await visit({ viewport: { width, height: 700 } });
    await put(page, program);
    await page.keyboard.type('Bu', { delay: 20 });
    await listed(page, 'Button');
    assert.ok(await page.isHidden('#suggestion'));
    await page.keyboard.press('ArrowDown');
    if (width > 390) {
      await page.waitForSelector('#suggestion:not([hidden])');
      assert.match(await page.textContent('#suggestion'), /component Button/);
      const list = await boxOf(page, '#suggestions'), about = await boxOf(page, '#suggestion');
      assert.ok(about.x >= list.x + list.width || about.x + about.width <= list.x);
      assert.ok(about.x >= 0 && about.x + about.width <= width);
    } else {
      await page.waitForTimeout(300);
      assert.ok(await page.isHidden('#suggestion'));
    }
    const { x, width: wide } = await boxOf(page, '#suggestions');
    assert.ok(x >= 0 && x + wide <= width);
    await page.done();
  }
});

/** Entries as the server sends them, for the word before the caret. */
const entries = `({ method, params }) => {
  const { line, character } = params.position ?? {}, place = from => ({ start: { line, character: from }, end: { line, character } });
  const entry = (label, newText = label, more = {}) => ({ label, kind: 3, textEdit: { newText, insert: place(more.from ?? character - 1), replace: place(more.from ?? character - 1) }, ...more });
  if (method === 'textDocument/completion') return { isIncomplete: false, items: [
    entry('loop', 'for \${1:item} in \${2:items} {\\n  $0\\n}', { insertTextFormat: 2 }), entry('later'), entry('lend', undefined, { additionalTextEdits: [{ range: { start: { line: 0, character: 0 }, end: { line: 0, character: 0 } }, newText: 'import { lend } from "./bank"\\n' }] }), entry('l' + 'ong_'.repeat(60), undefined, { labelDetails: { description: 'Something<With, A, Long, Type>'.repeat(9) } }),
    ...Array.from({ length: 300 }, (_, i) => entry('l' + i)),
  ] };
  return MORE;
}`;
const made = (more = 'null') => entries.replace('MORE', more);

test('Tab goes through the places to fill in, and Escape ends that', options, async () => {
  const page = await visit({ answer: made() });
  await put(page, 'func a() {\n  |\n}\n');
  await page.keyboard.type('l');
  await listed(page, 'loop');
  await page.keyboard.press('Tab');
  assert.equal(await withCaret(page), 'func a() {\n  for |item| in items {\n    \n  }\n}\n');
  assert.equal(await page.locator('.copy .place').count(), 2);
  await page.keyboard.type('x, ');
  await page.keyboard.press('Tab');
  assert.equal(await withCaret(page), 'func a() {\n  for x,  in |items| {\n    \n  }\n}\n');
  await page.keyboard.press('Shift+Tab');
  assert.equal(await withCaret(page), 'func a() {\n  for |x, | in items {\n    \n  }\n}\n');
  await page.keyboard.press('Tab');
  await page.keyboard.press('Tab');
  assert.equal(await withCaret(page), 'func a() {\n  for x,  in items {\n    |\n  }\n}\n');
  assert.equal(await page.locator('.copy .place').count(), 0);
  // It is an ordinary key again.
  await page.keyboard.press('Tab');
  assert.equal(await withCaret(page), 'func a() {\n  for x,  in items {\n      |\n  }\n}\n');
  await page.done();
});

test('what is somewhere else is imported, and one undo takes back both', options, async () => {
  const page = await visit({ answer: made() }), begin = `${'// A line.\n'.repeat(60)}let a = |\n`, top = async () => (await spot(page, 'let')).top;
  await put(page, begin);
  await page.keyboard.type('len', { delay: 20 });
  await listed(page, 'lend');
  const before = await top();
  await page.keyboard.press('Tab');
  assert.equal(await withCaret(page), `import { lend } from "./bank"\n${begin.replace('|', 'lend|')}`);
  assert.ok(Math.abs(await top() - before) < 2, 'the line with the caret stays where it is');
  await page.keyboard.press('Control+z');
  assert.equal(await withCaret(page), begin.replace('|', 'len|'));
  await page.done();
});

test('long lists and long names', options, async () => {
  const page = await visit({ answer: made() });
  await put(page, '|\n');
  await page.keyboard.type('l');
  await listed(page, 'later');
  assert.ok(await page.locator('#suggestions .entry').count() < 30);
  const { width } = await boxOf(page, '#suggestions');
  for (const { x, right, left } of await page.$$eval('#suggestions .entry > *', all => all.map(part => ({ x: part.getBoundingClientRect().x, right: part.getBoundingClientRect().right, left: part.closest('#suggestions').getBoundingClientRect().x })))) assert.ok(x >= left && right <= left + width);
  await page.keyboard.press('ArrowUp');
  await listed(page, 'l299');
  assert.equal(await page.textContent('#suggestions [aria-selected=true] .name'), 'l299');
  await page.keyboard.press('ArrowDown');
  assert.equal(await page.textContent('#suggestions [aria-selected=true] .name'), 'loop');
  await page.keyboard.press('PageDown');
  await page.keyboard.press('PageDown');
  const [list, chosen] = [await boxOf(page, '#suggestions'), await boxOf(page, '#suggestions [aria-selected=true]')];
  assert.ok(chosen.y >= list.y && chosen.y + chosen.height <= list.y + list.height);
  await page.locator('#suggestions .entry', { hasText: /^l1\d$/ }).first().click();
  assert.match(await textOf(page), /^l1\d\n$/);
  assert.ok(await page.evaluate(() => document.activeElement.id === 'text'));
  await page.done();
});

test('letters never wait for answers, and nobody hears answers that are too late', options, async () => {
  const page = await visit({ answer: made(), wait: 700 });
  await put(page, '|\n');
  await page.evaluate(() => {
    window.times = [];
    const area = document.getElementById('text');
    area.addEventListener('keydown', () => {
      const begun = performance.now();
      requestAnimationFrame(() => window.times.push({ time: performance.now() - begun, isThere: document.querySelector('.copy .row').textContent === area.value.split('\n')[0] }));
    });
  });
  await page.keyboard.type('later lo', { delay: 40 });
  const times = await page.evaluate(() => window.times);
  assert.equal(times.length, 8);
  assert.ok(times.every(({ isThere }) => isThere));
  // Only the one that is being answered and the last one are asked at all.
  assert.ok(await page.isHidden('#suggestions'));
  await listed(page, 'loop');
  assert.ok((await page.evaluate(() => window.asked)).filter(method => method === 'textDocument/completion').length <= 3);
  await page.keyboard.press('Home');
  await gone(page, '#suggestions');
  await page.done();
});

test('an input method is left alone', options, async () => {
  const page = await visit({ answer: made() }), client = await page.context().newCDPSession(page);
  await put(page, '// |\n');
  for (const text of ['ｎ', 'に', 'にほ', '日本']) {
    await client.send('Input.imeSetComposition', { text, selectionStart: text.length, selectionEnd: text.length });
    await page.waitForTimeout(60);
    assert.ok(await page.isHidden('#suggestions'));
  }
  await client.send('Input.insertText', { text: '日本' });
  await page.waitForTimeout(100);
  assert.equal(await withCaret(page), '// 日本|\n');
  assert.ok(await page.isHidden('#suggestions'));
  // A list that is there already goes when one begins.
  await page.keyboard.type(' l');
  await listed(page, 'later');
  await client.send('Input.imeSetComposition', { text: '´', selectionStart: 1, selectionEnd: 1 });
  await gone(page, '#suggestions');
  await client.send('Input.insertText', { text: 'é' });
  assert.equal(await withCaret(page), '// 日本 lé|\n');
  await page.done();
});

const phone = { viewport: { width: 390, height: 460 }, hasTouch: true, isMobile: true, deviceScaleFactor: 2 };

test('on a phone there is a row above the keyboard, and nothing moves', options, async () => {
  const page = await visit({ answer: made(), ...phone }), client = await page.context().newCDPSession(page);
  await put(page, 'let a = |\n');
  const before = await boxOf(page, '#editor');
  // Its keyboard writes each word as an input method does.
  for (const text of ['l', 'la']) await client.send('Input.imeSetComposition', { text, selectionStart: text.length, selectionEnd: text.length });
  await listed(page, 'later', '#suggestion-row');
  assert.ok(await page.isHidden('#suggestions'));
  const row = await boxOf(page, '#suggestion-row');
  assert.equal(Math.round(row.y + row.height), 460);
  assert.deepEqual(await boxOf(page, '#editor'), before);
  await page.locator('#suggestion-row .entry', { hasText: 'later' }).tap();
  assert.equal(await withCaret(page), 'let a = later|\n');
  assert.ok(await page.evaluate(() => document.activeElement.id === 'text'));
  assert.ok(await page.isHidden('#suggestion-row'));
  await page.keyboard.type('!');
  assert.equal(await withCaret(page), 'let a = later!|\n');
  await page.done();
});

test('without a server that answers, everything else works', options, async () => {
  const page = await visit({ answer: null });
  await put(page, program);
  await page.keyboard.type('Col', { delay: 20 });
  await page.keyboard.press('Control+Space');
  await page.keyboard.press('F12');
  await page.waitForTimeout(200);
  assert.deepEqual(await page.evaluate(() => [window.asked, document.getElementById('suggestions').hidden, document.getElementById('library').hidden]), [[], true, true]);
  assert.equal(await textOf(page), program.replace('|', 'Col'));
  await page.done();
});

// ---- Signatures

test('the argument that is being written is marked', real, async () => {
  const page = await visit(), marked = text => page.waitForFunction(text => document.querySelector('#signature:not([hidden]) strong')?.textContent === text, text);
  await put(page, program);
  await page.keyboard.type('Text(hello("a');
  await marked('name: string');
  assert.match(await page.textContent('#signature'), /^hello\(name: string, times: int = 1\) -> string/);
  await page.keyboard.press('End');
  await page.keyboard.press('ArrowLeft');
  await page.keyboard.press('ArrowLeft');
  await page.keyboard.type(', ');
  await marked('times: int = 1');
  // It isn't over the line, and not over the list.
  const { y, height } = await boxOf(page, '#signature'), line = await spot(page, 'hello', 'Text(hello');
  assert.ok(y + height <= line.top || y >= line.bottom);
  await page.keyboard.press('Control+Space');
  await page.waitForSelector('#suggestions:not([hidden])');
  const list = await boxOf(page, '#suggestions'), card = await boxOf(page, '#signature');
  assert.ok(card.y + card.height <= list.y || list.y + list.height <= card.y);
  await page.keyboard.press('Escape');
  assert.ok(await page.isVisible('#signature'));
  await page.keyboard.press('Escape');
  assert.ok(await page.isHidden('#signature'));
  await page.keyboard.press('Control+Shift+Space');
  await marked('times: int = 1');
  await page.keyboard.press('End');
  await gone(page, '#signature');
  await page.done();
});

// ---- Hover and definitions

test('a pointer that rests gets a card, which stays while it is in it', real, async () => {
  const page = await visit(), tip = '#tip:not([hidden])';
  await put(page, program);
  for (const [word, line, wanted] of [['hello', 'Button', /func hello\(name: string, times: int = 1\) -> string.*Says hello/s], ['danger', 'Text', /color\.danger/], ['plus', 'Button', /IconData/], ['state', 'state', /remembers/]]) {
    const at = await spot(page, word, line);
    await page.mouse.move(at.x, at.y);
    await page.waitForSelector(tip);
    assert.match(await page.textContent('#tip'), wanted);
    const { x, y, width, height } = await boxOf(page, '#tip');
    assert.ok(y + height <= at.top || y >= at.bottom, 'the word can be seen');
    assert.ok(x >= 0 && x + width <= 1280);
    if (word === 'danger' || word === 'plus') await page.waitForSelector('#tip .picture');
    else assert.equal(await page.locator('#tip .picture').count(), 0);
    assert.deepEqual(await boxOf(page, '#tip'), { x, y, width, height }, 'nothing moves when the picture comes');
    // From the word into the card, which stays.
    await page.mouse.move(at.x, y > at.y ? y + 20 : y + height - 20, { steps: 4 });
    await page.waitForTimeout(400);
    assert.ok(await page.isVisible('#tip'));
    await page.mouse.move(600, 470);
    await gone(page, '#tip');
  }
  await page.done();
});

test('a card that says what a name is stays when the program has been checked', real, async () => {
  const page = await visit(), told = () => page.textContent('#problems-text');
  await put(page, program);
  await page.waitForTimeout(1000);
  const before = await told();
  await page.keyboard.type('let one = 1');
  const at = await spot(page, 'danger', 'Text');
  await page.mouse.move(at.x, at.y);
  await page.waitForFunction(before => document.getElementById('problems-text').textContent !== before, before);
  await page.waitForSelector('#tip:not([hidden])');
  await page.waitForTimeout(600);
  assert.ok(await page.isVisible('#tip'));
  assert.match(await page.textContent('#tip'), /color\.danger/);
  await page.done();
});

test('the keys open the card, and go into it', real, async () => {
  const page = await visit();
  await put(page, program.replace('hello("a")', 'hel|lo("a")').replace('    |\n', ''));
  await page.keyboard.press('Control+k');
  await page.keyboard.press('Control+i');
  await page.waitForSelector('#tip:not([hidden])');
  assert.ok(await page.evaluate(() => document.activeElement.id === 'text'));
  await page.waitForFunction(() => /func hello.*Says hello/.test(document.getElementById('said').textContent));
  await page.keyboard.press('Control+k');
  await page.keyboard.press('Control+i');
  assert.deepEqual(await page.evaluate(() => [document.activeElement.id, document.activeElement.getAttribute('role'), document.activeElement.ariaLabel]), ['tip', 'dialog', 'About hello']);
  await page.keyboard.press('Tab');
  assert.match(await page.evaluate(() => document.activeElement.textContent), /^Go to definition/);
  await page.keyboard.press('Escape');
  assert.ok(await page.isHidden('#tip'));
  assert.ok(await page.evaluate(() => document.activeElement.id === 'text'));
  // The caret goes on, and the card doesn't stay behind.
  await page.keyboard.press('Control+k');
  await page.keyboard.press('Control+i');
  await page.waitForSelector('#tip:not([hidden])');
  await page.keyboard.press('Home');
  await gone(page, '#tip');
  await page.done();
});

test('what is wrong and what it is are in one card', real, async () => {
  const page = await visit();
  await put(page, program.replace('|', 'Text(hello(1))'));
  await page.waitForSelector('.copy .error');
  const at = await page.locator('.copy .error').first().boundingBox();
  await page.mouse.move(at.x + 3, at.y + 5);
  await page.waitForSelector('#tip .wrong');
  await page.done();
});

test('to the definition in the program, and back', real, async () => {
  const page = await visit(), here = () => page.evaluate(() => {
    const { value, selectionStart, selectionEnd } = document.getElementById('text');
    return [value.slice(0, selectionStart).split('\n').length, value.slice(selectionStart, selectionEnd)];
  });
  await put(page, program);
  const at = await spot(page, 'hello', 'Button');
  await page.keyboard.down('Control');
  for (const y of [at.top + 1, at.bottom - 1, at.y]) {
    await page.mouse.move(at.x, y);
    await page.waitForSelector('.copy .link');
    assert.equal(await page.textContent('.copy .link'), 'hello');
    await page.mouse.move(700, 700);
    await page.waitForFunction(() => !document.querySelector('.copy .link'));
  }
  await page.mouse.move(at.x, at.y);
  await page.waitForSelector('.copy .link');
  await page.mouse.click(at.x, at.y);
  await page.keyboard.up('Control');
  await page.waitForFunction(() => document.getElementById('text').selectionEnd - document.getElementById('text').selectionStart === 5);
  assert.deepEqual(await here(), [2, 'hello']);
  assert.equal(await page.locator('.copy .link').count(), 0);
  await page.goBack();
  await page.waitForFunction(() => document.getElementById('text').selectionEnd === document.getElementById('text').selectionStart);
  assert.deepEqual(await here(), [7, '']);
  await page.keyboard.press('F12');
  await page.waitForFunction(() => document.getElementById('text').selectionEnd - document.getElementById('text').selectionStart === 5);
  assert.deepEqual(await here(), [2, 'hello']);
  await page.done();
});

test('into the library, which can only be read, and back', real, async () => {
  const page = await visit(), file = name => page.waitForFunction(name => document.querySelector('.file').textContent === name && !document.getElementById('library').hidden, name);
  await put(page, program);
  const text = await textOf(page), at = await spot(page, 'Button');
  await page.mouse.move(at.x, at.y);
  await page.click('#tip .to');
  await file('std/ui/buttons.mos');
  const area = page.locator('#library textarea');
  assert.equal(await area.evaluate(area => area.value.slice(area.selectionStart, area.selectionEnd)), 'Button');
  assert.ok(await page.evaluate(() => document.getElementById('editor').inert));
  // Nothing changes it.
  const before = await area.inputValue();
  await page.keyboard.type('abc');
  for (const key of ['Backspace', 'Enter', 'Control+/', 'Alt+ArrowUp', 'Control+z', 'Control+x']) await page.keyboard.press(key);
  assert.equal(await area.inputValue(), before);
  // From there to another file, and back step by step.
  const icon = await spot(page, 'IconData', 'property icon:');
  await page.mouse.click(icon.x, icon.y);
  await page.keyboard.press('F12');
  await page.waitForFunction(() => document.querySelector('.file').textContent !== 'std/ui/buttons.mos');
  assert.equal(await page.textContent('#back'), 'Back');
  await page.click('#back');
  await file('std/ui/buttons.mos');
  assert.equal(await page.textContent('#back'), 'Back to the program');
  await page.goForward();
  await page.waitForFunction(() => document.querySelector('.file').textContent !== 'std/ui/buttons.mos');
  // Escape goes to the program at once.
  await page.keyboard.press('Escape');
  await gone(page, '#library');
  assert.equal(await textOf(page), text);
  assert.ok(await page.evaluate(() => document.activeElement.id === 'text' && !document.getElementById('editor').inert));
  await page.done();
});

test('whoever goes on with the program sees the program', real, async () => {
  const page = await visit(), into = async () => {
    const at = await spot(page, 'Button');
    await page.mouse.click(at.x, at.y);
    await page.keyboard.press('F12');
    await page.waitForSelector('#library:not([hidden])');
  };
  await put(page, program.replace('Text(name', 'Text(nam').replace('gap: ', 'gap:   ').replace('    |\n', ''));
  await page.waitForSelector('#problems button.message');
  for (const go of [() => page.click('#problems button.message'), () => page.keyboard.press('F8'), () => page.click('#format')]) {
    await into();
    await go();
    await gone(page, '#library');
    assert.ok(await page.evaluate(() => !document.getElementById('editor').inert));
    await page.keyboard.press('Escape');
  }
  assert.match(await textOf(page), /gap: space/);
  await page.done();
});

test('the list and the signature go with their line', real, async () => {
  const page = await visit();
  await put(page, program + '// a\n'.repeat(80));
  await page.keyboard.type('Text(co', { delay: 20 });
  await page.waitForSelector('#suggestions:not([hidden])');
  await page.waitForSelector('#signature:not([hidden])');
  const before = await boxOf(page, '#suggestions');
  await page.mouse.move(600, 540);
  await page.mouse.wheel(0, 40);
  await page.waitForFunction(y => Math.abs(document.getElementById('suggestions').getBoundingClientRect().y - y + 40) < 1, before.y);
  await page.mouse.wheel(0, 900);
  await gone(page, '#suggestions');
  await gone(page, '#signature');
  await page.done();
});

test('another program closes the library, and a way back that is over does nothing', real, async () => {
  const page = await visit();
  await put(page, program);
  const at = await spot(page, 'Button');
  await page.mouse.click(at.x, at.y);
  await page.keyboard.press('F12');
  await page.waitForSelector('#library:not([hidden])');
  await page.click('#programs-button');
  await page.locator('#programs button', { hasText: 'Counter' }).first().click();
  await gone(page, '#library');
  const text = await textOf(page);
  await page.goBack();
  await page.waitForTimeout(200);
  assert.equal(await textOf(page), text);
  assert.ok(await page.isHidden('#library'));
  await page.done();
});
