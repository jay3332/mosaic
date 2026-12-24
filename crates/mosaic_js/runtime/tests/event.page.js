// Events, the focus and the keyboard, with real input.
import * as m from 'mosaic';
import { same, test } from './check.js';
import { frames, listen, page, pause } from './page.js';

const { mark, turn, now } = m;
let log = [];
const taken = () => { const l = log; log = []; return l };
const say = word => () => { log.push(word) };
const size = 'style="width:100px;height:50px"';
const middle = el => { const r = el.getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2] };
const click = async (el, options) => { await input('move', 1, 599), await input('click', ...middle(el), options), await frames(1) };

test('click goes to the innermost view that listens', async () => {
  listen();
  let a, b, c;
  page(`<div id=a ${size}><div id=b style="padding:10px"><i id=c>text</i></div></div>`, (o, find) => { a = find('#a'), b = find('#b'), c = find('#c'), a._click = say('a'), b._click = say('b') });
  await click(c), same(taken(), ['b']);
  b._click = undefined, await click(c), same(taken(), ['a']);
});
test('a click while a turn is running', async () => {
  listen();
  let a, o, shown = true;
  page(`<div><button id=a></button><button id=b></button><div></div></div>`, (p, find) => {
    const b = find('#b'), r = m.spot(o, null, find('div').lastChild, [n => { n._n = document.createElement('button'), n._n._click = say('gone') }]);
    o = p, a = find('#a'), a._click = () => { log.push('one'), b.click(), mark(o, 1) }, b._click = () => { log.push('two'), shown = false, mark(o, 1) }, o._u = d => { log.push('views'), m.choose(r, shown ? 0 : 1, d) }, m.choose(r, 0, 0);
  });
  a.click(), same(taken(), ['one', 'views', 'two', 'views']);
});
test('disabled, on the view or around it', async () => {
  listen();
  let b;
  const stage = page(`<div ${size}><div id=g aria-disabled=true><button id=b>Go</button><p id=p>text</p></div></div>`, (o, find) => { b = find('#b'), b._click = say('b'), find('#p')._click = say('p'), find('#g')._click = say('g'), find('div')._click = say('out'), b._down = say('down'), b._menu = say('menu') });
  await click(b), await click(stage.querySelector('#p')), await click(b, { button: 'right' }), same(taken(), []);
  stage.querySelector('#g').ariaDisabled = null, await click(b), same(taken(), ['down', 'b']);
});
test('buttons and links in something that is disabled', async () => {
  listen();
  let b;
  const stage = page(`<div><button id=x>X</button><fieldset id=g disabled><button id=b>Go</button><a id=l href="#there">there</a><input id=i></fieldset></div>`, (o, find) => { b = find('#b'), b._click = say('b'), find('#l')._click = say('l'), find('#g')._click = say('g'), find('#l')._focus = say('focus') });
  const link = stage.querySelector('#l');
  await click(b), await click(link), same([taken(), location.hash], [[], '']);
  await input('press', 'Tab'), await input('press', 'Tab'), same([taken(), document.activeElement.matches('fieldset *')], [[], false]);
  stage.querySelector('#g').disabled = false, await click(link), same([taken(), location.hash], [['focus', 'l'], '#there']);
  history.replaceState(null, '', location.pathname);
});
test('double_click, context_menu', async () => {
  listen();
  let a;
  page(`<div id=a ${size}></div>`, (o, find) => { a = find('#a'), a._double = say('double'), a._menu = (e, el) => log.push(m.pointer(e, el).$button), a._click = e => log.push(m.pointer(e, a).$clicks) });
  await click(a, { clickCount: 2 }), same(taken(), [1, 2, 'double']);
  await click(a, { button: 'right' }), same(taken(), [m.pointer({ button: 2 , pointerType: 'mouse' }, a).$button]);
});
test('long_press, and what follows it is no click', async () => {
  listen();
  let a;
  page(`<div id=a ${size}></div>`, (o, find) => { a = find('#a'), a._hold = say('long'), a._click = say('click') });
  await input('move', ...middle(a)), await input('down'), await pause(700), await input('up'), await frames(), same(taken(), ['long']);
  await input('down'), await pause(50), await input('up'), await frames(), same(taken(), ['click']);
  await input('down'), await input('move', middle(a)[0] + 20, middle(a)[1]), await pause(700), await input('up'), await frames(), same(taken(), ['click']);
});
test('pointer events: all listening views from the inside out, and the pressed ones until release', async () => {
  listen();
  let a, b;
  page(`<div style="padding:20px;width:300px"><div id=a ${size}><div id=b style="width:20px;height:20px"></div></div></div>`, (o, find) => {
    a = find('#a'), b = find('#b');
    for (const n of [a, b]) n._down = (e, el) => log.push([el.id, 'down', m.placeOf(e, el).$x]), n._move = () => { if (!log.at(-1)?.endsWith?.('move')) log.push(n.id + ' move') }, n._up = () => log.push(n.id + ' up');
  });
  await input('move', ...middle(b)), await frames(), taken(), await input('down'), await input('move', 300, 300), await input('up'), await frames();
  same(taken(), [['b', 'down', 10], ['a', 'down', 10], 'b move', 'b up', 'a up'].flatMap(x => x === 'b move' ? ['b move'] : [x]));
  await input('move', 400, 400), await frames(), same(taken(), []);
});
test('hover: each view that is entered or left', async () => {
  listen();
  let a, b;
  await input('move', 700, 500);
  page(`<div id=a ${size}><div id=b style="width:20px;height:20px"></div></div>`, (o, find) => { a = find('#a'), b = find('#b'); for (const n of [a, b]) n._hover = v => log.push(n.id + v) });
  await input('move', ...middle(b)), await frames(), same(taken(), ['atrue', 'btrue']);
  await input('move', ...middle(a)), await frames(), same(taken(), ['bfalse']), await input('move', 500, 500), await frames(), same(taken(), ['afalse']);
});
test('drag: starts with the press, stays with the view, and is no click', async () => {
  listen();
  let a;
  page(`<div style="padding:10px"><div id=a style="width:100px;height:50px;touch-action:none"></div></div>`, (o, find) => { a = find('#a'), a._drag = d => log.push([d.$phase, d.$offset.$x, d.$offset.$y, d.$delta.$x, d.$position.$x]), a._click = say('click') });
  await input('move', 30, 30), await input('down'), await input('move', 40, 32), await input('move', 230, 330), await input('up'), await frames();
  same(taken(), [[0, 0, 0, 0, 20], [1, 10, 2, 10, 30], [1, 200, 300, 190, 220], [2, 200, 300, 0, 220]]);
  await input('move', 30, 30), await input('down'), await input('up'), await frames(), same(taken(), [[0, 0, 0, 0, 20], [2, 0, 0, 0, 20], 'click']);
});
test('claims: what is around and inside gets pointer_cancel, isn\'t pressed, and there is no click', async () => {
  listen();
  let a, b, d;
  page(`<div id=a style="padding:10px"><div id=d style="width:200px;height:100px;touch-action:none"><div id=b ${size}></div></div></div>`, (o, find) => {
    a = find('#a'), b = find('#b'), d = find('#d'), d._drag = x => log.push('drag ' + x.$phase);
    for (const n of [a, b, d]) n._cancel = say(n.id + ' cancel'), n._up = say(n.id + ' up'), n._click = say('click');
    b._move = say('b move');
  });
  const pressed = () => ['a', 'b', 'd'].filter(id => document.querySelector(`#${id}:active:not([data-held] *, :has([data-held]))`));
  await input('move', 30, 30), await frames(), taken(), await input('down'), same([taken(), pressed()], [['drag 0'], ['a', 'b', 'd']]);
  await input('move', 32, 30), await frames(), same([taken(), pressed()], [['b move', 'drag 1'], ['a', 'b', 'd']]);
  await input('move', 34, 30), await frames(), same([taken(), pressed()], [['b move', 'b cancel', 'a cancel', 'drag 1'], ['d']]);
  await input('move', 40, 30), await input('up'), await frames(), same([taken(), pressed(), !!document.querySelector('[data-held]')], [['drag 1', 'd up', 'drag 2'], [], false]);
  await input('down'), await input('up'), await frames(), same(taken(), ['drag 0', 'b up', 'd up', 'a up', 'drag 2', 'click']);
});
test('claims: a gesture takes the press from a drag', async () => {
  listen();
  let a, b, start;
  page(`<div id=a style="padding:10px;touch-action:none"><div id=b ${size}></div></div>`, (o, find) => {
    a = find('#a'), b = find('#b'), a._drag = x => log.push('drag ' + x.$phase), a._cancel = say('a cancel'), m.mayClaim(b);
    b._down = e => { start = e.clientX }, b._move = e => { if (e.buttons && e.clientX - start > 1) m.claim(b), log.push('swipe') }, b._up = say('b up'), b._click = say('click');
  });
  await input('move', 30, 30), await frames(), taken(), await input('down'), await input('move', 32, 30), await frames(), await input('move', 60, 30), await input('up'), await frames();
  same(taken(), ['drag 0', 'swipe', 'a cancel', 'drag 3', 'swipe', 'b up']);
});
test('claims: with a finger, a list scrolls unless a gesture is faster', async () => {
  listen();
  let a, b, start, way = 'x';
  const stage = page(`<div id=a style="height:200px;width:200px;overflow:auto"><div id=b style="height:900px"></div></div>`, (o, find) => {
    a = find('#a'), b = find('#b'), m.mayClaim(b);
    b._down = e => { start = e }, b._cancel = say('cancel'), b._up = say('up');
    b._move = e => { if (Math.abs(way === 'y' ? e.clientX - start.clientX : e.clientY - start.clientY) > 5) m.claim(b), log.push('claim') };
  });
  const swipe = async (x, y) => { await input('touch', 'Start', 100, 150); for (let i = 1; i < 9; i++) await input('touch', 'Move', 100 + x * i, 150 + y * i), await frames(1); await input('touch', 'End'), await frames(3) };
  await swipe(0, -10), same([a.scrollTop, [...new Set(taken())]], [0, ['claim', 'up']]);
  way = 'y', await swipe(0, -10), same([a.scrollTop > 20, taken()], [true, ['cancel']]);
});
test('drag: with a finger, a tap may move a little', async () => {
  listen();
  let a;
  page(`<div id=a ${size}></div>`, (o, find) => { a = find('#a'), a.style.touchAction = 'none', a._drag = x => log.push('drag ' + x.$phase), a._click = say('click') });
  await input('touch', 'Start', 30, 30), await input('touch', 'Move', 36, 30), await input('touch', 'End'), await frames(3);
  same([taken()].map(l => [l[0], l.at(-1), l.includes('drag 3')]), [['drag 0', 'click', false]]);
});
test('drag: speed, size and cancelling', async () => {
  listen();
  let a;
  page(`<div id=a ${size}></div>`, (o, find) => { a = find('#a'), a._drag = d => log.push(d) });
  const e = (type, x, timeStamp) => Object.defineProperty(new PointerEvent(type, { bubbles: true, pointerId: 1, pointerType: 'mouse', clientX: x, clientY: 5 }), 'timeStamp', { value: timeStamp });
  a.setPointerCapture = () => {};
  a.dispatchEvent(e('pointerdown', 10, 1000)), a.dispatchEvent(e('pointermove', 20, 1050)), a.dispatchEvent(e('pointermove', 40, 1100)), a.dispatchEvent(e('pointercancel', 0, 1100));
  const l = taken();
  same(l.map(d => [d.$phase, d.$velocity.$x, d.$offset.$x]), [[0, 0, 0], [1, 200, 10], [1, 300, 30], [3, 0, 30]]), same(l[0].$size, { $width: 100, $height: 50 });
});
test('wheel: the innermost that listens, unless something inside can scroll', async () => {
  listen();
  let a;
  page(`<div id=a style="width:200px;height:200px"><div id=s style="height:50px;overflow:auto"><div style="height:80px"></div></div></div>`, (o, find) => { a = find('#a'), m.onWheel(a, e => log.push(e.$delta.$y)) });
  await input('move', 100, 150), await input('wheel', 0, 40), await pause(100), same(taken(), [40]);
  await input('move', 20, 20), await input('wheel', 0, 30), await pause(300), same(taken(), []), same(a.firstChild.scrollTop, 30);
  await input('wheel', 0, 30), await pause(300), same(taken(), [30]);
});

