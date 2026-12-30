// The package in the folder in which this runs, in pages of somebody else. `ENGINES='chromium firefox webkit' node parts.js` tries it in each of them, and without it only in Chromium.
'use strict';
const playwright = require('playwright'), assert = require('assert'), fs = require('fs'), http = require('http');
const same = assert.deepStrictEqual, light = 'rgb(255, 255, 255)';

// A page that does what it wants with its own elements, and names that the package has inside. It says how an element is laid out, which is up to the page.
const hostile = `* { all: unset; transition: all 9s !important; animation: none !important; box-sizing: content-box } button { color: red; font-size: 40px; background: lime }
* { --n: 7; --ring: red; --a: red; --b: red; --c: red; --d: red; --e: red } p { margin: 50px; color: red } head, script, style { display: none }
html { font: italic 40px/3 serif; letter-spacing: 9px; word-spacing: 9px; color: red; text-align: right; text-transform: uppercase; white-space: nowrap; cursor: wait; direction: rtl; text-indent: 40px; hyphens: auto; quotes: none; tab-size: 1;
  word-break: break-all; text-shadow: 2px 2px red; font-variant: small-caps; -webkit-text-stroke: 1px red; user-select: none; visibility: visible; background: white }
m-body, .m, .root, .a, .C { display: none !important }`;
const page = (style, body) => `<!doctype html><meta charset=utf-8><style>body { margin: 0; background: white; height: 600px } ${style}
books-review, book-list { display: block; position: absolute; left: 20px; top: 20px; width: 500px } #field { position: absolute; left: 20px; top: 500px }</style><body>${body}<input id=field>
<script>globalThis.heard = []; for (const how of ['error', 'warn']) { const say = console[how]; console[how] = e => say(e?.message ?? e) } addEventListener('error', e => heard.push('page ' + e.message))</script><script type=module src=/index.js></script>${body.includes('<books-radio') ? '<script type=module src=/radio.js></script>' : ''}`;
const review = '<books-review id=one title=Emma stars=4></books-review>';
const server = http.createServer((request, response) => {
  const url = new URL(request.url, 'http://x'), name = url.pathname.slice(1);
  if (!name) return response.writeHead(200, { 'content-type': 'text/html' }).end(page(url.searchParams.get('style') || '', url.searchParams.get('body') || ''));
  if (!fs.existsSync(name)) return response.writeHead(404).end();
  response.writeHead(200, { 'content-type': 'text/javascript' }).end(fs.readFileSync(name));
});

