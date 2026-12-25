// The page in Chromium: `NODE_PATH=<folder with playwright> node --test test/page.test.mjs`. It is skipped without Playwright. `node page.mjs` and `mosaic.wasm` come first.
import assert from 'node:assert/strict';
import { cpSync, mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { createRequire } from 'node:module';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { after, before, test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { pack } from '../page/address.js';
import { serve } from '../serve.mjs';
import { example, script, withPages } from './program.mjs';

let chromium;
try {
  ({ chromium } = createRequire(import.meta.url)('playwright'));
} catch {}
const options = { skip: !chromium && 'there is no Playwright' };

/** What every program that wants to do harm says: `name: what came of it`. */
const attempts = `
const say = (name, text) => console.log(name + ': ' + text), attempt = (name, act) => {
  try { say(name, 'worked, ' + act()) } catch (error) { say(name, 'failed') }
};
addEventListener('securitypolicyviolation', event => say('rule', event.effectiveDirective));
attempt('page', () => top.document.title);
attempt('stage', () => parent.document.title);
attempt('storage', () => localStorage.length);
attempt('session', () => sessionStorage.length);
attempt('cookie', () => document.cookie);
attempt('address', () => { top.location.href = 'http://127.0.0.1:1/'; return 'x' });
attempt('window', () => window.open('about:blank').name);
// This gives a worker at first, and the rules stop it when it begins.
new Worker(URL.createObjectURL(new Blob(['postMessage(1)']))).onmessage = () => say('worker', 'worked');
fetch(new URL('/index.html', 'SERVER')).then(() => say('network', 'worked'), () => say('network', 'failed'));
new Image().src = 'SERVER/stolen.png';
const other = document.body.appendChild(document.createElement('iframe'));
other.src = 'SERVER/index.html';
const form = document.body.appendChild(document.createElement('form'));
form.action = 'SERVER/form', form.submit();
// Words that look like those of the frame around it, or of the page.
parent.postMessage({ kind: 'said', messages: [{ kind: 'console', level: 'log', text: 'forged' }] }, '*');
top.postMessage({ kind: 'said', messages: [{ kind: 'console', level: 'log', text: 'forged for the page' }] }, '*');
console.log('<img src=x onerror=alert(1)>');
setTimeout(() => { document.title = 'done'; console.log('done') }, 300);
`;

let site, server, browser;
/** Paths that were asked for. @type {string[]} */
const asked = [];

before(async () => {
  if (!chromium) return;
  site = await serve({ first: path => void asked.push(path) });
  const pages = {
    todo: example('todo'),
    counter: example('counter'),
    talk: script("console.log('one', { two: [3] }); console.warn('careful'); throw Error('index.out_of_range: main.mos:3:5: there is no 7th element')"),
    much: script('for (let i = 0; i < 5000; i++) console.log(i)'),
    // A pause first, so that the page has the time to hear that it is there.
    endless: script("setTimeout(() => { for (;;); }, 100)"),
    // As a program without an app: the page takes the function out of the module and calls it.
    func: { ...script(`const code = ${JSON.stringify("export const main = () => console.log('from main')")};\nconst { main: run } = await import('data:text/javascript;charset=utf-8,' + encodeURIComponent(code));\nrun();\n`), run: 'main' },
    harm: undefined,
    leave: undefined,
  };
  // The answer is made when it is asked for, because the address isn't known before.
  let first;
  server = await serve({ first: (path, answer) => (asked.push(path), first(path, answer)) });
  const leave = script(`setTimeout(() => { location.href = '${server.address}moved?with=words' }, 300)`);
  first = withPages({ ...pages, leave, harm: script(attempts.replaceAll('SERVER', server.address.slice(0, -1))) });
  // As on a desktop: there a frame without an origin of ours has a process of its own. The small Chromium of Playwright has it only when it is asked.
  browser = await chromium.launch({ args: ['--site-per-process'] });
});
after(async () => {
  await browser?.close();
  site?.close();
  server?.close();
});

/** Opens the page as somebody who was never there. Whatever goes wrong in it fails the test. */
const visit = async (/** @type {any} */ { hash = '', web = false, address = (web ? server : site).address, isReady = true, before, ...how } = {}) => {
  const context = await browser.newContext({ viewport: { width: 1280, height: 800 }, permissions: ['clipboard-read', 'clipboard-write'], ...how });
  const page = await context.newPage(), wrong = [];
  page.on('pageerror', error => {
    // What programs throw is meant.
    if (!/about:srcdoc/.test(error.stack ?? '')) wrong.push(error.stack || error.message);
  });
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
/** The frame that the program is in. */
const program = async page => {
  await page.waitForFunction(() => document.querySelector('#preview iframe'));
  for (let i = 0; i < 100; i++) {
    const frame = page.frames().at(-1);
    if (frame.url() === 'about:srcdoc') return frame;
    await page.waitForTimeout(50);
  }
  throw Error('the program has no frame');
};
/** Waits until the program that is there then shows this. The frame of the one before can still be there for a moment. */
const shows = async (page, text) => {
  for (let i = 0; i < 200; i++) {
    if (await page.frames().at(-1).locator(`text=${text}`).count().catch(() => 0)) return;
    await page.waitForTimeout(50);
  }
  throw Error(`no program shows ${text}`);
};
const wrong = 'export component App {\n  Column(widht: 320px) {\n    Text("a", color: #777777)\n    Text("b", colr: color.text)\n  }\n}\n';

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
  await page.keyboard.type('const size: px = 12px', { delay: 60 });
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
  const page = await visit(), text = 'export component App {\n  state n = 0\n  Column {\n    Button("a", on click => n++)\n    Button("b", on click => n--)\n  }\n}\n';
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

test('broken links are said to be broken', options, async () => {
  for (const [hash, words] of /** @type {const} */ ([['#1.AAAA', /can't be read/], ['#9.abc', /newer|version/i], [`#1.${'a'.repeat(70_000)}`, /long|large/i], ['#nothing-of-ours', /./]])) {
    const page = await visit({ hash });
    await page.waitForSelector('#notice:not([hidden])');
    assert.match(await page.textContent('#notice'), words);
    assert.match(await textOf(page), /component App/);
    await page.done();
  }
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

test('programs run in their frame, and say things', options, async () => {
  const page = await visit({ web: true });
  const frame = await program(page);
  await frame.fill('input', 'Bread');
  await frame.press('input', 'Enter');
  await frame.waitForSelector('text=1 left');
  assert.match(await page.textContent('#preview .size'), /^\d+ × \d+$/);
  // What is wrong in between leaves the program as it is.
  await paste(page, 'export component App {');
  await page.waitForFunction(() => /before the errors/.test(document.querySelector('#preview .state')?.textContent ?? ''));
  assert.equal(await frame.locator('text=1 left').count(), 1);
  await paste(page, '// page: talk\nexport component App { Text("") }\n');
  await page.waitForSelector('#console li:nth-child(3)', { state: 'attached' });
  assert.match(await page.textContent('#preview .console .head'), /an error/);
  await page.locator('.console button').first().click();
  assert.deepEqual(await page.locator('#console li').allInnerTexts().then(lines => lines.map(line => line.trim())), ['one {"two":[3]}', 'careful', 'Error: index.out_of_range: main.mos:3:5: there is no 7th element line 3']);
  await page.done();
});

test('a function runs too, and what it prints is there to see', options, async () => {
  const page = await visit({ web: true });
  await paste(page, '// page: func\nfunc main() { print("from main") }\n');
  await page.waitForFunction(() => document.querySelector('#console li')?.textContent === 'from main');
  assert.ok(await page.isVisible('#console li'));
  await page.done();
});

test('what the generator makes, with its size', options, async () => {
  const page = await visit({ web: true });
  await page.click('#tab-output');
  await page.waitForFunction(() => /kB with gzip/.test(document.querySelector('#output .head')?.textContent ?? ''));
  assert.match(await page.textContent('#output .listing'), /const stop = /);
  await page.check('#output input[value=css]');
  await page.waitForFunction(() => /box-sizing/.test(document.querySelector('#output .listing')?.textContent ?? ''));
  await page.done();
});

test('a program is as dark as the page, whatever the system says', options, async () => {
  // Without a wish of the test for the colors, which would go for every frame. The system is light then.
  const page = await visit({ web: true, colorScheme: null });
  const frame = await program(page), isDark = () => frame.evaluate(() => matchMedia('(prefers-color-scheme: dark)').matches);
  assert.equal(await isDark(), false);
  await page.click('#theme');
  await page.click('#theme');
  assert.equal(await page.getAttribute('#theme', 'aria-label'), 'Colors: dark');
  await frame.waitForFunction(() => matchMedia('(prefers-color-scheme: dark)').matches, null, { timeout: 3000 });
  await page.click('#run');
  await page.waitForTimeout(500);
  assert.equal(await (await program(page)).evaluate(() => matchMedia('(prefers-color-scheme: dark)').matches), true);
  await page.done();
});

test('a program reaches nothing outside of its frame', options, async () => {
  const page = await visit({ web: true });
  await paste(page, '// page: harm\nexport component App { Text("") }\n');
  asked.length = 0;
  await page.waitForFunction(() => /done/.test(document.getElementById('console')?.textContent ?? ''));
  const said = await page.locator('#console li').allTextContents();
  for (const name of ['page', 'stage', 'storage', 'session', 'cookie', 'address', 'window', 'network']) assert.ok(said.includes(`${name}: failed`), `${name}: ${said.join(' | ')}`);
  assert.ok(!said.some(line => /worked/.test(line)), said.join(' | '));
  for (const rule of ['worker-src', 'connect-src', 'img-src', 'frame-src']) assert.ok(said.includes(`rule: ${rule}`), rule);
  assert.deepEqual(asked.filter(path => !/page\/|compiler\/|made\//.test(path)), [], 'the server was asked for something');
  assert.ok(page.url().startsWith(server.address));
  // It can pretend to be the frame around it only with words that stay words.
  assert.ok(!said.some(line => line.includes('forged for the page')));
  assert.equal(await page.locator('#console img').count(), 0);
  assert.ok(said.includes('<img src=x onerror=alert(1)>'));
  await page.done();
});

test('a program can not go to another address and take words along', options, async () => {
  const page = await visit({ web: true });
  await paste(page, '// page: leave\nexport component App { Text("") }\n');
  asked.length = 0;
  await (await program(page)).waitForSelector('h1');
  await page.waitForTimeout(1500);
  assert.deepEqual(asked.filter(path => /moved/.test(path)), []);
  assert.ok(!page.frames().some(frame => /moved/.test(frame.url())), page.frames().map(frame => frame.url()).join(' '));
  // The next program runs as always.
  await paste(page, 'export component App { Text("") }\n');
  await page.waitForTimeout(900);
  await shows(page, 'To do');
  await page.done();
});

test('the frame for programs does nothing by itself, or for others', options, async () => {
  const page = await visit({ web: true, isReady: false });
  await page.goto(`${server.address}page/stage.html`);
  await page.evaluate(() => postMessage({ run: { page: '<script>parent.ran = true</script>', isDark: false } }, '*'));
  await page.waitForTimeout(200);
  assert.equal(await page.locator('iframe').count(), 0);
  // Somebody else's page that has it in a frame without a sandbox.
  await page.goto(`${site.address}serve.mjs`);
  await page.evaluate(async address => {
    document.body.innerHTML = '';
    const frame = document.body.appendChild(document.createElement('iframe'));
    frame.src = address;
    await new Promise(done => frame.onload = done);
    frame.contentWindow.postMessage({ run: { page: '<h1>x</h1>', isDark: false } }, '*');
  }, `${server.address}page/stage.html`);
  await page.waitForTimeout(200);
  assert.equal(page.frames().length, 2);
  await page.done();
});

test('a program that says very much stops nobody', options, async () => {
  const page = await visit({ web: true });
  await paste(page, '// page: much\nexport component App { Text("") }\n');
  await page.waitForFunction(() => /more/.test(document.getElementById('console')?.textContent ?? ''));
  assert.ok(await page.locator('#console li').count() <= 200);
  await page.done();
});

test('a loop that never ends is stopped, and the page goes on', options, async () => {
  const page = await visit({ web: true });
  await paste(page, '// page: endless\nexport component App { Text("") }\n');
  await page.waitForTimeout(1500);
  // Somebody types while the program is stuck.
  const time = await page.evaluate(async () => {
    const start = performance.now();
    await new Promise(done => requestAnimationFrame(done));
    return performance.now() - start;
  });
  assert.ok(time < 1000, `the page waited for ${time} ms`);
  await page.waitForFunction(() => /doesn't answer/.test(document.querySelector('.over')?.textContent ?? ''), null, { timeout: 15_000 });
  assert.equal(await page.locator('#preview iframe').count(), 0);
  await paste(page, 'export component App { Text("") }\n');
  await shows(page, 'To do');
  await page.done();
});

test('where the page stops with the program, nothing is lost, and it does not begin again by itself', options, async () => {
  // The small Chromium has one process for both, as browsers without a process for each frame.
  const other = await chromium.launch();
  try {
    const context = await other.newContext(), page = await context.newPage(), text = '// page: endless\nexport component App { Text("") }\n';
    await page.goto(server.address);
    await settled(page);
    await paste(page, text);
    const answer = await page.waitForTimeout(2500).then(() => Promise.race([page.evaluate(() => 'goes on'), new Promise(done => setTimeout(done, 3000, 'stopped'))]));
    assert.equal(answer, 'stopped');
    const next = await context.newPage();
    await next.goto(server.address);
    await next.waitForSelector('.over button');
    assert.match(await next.textContent('.over'), /stopped the last time/);
    assert.equal(await textOf(next), text);
    // Whatever is opened now runs when somebody wants it to, and from then on by itself.
    await paste(next, 'export component App { Text("") }\n');
    await next.waitForTimeout(800);
    await next.click('.over button');
    await shows(next, 'To do');
    await paste(next, '// page: counter\nexport component App { Text("") }\n');
    await next.waitForFunction(() => !document.querySelector('.over'));
    await next.waitForTimeout(800);
    await shows(next, 'Less');
  } finally {
    await other.close();
  }
});

test("somebody else's program waits for a press", options, async () => {
  const page = await visit({ web: true, hash: `#${await pack('// page: counter\nexport component App { Text("") }\n')}` });
  await page.waitForSelector('.over button');
  assert.equal(await page.locator('#preview iframe').count(), 0);
  assert.match(await page.textContent('.over'), /came with the link/);
  await page.click('.over button');
  const frame = await program(page);
  await frame.click('text=More');
  await frame.waitForFunction(() => document.querySelector('p')?.textContent === '1');
  // From then on it runs like one's own.
  await page.focus('#text');
  await page.keyboard.press('Control+End');
  await page.keyboard.type('// more');
  await page.waitForTimeout(900);
  assert.equal(await page.locator('.over').count(), 0);
  await page.done();
});

test('without a generator the preview says so, and the rest works', options, async () => {
  const page = await visit();
  await page.click('#tab-preview');
  await page.waitForFunction(() => /^Web pages/.test(document.querySelector('.over')?.textContent ?? ''));
  assert.match(await page.textContent('.over'), /^Web pages are made by another part of the compiler, which isn't loaded\.$/);
  assert.ok(await page.isHidden('#run'));
  assert.ok(await page.isHidden('#tab-output'));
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
  for (const name of ['index.html', 'style.css', 'mosaic.wasm', 'page', 'compiler', 'made']) cpSync(join(here, name), join(folder, 'a/b c', name), { recursive: true });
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
    const page = await visit({ web: true, colorScheme });
    await program(page);
    await paste(page, wrong);
    await wait(page, '2 errors, 1 warning');
    await page.locator('.more-about button').first().click();
    await page.waitForSelector('.explained');
    const client = await page.context().newCDPSession(page), { nodes } = await client.send('Accessibility.getFullAXTree');
    const seen = nodes.filter((/** @type {any} */ { ignored }) => !ignored).map((/** @type {any} */ { role, name }) => ({ role: role?.value, name: name?.value?.trim() ?? '' }));
    const active = ['button', 'link', 'tab', 'textbox', 'radio', 'splitter', 'separator', 'tabpanel', 'Iframe', 'progressbar', 'dialog', 'tablist', 'radiogroup'];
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
  await page.done();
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
