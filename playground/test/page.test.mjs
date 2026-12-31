// The page in Chromium: `NODE_PATH=<folder with playwright> node --test test/page.test.mjs`. It is skipped without Playwright. `node page.mjs`, `mosaic.wasm` and
// `show.wasm` come first.
import assert from 'node:assert/strict';
import { cpSync, existsSync, mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { createRequire } from 'node:module';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { after, before, test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { pack } from '../page/address.js';
import { serve } from '../serve.mjs';

let chromium;
try {
  ({ chromium } = createRequire(import.meta.url)('playwright'));
} catch {}
const options = { skip: !chromium && 'there is no Playwright' };

/** For what needs the module that runs programs. */
const running = { skip: options.skip || !existsSync(new URL('../show.wasm', import.meta.url)) && 'there is no show.wasm' };

let site, bare, browser;
/** Paths that were asked for. @type {string[]} */
const asked = [];

before(async () => {
  if (!chromium) return;
  site = await serve({ first: path => void asked.push(path) });
  // As if there were no module that runs programs.
  bare = await serve({ first: (path, answer) => {
    if (!path.endsWith('/made/about.js')) return false;
    answer.writeHead(200, { 'content-type': 'text/javascript' }).end(readFileSync(new URL('../made/about.js', import.meta.url), 'utf8').replace(/show = \d+/, 'show = 0'));
    return true;
  } });
  browser = await chromium.launch();
});
after(async () => {
  await browser?.close();
  site?.close();
  bare?.close();
});

/** Opens the page as somebody who was never there. Whatever goes wrong in it fails the test. */
const visit = async (/** @type {any} */ { hash = '', address = site.address, isReady = true, before, ...how } = {}) => {
  const context = await browser.newContext({ viewport: { width: 1280, height: 800 }, permissions: ['clipboard-read', 'clipboard-write'], ...how });
  const page = await context.newPage(), wrong = [];
  page.on('pageerror', error => wrong.push(error.stack || error.message));
  await before?.(page, context);
  await page.goto(address + hash);
  if (isReady) await settled(page);
  return Object.assign(page, { done: async () => {
    await context.close();
    assert.deepEqual(wrong, []);
  } });
};
/** Waits until the compiler has said something about the text that is there. */
const settled = page => page.waitForFunction(() => /^(No problems|\d+ (error|warning|note))/.test(document.getElementById('problems-text')?.textContent ?? ''));
const problems = page => page.locator('#problems-list .problem');
const textOf = page => page.inputValue('#text');
/** Puts a text in place of the old one, as pasting does. */
const paste = async (page, text) => {
  await page.focus('#text');
  await page.keyboard.press('Control+a');
  await page.evaluate(text => document.execCommand('insertText', false, text), text);
};
const wait = (page, text) => page.waitForFunction(text => document.getElementById('problems-text')?.textContent === text, text);
/** Waits until a program is shown. Nothing of it is in the page but a picture, so programs in these tests say with `print` what they do. */
const program = page => page.waitForFunction(() => document.querySelector('.window canvas') && !document.querySelector('.over'), null, { timeout: 25_000 });
/** Presses the large button in the corner. */
const press = page => page.click('.window', { position: { x: 100, y: 50 } });
/** Waits until the console has this line. */
const printed = (page, line) => page.waitForFunction(line => [...document.querySelectorAll('#console li')].some(({ textContent }) => textContent?.trim() === line), line, { timeout: 25_000 });
/** A large button in the corner that counts. @param {string} [word] */
const counter = (word = 'now') => `export component App {
  state count = 0
  Button(on click { count += 1; print("${word} $count") }, width: 300px, height: 100px) { "Count" }
}
import std.ui.{Button}
`;
/** The color in the middle of the program, from 0 to 255 for red. @param {any} page */
const middle = async page => {
  const picture = (await page.locator('.window').screenshot()).toString('base64');
  // The rules of the page don't let it read a picture like this, so another one does.
  const other = await page.context().newPage(), red = await other.evaluate(async (/** @type {string} */ picture) => {
    const bitmap = await createImageBitmap(await (await fetch(`data:image/png;base64,${picture}`)).blob()), canvas = new OffscreenCanvas(bitmap.width, bitmap.height), context = /** @type {any} */ (canvas.getContext('2d'));
    context.drawImage(bitmap, 0, 0);
    return context.getImageData(bitmap.width >> 1, bitmap.height >> 1, 1, 1).data[0];
  }, picture);
  await other.close();
  return red;
};
const wrong = 'export component App {\n  Column(widht: 320px) {\n    Text("a", color: #777777)\n    Text("b", colr: color.text, pad: space.sm)\n  }\n}\nimport std.ui.{Base}\n';

test('there is a program to begin with, in color, and nothing is wrong with it', options, async () => {
  const page = await visit();
  assert.match(await textOf(page), /export component App/);
  assert.equal(await page.textContent('#problems-text'), 'No problems');
  assert.equal(await page.textContent('#name'), 'First program');
  assert.ok(await page.locator('.copy .k').count() > 3);
  // The copy has the same words as the text field that lies over it.
  assert.equal((await page.locator('.copy .row').allTextContents()).join('\n').trimEnd(), (await textOf(page)).trimEnd());
  await page.done();
});

test('typing: brackets, indentation, comments, Tab and a way out', options, async () => {
  const page = await visit();
  await paste(page, '');
  await page.keyboard.type('component A {');
  await page.keyboard.press('Enter');
  await page.keyboard.type('Text("a');
  assert.equal(await textOf(page), 'component A {\n  Text("a")\n}');
  await page.keyboard.press('Control+/');
  assert.equal(await textOf(page), 'component A {\n  // Text("a")\n}');
  await page.keyboard.press('Control+/');
  await page.keyboard.press('Tab');
  assert.match(await textOf(page), /^component A \{\n {4}?Text|^component A \{\n  Text\("a {1,2}"\)/);
  assert.equal(await page.evaluate(() => document.activeElement?.id), 'text');
  await page.keyboard.press('Escape');
  await page.keyboard.press('Tab');
  assert.notEqual(await page.evaluate(() => document.activeElement?.id), 'text');
  await page.done();
});

test('problems are at their places, and go with the text while somebody types', options, async () => {
  const page = await visit();
  await paste(page, wrong);
  await wait(page, '2 errors, 1 warning');
  assert.deepEqual(await page.locator('.copy .error, .copy .warning').allTextContents(), ['widht', '#777777', 'colr']);
  assert.deepEqual(await page.locator('.place').allTextContents(), ['2:10', '3:22', '4:15']);
  assert.equal(await page.locator('.numbers .sign, .sign').count(), 3);
  await page.evaluate(() => /** @type {any} */ (document.getElementById('text')).setSelectionRange(0, 0));
  await page.keyboard.type('// x\n');
  // The answer isn't there yet, and what is underlined is still the right thing.
  assert.deepEqual(await page.locator('.copy .error, .copy .warning').allTextContents(), ['widht', '#777777', 'colr']);
  await page.waitForFunction(() => document.querySelector('.place')?.textContent === '3:10');
  await page.done();
});

test('the list stays while somebody types, and says nothing about half a word', options, async () => {
  const page = await visit();
  await page.evaluate(() => {
    const seen = /** @type {any} */ (globalThis).seen = [];
    new MutationObserver(() => seen.push(document.getElementById('problems-text')?.textContent)).observe(/** @type {Node} */ (document.getElementById('problems')), { childList: true, subtree: true, characterData: true });
  });
  await page.focus('#text');
  await page.keyboard.press('Control+End');
  await page.keyboard.type('export const size: px = 12px', { delay: 60 });
  await page.waitForTimeout(700);
  assert.deepEqual(await page.evaluate(() => /** @type {any} */ (globalThis).seen.filter((/** @type {string} */ text) => text !== 'No problems')), []);
  await page.done();
});

test('a fix says what it changes, does it, and can be undone', options, async () => {
  const page = await visit();
  await paste(page, wrong);
  await wait(page, '2 errors, 1 warning');
  const fix = problems(page).first().locator('.fix').first();
  assert.equal(await fix.locator('del').textContent(), 'widht');
  assert.equal(await fix.locator('ins').textContent(), 'width');
  await fix.locator('button').click();
  await wait(page, '1 error, 1 warning');
  assert.match(await textOf(page), /Column\(width: 320px\)/);
  await page.focus('#text');
  await page.keyboard.press('Control+z');
  assert.equal(await textOf(page), wrong);
  await page.keyboard.press('Control+Shift+z');
  assert.match(await textOf(page), /Column\(width: 320px\)/);
  await page.done();
});

test('all certain fixes at once, in one step for undo', options, async () => {
  const page = await visit(), text = 'export component App {\n  state n = 0\n  Column {\n    Button("a", on click => n++)\n    Button("b", on click => n--)\n  }\n}\nimport std.ui.{Button}\n';
  await paste(page, text);
  await page.waitForSelector('#fix-all:not([hidden])');
  assert.equal(await page.textContent('#fix-all'), 'Fix all 2');
  await page.click('#fix-all');
  await page.waitForFunction(() => /\+= 1/.test(/** @type {any} */ (document.getElementById('text')).value));
  assert.match(await textOf(page), /n \+= 1\)[^]*n -= 1\)/);
  await page.focus('#text');
  await page.keyboard.press('Control+z');
  assert.equal(await textOf(page), text);
  await page.done();
});

test('a code says what it means', options, async () => {
  const page = await visit();
  await paste(page, wrong);
  await wait(page, '2 errors, 1 warning');
  const code = problems(page).first().locator('.more-about button');
  assert.equal(await code.getAttribute('aria-expanded'), 'false');
  await code.click();
  await page.waitForSelector('.explained pre');
  assert.equal(await code.getAttribute('aria-expanded'), 'true');
  await code.click();
  assert.equal(await page.locator('.explained').count(), 0);
  await page.done();
});

test('formatting puts the text right, and can be undone', options, async () => {
  const page = await visit();
  await paste(page, 'component A {\nText( "a" )\n}');
  await page.keyboard.press('Control+s');
  await page.waitForFunction(() => /** @type {any} */ (document.getElementById('text')).value === 'component A {\n  Text("a")\n}\n');
  await page.keyboard.press('Control+z');
  assert.equal(await textOf(page), 'component A {\nText( "a" )\n}');
  await page.click('#tab-formatted');
  await page.waitForSelector('#formatted .changed');
  assert.equal(await page.locator('#formatted .changed').first().textContent(), '  Text("a")');
  await page.click('#formatted button');
  await page.waitForFunction(() => /is formatted/.test(document.querySelector('#formatted .head')?.textContent ?? ''));
  await page.done();
});

test('the outline says what is declared, and goes there', options, async () => {
  const page = await visit({ hash: '#todo' });
  await page.click('#tab-outline');
  await page.waitForSelector('.declared section');
  const row = page.locator('.declared h3 button', { hasText: 'component TodoRow' });
  await row.click();
  assert.equal(await page.evaluate(() => {
    const { selectionStart, selectionEnd, value } = /** @type {any} */ (document.getElementById('text'));
    return value.slice(selectionStart, selectionEnd);
  }), 'TodoRow');
  assert.ok(await page.evaluate(() => /** @type {any} */ (document.getElementById('editor')).scrollTop) > 500);
  await page.done();
});

test('examples replace nothing that somebody has written', options, async () => {
  const page = await visit();
  await page.focus('#text');
  await page.keyboard.press('Control+End');
  await page.keyboard.type('// mine');
  await page.click('#programs-button');
  await page.locator('#programs li button', { hasText: 'Counter' }).click();
  await settled(page);
  assert.match(await textOf(page), /State, events and a test/);
  await page.click('#programs-button');
  await page.locator('.yours li button').first().click();
  assert.match(await textOf(page), /\/\/ mine$/);
  await page.reload();
  await settled(page);
  assert.match(await textOf(page), /\/\/ mine$/);
  assert.equal(await page.textContent('#name'), 'First program yours');
  // Whoever takes it all back has nothing of their own.
  await page.focus('#text');
  await page.keyboard.press('Control+End');
  for (let i = 0; i < 7; i++) await page.keyboard.press('Backspace');
  await page.click('#programs-button');
  await page.locator('.yours .square').click();
  assert.equal(await page.locator('.yours').count(), 0);
  await page.done();
});

test('without a place to keep programs the page says so, once', options, async () => {
  const page = await visit({ before: page => page.addInitScript(() => Object.defineProperty(window, 'localStorage', { get: () => { throw new DOMException('no', 'SecurityError') } })) });
  await page.focus('#text');
  await page.keyboard.type('// a');
  await page.waitForSelector('#notice:not([hidden])');
  assert.match(await page.textContent('#notice'), /doesn't keep programs/);
  await page.click('#notice button');
  await page.keyboard.press('Escape');
  await page.focus('#text');
  await page.keyboard.type('b');
  await page.waitForTimeout(700);
  assert.ok(await page.isHidden('#notice'));
  // As long as the page is open, it still has them.
  await page.click('#programs-button');
  assert.equal(await page.locator('.yours li').count(), 1);
  await page.done();
});

test('the link has the whole program in it, and opening it loses nothing', options, async () => {
  const page = await visit(), text = 'component Ä {\n  Text("🌍 schön")\n}\n';
  await paste(page, text);
  await page.click('#share');
  await page.waitForFunction(() => location.hash.length > 5);
  const link = await page.evaluate(() => navigator.clipboard.readText());
  assert.equal(link, page.url());
  assert.match(link, /#1\.[\w-]+$/);
  // Another browser, in which somebody has written something else.
  const other = await visit();
  await paste(other, '// not lost\n');
  await other.waitForTimeout(400);
  await other.goto(link);
  await other.waitForFunction(text => /** @type {any} */ (document.getElementById('text')).value === text, text);
  assert.equal(await other.textContent('#name'), 'Ä from a link');
  await other.click('#programs-button');
  await other.locator('.yours li button').first().click();
  assert.equal(await textOf(other), '// not lost\n');
  // Nothing of it went anywhere: a fragment isn't part of what is asked for.
  assert.ok(!asked.some(path => path.includes('1.')));
  await page.done();
  await other.done();
});

test('after a link was copied, what is written next is there after loading again', options, async () => {
  const page = await visit();
  await paste(page, 'component Mine { Text("a") }\n');
  await page.click('#share');
  await page.waitForFunction(() => location.hash.length > 5);
  await page.focus('#text');
  await page.keyboard.press('Control+End');
  await page.keyboard.type('// more');
  await page.waitForTimeout(500);
  assert.equal(new URL(page.url()).hash, '');
  await page.reload();
  await settled(page);
  assert.match(await textOf(page), /\/\/ more$/);
  await page.done();
});

test('two tabs with the same program', options, async () => {
  const page = await visit(), write = async (page, text) => {
    await page.focus('#text');
    await page.keyboard.press('Control+End');
    await page.keyboard.type(text);
    await page.waitForTimeout(500);
  };
  await write(page, '// one');
  const other = await page.context().newPage();
  await other.goto(site.address);
  await settled(other);
  await write(other, ' two');
  // The older one is only closed, or looked at: it takes over what is new.
  await page.evaluate(() => dispatchEvent(new Event('pagehide')));
  await page.evaluate(() => dispatchEvent(new Event('focus')));
  assert.match(await textOf(page), /\/\/ one two$/);
  // Both go on, and nothing is lost.
  await page.bringToFront();
  await page.focus('#text');
  await page.keyboard.press('Control+End');
  await page.keyboard.type(' here');
  await other.evaluate(() => {
    const field = /** @type {any} */ (document.getElementById('text'));
    field.focus();
    field.setSelectionRange(field.value.length, field.value.length);
    document.execCommand('insertText', false, ' there');
  });
  await page.waitForTimeout(700);
  const kept = await page.evaluate(() => Object.entries(localStorage).filter(([name]) => name.includes('program:')).map(([, text]) => JSON.parse(text).text.split('// ').pop()).sort());
  assert.deepEqual(kept, ['one two here', 'one two there']);
  await page.done();
});

test('a line that is far too long breaks nothing', options, async () => {
  const page = await visit({ hash: `#${await pack('1 '.repeat(75_000))}`, isReady: false });
  await page.waitForFunction(() => /** @type {any} */ (document.getElementById('text')).value.length === 150_000);
  await paste(page, wrong);
  await wait(page, '2 errors, 1 warning');
  await page.waitForTimeout(500);
  await page.reload();
  await settled(page);
  assert.equal(await textOf(page), wrong);
  await page.done();
});

test('shortcuts with other keyboards', options, async () => {
  const page = await visit();
  for (const key of ['s', 'S', 'ы', 'σ']) {
    await paste(page, 'component   A { }\n');
    const isTaken = await page.evaluate(key => !document.getElementById('text')?.dispatchEvent(new KeyboardEvent('keydown', { key, code: 'KeyS', ctrlKey: true, bubbles: true, cancelable: true })), key);
    assert.ok(isTaken, key);
    await page.waitForFunction(() => !/ {3}/.test(/** @type {any} */ (document.getElementById('text')).value), null, { timeout: 5000 });
  }
  // Ctrl and the minus of a German keyboard, which is where others have the slash, makes the page smaller.
  assert.ok(await page.evaluate(() => document.getElementById('text')?.dispatchEvent(new KeyboardEvent('keydown', { key: '-', code: 'Slash', ctrlKey: true, bubbles: true, cancelable: true }))));
  await page.done();
});

test('a browser that is too old is told so', options, async () => {
  const page = await visit({ isReady: false, before: page => page.addInitScript(() => {
    const { supports } = CSS;
    CSS.supports = (/** @type {any[]} */ ...of) => !String(of[1]).startsWith('light-dark') && supports.apply(CSS, /** @type {any} */ (of));
  }) });
  await page.waitForSelector('.too-old');
  assert.ok(await page.isVisible('.too-old') && await page.isHidden('main') && await page.isHidden('header'));
  await page.done();
});

test('broken links are said to be broken', options, async () => {
  for (const [hash, words] of /** @type {const} */ ([['#1.AAAA', /can't be read/], ['#9.abc', /newer|version/i], [`#1.${'a'.repeat(70_000)}`, /long|large/i], ['#nothing-of-ours', /./], ['#%', /can be read/], ['#1.%E0%A4%A', /can't be read/]])) {
    const page = await visit({ hash });
    await page.waitForSelector('#notice:not([hidden])');
    assert.match(await page.textContent('#notice'), words);
    assert.match(await textOf(page), /component App/);
    await page.done();
  }
});

test('a program from an old link gets its imports', options, async () => {
  const page = await visit({ hash: `#${await pack('export component App {\n  Button(on click => {}) { "Go" }\n}\n')}`, isReady: false });
  await page.waitForSelector('#notice:not([hidden])');
  assert.match(await page.textContent('#notice'), /older Mosaic/);
  await page.click('#notice button:text("Make it fit")');
  await wait(page, 'No problems');
  assert.match(await textOf(page), /^import std\.ui\.\{Button\}\n/);
  assert.ok(await page.isHidden('#notice'));
  await page.done();
});

test('light and dark', options, async () => {
  const page = await visit({ colorScheme: 'dark' });
  const light = () => page.evaluate(() => {
    const canvas = document.createElement('canvas').getContext('2d');
    canvas.fillStyle = getComputedStyle(document.body).backgroundColor;
    canvas.fillRect(0, 0, 1, 1);
    return canvas.getImageData(0, 0, 1, 1).data[0];
  });
  assert.ok(await light() < 40);
  await page.click('#theme');
  assert.equal(await page.getAttribute('#theme', 'aria-label'), 'Colors: light');
  assert.ok(await light() > 240);
  await page.reload();
  await settled(page);
  assert.ok(await light() > 240);
  await page.click('#theme');
  await page.emulateMedia({ colorScheme: 'light' });
  assert.ok(await light() < 40);
  await page.done();
});

test('one pane at a time on a phone', options, async () => {
  const page = await visit({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });
  assert.ok(await page.isVisible('#text'));
  assert.ok(await page.isHidden('#outline'));
  assert.equal(await page.getAttribute('#problems-toggle', 'aria-expanded'), 'false');
  await page.tap('#tab-outline');
  assert.ok(await page.isHidden('#text'));
  await page.tap('#outline h3 button');
  assert.ok(await page.isVisible('#text'));
  // No keyboard comes up for somebody who only wants to read.
  assert.notEqual(await page.evaluate(() => document.activeElement?.id), 'text');
  // Nothing is wider than the screen, but the text in its own frame.
  assert.equal(await page.evaluate(() => document.documentElement.scrollWidth), 390);
  // Letters of 16 pixels, or Safari would enlarge the page.
  assert.equal(await page.evaluate(() => getComputedStyle(/** @type {any} */ (document.getElementById('text'))).fontSize), '16px');
  // The program has all of the width, and nothing in the row above it is cut off.
  await page.tap('#tab-preview');
  assert.ok(await page.isHidden('#preview input[value="390"]'));
  const head = await page.evaluate(() => { const row = /** @type {any} */ (document.querySelector('#preview > .head')); return [row.scrollWidth, row.clientWidth]; });
  assert.ok(head[0] <= head[1], `${head[0]} in ${head[1]}`);
  await page.done();
});

test('the caret is above the keyboard of a phone', options, async () => {
  const page = await visit({ hash: '#todo', viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });
  await page.focus('#text');
  await page.evaluate(() => /** @type {any} */ (document.getElementById('text')).setSelectionRange(900, 900));
  // As browsers do that make the page smaller.
  await page.setViewportSize({ width: 390, height: 420 });
  await page.waitForTimeout(200);
  const { caret, frame } = await page.evaluate(() => {
    const { value } = /** @type {any} */ (document.getElementById('text')), line = value.slice(0, 900).split('\n').length;
    const sheet = /** @type {any} */ (document.querySelector('.sheet')).getBoundingClientRect(), height = parseFloat(getComputedStyle(/** @type {any} */ (document.querySelector('.row'))).height);
    const { top, bottom } = /** @type {any} */ (document.getElementById('editor')).getBoundingClientRect();
    return { caret: sheet.top + line * height, frame: { top, bottom } };
  });
  assert.ok(caret > frame.top && caret < frame.bottom, `${caret} is not between ${frame.top} and ${frame.bottom}`);
  await page.done();
});

test('with the keyboard alone', options, async () => {
  const page = await visit({ hash: '#1.' + (await pack(wrong)).slice(2) });
  await page.focus('#text');
  await page.keyboard.press('Control+Home');
  await page.keyboard.press('F8');
  assert.match(await page.textContent('#tip'), /has no property widht/);
  assert.match(await page.locator('#said').textContent({ timeout: 1000 }).then(async () => (await page.waitForTimeout(80), page.textContent('#said'))), /^Problem 1 of 3, line 2/);
  await page.keyboard.press('F8');
  await page.keyboard.press('F8');
  assert.match(await page.textContent('#tip'), /colr/);
  await page.keyboard.press('F8');
  assert.match(await page.textContent('#tip'), /widht/);
  await page.keyboard.press('Shift+F8');
  assert.match(await page.textContent('#tip'), /colr/);
  await page.keyboard.press('Escape');
  assert.ok(await page.isHidden('#tip'));
  await page.keyboard.press('Control+.');
  await page.keyboard.press('Enter');
  await wait(page, '1 error, 1 warning');
  assert.match(await textOf(page), /color: color\.text/);
  // The focus isn't lost with the button that is gone.
  assert.notEqual(await page.evaluate(() => document.activeElement?.tagName), 'BODY');
  await page.keyboard.press('Escape');
  assert.equal(await page.evaluate(() => document.activeElement?.id), 'text');
  await page.focus('#programs-button');
  await page.keyboard.press('Enter');
  await page.waitForFunction(() => document.activeElement?.closest('#programs'));
  // The first one is what was just changed, and then come ours.
  await page.keyboard.press('Home');
  assert.equal(await page.evaluate(() => !!document.activeElement?.closest('.yours')), true);
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('Enter');
  await page.waitForFunction(() => /** @type {any} */ (document.getElementById('text')).value.includes('The Sea of Stories'));
  await page.focus('#tab-outline');
  await page.keyboard.press('ArrowRight');
  assert.equal(await page.evaluate(() => document.activeElement?.id), 'tab-formatted');
  assert.ok(await page.isVisible('#formatted'));
  await page.focus('#split-result');
  const before = await page.evaluate(() => /** @type {any} */ (document.getElementById('program')).offsetWidth);
  await page.keyboard.press('ArrowRight');
  assert.ok(await page.evaluate(() => /** @type {any} */ (document.getElementById('program')).offsetWidth) > before + 20);
  await page.done();
});

test('a message for the pointer', options, async () => {
  const page = await visit({ hash: '#1.' + (await pack(wrong)).slice(2) });
  await page.locator('.copy .error').first().hover({ force: true });
  await page.waitForSelector('#tip:not([hidden])');
  assert.match(await page.textContent('#tip'), /has no property/);
  await page.mouse.move(400, 500);
  await page.waitForSelector('#tip', { state: 'hidden' });
  await page.done();
});

test('programs run in the page, and say things', running, async () => {
  const page = await visit();
  await program(page);
  await paste(page, counter());
  await page.waitForTimeout(900);
  await press(page);
  await printed(page, 'now 1');
  assert.match(await page.textContent('#preview .size'), /^\d+ × \d+$/);
  // What is wrong in between leaves the program as it is.
  await paste(page, 'export component App {');
  await page.waitForFunction(() => /before the errors/.test(document.querySelector('#preview .state')?.textContent ?? ''));
  await press(page);
  await printed(page, 'now 2');
  // And a changed one goes on where it was.
  await paste(page, counter('then'));
  await page.waitForFunction(() => document.querySelector('#preview .state')?.textContent === '');
  await page.waitForFunction(() => !document.querySelector('#console li'));
  await press(page);
  await printed(page, 'then 3');
  // But not when somebody wants it to begin again.
  await page.click('#run');
  await program(page);
  await page.waitForFunction(() => !document.querySelector('#console li'));
  await press(page);
  await printed(page, 'then 1');
  await page.done();
});

test('a program that stops says why and where', running, async () => {
  const page = await visit();
  await paste(page, 'export component App {\n  state list = [1, 2]\n  Button(on click { print("${list[7]}") }, width: 300px, height: 100px) { "Stop" }\n}\nimport std.ui.{Button}\n');
  await page.waitForTimeout(900);
  await program(page);
  await press(page);
  await page.waitForSelector('#console li.error');
  assert.match(await page.textContent('#preview .console .head'), /an error/);
  assert.match(await page.textContent('#preview .state'), /Stopped/);
  await page.locator('#console li.error button').click();
  const at = await page.evaluate(() => /** @type {any} */ (document.getElementById('text')).selectionStart);
  assert.equal((await textOf(page)).slice(0, at).split('\n').length, 3);
  await paste(page, counter());
  await page.waitForFunction(() => !document.querySelector('#console li'));
  await press(page);
  await printed(page, 'now 1');
  await page.done();
});

test('one component in place of the app', running, async () => {
  const page = await visit();
  await paste(page, 'app Two { window Main(width: 400px, height: 300px) { First() } }\ncomponent First { mount { print("first") } Text("a") }\ncomponent Second { mount { print("second") } Text("b") }\n');
  await printed(page, 'first');
  assert.deepEqual(await page.locator('#preview select option').allTextContents(), ['App', 'First', 'Second']);
  await page.selectOption('#preview select', { label: 'Second' });
  await printed(page, 'second');
  // The program begins anew, and not the choice.
  await page.click('#run');
  await page.waitForSelector('#preview select:visible');
  await printed(page, 'second');
  assert.equal(await page.locator('#preview select').inputValue(), 'main.Second');
  // With errors in the text, it is the program from before them.
  await page.focus('#text');
  await page.keyboard.press('Control+End');
  await page.keyboard.type('component');
  await page.waitForFunction(() => /before the errors/.test(document.querySelector('#preview .state')?.textContent ?? ''));
  await page.selectOption('#preview select', { label: 'First' });
  await printed(page, 'first');
  assert.equal(await page.locator('#preview select').inputValue(), 'main.First');
  assert.match(await page.textContent('#preview .state'), /before the errors/);
  await page.selectOption('#preview select', { label: 'Second' });
  await printed(page, 'second');
  // Without it, the app is there again.
  await paste(page, 'app Two { window Main(width: 400px, height: 300px) { First() } }\ncomponent First { mount { print("again") } Text("a") }\n');
  await printed(page, 'again');
  assert.equal(await page.locator('#preview select').inputValue(), '');
  await page.done();
});

test('a program with nothing to see says so', running, async () => {
  const page = await visit();
  await paste(page, 'func main() { print("from main") }\n');
  await page.waitForFunction(() => /no component/.test(document.querySelector('.over')?.textContent ?? ''));
  assert.ok(await page.isHidden('#run'));
  await page.done();
});

test('what the generator makes, with its size', running, async () => {
  const page = await visit();
  await page.click('#tab-output');
  await page.waitForFunction(() => /kB with gzip/.test(document.querySelector('#output .head')?.textContent ?? ''), null, { timeout: 25_000 });
  assert.ok(await page.locator('#output .listing > div').count() > 100);
  await page.check('#output input[value=css]');
  await page.waitForFunction(() => /box-sizing/.test(document.querySelector('#output .listing')?.textContent ?? ''));
  await page.done();
});

test('a program is as dark as the page, whatever the system says', running, async () => {
  const page = await visit({ colorScheme: 'light' });
  await paste(page, 'export component App { Box(width: .fill, height: .fill, background: color.surface) }\n');
  await program(page);
  await page.waitForTimeout(900);
  assert.ok(await middle(page) > 200);
  await page.click('#theme');
  await page.click('#theme');
  assert.equal(await page.getAttribute('#theme', 'aria-label'), 'Colors: dark');
  await page.waitForTimeout(900);
  assert.ok(await middle(page) < 80);
  await page.click('#run');
  await program(page);
  await page.waitForTimeout(900);
  assert.ok(await middle(page) < 80);
  await page.done();
});

test('a program reaches nothing, and where it leads is only a button', running, async () => {
  const page = await visit();
  await program(page);
  asked.length = 0;
  const address = site.address.slice(0, -1);
  await paste(page, `async func load() -> string needs { http } =
  match await http.get("${address}/stolen") { case ok(_) => "worked", case error(_) => "failed" }
export component App {
  consume http
  async computed answer = load()
  watch answer { if let .ready(text) = answer { print("network: $text") } }
  Column {
    Link("<img src=x onerror=alert(1)>", href: "${address}/moved?with=words")
  }
}
import std.ui.{Link}
`);
  // So it runs, and this is what it got.
  await printed(page, 'network: failed');
  await page.click('.window', { position: { x: 30, y: 10 } });
  await printed(page, `It wants to go to ${new URL(address).host}: ${address}/moved?with=words`);
  await page.waitForTimeout(300);
  assert.deepEqual(asked.filter(path => /stolen|moved/.test(path)), []);
  assert.ok(page.url().startsWith(site.address));
  assert.equal(page.context().pages().length, 1);
  assert.equal(await page.locator('#console img').count(), 0);
  // The person decides.
  await page.click('#console button');
  await page.waitForTimeout(500);
  assert.deepEqual(asked.filter(path => /stolen|moved/.test(path)), ['/moved']);
  await page.done();
});

test('an address cannot look like another one', running, async () => {
  const page = await visit(), long = `https://github.com:${'mosaic-'.repeat(20)}@example.com:1/evil`;
  await paste(page, `export component App {\n  consume window\n  Column {\n    Button(on click => window.open_url("${long}"), width: 300px, height: 100px) { "Go" }\n  }\n}\nimport std.ui.{Button}\n`);
  await page.waitForTimeout(900);
  await program(page);
  await press(page);
  await printed(page, 'It wants to go to example.com:1: https://example.com:1/evil');
  await page.done();
});

test('long texts, a full memory and copying', running, async () => {
  const page = await visit(), run = async text => {
    await paste(page, `func long(times: int) -> string {\n  var text = "a"\n  for _ in 0..<times { text = "$text$text" }\n  return text\n}\nexport component App {\n${text}\n}\nimport std.ui.{Button}\n`);
    await page.waitForTimeout(900);
    await program(page);
    await press(page);
  };
  await run('  Button(on click => print(long(22)), width: 300px, height: 100px) { "Print" }');
  await page.waitForFunction(() => document.querySelector('#console li')?.textContent?.length === 2001);
  await run('  Button(on click => panic(long(22)), width: 300px, height: 100px) { "Panic" }');
  await page.waitForFunction(() => /^a{2000}…/.test(document.querySelector('#console .error')?.textContent ?? ''));
  await run('  consume clipboard\n  Button(on click => clipboard.write_text("not mine"), width: 300px, height: 100px) { "Copy" }');
  await page.waitForFunction(async () => await navigator.clipboard.readText() === 'not mine');
  await run('  state all: List<string> = []\n  Button(on click { for i in 0..<80 { all.push("$i${long(23)}") } }, width: 300px, height: 100px) { "Fill" }');
  await printed(page, 'it needs too much memory');
  await page.done();
});

test('a program can be stopped', running, async () => {
  const page = await visit();
  await program(page);
  await page.click('#preview [aria-label=Stop]');
  assert.match(await page.textContent('.over'), /was stopped/);
  await page.keyboard.press('Enter');
  await program(page);
  await page.done();
});

test('a program that says very much stops nobody', running, async () => {
  const page = await visit();
  await paste(page, 'export component App { mount { for i in 0..<5000 { print("$i") } } Text("a") }\n');
  await printed(page, '4999');
  assert.ok(await page.locator('#console li').count() <= 200);
  await page.done();
});

test('a loop that never ends is stopped, and the page goes on', running, async () => {
  const page = await visit();
  await paste(page, 'export component App {\n  state n = 0\n  Button(on click { while n >= 0 { n = 1 } }, width: 300px, height: 100px) { "Never" }\n}\nimport std.ui.{Button}\n');
  await page.waitForTimeout(900);
  await program(page);
  await press(page);
  await page.waitForTimeout(500);
  // Somebody types while the program is stuck.
  const time = await page.evaluate(async () => {
    const start = performance.now();
    await new Promise(done => requestAnimationFrame(done));
    return performance.now() - start;
  });
  assert.ok(time < 1000, `the page waited for ${time} ms`);
  await page.waitForFunction(() => /doesn't answer/.test(document.querySelector('.over')?.textContent ?? ''), null, { timeout: 25_000 });
  await paste(page, counter());
  await page.waitForTimeout(900);
  await program(page);
  await press(page);
  await printed(page, 'now 1');
  await page.done();
});

test("somebody else's program waits for a press", running, async () => {
  const page = await visit({ hash: `#${await pack(counter())}` });
  await page.waitForSelector('.over button');
  assert.equal(await page.locator('.window canvas').count(), 0);
  assert.match(await page.textContent('.over'), /came with a link/);
  await page.click('.over button');
  await program(page);
  await press(page);
  await printed(page, 'now 1');
  // From then on it runs like one's own.
  await page.focus('#text');
  await page.keyboard.press('Control+End');
  await page.keyboard.type('// more');
  await page.waitForTimeout(900);
  assert.equal(await page.locator('.over').count(), 0);
  // It doesn't ask again on the next visit.
  await page.waitForTimeout(500);
  await page.reload();
  await program(page);
  await page.done();
});

test("somebody else's program waits, also after a change and another visit, and beside its code", running, async () => {
  const page = await visit({ hash: `#${await pack(counter())}` });
  await page.waitForSelector('.over button');
  await page.click('#tab-output');
  await page.waitForFunction(() => /kB with gzip/.test(document.querySelector('#output .head')?.textContent ?? ''), null, { timeout: 25_000 });
  await page.click('#tab-preview');
  await page.waitForTimeout(500);
  assert.match(await page.textContent('.over'), /came with a link.*Run$/);
  await page.focus('#text');
  await page.keyboard.press('Control+End');
  await page.keyboard.type(' ');
  await page.waitForTimeout(500);
  await page.reload();
  await settled(page);
  await page.waitForSelector('.over button');
  assert.match(await page.textContent('.over'), /came with a link/);
  assert.equal(await page.textContent('#name'), 'App yours'.replace('App', 'Program'));
  await page.done();
});

test('another program is opened while the first one still loads', running, async () => {
  /** @type {(() => void) | undefined} */
  let go;
  const page = await visit({ hash: `#${await pack(counter('one'))}`, before: page => page.route('**/show.wasm', async route => {
    await new Promise(done => go = () => done(undefined));
    await route.continue();
  }) });
  await page.click('.over button');
  await page.waitForFunction(() => /^Loading/.test(document.querySelector('.over')?.textContent ?? ''));
  await page.evaluate(packed => location.hash = packed, await pack(counter('two')));
  await page.waitForFunction(() => /came with a link/.test(document.querySelector('.over')?.textContent ?? ''));
  go?.();
  await page.waitForTimeout(3000);
  assert.match(await page.textContent('.over'), /came with a link/);
  await page.click('.over button');
  await program(page);
  await press(page);
  await printed(page, 'two 1');
  await page.done();
});

test('what runs programs stops coming', running, async () => {
  let isStuck = true;
  const page = await visit({ isReady: false, before: async page => {
    await page.clock.install();
    await page.route('**/show.wasm', route => isStuck ? undefined : route.continue());
  } });
  await page.waitForFunction(() => /^Loading what runs/.test(document.querySelector('.over')?.textContent ?? ''));
  await page.clock.runFor(16_000);
  assert.match(await page.textContent('.over'), /still loading.*Try again/);
  assert.ok(await page.isVisible('.over button'));
  await page.click('#tab-output');
  await page.waitForSelector('#output button');
  assert.match(await page.textContent('#output'), /still loading/);
  isStuck = false;
  await page.click('#output button');
  await page.clock.resume();
  await page.waitForFunction(() => /kB with gzip/.test(document.querySelector('#output .head')?.textContent ?? ''), null, { timeout: 25_000 });
  await page.click('#tab-preview');
  await program(page);
  await page.done();
});

test('a browser that cannot paint on another thread', running, async () => {
  const page = await visit({ before: page => page.addInitScript(() => Reflect.deleteProperty(HTMLCanvasElement.prototype, 'transferControlToOffscreen')) });
  await page.waitForFunction(() => /can't show programs/.test(document.querySelector('.over')?.textContent ?? ''));
  await page.focus('#text');
  for (let i = 0; i < 3; i++) {
    await page.keyboard.type(' ');
    await page.waitForTimeout(600);
  }
  assert.equal(await page.locator('.window canvas, .window textarea').count(), 0);
  assert.equal(page.workers().length, 1);
  await page.done();
});

test('what runs programs does not load', running, async () => {
  let isBroken = true;
  const page = await visit({ before: page => page.route('**/show.wasm', route => isBroken ? route.fulfill({ status: 503, body: 'no' }) : route.continue()) });
  await page.waitForSelector('.over button');
  assert.match(await page.textContent('.over'), /503/);
  isBroken = false;
  await page.click('.over button');
  await program(page);
  await page.done();
});

test('without what runs programs, the rest works', options, async () => {
  const page = await visit({ address: bare.address });
  assert.ok(await page.isHidden('#tab-preview'));
  assert.ok(await page.isHidden('#tab-output'));
  await page.waitForSelector('.declared');
  await page.done();
});

test('the page works before the compiler is there, and says how much of it is', options, async () => {
  /** @type {any} */ let go;
  const held = new Promise(done => go = done);
  const page = await visit({ isReady: false, before: page => page.route('**/mosaic.wasm', async route => {
    await held;
    await route.continue();
  }) });
  await page.waitForSelector('#loading:not([hidden])');
  await paste(page, wrong);
  assert.match(await page.textContent('#problems-text'), /^Loading the compiler, \d+ %$/);
  assert.ok(await page.locator('.copy .k').count() > 1);
  go();
  await wait(page, '2 errors, 1 warning');
  assert.ok(await page.isHidden('#loading'));
  await page.done();
});

test('a compiler that does not load', options, async () => {
  let isBroken = true;
  const page = await visit({ isReady: false, before: page => page.route('**/mosaic.wasm', route => isBroken ? route.fulfill({ status: 503, body: 'no' }) : route.continue()) });
  await page.waitForSelector('#again:not([hidden])');
  assert.match(await page.textContent('#problems-text'), /503/);
  await paste(page, wrong);
  assert.equal(await textOf(page), wrong);
  isBroken = false;
  await page.click('#again');
  await wait(page, '2 errors, 1 warning');
  assert.ok(await page.isHidden('#again'));
  await page.done();
});

test('no network is needed once it is there', options, async () => {
  const page = await visit();
  await page.context().setOffline(true);
  await paste(page, wrong);
  await wait(page, '2 errors, 1 warning');
  await page.locator('.more-about button').first().click();
  await page.waitForSelector('.explained');
  for (const name of ['formatted', 'preview', 'outline']) await page.click(`#tab-${name}`);
  await page.waitForSelector('.declared');
  await page.done();
});

test('from any folder, and from a server that does not know wasm', options, async () => {
  const folder = mkdtempSync(join(tmpdir(), 'mosaic-')), here = fileURLToPath(new URL('..', import.meta.url));
  for (const name of ['index.html', 'style.css', 'mosaic.wasm', 'show.wasm', 'page', 'compiler', 'made']) if (existsSync(join(here, name))) cpSync(join(here, name), join(folder, 'a/b c', name), { recursive: true });
  const other = await serve({ folder, first: (path, answer) => {
    if (!path.endsWith('.wasm')) return false;
    answer.writeHead(200, { 'content-type': 'application/octet-stream' }).end(readFileSync(join(folder, path)));
    return true;
  } });
  const page = await visit({ address: `${other.address}a/b%20c/` });
  assert.equal(await page.textContent('#problems-text'), 'No problems');
  await page.done();
  other.close();
  rmSync(folder, { recursive: true });
});

test('names, roles and contrast', options, async () => {
  for (const colorScheme of ['light', 'dark']) {
    const page = await visit({ colorScheme });
    if (!running.skip) await program(page);
    await paste(page, wrong);
    await wait(page, '2 errors, 1 warning');
    await page.locator('.more-about button').first().click();
    await page.waitForSelector('.explained');
    const client = await page.context().newCDPSession(page), { nodes } = await client.send('Accessibility.getFullAXTree');
    const seen = nodes.filter((/** @type {any} */ { ignored }) => !ignored).map((/** @type {any} */ { role, name }) => ({ role: role?.value, name: name?.value?.trim() ?? '' }));
    const active = ['button', 'link', 'tab', 'textbox', 'radio', 'splitter', 'separator', 'tabpanel', 'combobox', 'progressbar', 'dialog', 'tablist', 'radiogroup'];
    assert.deepEqual(seen.filter((/** @type {any} */ { role, name }) => active.includes(role) && !name), []);
    for (const name of ['Program', 'Copy link', 'Preview', 'Format', 'Next problem', 'Colors: as on this device']) assert.ok(seen.some((/** @type {any} */ node) => node.name === name), name);
    // Every text that can be seen has enough contrast to what is behind it: 4.5, or 3 for the numbers of the lines.
    const weak = await page.evaluate(() => {
      const canvas = /** @type {any} */ (document.createElement('canvas').getContext('2d', { willReadFrequently: true }));
      /** @param {string[]} colors One over the other. */
      const mix = colors => {
        canvas.clearRect(0, 0, 1, 1);
        for (const color of colors) canvas.fillStyle = color, canvas.fillRect(0, 0, 1, 1);
        return [...canvas.getImageData(0, 0, 1, 1).data].slice(0, 3).map(v => (v /= 255) <= .04045 ? v / 12.92 : ((v + .055) / 1.055) ** 2.4).reduce((sum, v, i) => sum + v * [.2126, .7152, .0722][i], 0);
      };
      const weak = [], walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
      for (let node; node = walker.nextNode();) {
        const element = /** @type {any} */ (node.parentElement);
        if (!node.data.trim() || !element.checkVisibility({ visibilityProperty: true, opacityProperty: true }) || element.closest('.away, :disabled, svg, textarea')) continue;
        const behind = [];
        for (let at = element; at; at = at.parentElement) behind.unshift(getComputedStyle(at).backgroundColor);
        const back = mix(['white', ...behind]), front = mix(['white', ...behind, getComputedStyle(element).color]), ratio = (Math.max(back, front) + .05) / (Math.min(back, front) + .05);
        if (ratio < (element.closest('.numbers') ? 3 : 4.5)) weak.push(`${node.data.trim().slice(0, 30)} (${element.className || element.tagName}): ${ratio.toFixed(2)}`);
      }
      return weak;
    });
    assert.deepEqual(weak, [], colorScheme);
    await page.done();
  }
});

test('with colors that the system forces', options, async () => {
  const page = await visit({ forcedColors: 'active' });
  await paste(page, wrong);
  await wait(page, '2 errors, 1 warning');
  // The browser colors the text field itself, so the copy under it would be a second text. Only the lines under the problems are needed of it.
  const { color, line } = await page.evaluate(() => {
    const { color, textDecorationColor: line } = getComputedStyle(/** @type {any} */ (document.querySelector('.copy .error')));
    return { color, line };
  });
  assert.equal(color, 'rgba(0, 0, 0, 0)');
  assert.notEqual(line, color);
  assert.notEqual(await page.evaluate(() => getComputedStyle(/** @type {any} */ (document.getElementById('text'))).color), 'rgba(0, 0, 0, 0)');
  // What is chosen looks different from the rest.
  await page.click('#programs-button');
  const [chosen, other] = await page.evaluate(() => ['#programs li > button[aria-current=true]', '#programs li > button:not([aria-current])'].map(which => getComputedStyle(/** @type {any} */ (document.querySelector(which))).backgroundColor));
  assert.notEqual(chosen, other);
  await page.done();
});

test('the logo leads to the site, and nothing that was written is lost', options, async () => {
  for (const viewport of [{ width: 1280, height: 800 }, { width: 320, height: 640 }]) {
    const page = await visit({ viewport });
    const logo = page.getByRole('link', { name: 'To the Mosaic site' });
    assert.equal(await logo.getAttribute('href'), '../');
    const { width, height } = await logo.boundingBox();
    assert.ok(width >= 44 && height >= 44, `${width} x ${height}`);
    assert.equal(await page.getByRole('heading', { level: 1 }).textContent(), 'Mosaic playground');
    await paste(page, '// Still here');
    await logo.click();
    await page.waitForLoadState();
    assert.match(await page.inputValue('#text'), /Still here/);
    await page.done();
  }
});

test('twice as large letters, and no movement', options, async () => {
  // The setting of the browser, which rules for the width follow too.
  const page = await visit({ reducedMotion: 'reduce', before: async (page, context) => (await context.newCDPSession(page)).send('Page.setFontSizes', { fontSizes: { standard: 32, fixed: 26 } }) });
  assert.equal(await page.evaluate(() => getComputedStyle(document.documentElement).fontSize), '32px');
  await page.click('#problems-toggle');
  await paste(page, wrong);
  await wait(page, '2 errors, 1 warning');
  // Nothing that has words cuts them off, but where three dots say so.
  const cut = await page.evaluate(() => [...document.querySelectorAll('button, .problem, .head')].filter(element => /** @type {any} */ (element).checkVisibility() && element.scrollHeight > element.clientHeight + 3 && !element.closest('.tabs')).map(element => element.outerHTML.slice(0, 100)));
  assert.deepEqual(cut, []);
  assert.equal(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth), true);
  assert.equal(await page.evaluate(() => getComputedStyle(/** @type {any} */ (document.querySelector('button'))).transitionDuration), '0s');
  await page.done();
});