const checks = {
  /** Attributes, fields, an event, and two that know nothing of each other. */
  async values(open) {
    const p = await open(review + '<books-review id=two stars=x style="top: 250px"></books-review>'), stars = id => p.evaluate(id => window[id].shadowRoot?.querySelector('#stars').textContent, id);
    same([await stars('one'), await stars('two')], ['★★★★☆', undefined]);
    assert(p.said.some(text => text.includes("<books-review>: `stars` can't be \"x\", it is an `int`")), p.said.join('\n'));
    await p.evaluate(() => { two.title = 'Persuasion' });
    same([await stars('one'), await stars('two'), await p.evaluate(() => [one.title, one.stars, two.stars])], ['★★★★☆', '☆☆☆☆☆', ['Emma', 4, 0]]);
    await p.evaluate(() => {
      one.addEventListener('rate', e => { heard.push([e.constructor.name, e.detail, e.bubbles, e.target.id].join(' ')); one.stars = e.detail });
      document.addEventListener('rate', () => heard.push('the page')), document.addEventListener('click', e => heard.push('click ' + e.target.id));
    });
    await p.locator('#one #star2').click();
    same([await stars('one'), await stars('two'), await p.evaluate(() => heard.splice(0))], ['★★☆☆☆', '☆☆☆☆☆', ['CustomEvent 2 false one', 'click one']]);
    same(await p.evaluate(() => {
      const wrong = v => { try { one.stars = v } catch (e) { return e.constructor.name + ' ' + e.message } };
      return [wrong('4'), wrong(1.5), wrong(null), one.stars];
    }), ['"4"', '1.5', 'null'].map(v => `TypeError <books-review>: \`stars\` can't be ${v}, it is an \`int\``).concat(2));
    await p.evaluate(() => { one.stars = undefined, one.setAttribute('title', 'Emma, again') });
    same([await stars('one'), await p.evaluate(() => one.shadowRoot.querySelector('p').textContent)], ['☆☆☆☆☆', 'Emma, again']);
  },
  /** Every type goes in and comes out. */
  async types(open) {
    const p = await open('<book-list id=list is-new size=large share=0.25 wait=250 copies=9007199254740993 note=hm></book-list>'), text = id => p.evaluate(id => list.shadowRoot.getElementById(id).textContent, id);
    same(await text('said'), 'new true size large share 0.25 wait 250ms copies 9007199254740993 count 1');
    same(await p.evaluate(() => {
      Object.assign(list, { books: [{ name: 'Emma', pages: 474 }, { name: 'Persuasion' }], tags: new Set(['a', 'b']), prices: new Map([['a', 1.5]]), place: [3, 'x'], note: null });
      return [list.isNew, list.size, list.copies, list.note, list.books, [...list.tags], [...list.prices], list.place, list.count].map(v => typeof v === 'bigint' ? v + 'n' : v);
    }), [true, 'large', '9007199254740993n', null, [{ name: 'Emma', pages: 474 }, { name: 'Persuasion' }], ['a', 'b'], [['a', 1.5]], [3, 'x'], undefined].map(v => v === undefined ? undefined : v));
    // The count follows the list, until it is given and after it is taken back.
    same([await text('said'), await text('more')], ['new true size large share 0.25 wait 250ms copies 9007199254740993 count 3', 'note none tags 2 prices 1 place 3x']);
    await p.evaluate(() => { list.count = 9, list.isNew = false });
    same(await text('said'), 'new false size large share 0.25 wait 250ms copies 9007199254740993 count 9');
    await p.evaluate(() => { list.count = undefined, list.books = [], list.books = [{ name: 'Emma' }] });
    same(await text('said'), 'new false size large share 0.25 wait 250ms copies 9007199254740993 count 2');
    same(await p.evaluate(() => [['size', 'huge'], ['share', 2], ['books', [{ name: 1 }]], ['copies', 1], ['place', [1]]].map(([name, v]) => {
      try { list[name] = v } catch (e) { return e.constructor.name }
      return name;
    })), Array(5).fill('TypeError'));
    await p.evaluate(() => { for (const type of ['choose', 'click', 'play-all', 'tell']) list.addEventListener(type, e => heard.push([type, e.detail])) });
    await p.locator('#list :is(button, [role=button])').first().click();
    same(await p.evaluate(() => heard.splice(0)), [['choose', { book: { name: 'Emma' }, at: 0 }]]);
    for (const id of ['own', 'play', 'tell']) await p.locator('#list #' + id).click();
    // The element sends one `click`, and not also those of the browser.
    same(await p.evaluate(() => heard.splice(0)), [['click', null], ['play-all', null], ['tell', null]]);
  },
  /** Moved, taken out, and put in again. */
  async life(open) {
    const p = await open('<div id=other></div><book-list id=list></book-list>'), clicks = () => p.evaluate(() => kept.shadowRoot.getElementById('clicks')?.textContent);
    // An element that is taken out is no name of the window anymore.
    await p.evaluate(() => { globalThis.kept = list; list.books = [{ name: 'Emma' }] });
    await p.locator('#list :is(button, [role=button])').first().click();
    await p.evaluate(() => other.append(kept)), same(await clicks(), 'clicks 1');
    await p.evaluate(() => { kept.remove(), document.body.append(kept) }), same(await clicks(), 'clicks 1');
    same(await p.evaluate(async () => { kept.remove(); await null; await null; return kept.shadowRoot.querySelector('m-body').childNodes.length }), 0);
    await p.evaluate(() => { document.body.append(kept) }), same([await clicks(), await p.locator('#list :is(button, [role=button])').first().textContent()], ['clicks 0', 'Emma 0']);
  },
  /** A press that ends outside is no click, and leaves nothing pressed. */
  async presses(open) {
    const p = await open(review + '<books-review id=two title=Persuasion style="top: 250px"></books-review>');
    await p.evaluate(() => { for (const el of [one, two]) el.addEventListener('rate', e => heard.push(el.id + e.detail)) });
    const middle = async (id, star) => { const { x, y, width, height } = await p.locator(`#${id} #star${star}`).boundingBox(); return [x + width / 2, y + height / 2] };
    const looks = () => p.locator('#one #star3').evaluate(el => { const s = getComputedStyle(el); return [s.backgroundColor, s.transform, s.scale, s.opacity, el.className].join() });
    await p.mouse.move(...await middle('one', 3)), await p.mouse.move(700, 580);
    await p.waitForTimeout(400);
    const before = await looks();
    for (const end of [[700, 580], await middle('two', 3), await middle('one', 1)]) {
      await p.mouse.move(...await middle('one', 3)), await p.mouse.down(), await p.mouse.move(...end), await p.mouse.up(), await p.mouse.move(700, 580);
      await p.waitForTimeout(400);
      same([await p.evaluate(() => heard.splice(0)), await looks()], [[], before]);
    }
    await p.mouse.click(...await middle('two', 5)), same(await p.evaluate(() => heard.splice(0)), ['two5']);
    // The focus goes through it like through everything else, and `focus()` finds the first view that takes it.
    await p.evaluate(() => one.focus());
    same(await p.evaluate(() => [document.activeElement.id, one.shadowRoot.activeElement.id]), ['one', 'star1']);
    await p.keyboard.press('Enter'), same(await p.evaluate(() => heard.splice(0)), ['one1']);
    await p.evaluate(() => field.focus()), same(await p.evaluate(() => [document.activeElement.id, one.shadowRoot.activeElement]), ['field', null]);
  },
  /** Commands of the part with the focus, what is pasted there, and what is selected in a field. */
  async keys(open) {
    const p = await open('<books-note id=one></books-note><books-note id=two style="position: absolute; top: 250px"></books-note>');
    const said = async () => [await p.locator('#one #said').textContent(), await p.locator('#two #said').textContent()];
    const save = await p.evaluate(() => /Mac|iP/.test(navigator.platform)) ? 'Meta+s' : 'Control+s', field = p.locator('#two input');
    await p.evaluate(() => document.addEventListener('keydown', e => { if (e.key === 's') heard.push(e.defaultPrevented), e.preventDefault() }));
    await field.focus(), await p.keyboard.press('End'), await p.keyboard.type(' and'), await p.keyboard.press(save);
    await p.waitForFunction(() => two.shadowRoot.getElementById('said').textContent === 'saved Dear Ana and, 12 to 12');
    await field.evaluate(el => el.setSelectionRange(1, 4));
    await p.waitForFunction(() => two.shadowRoot.getElementById('said').textContent === 'saved Dear Ana and, 1 to 4');
    await p.evaluate(() => field.focus()), await p.keyboard.press(save);
    // The page has heard each once, and the last one is its own.
    same([await p.evaluate(() => heard.splice(0)), (await said())[0]], [[true, false], '-, 0 to 0']);
    await p.locator('#one :is(button, [role=button])').focus();
    await p.evaluate(() => {
      const data = new DataTransfer;
      // Firefox takes no data for an event of its own.
      const paste = Object.defineProperty(new Event('paste', { bubbles: true, composed: true, cancelable: true }), 'clipboardData', { value: data });
      data.setData('text/plain', 'a'), one.shadowRoot.activeElement.dispatchEvent(paste);
    });
    same((await said())[0], 'pasted 1, 0 to 0');
    // Tab gets to what is wide, also from the page. Safari has no stop there by itself.
    const stops = () => p.evaluate(() => two.shadowRoot.querySelectorAll('.Sx[tabindex="0"]').length);
    same(await stops(), 0), await p.evaluate(() => field.focus()), await p.keyboard.press('Tab'), same(await stops(), 1);
  },
  /** It looks the same in every page, and the page looks the same with it. */
  async looks(open) {
    const picture = async (style, body = review) => {
      const p = await open(body, style), found = await p.screenshot({ clip: { x: 0, y: 0, width: 540, height: 220 } });
      if (style) same(await p.evaluate(() => getComputedStyle(one.shadowRoot.querySelector('p')).fontStyle), 'normal');
      return found;
    };
    const [plain, other, empty] = [await picture(''), await picture(hostile), await picture('', '')];
    assert(!plain.equals(empty), 'nothing is shown');
    if (!plain.equals(other)) fs.writeFileSync('plain.png', plain), fs.writeFileSync('hostile.png', other), assert.fail('styles of the page come in');
    const p = await open('<p id=text class="m a root">Text</p><button id=button>Button</button>' + review), of = () => p.evaluate(() => [text, button, document.body].map(el => { const s = getComputedStyle(el); return [s.font, s.color, s.display, s.margin, s.padding, s.backgroundColor].join() }));
    const now = await of();
    await p.evaluate(() => { document.querySelector('books-review').remove() }), same(await of(), now);
    // Nothing of it is in the page.
    same(await p.evaluate(() => [document.adoptedStyleSheets.length, document.styleSheets.length, document.documentElement.attributes.length, document.title]), [0, 1, 0, '']);
  },
  /** Dark is what the page says, and not what the system does. */
  async dark(open) {
    const ground = p => p.evaluate(() => [one.shadowRoot.querySelector('m-body').dataset.dark, getComputedStyle(one.shadowRoot.querySelector('#all')).backgroundColor]);
    const p = await open(review, '', { colorScheme: 'dark' }), [is, color] = await ground(p);
    same(is, '0');
    await p.evaluate(() => { document.documentElement.style.colorScheme = 'light dark' });
    await p.waitForFunction(() => one.shadowRoot.querySelector('m-body').dataset.dark === '1');
    assert.notStrictEqual((await ground(p))[1], color), assert.notStrictEqual((await ground(p))[1], light);
    // A tag in the page says it too.
    await p.evaluate(() => { document.documentElement.style.colorScheme = '', document.head.insertAdjacentHTML('beforeend', '<meta name=color-scheme content=dark>') });
    same((await ground(p))[0], '1');
    await p.evaluate(() => { document.querySelector('meta[name=color-scheme]').content = 'light' });
    await p.waitForFunction(() => one.shadowRoot.querySelector('m-body').dataset.dark === '0');
    await p.evaluate(() => { document.querySelector('meta[name=color-scheme]').content = 'light dark' });
    await p.waitForFunction(() => one.shadowRoot.querySelector('m-body').dataset.dark === '1');
    await p.emulateMedia({ colorScheme: 'light' }), await p.waitForFunction(() => one.shadowRoot.querySelector('m-body').dataset.dark === '0');
    same(await ground(p), ['0', color]);
  },
  /** A sound ends with the element that has it, and begins again only when somebody wants that. */
  async sound(open) {
    const p = await open('<books-radio id=one></books-radio>' + review.replace('id=one', 'id=two style="top: 250px"')), button = p.locator('#one :is(button, [role=button])');
    await p.evaluate(() => {
      const { play } = HTMLMediaElement.prototype, n = 160000, wave = new DataView(new ArrayBuffer(44 + n)), text = (at, s) => [...s].forEach((c, i) => wave.setUint8(at + i, c.charCodeAt()));
      HTMLMediaElement.prototype.play = function () { globalThis.tape = this; return play.call(this) };
      text(0, 'RIFF'), text(8, 'WAVEfmt '), text(36, 'data');
      for (const [at, v] of [[4, 36 + n], [16, 16], [20, 1 | 1 << 16], [24, 8000], [28, 8000], [32, 1 | 8 << 16], [40, n]]) wave.setUint32(at, v, true);
      new Uint8Array(wave.buffer, 44).fill(128), one.address = URL.createObjectURL(new Blob([wave], { type: 'audio/wav' })), globalThis.kept = one;
    });
    await button.click(), await p.waitForFunction(() => globalThis.tape?.currentTime > 0 && !tape.paused), same(await button.textContent(), 'pause');
    await p.evaluate(() => { kept.remove() }), await p.waitForFunction(() => tape.paused);
    same(await p.evaluate(() => [tape.isConnected, two.isConnected]), [false, true]);
    await p.evaluate(() => { document.body.append(kept) }), await p.waitForFunction(() => /play/.test(kept.shadowRoot.textContent));
    same(await p.evaluate(() => tape.paused), true), await button.click(), await p.waitForFunction(() => !tape.paused);
  },
  /** An index that comes from outside is looked at. Then the program has stopped, and the page goes on. */
  async stops(open) {
    const p = await open('<books-pick id=pick at=1></books-pick><books-inside id=inside></books-inside>'), text = id => p.evaluate(id => { let el = window[id].shadowRoot.getElementById('picked'); return el.textContent }, id);
    same([await text('pick'), await text('inside')], ['two', 'two']);
    await p.evaluate(() => { for (const el of [pick, inside]) el.addEventListener('error', e => heard.push([el.id, e.detail.code])) });
    await p.evaluate(() => { pick.at = 7 });
    await p.waitForFunction(() => heard.length > 1);
    same((await p.evaluate(() => heard.splice(0))).filter(one => typeof one !== 'string'), [['pick', 'list.index'], ['inside', 'list.index']]);
    same([await text('pick'), await text('inside')], ['two', 'two']);
    p.wrong.length = 0;
  },
};

