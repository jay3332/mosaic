// Components as elements of a page that somebody else has written, with GUEST.
import * as m from 'mosaic';
import { same, test } from './check.js';
import { frames, pause, until, wave } from './page.js';

const { mark, guests, define, startParts, template, changed, child, gone, start, emit } = m;
let log = [];
const taken = () => { const l = log; log = []; return l };
const make = (tag, use) => { const el = document.createElement(tag); use?.(el); return el };
const stage = html => {
  document.querySelector('#stage')?.remove();
  const el = document.body.appendChild(make('div'));
  el.id = 'stage', el.innerHTML = html ?? '';
  return el;
};
const inside = (el, s) => el.shadowRoot.querySelector(s), middle = el => { const r = el.getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2] };
/** Text that the console got as an error or a warning while `f` ran. */
const told = async f => {
  const { error, warn } = console, all = [];
  console.error = e => all.push(e?.message ?? e), console.warn = text => all.push(text);
  try { await f() } finally { Object.assign(console, { error, warn }) }
  return all;
};

/** `property title: string`, `property stars: int = 1`, `event rate(stars: int)`, `event click`, a state, a task, and a list of what happens. */
const Review = (up, title, stars, rate, click) => {
  const o = child(up), n = o._n = template('<div class="m C" id=all><p id=title> </p><button id=more> </button><button id=other>Other</button><input id=name></div>')();
  let count = 0;
  const [p, more, other, field] = n.children;
  log.push('+' + title);
  gone(o, () => log.push('-' + title));
  start(o, function* () { try { yield* m.sleep(1e6) } finally { log.push('cancel ' + title) } }());
  o._p = (t, s) => changed(o, (title !== (title = t) ? 1 : 0) | (stars !== (stars = s) ? 2 : 0));
  more._click = () => { count++, mark(o, 4), emit(o, rate, stars + count), emit(o, click) };
  for (const [el, name] of [[more, 'more'], [other, 'other'], [field, 'name']]) {
    el._focus = () => log.push('focus ' + name), el._blur = () => log.push('blur ' + name), el._hover = is => log.push(`hover ${name} ${is}`);
    el._down = () => log.push('down ' + name), el._up = () => log.push('up ' + name);
    el._key = e => { log.push(`key ${name} ${e.key}`) };
  }
  o._u = d => {
    if (d !== -1) log.push(`views ${title} ${stars} ${count}`);
    if (d & 1) p.firstChild.data = title;
    if (d & 6) more.firstChild.data = `${stars} and ${count}`;
  };
  o._u(-1);
  return o;
};
const number = (least, greatest) => v => m.takeInt(v, least, greatest);
const properties = [
  { _name: 'title', _attribute: 'title', _kind: 0, _take: m.takeText, _type: 'a `string`', _needed: true },
  { _name: 'stars', _attribute: 'stars', _kind: 2, _take: number(-2147483648, 2147483647), _type: 'an `int`' },
];
let begins = 0;
startParts({
  _about: 'books 1.0.0', _css: ':host { display: block } .root { all: initial; display: block } .L { position: fixed; margin: 0 } [popover]:not(:popover-open) { display: none } #more { color: #000 } .root[data-dark="1"] #more { color: #fff }',
  _begin: () => {
    begins++;
    for (const [type, f] of [['click', m.onClick], ['pointerdown', m.onPointerDown], ['pointermove', m.onPointerMove], ['pointerup', m.onPointerUp], ['pointercancel', m.onPointerCancel],
      ['pointerover', m.onPointerOver], ['pointerout', m.onPointerOut], ['focusin', m.onFocusIn], ['focusout', m.onFocusOut], ['keydown', m.onKeyDown], ['input', m.onInput]]) m.on(type, f);
  },
});
const reviews = (tag = 'books-review') => define(tag, (up, [title, stars], send) => Review(up, title, stars, stars => send('rate', stars), () => send('click', null)), () => [null, 1], properties, ['click']);