const keys = (e, el) => { const k = m.keyData(e); log.push(`${el.id} ${k.$named || k.$text}`); return el.id === 'b' && k.$text === 'x' };
test('key: from the inside out until one uses it', async () => {
  listen();
  let b;
  page(`<div id=a ${size}><button id=b>B</button></div>`, (o, find) => { b = find('#b'), b._key = keys, find('#a')._key = keys, b._click = say('click') });
  b.focus(), await input('press', 'x'), await input('press', 'y'), await input('press', 'Escape'), await input('press', 'Enter');
  same(taken(), ['b x', 'b y', 'a y', 'b 4', 'a 4', 'b 1', 'a 1', 'click']);
  b.blur(), await input('press', 'q'), same(taken(), ['a q']);
});
test('Space and Enter press what is no button', async () => {
  listen();
  let a;
  page(`<div id=a role=button tabindex=0 ${size}></div>`, (o, find) => { a = find('#a'), a._click = (e, el) => log.push(m.pointer(e, el).$position) });
  a.focus(), await input('press', 'Space'), await input('press', 'Enter'), same(taken(), [{ $x: 50, $y: 25 }, { $x: 50, $y: 25 }]);
});
test('focus and blur, for things inside too', async () => {
  listen();
  let a, b, c;
  page(`<div id=a><button id=b>B</button><button id=c>C</button><button id=d>D</button></div>`, (o, find) => { a = find('#a'), b = find('#b'), c = find('#c'); for (const n of [a, b, c]) n._focus = say('+' + n.id), n._blur = say('-' + n.id) });
  b.focus(), same(taken(), ['+b', '+a']), c.focus(), same(taken(), ['-b', '+c']), await input('press', 'Tab'), same(taken(), ['-c']), document.activeElement.blur(), same(taken(), ['-a']);
});
test('a focused view that is removed gets blur', async () => {
  listen();
  let b, shown = true, o;
  page(`<div id=a></div>`, (p, find) => {
    o = p;
    const a = find('#a'), r = m.spot(o, null, a, [n => { b = n._n = document.createElement('button'), b._blur = say('blur b') }]);
    a._blur = say('blur a'), a._focus = say('focus a'), m.choose(r, 0, 0), o._u = d => m.choose(r, shown ? 0 : 1, d);
  });
  b.focus(), taken(), turn(() => { shown = false, mark(o, 1) });
  same(taken(), ['blur a']);
});
test('focus.to, focus.clear, autofocus', async () => {
  listen();
  let o, a;
  page(`<div id=a><input id=b><div id=c><button id=in>x</button></div><input id=e></div>`, (p, find) => { o = p, a = find('#a'), m.mount(o, () => {}, a), m.autofocus(find('#e')) });
  same(document.activeElement.id, 'e'), turn(() => m.focusTo(o, 'b')), same(document.activeElement.id, 'b'), turn(() => m.focusTo(o, 'c')), same(document.activeElement.id, 'in');
  turn(() => m.focusTo(o, 'nowhere')), same(document.activeElement.id, 'in'), turn(() => m.clearFocus()), same(document.activeElement, document.body);
});
test('a press gives the focus to what the program says', async () => {
  listen();
  let o, a;
  page(`<div id=a><button id=b>B</button><input id=c></div>`, (p, find) => { o = p, a = find('#b'), a._down = () => m.focusTo(o, 'c') });
  await input('move', ...middle(a)), await input('down'), await input('up'), await frames(), same(document.activeElement.id, 'c');
});
test('a view that gets disabled loses the focus', async () => {
  listen();
  let a, o;
  page(`<button id=a>B</button>`, (p, find) => { o = p, a = find('#a'), a._blur = say('blur'), o._u = () => { a.disabled = true } });
  a.focus(), turn(() => mark(o, 1)), same([taken(), document.activeElement], [['blur'], document.body]);
});
test('focus groups: arrows move, Tab goes on', async () => {
  listen();
  let g;
  page(`<div><button id=x>X</button><div id=g><button id=a>A</button><button id=b disabled>B</button><button id=c>C</button><button id=d>D</button></div><button id=y>Y</button></div>`, (o, find) => { g = find('#g'), g._group = 0 });
  const at = () => document.activeElement.id, press = async key => { await input('press', key); return at() };
  document.getElementById('x').focus(), same(await press('Tab'), 'a'), same(await press('ArrowDown'), 'c'), same(await press('ArrowDown'), 'd'), same(await press('ArrowDown'), 'a'), same(await press('ArrowUp'), 'd');
  same(await press('Home'), 'a'), same(await press('End'), 'd'), same(await press('ArrowLeft'), 'd'), same(await press('Tab'), 'y'), same(await press('Shift+Tab'), 'd'), same(await press('Shift+Tab'), 'x');
  g._group = 1, document.getElementById('a').focus(), same(await press('ArrowRight'), 'c'), same(await press('ArrowDown'), 'c');
  document.dir = 'rtl', same(await press('ArrowRight'), 'a'), document.dir = '';
});
test('increment and decrement by arrows', async () => {
  listen();
  let a;
  page(`<div id=a role=slider tabindex=0 ${size}></div>`, (o, find) => { a = find('#a'), a._more = say('+'), a._less = say('-') });
  a.focus(), await input('press', 'ArrowUp'), await input('press', 'ArrowRight'), await input('press', 'ArrowDown'), await input('press', 'ArrowLeft'), same(taken(), ['+', '+', '-', '-']);
});
test('drop', async () => {
  listen();
  let a;
  page(`<div id=a ${size}><i id=b>x</i></div>`, (o, find) => { a = find('#a'), m.onDrop(a, items => log.push(items.map(i => [i._tag, i._0, i._1]))) });
  const data = new DataTransfer();
  data.items.add(new File(['hi'], 'a.txt')), data.setData('text/plain', 'some');
  const go = (type, el) => el.dispatchEvent(new DragEvent(type, { bubbles: true, cancelable: true, dataTransfer: data }));
  go('dragenter', a), go('dragenter', a.firstChild), go('dragleave', a), same([a.hasAttribute('data-over'), go('dragover', a.firstChild)], [true, false]);
  go('drop', a.firstChild), await pause(50), same([taken(), a.hasAttribute('data-over')], [[[[0, 'some', undefined], [1, 'a.txt', [104, 105]]]], false]);
});
test('surroundings', async () => {
  let o;
  page(`<div></div>`, p => { o = p, m.follow(o, m.surroundings(), 1 | 4 | 8 | 16, 1), o._u = d => log.push([m.around._dark, m.around._less, m.around._mirrored]) });
  same([m.around._width, m.around._height, m.around._dark], [800, 600, false]);
  await input('media', { colorScheme: 'dark' }), await pause(50), same(taken(), [[true, false, false]]), turn(() => m.setDark(false)), await pause(10), same(taken(), [[false, false, false]]), turn(() => m.setDark()), await pause(10), taken();
  await input('media', { colorScheme: 'light', reducedMotion: 'reduce' }), await pause(50), same(taken().at(-1), [false, true, false]), document.dir = 'rtl', await pause(10), same(taken(), [[false, true, true]]);
  document.dir = '', await input('media', { reducedMotion: 'no-preference' }), await pause(50), taken();
});
test('live texts are announced', async () => {
  page(`<p>Saved</p>`, o => m.announce(o._n, false));
  await pause(100), same([document.querySelector('#say').textContent, document.querySelector('#say').ariaLive], ['Saved', 'polite']);
});