(async () => {
  await new Promise(done => server.listen(0, '127.0.0.1', done));
  const home = `http://127.0.0.1:${server.address().port}/`;
  // All of them are tried, so that one run says everything.
  const failed = [];
  for (const engine of (process.env.ENGINES || 'chromium').split(' ')) {
    const browser = await playwright[engine].launch();
    for (const [name, check] of Object.entries(checks)) {
      const opened = [];
      const open = async (body, style = '', options = {}) => {
        const p = await (await browser.newContext({ viewport: { width: 800, height: 600 }, reducedMotion: 'reduce', ...options })).newPage();
        opened.push(p), p.said = [], p.wrong = [];
        p.on('console', message => p.said.push(message.text())), p.on('pageerror', error => p.wrong.push(error.message));
        await p.goto(home + '?' + new URLSearchParams({ body, style }));
        return p;
      };
      try {
        await check(open);
        same(opened.flatMap(p => p.wrong), []);
      } catch (error) {
        const said = opened.flatMap(p => [...p.said, ...p.wrong]).join('\n');
        failed.push(`${engine}, ${name}: ${error.stack}\n${said}`);
      }
      for (const p of opened) await p.context().close();
    }
    await browser.close();
  }
  // Without a browser it does nothing.
  await import(process.cwd() + '/index.js');
  server.close(), server.closeAllConnections();
  if (failed[0]) throw Error(failed.join('\n\n'));
})().catch(error => { console.log(error.message), process.exit(1) });