test('what is there before the class', async () => {
  const el = stage('<books-review title="Emma"></books-review><books-review></books-review>'), [a, b] = el.children;
  a.stars = 3;
  same([begins, a.shadowRoot], [0, null]);
  reviews();
  same([begins, a.title, a.stars, Object.hasOwn(a, 'stars'), inside(a, '#title').textContent, inside(a, '#more').textContent], [1, 'Emma', 3, false, 'Emma', '3 and 0']);
  // The other one has no title yet.
  same([b.shadowRoot, b.title, b.stars], [null, undefined, 1]);
  b.title = 'Persuasion', b.stars = 5;
  same(b.shadowRoot, null);
  await pause(0);
  same([inside(b, '#title').textContent, inside(b, '#more').textContent, begins], ['Persuasion', '5 and 0', 1]);
  same(taken(), ['+Emma', '+Persuasion']);
  same([getComputedStyle(a).display, inside(a, 'm-body').className, inside(a, 'm-body').dir, inside(a, 'm-body').lang], ['block', 'root C', 'ltr', 'en']);
  el.remove(), await pause(0), taken();
});

test('made by a script, and what is missing', async () => {
  const el = make('books-review');
  same(await told(async () => { stage().append(el), await pause(0) }), []);
  same(el.shadowRoot, null);
  // Several in a row are one cause.
  el.title = 'Emma', el.setAttribute('stars', '2'), el.stars = 4;
  await pause(0), same([taken(), inside(el, '#more').textContent], [['+Emma'], '4 and 0']);
  el.title = 'Emma 2', el.stars = 1, el.stars = 2;
  same([el.title, el.stars, taken()], ['Emma 2', 2, []]);
  await pause(0), same(taken(), ['views Emma 2 2 0']);
  // The same again is no change, and neither is something that somebody has taken back.
  el.title = 'Emma 2', el.stars = 9, el.stars = 2;
  await pause(0), same(taken(), []);
  // Without a value, the default holds. A property without one stays as it was.
  el.stars = undefined, el.title = undefined;
  await pause(0), same([taken(), el.stars], [['views Emma 2 1 0'], 1]);
  el.setAttribute('stars', '-3'), await pause(0), same(el.stars, -3);
  el.removeAttribute('stars'), await pause(0), same([el.stars, taken()], [1, ['views Emma 2 -3 0', 'views Emma 2 1 0']]);
  el.remove(), await pause(0), taken();
});

test('wrong values', async () => {
  const el = stage('<books-review title="Emma" stars="4"></books-review>').firstChild, wrong = v => { try { el.stars = v } catch (e) { return e.constructor.name + ': ' + e.message } };
  same(wrong('4'), 'TypeError: <books-review>: `stars` can\'t be "4", it is an `int`');
  same([wrong(1.5), wrong(null), wrong(1e10), wrong([4])].map(text => /can't be (.*),/.exec(text)[1]), ['1.5', 'null', '10000000000', '[4]']);
  same(el.stars, 4);
  for (const text of ['', '4px', ' 4', '0x4', 'Infinity', '1.5']) same(await told(() => el.setAttribute('stars', text)), [`<books-review>: \`stars\` can't be ${text === '1.5' ? text : JSON.stringify(text)}, it is an \`int\``]);
  await pause(0), same([el.stars, inside(el, '#more').textContent], [4, '4 and 0']);
  // Before the class is there, it can only be told.
  const early = make('books-early');
  early.stars = 'many', early.title = 'Emma', stage().append(early);
  same(await told(() => reviews('books-early')), ['<books-early>: `stars` can\'t be "many", it is an `int`']);
  same(inside(early, '#more').textContent, '1 and 0');
  early.remove(), await pause(0), taken();
});

test('moved, taken out and put in again', async () => {
  const el = stage('<div></div><books-review title="Emma"></books-review>'), a = el.lastChild;
  await input('click', ...middle(inside(a, '#more'))), a.blur?.();
  same(inside(a, '#more').textContent, '1 and 1'), taken();
  el.firstChild.append(a), await pause(0);
  same([taken(), inside(a, '#more').textContent], [[], '1 and 1']);
  if (el.moveBefore) el.moveBefore(a, el.firstChild), await pause(0), same([taken(), inside(a, '#more').textContent], [[], '1 and 1']);
  const size = guests._all.size;
  a.remove(), same(taken(), []);
  await pause(0), same([taken(), inside(a, 'm-body').childNodes.length, size - guests._all.size, m.top._in.length], [['cancel Emma', '-Emma'], 0, 1, m.top._services]);
  // It can change while it is away.
  a.stars = 7, el.append(a);
  same([taken(), inside(a, '#more').textContent], [['+Emma'], '7 and 0']);
  a.remove(), el.append(a), a.remove(), await pause(0), same(taken(), ['cancel Emma', '-Emma']);
  el.remove();
});

test('events', async () => {
  const el = stage('<books-review title="a"></books-review><books-review title="b" stars="4"></books-review>'), [a, b] = el.children;
  // Several in a row are one cause, and that of the attributes comes first.
  await pause(0);
  const hear = (at, name, type) => at.addEventListener(type, e => log.push(`${name} ${type} ${e.detail} ${e.constructor.name} ${e.bubbles}`));
  for (const type of ['rate', 'click']) hear(a, 'a', type), hear(b, 'b', type), hear(el, 'around', type);
  taken(), inside(b, '#more').click();
  same(taken(), ['b rate 5 CustomEvent false', 'b click null CustomEvent false', 'views b 4 1']);
  // The page answers with other values, and those come after the turn. A mistake there is one of the page.
  b.addEventListener('rate', e => { b.stars = e.detail, a.stars = 9 }, { once: true });
  inside(b, '#more').click(), same([taken().slice(2), a.stars], [['views b 4 2', 'views b 6 2', 'views a 9 0'], 9]);
  // One that the page makes is its own.
  b.click(), same(taken(), ['b click 0 PointerEvent true', 'around click 0 PointerEvent true']);
  el.remove(), await pause(0), taken();
});

test('presses and the pointer, in and out of parts', async () => {
  const el = stage('<books-review title="a"></books-review><books-review title="b"></books-review><p id=text style="height:40px">Text</p>'), [a, b, text] = el.children, more = inside(a, '#more');
  // Also when it is there before the mouse moves again.
  await frames(3), await input('move', 1, 599), taken();
  await input('move', ...middle(more)), await input('down'), same(taken(), ['hover more true', 'down more', 'focus more']);
  await input('move', ...middle(text)), await input('up');
  same([taken(), m.press._of.size], [['hover more false', 'up more'], 0]);
  // Over another part it ends there, and one that is captured in its own.
  await input('move', ...middle(more)), await input('down'), await input('move', ...middle(inside(b, '#more'))), taken(), await input('up');
  same([taken(), m.press._of.size], [['up more'], 0]);
  more.onpointerdown = e => more.setPointerCapture(e.pointerId);
  await input('move', ...middle(more)), await input('down'), await input('move', ...middle(text)), taken(), await input('up');
  same([taken().filter(line => line.startsWith('up')), m.press._of.size], [['up more'], 0]);
  // A page that presses its own things is not heard.
  await input('move', ...middle(text)), taken(), await input('down'), await input('move', 1, 599), await input('up'), same(taken(), ['blur more']);
  el.remove(), await pause(0), taken();
});

test('a view that moves under the mouse', async () => {
  const el = stage('<books-review title="a"></books-review>'), a = el.firstChild, more = inside(a, '#more'), other = inside(a, '#other'), heard = [], hear = e => { if (!e.isTrusted) heard.push(e.type) };
  for (const type of ['pointerover', 'pointerout']) document.addEventListener(type, hear);
  const [x, y] = middle(more);
  await input('move', 1, 599), taken(), await input('move', x, y), await input('move', x + 1, y), await frames(3), same(taken(), ['hover more true']);
  // Not every browser says it by itself.
  more.before(other), other.style.width = '200px', await until(() => log.length > 1), same(taken(), ['hover more false', 'hover other true']);
  // The page has no events that are made up, also when the part has gone from under the mouse.
  el.style.paddingTop = '300px', other.style.width = '', await frames(3), el.remove(), dispatchEvent(new Event('resize')), await frames(3), same(heard, []);
  for (const type of ['pointerover', 'pointerout']) document.removeEventListener(type, hear);
  await pause(0), taken();
});

test('what is hovered and pressed, for `self.hovered` and `self.pressed`', async () => {
  let states;
  define('books-state', up => {
    const o = child(up), is = states = m.statesOf(o, 1);
    o._n = template('<button id=b>Button</button>')(), o._u = () => log.push([is._hovered, is._pressed, is._focused].map(Number).join(''));
    return o;
  }, () => [], [], []);
  const el = stage('<books-state></books-state><p>Text</p>'), b = inside(el.firstChild, '#b');
  await input('move', 1, 599), await input('move', ...middle(b)), await input('down'), await input('move', ...middle(el.lastChild)), await input('up');
  same(taken(), ['100', '110', '111', '011', '001']);
  await input('click', 1, 599), same(taken(), ['000']);
  // One that comes under the mouse, which goes on to the page.
  await input('move', ...middle(b)), taken(), el.firstChild.replaceWith(make('books-state'));
  await until(() => log.includes('100')), await input('move', 1, 599), same(taken(), ['100', '000']);
  el.remove(), await pause(0);
});

test('the focus, in and out of parts', async () => {
  const el = stage('<input id=before><books-review title="a"></books-review><books-review title="b"></books-review><input id=after>'), [before, a, b, after] = el.children;
  taken(), before.focus(), a.focus();
  same([document.activeElement, a.shadowRoot.activeElement.id, taken()], [a, 'more', ['focus more']]);
  inside(a, '#other').focus(), same(taken(), ['blur more', 'focus other']);
  inside(b, '#other').focus(), same([taken(), m.activeHere() === inside(b, '#other')], [['blur other', 'focus other'], true]);
  after.focus(), same([taken(), m.activeHere() === document.body], [['blur other'], true]);
  await input('press', 'Shift+Tab'), same([taken(), b.shadowRoot.activeElement.id], [['focus name'], 'name']);
  await input('press', 'Tab'), same([taken(), document.activeElement], [['key name Tab', 'blur name'], after]);
  // One that goes away has no focus.
  a.focus(), taken(), a.remove(), await pause(0), same(m.focusing._nodes.length, 0);
  el.remove(), await pause(0), taken();
});

test('keys, and shortcuts of the page', async () => {
  const el = stage('<books-review title="a"></books-review><p>Text</p>'), a = el.firstChild, heard = [], hear = e => heard.push(e.key);
  document.addEventListener('keydown', hear);
  inside(a, '#name').focus(), taken();
  for (const key of ['q', 'Enter', 'Escape', 'Control+b']) await input('press', key);
  same([heard.splice(0), inside(a, '#name').value], [['Escape', 'Control', 'b'], 'q']);
  inside(a, '#more').focus(), await input('press', 'q'), same(heard.splice(0), ['q']);
  // Nobody in here has the focus.
  document.activeElement.blur(), taken(), await input('press', 'q'), same([heard.splice(0), taken()], [['q'], []]);
  document.removeEventListener('keydown', hear), el.remove(), await pause(0), taken();
});

test('commands, only of the part with the focus', async () => {
  define('books-commands', (up, name) => {
    const o = child(up), n = o._n = template('<div id=all><button id=button>Button</button><input id=field></div>')(), fits = k => k.$base === 'k' && k.$command;
    const [, field] = n.children;
    m.askKeys(n, fits), m.hearKeys(n, k => fits(k) && !!log.push(`${name} runs`));
    field._focus = () => log.push(name + ' focus'), field._blur = () => log.push(name + ' blur');
    return o;
  }, () => [''], [{ _name: 'title', _attribute: 'title', _kind: 0, _take: m.takeText, _type: 'a `string`' }], []);
  const el = stage('<books-commands title=a></books-commands><books-commands title=b></books-commands><input id=page>'), [a, b, page] = el.children, heard = [];
  const hear = e => { if (e.key === 'k') heard.push(e.defaultPrevented), e.preventDefault() };
  m.on('keydown', m.onCommandKey), document.addEventListener('keydown', hear), taken();
  const press = async (el, id) => { inside(el, id).focus(), taken(), await input('press', m.isApple() ? 'Meta+k' : 'Control+k'); return taken() };
  same([await press(a, '#button'), await press(b, '#button')], [['a runs'], ['b runs']]);
  // What was typed is taken over first.
  same(await press(b, '#field'), ['b blur', 'b focus', 'b runs']);
  same(heard.splice(0), [true, true, true]);
  // The page keeps its own.
  page.focus(), taken(), await input('press', m.isApple() ? 'Meta+k' : 'Control+k'), same([taken(), heard.splice(0)], [[], [false]]);
  document.removeEventListener('keydown', hear), el.remove(), await pause(0), taken();
});

test('what is selected, also where only the document says it', async () => {
  const el = stage('<books-review title="a"></books-review>');
  let isHere = true;
  m.on('selectionchange', () => { if (isHere) log.push('selected') });
  await pause(20), taken();
  document.dispatchEvent(new Event('selectionchange')), same(taken(), ['selected']);
  inside(el.firstChild, '#name').dispatchEvent(new Event('selectionchange', { bubbles: true })), same(taken(), ['selected']);
  isHere = false, el.remove(), await pause(0), taken();
});

test('dark as the page', async () => {
  const el = stage('<books-review title="a"></books-review>'), a = el.firstChild, root = document.documentElement, color = () => getComputedStyle(inside(a, '#more')).color;
  same(color(), 'rgb(0, 0, 0)');
  root.style.colorScheme = 'dark', await pause(0), same([color(), guests._dark], ['rgb(255, 255, 255)', true]);
  root.style.colorScheme = 'light dark', await pause(0), same(color(), 'rgb(0, 0, 0)');
  await input('media', { colorScheme: 'dark' }), await until(() => color() === 'rgb(255, 255, 255)');
  root.style.colorScheme = '', await pause(0), same(color(), 'rgb(0, 0, 0)');
  await input('media', { colorScheme: null }), el.remove(), await pause(0), taken();
});

test('another library with the same name', async () => {
  const before = customElements.get('books-review');
  startParts({ _about: 'books 2.0.0' });
  same(await told(() => reviews()), ["<books-review> is there already, from books 1.0.0, so the one from books 2.0.0 isn't used"]);
  same(customElements.get('books-review') === before, true);
});

test('nothing is heard, and nobody listens, without a part that has to do with it', async () => {
  define('books-radio', up => { const o = child(up); o._n = template('<p>Radio</p>')(); return o }, () => [], [], [], [m.restTapes, m.restSounds, m.restMicrophone, m.restCamera]);
  const el = stage('<books-radio></books-radio><books-radio></books-radio><books-review title="a"></books-review>'), [a, b] = el.children, { mediaSession } = navigator;
  await input('click', 5, 5);
  m.loadTape(1, 1, wave(20000), 0, true), m.beginSound(1, wave(20000), 1, 1, 0, 0), m.openMicrophone(1, 60000), m.openCamera(1, true);
  m.showTape(1, 'a', '', '', undefined, 20000, 0, 1, true, false);
  const { _e: e, _news: news } = m.tapes.get(1), take = m.hearings.get(1);
  await until(() => e.currentTime > 0 && m.sounding._playing.get(1)?._source && take._recorder?.state === 'recording' && m.seeing._stream);
  const streams = [take._stream, m.seeing._stream], areOn = () => streams.map(stream => stream.getTracks().some(track => track.readyState === 'live'));
  // Another one that has to do with it is still there.
  a.remove(), await pause(20);
  same([e.paused, m.sounding._playing.size, mediaSession.playbackState, areOn()], [false, 1, 'playing', [true, true]]);
  // Only moved.
  el.prepend(b), await pause(20), same([e.paused, areOn()], [false, [true, true]]);
  document.head.append(e), b.remove(), await until(() => news.some(one => one.$what === 10));
  same([e.paused, e.isConnected, m.sounding._playing.size, mediaSession.playbackState, m.hearings.size, areOn()], [true, false, 0, 'none', 0, [false, false]]);
  same(m.seeing._news.at(-1).$what, 6);
  // The services go on, and could begin again.
  m.closeCamera(1), m.runTape(1, true), m.beginSound(2, wave(100), 1, 1, 0, 0), m.openMicrophone(2, 60000), m.openCamera(2, true);
  m.showTape(1, 'a', '', '', undefined, 20000, 0, 1, true, false);
  await pause(100);
  same([e.paused, m.sounding._playing.size, mediaSession.playbackState, m.hearings.get(2)._stream, m.seeing._stream], [true, 0, 'none', undefined, undefined]);
  m.closeMicrophone(2, false), m.closeCamera(2);
  el.append(b), m.runTape(1, true), await until(() => !e.paused);
  // The answer comes when it has gone.
  m.openCamera(3, true), b.remove(), await pause(300), same([m.seeing._stream, m.seeing._news.map(one => one.$what)], [undefined, [6]]), m.closeCamera(3);
  m.closeTape(1), el.remove(), await pause(0), taken();
});

test('a text that a service reads ends with the last part that has to do with it', async () => {
  const said = [], cancelled = [], ends = [], voices = Object.assign(new EventTarget, { getVoices: () => [{ lang: 'en-US', default: true }], speak: one => said.push(one.text), cancel: () => cancelled.push(said.length) });
  Object.defineProperty(globalThis, 'speechSynthesis', { configurable: true, value: voices });
  Object.defineProperty(navigator, 'userActivation', { configurable: true, value: { hasBeenActive: true } });
  const { SpeechSynthesisUtterance: real } = globalThis;
  globalThis.SpeechSynthesisUtterance = class { constructor(text) { this.text = text } };
  define('books-speech', up => { const o = child(up); o._n = template('<p>Speech</p>')(); return o }, () => [], [], [], [m.restSpeech]);
  const el = stage('<books-speech></books-speech><books-speech></books-speech>'), [a, b] = el.children;
  // As a service does it, which has no part.
  const read = text => m.turn(() => start(m.top, function* () { ends.push(yield* m.readAloud(text, 'en')) }()));
  try {
    read('Long'), await pause(5), a.remove(), await pause(5), same([said, cancelled, ends], [['Long'], [], []]);
    b.remove(), await pause(5), same([cancelled, ends, m.readings.size], [[1], [0], 0]);
    // What the page itself reads goes on.
    read('Later'), await pause(5), same([said, cancelled, ends, m.readings.size], [['Long'], [1], [0, 0], 0]);
    el.append(b), read('Again'), await pause(5), same([said, ends], [['Long', 'Again'], [0, 0]]);
  } finally {
    el.remove(), await pause(5), delete globalThis.speechSynthesis, delete navigator.userActivation, globalThis.SpeechSynthesisUtterance = real;
  }
});

/** `property open: bool`, a button, and while it is `open` a layer with a button, which asks to be closed with `event shut`. */
const layered = (tag, isModal) => define(tag, (up, [open], send) => {
  const o = child(up), n = o._n = template('<div><button id=own>Own</button><!></div>')();
  const r = m.spot(o, n.lastChild, undefined, [b => {
    const el = b._n = template(`<${isModal ? 'dialog' : 'div popover=manual'} class=L id=layer><button id=in>In</button></${isModal ? 'dialog' : 'div'}>`)();
    m[isModal ? 'openModal' : 'openLayer'](b, el, { _anchor: isModal ? 0 : 7, _gap: 4, _dismiss: () => send('shut', null) });
  }]);
  o._p = now => changed(o, open !== (open = now) ? 1 : 0);
  (o._u = d => m.choose(r, open ? 0 : 1, d))(-1);
  return o;
}, () => [false], [{ _name: 'open', _attribute: 'open', _kind: 1, _take: m.takeBool, _type: 'a `bool`' }], []);

test('layers: the page and its focus', async () => {
  guests._page.push(['resize', m.placeLayers], ['pointerdown', m.onPointed, true], ['click', m.onClickOutside, true]);
  layered('books-modal', true), layered('books-beside', false);
  const el = stage('<input id=page><books-modal></books-modal><books-beside></books-beside><div popover=manual id=above style="inset: 0; margin: 0; width: 800px; height: 600px; border: 0; padding: 0"><input id=field></div>'), [page, modal, beside, above] = el.children;
  for (const at of [modal, beside]) at.addEventListener('shut', () => { log.push('shut ' + at.localName), at.open = false });
  const open = async at => { at.open = true, await pause(0) }, hears = () => guests._hears.length, focus = () => m.focusOfPage().id;
  page.focus(), taken(), await open(modal), same([focus(), document.adoptedStyleSheets.length], ['in', 1]);
  // Nothing behind it gets the focus, unless the page insists.
  page.focus(), same(focus(), 'in');
  const insist = e => { if (e.target !== page) page.focus() };
  document.addEventListener('focusin', insist), page.focus(), same(focus(), 'page'), document.removeEventListener('focusin', insist);
  // What the page shows above it has the focus and the keys.
  above.showPopover(), above.firstChild.focus(), same(focus(), 'field'), await input('press', 'Escape'), same(taken(), []);
  above.hidePopover(), page.focus(), same(focus(), 'in');
  // Without a focus, Tab stays in the layer.
  m.focusOfPage().blur(), same(focus(), ''), await input('press', 'Tab'), same(focus(), 'in');
  const before = hears();
  await input('press', 'Escape'), await pause(0), same([taken(), focus(), document.adoptedStyleSheets.length], [['shut books-modal'], 'page', 0]);
  await open(modal), modal.open = false, await pause(0), same(hears(), before);
  // Another one is opened from it and stays longer, and the way back is the same.
  const next = el.appendChild(make('books-modal'));
  await open(modal), await open(next), modal.open = false, await pause(0), same(focus(), 'in'), next.open = false, await pause(0), same(focus(), 'page'), next.remove();
  // Hidden with its element, and taken out, while it is open.
  await open(modal), modal.style.display = 'none', await until(() => !document.adoptedStyleSheets.length), modal.style.display = '', await until(() => document.adoptedStyleSheets.length);
  modal.remove(), await pause(0), same([focus(), document.adoptedStyleSheets.length, m.layers.length], ['page', 0, 0]);
  // One that isn't modal leaves the page alone. The keys in it aren't those of the page, and a layer that goes doesn't take the focus from it.
  const heard = [], hear = e => heard.push(e.key);
  document.addEventListener('keydown', hear);
  await open(beside), same(focus(), 'page'), inside(beside, '#in').focus(), await input('press', 'ArrowDown'), same(heard.splice(0), []);
  page.focus(), await input('press', 'ArrowDown'), same(heard.splice(0), ['ArrowDown']), await input('click', ...middle(page)), await pause(0), same([taken(), focus()], [['shut books-beside'], 'page']);
  // What closes because the focus goes to the page doesn't take it back.
  const own = inside(beside, '#own');
  own._blur = () => { beside.open = false }, own.focus(), await open(beside), page.focus(), same([focus(), m.layers.length], ['page', 0]);
  document.removeEventListener('keydown', hear), el.remove(), await pause(0), taken(), guests._page.length = 0;
});

test('`focus.back` goes to the page, and to another element', async () => {
  const el = stage('<input><books-review title=a></books-review><books-review title=b></books-review>'), [page, a, b] = el.children, other = inside(a, '#other');
  const back = () => { inside(b, '#name').focus(), m.turn(() => m.focusBack({ _n: inside(b, '#all') })); return m.focusOfPage() };
  page.focus(), same(back(), page);
  other.focus(), same(back(), other), el.remove(), await pause(0), taken();
});

test('the caret is found whatever the page says of its texts', async () => {
  const el = stage('<books-review title=a></books-review><style></style>'), field = inside(el.firstChild, '#name'), at = () => { field._caret = undefined; return m.caretBox(inside(el.firstChild, '#all')).left };
  field._value = field.value = 'abc', field.focus(), field.setSelectionRange(3, 3);
  const plain = at();
  el.lastChild.textContent = 'span { display: block !important; letter-spacing: 9px !important }', same([at(), plain > field.getBoundingClientRect().left + 9], [plain, true]);
  el.remove(), await pause(0), taken();
});

test('what is said is in an element that is seen', async () => {
  define('books-says', up => { const o = child(up); o._n = template('<p>There</p>')(), m.sayNew(o._n, false); return o }, () => [], [], []);
  const el = stage('<books-says style="display: none"></books-says><books-says></books-says><books-review title="a"></books-review>'), [hidden, seen, focused] = el.children;
  const said = async () => { await pause(120); return [hidden, seen, focused].map(at => [...at.shadowRoot.querySelectorAll('[aria-live]')].map(el => `${el.ariaLive} ${[...el.children].map(line => line.textContent)}`).join()) };
  same(await said(), ['', '', '']);
  m.sayText('Saved', false), same(await said(), ['', 'polite Saved', '']);
  // Beside the view that it is about, with the words that it has then.
  const late = make('p');
  m.turn(() => { inside(focused, 'm-body').append(late), m.sayNew(late, true) }), late.textContent = 'Late', same(await said(), ['', 'polite Saved', 'assertive Late']);
  focused.focus(), m.sayText('Again', false), same(await said(), ['', 'polite Saved', 'assertive Late,polite Again']);
  el.remove(), m.sayText('Gone', false), await pause(120), same(document.querySelector('[aria-live]'), null), taken();
});

test('the size of a text, whatever the page says', async () => {
  const el = stage('<books-review title="a"></books-review><style></style>'), size = () => (m.ruler._new = new Map, m.textSize('a few words', { $family: 'system', $size: 14, $line: 20, $weight: 400, $tracking: 0, $italic: false, $tabular: false, $ligatures: true }, 60, 0));
  const plain = size();
  same([plain.$lines, plain.$width > 20], [2, true]);
  el.lastChild.textContent = '* { letter-spacing: 9px; word-spacing: 9px; text-transform: uppercase; text-indent: 9px; white-space: nowrap } html > * { zoom: 2 } m-ruler, books-review { display: none !important }';
  same(size(), plain), el.remove(), await pause(0), same(document.querySelector('m-ruler'), null), taken();
  // Again for the next one.
  stage('<books-review title="a"></books-review>'), same([size(), !!document.querySelector('m-ruler')], [plain, true]), stage().remove(), await pause(0), taken();
});

test('nothing stays behind', async () => {
  const el = stage(), run = async times => {
    for (let i = 0; i < times; i++) {
      const a = el.appendChild(make('books-review', a => { a.title = 'a', a.stars = i }));
      a.stars = i + 1;
      await null, a.remove(), await null;
      if (i % 100 === 0) await frames(1);
    }
    log = [], await frames(3), await pause(20);
    return input('memory');
  };
  await run(200);
  const [nodes, listeners, heap] = await run(20), [nodes2, listeners2, heap2] = await run(1000);
  same([nodes2 - nodes < 50, listeners2 - listeners < 50, heap2 - heap < 200, guests._all.size, m.top._in.length], [true, true, true, 0, m.top._services], `nodes ${nodes} ${nodes2}, listeners ${listeners} ${listeners2}, heap ${heap} ${heap2} kB`);
});

// The last one: nothing runs after it.
test('a stop ends all of them, and each says so', async () => {
  let ended;
  startParts({ _end: problem => { ended = problem } });
  define('books-stop', up => {
    const o = child(up);
    o._n = template('<p>Stop</p>')();
    return o;
  }, () => [], [], []);
  const el = stage('<books-stop></books-stop><books-review title="a"></books-review><books-modal open></books-modal>'), [a, b, modal] = el.children;
  for (const el of [a, b]) el.addEventListener('error', e => log.push(`${el.localName} ${e.detail.code}: ${e.detail.message}`));
  taken(), globalThis.expectedErrors = 1, setTimeout(() => m.turn(m.stop, 'list.index', '7 is outside of a list with 5 items')), await pause(20);
  same([taken(), ended.$code], [['books-stop list.index: 7 is outside of a list with 5 items', 'books-review list.index: 7 is outside of a list with 5 items'], 'list.index']);
  // Nobody could close a layer, and nothing of the page would be reached.
  same([inside(modal, ':popover-open'), document.adoptedStyleSheets.length, document.elementFromPoint(790, 590)?.localName !== 'books-modal'], [null, 0, true]);
  // What was shown stays, and what comes later stays empty.
  b.stars = 8, await pause(0), same(inside(b, '#more').textContent, '1 and 0');
  const late = make('books-review', el => { el.title = 'late', el.addEventListener('error', e => log.push('late ' + e.detail.code)) });
  el.append(late), same([taken(), late.shadowRoot], [['late list.index'], null]);
  a.remove(), modal.remove(), late.remove(), await pause(0);
});
