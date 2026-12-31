// Events, the focus and the keyboard, with real input.
import * as m from 'mosaic';
import { same, test } from './check.js';
import { frames, listen, page, pause, program } from './page.js';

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
test('presses that follow each other are counted, though browsers count only clicks', async () => {
  listen();
  let a;
  page(`<div id=a ${size}></div>`, (o, find) => { a = find('#a'), a._down = e => log.push(['down', m.pointer(e, a).$clicks]), a._up = e => log.push(['up', m.pointer(e, a).$clicks]) });
  const [x, y] = middle(a), press = async (x, y, options) => { await input('move', x, y), await input('down', options), await input('up', options), await frames(1) };
  await press(x, y), await press(x + 2, y), same(taken(), [['down', 1], ['up', 1], ['down', 2], ['up', 2]]);
  await press(x + 30, y), same(taken(), [['down', 1], ['up', 1]]);
  await press(x + 30, y, { button: 'right' }), same(taken(), [['down', 1], ['up', 1]]);
  await pause(600), await press(x + 30, y, { button: 'right' }), same(taken(), [['down', 1], ['up', 1]]);
});
test('Tab stops at those with a tab_index above 0 first', () => {
  const stage = page('<div><button id=a></button><i id=b tabindex=2>b</i><i id=c tabindex=1>c</i><button id=d tabindex=-1></button><button id=e></button><i id=f tabindex=1>f</i></div>');
  same(m.stopsIn([stage]).map(el => el.id), ['c', 'f', 'b', 'a', 'e']);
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
test('hover: views that move under a mouse that stays', async () => {
  listen();
  let a, b, top;
  page(`<div><div id=top style="width:100px;height:60px"></div><div id=a ${size}></div><div id=b ${size}></div></div>`, (o, find) => {
    a = find('#a'), b = find('#b'), top = find('#top');
    for (const n of [top, a, b]) n._hover = inside => { log.push(n.id + ' ' + inside) }, n._move = say('move');
  });
  const until = async words => { for (let i = 0; i < 100 && log.length < words.length; i++) await pause(20); same(taken(), words) };
  await input('move', ...middle(a)), await frames(2), same(taken(), ['a true', 'move']);
  // Browsers look again after a frame, and nothing says that the mouse has moved.
  top.style.height = '10px', await until(['a false', 'b true']);
  b.remove(), await until([]), top.style.height = '60px', await until(['a true']);
  // What is gone hears nothing.
  a.style.transform = 'translateX(300px)', await until(['a false']);
});
test('hover: a view that moves away from the mouse comes to rest', async () => {
  listen();
  let top, next;
  await input('move', 700, 500);
  page(`<div><div id=top style="width:100px;height:32px"></div><div id=next ${size}></div></div>`, (o, find) => {
    top = find('#top'), next = find('#next');
    top._hover = inside => { log.push('top ' + inside), top.style.height = inside ? '10px' : '32px' };
  });
  await input('move', 20, 24), await pause(400);
  const { length } = taken();
  same(length > 1 && length < 8, true), await pause(300), same(taken(), []);
  // As soon as the mouse moves, it is looked for again.
  await input('move', 20, 4), await pause(300), same([top.style.height, taken().at(-1)], ['10px', 'top true']);
  await input('move', 700, 500), await pause(100), taken();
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
/** Sends an event of a pointer that isn't there, for several fingers. */
const send = (el, type, id, x = 30, y = 30, more) => el.dispatchEvent(new PointerEvent(type, { bubbles: true, cancelable: true, pointerId: id, pointerType: 'touch', clientX: x, clientY: y, ...more }));
/** A gesture that tells all it gets, and may do something with it. */
const gesture = (el, name, act = {}) => {
  const g = { _el: el };
  g._down = e => { log.push(name + ' down'), act.down?.(g, e) }, g._move = e => { log.push(name + ' move'), act.move?.(g, e) };
  g._up = e => { log.push(name + ' up'), act.up?.(g, e) }, g._cancel = e => { log.push(name + ' cancel'), act.cancel?.(g, e) };
  (el._gestures ||= []).push(g);
  return g;
};
const all = (el, name = el.id) => { el._down = say(name + ' down'), el._move = say(name + ' move'), el._up = say(name + ' up'), el._cancel = say(name + ' cancel') };
test('gestures: those of a view come before its own handlers, in one turn, and one that claims takes the press from all others', () => {
  listen();
  let a, b, turns = 0, when;
  page(`<div id=a><div id=b></div></div>`, (o, find) => {
    a = find('#a'), b = find('#b'), all(a), all(b);
    gesture(b, 'one'), gesture(b, 'two', { move: g => when === 'move' && m.claim(g), up: g => when === 'up' && m.claim(g) }), gesture(b, 'three');
    o._u = () => { turns++ };
    const down = b._down;
    b._down = e => { down(e), mark(o, 1) }, b._gestures[0]._move = () => { log.push('one move'), mark(o, 1) };
  });
  send(b, 'pointerdown', 1), same([taken(), turns], [['one down', 'two down', 'three down', 'b down', 'a down'], 1]);
  send(b, 'pointermove', 1), same(taken(), ['one move', 'two move', 'three move', 'b move', 'a move']);
  when = 'move', send(b, 'pointermove', 1), same(taken(), ['one move', 'two move', 'one cancel', 'three cancel', 'b cancel', 'a cancel']);
  send(a, 'pointermove', 1), send(a, 'pointerup', 1), same(taken(), ['two move', 'two up']);
  send(b, 'pointerdown', 1), taken(), when = 'up', send(b, 'pointerup', 1), same(taken(), ['one up', 'two up', 'one cancel', 'three cancel', 'b cancel', 'a cancel']);
  send(b, 'pointerdown', 1), taken(), send(b, 'pointercancel', 1), same(taken(), ['one cancel', 'two cancel', 'three cancel', 'b cancel', 'a cancel']);
});
test('gestures: a claim in pointer_down hides the press from who has not got it yet', async () => {
  listen();
  let a, b, c;
  page(`<div id=a><div id=b><div id=c></div></div></div>`, (o, find) => {
    a = find('#a'), b = find('#b'), c = find('#c'), all(a), all(b), all(c);
    gesture(b, 'one'), gesture(b, 'two', { down: g => m.claim(g) }), gesture(b, 'three');
    a._drag = say('drag'), b._drag = say('drag'), b._hold = say('hold');
  });
  send(c, 'pointerdown', 1), same(taken(), ['c down', 'one down', 'two down', 'c cancel', 'one cancel']);
  await pause(600), send(c, 'pointermove', 1, 60, 30), send(c, 'pointerup', 1), same(taken(), ['two move', 'two up']);
});
test('gestures: with two fingers, one press may be over and the other still claimed', () => {
  listen();
  let a, g, claims = true;
  page(`<div id=a></div>`, (o, find) => { a = find('#a'), g = gesture(a, 'g', { move: g => claims && m.claim(g) }), all(a) });
  send(a, 'pointerdown', 1), send(a, 'pointerdown', 2), taken(), send(a, 'pointermove', 1), same(taken(), ['g move', 'a cancel', 'a cancel']);
  // A third one comes later, and has to be claimed again.
  claims = false, send(a, 'pointerdown', 3), same(taken(), ['g down', 'a down']), send(a, 'pointercancel', 3), same([taken(), m.holding(g)], [['g cancel', 'a cancel'], true]);
  send(a, 'pointerup', 1), same([taken(), m.holding(g)], [['g up'], true]), send(a, 'pointercancel', 2), same([taken(), m.holding(g)], [['g cancel'], false]);
});
test('drag: two fingers move two views, but not one', () => {
  listen();
  let a, b;
  page(`<div><div id=a></div><div id=b></div></div>`, (o, find) => { a = find('#a'), b = find('#b'); for (const n of [a, b]) n._drag = d => log.push(n.id + d.$phase + d.$offset.$x) });
  send(a, 'pointerdown', 1, 0), send(a, 'pointerdown', 2, 100), send(b, 'pointerdown', 3, 200), same(taken(), ['a00', 'b00']);
  send(a, 'pointermove', 2, 150), send(b, 'pointermove', 3, 220), send(a, 'pointermove', 1, 15), same(taken(), ['b120', 'a115']);
  send(a, 'pointerup', 1, 16), send(b, 'pointercancel', 3), send(a, 'pointerup', 2), same(taken(), ['a216', 'b320']);
  send(a, 'pointerdown', 4), same(taken(), ['a00']), send(a, 'pointerup', 4);
});
test('drag: the view is removed while it is dragged', async () => {
  listen();
  let a, o, r, shown = true;
  page(`<div style="height:300px"><!----></div>`, (p, find) => {
    o = p, r = m.spot(o, find('div').firstChild, undefined, [b => {
      a = b._n = document.createElement('div'), a.style.cssText = 'width:100px;height:100px;background:red', a._drag = d => { log.push(d.$phase), d.$offset.$x > 50 && (shown = false, mark(o, 1)) };
    }]);
    find('div')._up = say('up'), find('div')._move = say('move'), find('div')._cancel = say('cancel'), find('div')._click = say('click');
    (o._u = d => m.choose(r, shown ? 0 : 1, d))(-1);
  });
  const { press } = m;
  await input('move', 20, 20), await frames(), taken(), await input('down'), await input('move', 40, 20), await frames(), same(taken(), [0, 'move', 'cancel', 1]);
  await input('move', 90, 20), await input('move', 95, 20), await frames(), same([taken(), a.isConnected], [[1], false]);
  // The view had claimed the press, so nobody else gets the rest of it.
  await input('up'), await frames(), same([taken(), press._of.size], [[], 0]);
  shown = true, turn(() => mark(o, 1)), await input('move', 21, 21), await frames(), taken(), await input('down'), await input('up'), await frames(), same(taken(), [0, 'up', 2, 'click']);
});
test('positions: from the top start corner of the view, as if nothing were turned or scaled', async () => {
  listen();
  let a, o;
  const at = (x, y) => { const p = m.placeOf({ clientX: x, clientY: y }, a); return [Math.round(p.$x), Math.round(p.$y)] };
  const stage = page(`<div style="position:absolute;left:100px;top:100px;width:200px;height:200px"><div id=a style="position:absolute;left:50px;top:80px;width:100px;height:40px"></div></div>`, (p, find) => { o = p, a = find('#a') });
  const outer = stage.firstChild;
  same([at(150, 180), at(250, 220), at(160, 200)], [[0, 0], [100, 40], [10, 20]]);
  a.style.rotate = '90deg', same([at(200, 200), at(220, 150), at(180, 250)], [[50, 20], [0, 0], [100, 40]]);
  a.style.rotate = '', a.style.transform = 'translate(20px,10px) scale(2)', same([at(120, 170), at(320, 250)], [[0, 0], [100, 40]]);
  a.style.transform = '', outer.style.scale = '.5', same([at(175, 190), at(225, 210)], [[0, 0], [100, 40]]);
  outer.style.rotate = '180deg', same([at(225, 210), at(175, 190)], [[0, 0], [100, 40]]);
  const p = m.pointer(new PointerEvent('pointerdown', { clientX: 200, clientY: 200 }), a);
  same([p.$position, p.$view_size, p.$window_position], [{ $x: 50, $y: 20 }, { $width: 100, $height: 40 }, { $x: 200, $y: 200 }]);
  document.dir = 'rtl', outer.style.rotate = outer.style.scale = '', same([at(250, 180), at(240, 190)], [[0, 0], [10, 10]]), document.dir = '';
  // What happens in a layer doesn't move with what the layer is attached to.
  a._layer = {}, outer.style.scale = '2', same(at(150, 180)[0] !== undefined, true), a._layer = undefined;
});
test('a finger that stays down: long_press, or else context_menu', async () => {
  listen();
  let a, b;
  page(`<div id=a><div id=b></div></div>`, (o, find) => { a = find('#a'), b = find('#b'), a._menu = say('menu'), b._click = say('click') });
  const menu = () => send(b, 'contextmenu', 1);
  send(b, 'pointerdown', 1), await pause(560), same(taken(), ['menu']), same(menu(), false), send(b, 'pointerup', 1), b.dispatchEvent(new MouseEvent('click', { bubbles: true, detail: 1 })), same(taken(), []);
  b._hold = say('hold'), send(b, 'pointerdown', 1), await pause(560), same([menu(), taken()], [false, ['hold']]), send(b, 'pointerup', 1);
  // With a second finger both go on.
  send(b, 'pointerdown', 1), send(a, 'pointerdown', 2), await pause(560), same(taken(), ['hold', 'menu']), send(b, 'pointerup', 1), send(a, 'pointerup', 2);
});
test('a press that was claimed is no part of a double_click, and shows no menu', () => {
  listen();
  let a, g;
  page(`<div id=a></div>`, (o, find) => { a = find('#a'), g = gesture(a, 'g', { move: g => m.claim(g) }), a._double = say('double'), a._menu = say('menu') });
  const mouse = { pointerType: 'mouse' };
  send(a, 'pointerdown', 1, 0, 0, mouse), send(a, 'pointermove', 1, 0, 0, mouse), send(a, 'pointerup', 1, 0, 0, mouse), taken();
  a.dispatchEvent(new MouseEvent('dblclick', { bubbles: true, detail: 2 })), same(taken(), []), send(a, 'contextmenu', 1, 0, 0, { ...mouse, button: 2 }), same(taken(), []);
  send(a, 'pointerdown', 1, 0, 0, mouse), send(a, 'pointerup', 1, 0, 0, mouse), taken(), a.dispatchEvent(new MouseEvent('dblclick', { bubbles: true, detail: 2 })), send(a, 'contextmenu', 1, 0, 0, { ...mouse, button: 2 }), same(taken(), ['double', 'menu']);
});
test('hover: a view that stays hovered hears nothing, however often what is inside changes', () => {
  listen();
  let a, b, c;
  page(`<div id=a><div id=b><div id=c></div></div></div>`, (o, find) => { [a, b, c] = ['#a', '#b', '#c'].map(find); for (const n of [a, b, c]) n._hover = v => log.push(n.id + (v ? '+' : '-')) });
  const over = el => send(el, 'pointerover', 1, 0, 0, { pointerType: 'mouse' });
  over(c), same(taken(), ['a+', 'b+', 'c+']), over(b), same(taken(), ['c-']), over(c), same(taken(), ['c+']), over(a), same(taken(), ['c-', 'b-']), over(document.body), same(taken(), ['a-']);
});
test('links: a button in one is clicked alone, and a handler can change where it leads', async () => {
  listen();
  let a, b, went = [];
  page(`<div><a id=a href="#there"><button id=b>b</button> text</a></div>`, (o, find) => { a = find('#a'), b = find('#b'), b._click = say('b') });
  const hash = async () => { await frames(); const h = location.hash; history.replaceState(null, '', location.pathname); return h };
  b.click(), same([taken(), await hash()], [['b'], '']), a.click(), same([taken(), await hash()], [[], '#there']);
  a._click = () => { a.href = '#elsewhere' }, a.click(), same(await hash(), '#elsewhere');
  a._click = () => { a.setAttribute('href', '/in') }, a._go = place => went.push(place), a.click(), same([went, await hash()], [['/in'], '']);
});
test('an <a> without an address is no link: it is a button, or what is around it gets the click', async () => {
  listen();
  let a, b;
  page(`<div><div id=a><a id=b tabindex=0>text</a></div></div>`, (o, find) => { a = find('#a'), b = find('#b'), a._click = say('a') });
  b.click(), same(taken(), ['a']), b._click = say('b'), b.click(), same(taken(), ['b']);
  b.focus(), await input('keydown', 'Space'), await input('keyup', 'Space'), await input('keydown', 'Enter'), await input('keyup', 'Enter'), same(taken(), ['b', 'b']);
});
test('a link with controls in it is no <a>, and is followed all the same', async () => {
  listen();
  let a, b, went = [];
  page(`<div><div id=a role=link tabindex=0 href="/in"><button id=b>b</button> text</div></div>`, (o, find) => { a = find('#a'), b = find('#b'), b._click = say('b'), a._go = place => went.push(place) });
  b.click(), same([taken(), went], [['b'], []]), a.click(), same(went, ['/in']);
  a.focus(), await input('keydown', 'Enter'), await input('keyup', 'Enter'), same(went, ['/in', '/in']);
  const opened = [], usual = globalThis.open;
  globalThis.open = (...all) => opened.push(all);
  a.click(), a.setAttribute('href', 'https://a.b/'), a.click(), a.dispatchEvent(new MouseEvent('click', { bubbles: true, ctrlKey: true }));
  globalThis.open = usual;
  same([opened, went.length], [[['https://a.b/', '_self', ''], ['https://a.b/', '_blank', 'noopener']], 3]);
});
test('a button whose content changes while it is pressed is clicked', async () => {
  listen();
  for (const [down, up] of [[1, 0], [0, 1], [1, 1], [0, 0]]) {
    let a;
    page('<div><button id=a style="width:80px;height:40px"><b style="display:block;height:40px">x</b></button></div>', (o, find) => {
      const swap = () => { a.innerHTML = '<i style="display:block;height:40px">y</i>' };
      a = find('#a'), a._click = say('a'), a._down = down && swap, a._up = up && swap;
    });
    const { x, y } = a.getBoundingClientRect();
    await input('click', x + 20, y + 20), same(taken(), ['a']);
  }
});
test('Enter and Space click, and only once if they repeat', async () => {
  listen();
  let a, b, l;
  page(`<div><button id=a>a</button><div id=b tabindex=0>b</div><a id=l href="#x" tabindex=0>l</a></div>`, (o, find) => { a = find('#a'), b = find('#b'), l = find('#l'); for (const n of [a, b, l]) n._click = say(n.id) });
  // Space doesn't click a link.
  for (const [el, key] of [[a, 'Enter'], [a, 'Space'], [b, 'Enter'], [b, 'Space'], [l, 'Enter'], [l, 'Space']]) {
    el.focus(), await input('keydown', key), await input('keydown', key), await input('keydown', key), await input('keyup', key), await frames();
    same(taken(), el === l && key === 'Space' ? [] : [el.id], el.id + key);
  }
  history.replaceState(null, '', location.pathname);
});
test('drag: with a finger, a tap may move a little', async () => {
  listen();
  let a;
  page(`<div id=a ${size}></div>`, (o, find) => { a = find('#a'), a.style.touchAction = 'none', a._drag = x => log.push('drag ' + x.$phase), a._click = say('click') });
  await input('touch', 'Start', 30, 30), await input('touch', 'Move', 36, 30), await input('touch', 'End'), await frames(3);
  same([taken()].map(l => [l[0], l.at(-1), l.includes('drag 3')]), [['drag 0', 'click', false]]);
});
test('drag: how far the pointer has to go until the press is claimed', () => {
  listen();
  let a;
  page(`<div id=a ${size}></div>`, (o, find) => { a = find('#a'), a._drag = () => {}, a.setPointerCapture = () => {} });
  for (const [pointerType, far] of [['mouse', 3], ['touch', 10], ['pen', 10]]) {
    const go = (type, x, y) => a.dispatchEvent(new PointerEvent(type, { bubbles: true, pointerId: 1, pointerType, clientX: 20 + x, clientY: 20 + y })), claimed = () => a.hasAttribute('data-held');
    go('pointerdown', 0, 0), go('pointermove', far, 0), go('pointermove', 0, -far), same(claimed(), false, pointerType), go('pointermove', far, 1), same(claimed(), true, pointerType), go('pointerup', far, 1), same(claimed(), false);
  }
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
test('wheel: a gesture hears of it before the view, and whoever uses it is the last', async () => {
  listen();
  let on = false, b;
  page(`<div id=a style="width:200px;height:200px"><div id=b style="height:50px"></div></div>`, (o, find) => {
    m.onWheel(find('#a'), () => { log.push('a') });
    m.onPhaseWheel(b = find('#b'), () => { if (on) return log.push('b'), on = false, true });
  });
  await input('move', 20, 20), await input('wheel', 0, 30), await pause(100), same(taken(), ['a']);
  on = true, await input('wheel', 0, 30), await pause(100), same(taken(), ['b']);
  await input('wheel', 0, 30), await pause(100), same(taken(), ['a']);
  m.onWheel(b, w => { log.push(`own ${w.$position.$x} ${w.$position.$y}`); return false }, true);
  await input('wheel', 0, 30), await pause(100), same(taken(), ['own 20 20', 'a']);
  on = true, await input('wheel', 0, 30), await pause(100), same(taken(), ['b']);
});
test('wheel: what nobody uses scrolls the page around it', async () => {
  listen();
  let s;
  page(`<div id=s style="width:200px;height:50px;overflow:auto"><div id=a style="height:200px"></div></div>`, (o, find) => {
    s = find('#s'), m.onWheel(find('#a'), w => { log.push(w.$modifiers.$control); return w.$modifiers.$control }, true);
  });
  await input('move', 20, 20), await input('wheel', 0, 30), await pause(300), same(taken(), [false]), same(s.scrollTop, 30);
});
test('wheel: two fingers on a trackpad in Safari are a wheel with Control', () => {
  let a;
  page(`<div id=a ${size}></div>`, (o, find) => { a = find('#a'), m.onPhaseWheel(a, w => { log.push([w.$modifiers.$control, Math.round(w.$delta.$y * 100) / 100, w.$position.$x]); return true }) });
  const send = (type, scale) => a.dispatchEvent(Object.assign(new Event(type, { bubbles: true, cancelable: true }), { scale, clientX: 30, clientY: 10 }));
  const fingers = () => [send('gesturestart', 1), send('gesturechange', 2), send('gesturechange', 1)];
  try {
    // A Mac has no screen for fingers, and this browser says that it has one.
    Object.defineProperty(navigator, 'maxTouchPoints', { value: 0, configurable: true });
    same(fingers(), [false, false, false]);
    same(taken(), [[true, -69.31, 30], [true, 69.31, 30]]);
    // On an iPhone the fingers come as pointers, so nothing takes these events.
    Object.defineProperty(navigator, 'maxTouchPoints', { value: 5, configurable: true });
    same(fingers(), [true, true, true]), same(taken(), []);
  } finally {
    delete navigator.maxTouchPoints;
  }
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
test('key_up: for the view that used the key, once, or before it goes up', async () => {
  listen();
  let a, b, c;
  page(`<div id=a ${size}><button id=b>B</button><button id=c>C</button></div>`, (o, find) => {
    a = find('#a'), b = find('#b'), c = find('#c');
    a._key = e => e.key === 'y', b._key = e => e.key === 'x';
    for (const n of [a, b, c]) n._release = k => log.push(`${n.id} ${k.$text} ${k.$repeated}`);
    b._blur = say('blur'), c._focus = say('focus');
  });
  b.focus(), await input('keydown', 'x'), await input('keydown', 'x'), await input('keydown', 'z'), same(taken(), []);
  await input('keyup', 'x'), await input('keyup', 'z'), same(taken(), ['b x false']);
  // What is around both keeps its key.
  await input('keydown', 'x'), await input('keydown', 'y'), c.focus(), same(taken(), ['blur', 'focus', 'b x false']);
  await input('keyup', 'x'), await input('keyup', 'y'), same(taken(), ['a y false']);
  b.focus(), await input('keydown', 'x'), dispatchEvent(new Event('blur')), await input('keyup', 'x'), same(taken(), ['b x false']);
  await input('keydown', 'x'), b.blur(), same(taken(), ['blur', 'b x false']), await input('keyup', 'x');
  b.focus(), await input('keydown', 'x'), m.turn(() => b.disabled = true), same(taken(), ['blur', 'b x false']), await input('keyup', 'x');
  b.disabled = false, b.focus(), await input('keydown', 'x'), m.turn(() => b.remove()), await input('keyup', 'x'), same(taken(), []);
});
test('what is typed goes to the field before it goes to the views around it', async () => {
  listen();
  let a, b, i, t;
  page(`<div id=a><div id=b><input id=i><textarea id=t></textarea></div><input id=r readonly><button id=c>c</button></div>`, (o, find) => {
    a = find('#a'), b = find('#b'), i = find('#i'), t = find('#t');
    a._key = e => { log.push('a ' + e.key); return !e.ctrlKey };
    b._key = e => { log.push('b ' + e.key) };
  });
  const press = async (...keys) => { for (const key of keys) await input('press', key) };
  i.focus(), await press('n', 'Space', 'N'), same([taken(), i.value], [[], 'n N']);
  t.focus(), await press('x', '1'), same([taken(), t.value], [[], 'x1']);
  await press('Enter', 'Backspace', 'ArrowLeft', 'Escape'), same([taken(), t.value], [['Enter', 'Backspace', 'ArrowLeft', 'Escape'].flatMap(k => ['b ' + k, 'a ' + k]), 'x1']);
  await press('Control+j'), same(taken().filter(s => s.endsWith('j')), ['b j', 'a j']);
  // One on the field, and one on the component that it is the field of.
  i.focus(), i._key = e => { log.push('i ' + e.key); return e.key === ',' }, await press('o', ','), same([taken(), i.value], [['i o', 'i ,'], 'n No']);
  b._types = true, await press('p'), same([taken(), i.value], [['i p', 'b p'], 'n Nop']);
  // Where nothing can be typed, everything goes outward.
  for (const id of ['#r', '#c']) document.querySelector(id).focus(), await press('n'), same(taken(), ['a n']);
});
test('which keys type', () => {
  const field = document.createElement('input');
  const typed = (key, more) => m.isTyped(new KeyboardEvent('keydown', { key, ...more }), field);
  same([typed('a'), typed(' '), typed('é'), typed('A', { shiftKey: true }), typed('@', { ctrlKey: true, altKey: true, modifierAltGraph: true })], [true, true, true, true, true]);
  same([typed('Enter'), typed('Dead'), typed('Unidentified'), typed('a', { ctrlKey: true }), typed('a', { metaKey: true }), typed('a', { ctrlKey: true, altKey: true })], [false, false, false, false, false, false]);
  same(typed('å', { altKey: true }), m.isApple()), field.readOnly = true, same(typed('a'), false);
});
test('Key.base: the key without Shift and Alt, in Latin letters', () => {
  const keys = [['s', 'KeyS'], ['S', 'KeyS', 1], ['a', 'KeyQ'], ['\u0441', 'KeyC'], ['\u0421', 'KeyC', 1], ['>', 'Period', 1], ['\u00df', 'KeyS', 0, 1], ['\u00f6', 'Semicolon'], [' ', 'Space'], ['Enter', 'Enter'], ['F1', 'F1']];
  same(keys.map(([key, code, shiftKey, altKey]) => { const k = m.keyData(new KeyboardEvent('keydown', { key, code, shiftKey: !!shiftKey, altKey: !!altKey })); return [k.$text, k.$base] }),
    [['s', 's'], ['S', 's'], ['a', 'a'], ['\u0441', 'c'], ['\u0421', 'c'], ['>', '.'], ['\u00df', 's'], ['\u00f6', '\u00f6'], [' ', ' '], ['', ''], ['', '']]);
});
test('a browser that fills in a field sends keys without a name', () => {
  listen();
  const failed = [], hear = e => failed.push(e.message);
  addEventListener('error', hear);
  page('<input id=a>', (o, find) => { find('#a')._key = keys });
  document.querySelector('#a').focus();
  document.querySelector('#a').dispatchEvent(new Event('keydown', { bubbles: true, cancelable: true }));
  removeEventListener('error', hear);
  same(taken(), ['a ']), same(failed, []);
});
test('Space and Enter press what is no button', async () => {
  listen();
  let a;
  page(`<div id=a role=button tabindex=0 ${size}></div>`, (o, find) => { a = find('#a'), a._click = (e, el) => log.push(m.pointer(e, el).$position) });
  a.focus(), await input('press', 'Space'), await input('press', 'Enter'), same(taken(), [{ $x: 50, $y: 25 }, { $x: 50, $y: 25 }]);
});
test('a click says whether it came from the keyboard', async () => {
  listen();
  let a, b;
  const kind = (e, el) => log.push(m.pointer(e, el).$kind);
  page(`<div><div id=a role=button tabindex=0 ${size}></div><button id=b ${size}><i>B</i></button></div>`, (o, find) => { a = find('#a'), b = find('#b'), a._click = b._click = kind, a._menu = kind });
  for (const el of [a, b]) {
    el.focus(), await input('press', 'Enter'), await input('press', 'Space'), same(taken(), [3, 3]);
    // As a screen reader does it, also when the key before it went elsewhere.
    el.click(), await input('press', 'x'), el.click(), same(taken(), [4, 4]);
    await click(el), same(taken(), [0]);
  }
  a.focus(), await input('press', 'Enter'), b.click(), same(taken(), [3, 4]);
  await input('press', 'ContextMenu'), await frames(2), same(taken(), [3]);
  await click(a, { button: 'right' }), same(taken(), [0]);
});
test('Enter and Space press what has the focus when the handlers have run', async () => {
  listen();
  const stage = page(`<div tabindex=-1><button id=a>A</button><button id=b>B</button></div>`, (o, find) => {
    for (const n of [o._n, find('#a'), find('#b')]) n._click = say(n.id || 'root');
    find('#a')._key = () => find('#b').focus();
  }), a = stage.querySelector('#a');
  a.focus(), await input('press', 'Enter'), a.focus(), await input('press', 'Space'), await frames(), same(taken(), ['b', 'b']);
  // Without a focus there is nothing to press.
  document.activeElement.blur(), await input('press', 'Enter'), await input('press', 'Space'), await frames(), same(taken(), []);
});
test('focus and blur, for things inside too', async () => {
  listen();
  let a, b, c;
  page(`<div id=a><button id=b>B</button><button id=c>C</button><button id=d>D</button></div>`, (o, find) => { a = find('#a'), b = find('#b'), c = find('#c'); for (const n of [a, b, c]) n._focus = say('+' + n.id), n._blur = say('-' + n.id) });
  b.focus(), same(taken(), ['+b', '+a']), c.focus(), same(taken(), ['-b', '+c']), await input('press', 'Tab'), same(taken(), ['-c']), document.activeElement.blur(), same(taken(), ['-a']);
});
test('a focused view that is removed gets no blur, nor does what is around it, until the focus goes elsewhere', async () => {
  listen();
  let b, shown = true, o;
  page(`<div id=a></div>`, (p, find) => {
    o = p;
    const a = find('#a'), r = m.spot(o, null, a, [n => { b = n._n = document.createElement('button'), b._blur = say('blur b') }]);
    a._blur = say('blur a'), a._focus = say('focus a'), m.choose(r, 0, 0), o._u = d => m.choose(r, shown ? 0 : 1, d);
  });
  b.focus(), taken(), turn(() => { shown = false, mark(o, 1) });
  same(taken(), []);
});
test('focus.to, focus.clear, autofocus', async () => {
  listen();
  let o, a;
  page(`<div id=a><input id=b><div id=c><button id=in>x</button></div><input id=e></div>`, (p, find) => { o = p, a = find('#a'), find('#b')._by = find('#c')._by = o, m.mount(o, () => {}, a), m.autofocus(find('#e')) });
  same(document.activeElement.id, 'e'), turn(() => m.focusTo(o, 'b')), same(document.activeElement.id, 'b'), turn(() => m.focusTo(o, 'c')), same(document.activeElement.id, 'in');
  turn(() => m.focusTo(o, 'nowhere')), same(document.activeElement.id, 'in'), turn(() => m.clearFocus()), same(document.activeElement, document.body);
});
test('focus.to scrolls as little as needed', () => {
  listen();
  let o, scroll;
  const items = Array.from({ length: 20 }, (_, i) => `<button id=b${i} style="display:block;height:40px">${i}</button>`).join('');
  page(`<div><div id=s style="height:100px;overflow:auto">${items}</div></div>`, (p, find) => { o = p, scroll = find('#s'), Array.from(scroll.children, el => { el._by = o }) });
  const to = i => (turn(() => m.focusTo(o, 'b' + i)), scroll.scrollTop);
  same([to(1), to(10), to(9), to(15), to(4)], [0, 340, 340, 540, 160]);
});
test('focus.to and autofocus leave out what a layer in the view shows', () => {
  listen();
  let o, layer;
  page(`<div><div id=a><div popover=manual id=l class=L><button id=in>x</button></div><button id=next>y</button></div></div>`, (p, find) => { o = p, layer = find('#l'), find('#a')._by = layer._by = o });
  turn(() => m.openLayer(o, layer, { _anchor: 7, _gap: 0 }));
  turn(() => m.focusTo(o, 'a')), same(document.activeElement.id, 'next'), turn(() => m.focusTo(o, 'l')), same(document.activeElement.id, 'in');
});
test('a key without a focus is for the layer in front, or else for the root, not for a service', async () => {
  listen();
  let layer;
  program(up => {
    m.service(up, 'clock', up => m.child(up));
    const o = m.child(up);
    o._n = document.createElement('div'), o._n.id = 'a', o._n._key = say('root'), layer = o._n.appendChild(document.createElement('div')), layer.popover = 'manual', layer._key = say('layer');
    return o;
  });
  await input('press', 'q'), same(taken(), ['root']);
  // One that takes no input, as a tooltip, lets keys through.
  const at = { _anchor: 7, _gap: 0 };
  turn(() => m.openLayer(m.top._in[1], layer, at)), await input('press', 'q'), same(taken(), ['root']);
  at._dismiss = say('dismiss'), await input('press', 'q'), await input('press', 'Escape'), same(taken(), ['layer', 'layer', 'dismiss']);
  const { firstChild } = Object.assign(document.createElement('div'), { innerHTML: '<dialog></dialog>' }), behind = layer;
  layer = behind.parentNode.appendChild(firstChild), layer._key = say('modal'), turn(() => m.openModal(m.top._in[1], layer, { _anchor: 0, _gap: 0 }));
  document.activeElement.blur(), await input('press', 'q'), await input('press', 'Escape'), same(taken(), ['modal', 'modal']);
});
test('focus.to: the first that this component made, not what other components made or what is on its way out', () => {
  listen();
  let o;
  page(`<div><div><button id=x>of another</button></div><div inert><button id=x>going</button></div><button id=x>mine</button><button id=x>second</button><div id=y><button disabled>1</button><button style="visibility:hidden">2</button><button tabindex=-1>3</button></div></div>`, (p, find) => {
    o = p, [...o._n.querySelectorAll('[id]')].forEach((n, i) => { if (i) n._by = o });
  });
  const at = () => document.activeElement.textContent;
  turn(() => m.focusTo(o, 'x')), same(at(), 'mine'), turn(() => m.focusTo(o, 'y')), same(at(), '3'), turn(() => { m.focusTo(o, 'x'), m.focusTo(o, 'nothing') }), same(at(), '3');
});
test('a press gives the focus to what the program says', async () => {
  listen();
  let o, a;
  page(`<div id=a><button id=b>B</button><input id=c></div>`, (p, find) => { o = p, a = find('#b'), find('#c')._by = o, a._down = () => m.focusTo(o, 'c') });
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
test('a group in a cell belongs to the one around the cell', async () => {
  listen();
  const segments = n => `<div role=cell><div class=g><button id=a${n} role=radio>A</button><button id=b${n} role=radio aria-checked=true>B</button><button id=c${n} role=radio>C</button></div></div>`;
  const line = n => `<div role=row>${segments(n)}<div role=cell><button id=d${n}>D</button></div></div>`;
  page(`<div><button id=x>X</button><div class=g>${line(0)}${line(1)}</div><button id=y>Y</button></div>`, (o, find) => find('#x').parentNode.querySelectorAll('.g').forEach(el => { el._group = 1 }));
  const went = [];
  document.getElementById('x').focus();
  for (const key of ['Tab', 'ArrowRight', 'ArrowRight', 'ArrowRight', 'ArrowLeft', 'ArrowLeft', 'ArrowLeft', 'Home', 'End', 'ArrowDown', 'F2', 'ArrowRight', 'Tab', 'Shift+Tab', 'Shift+Tab']) {
    await input('press', key), went.push(document.activeElement.id);
  }
  same(went, ['b0', 'c0', 'd0', 'b1', 'a1', 'd0', 'b0', 'a0', 'c0', 'c0', 'c0', 'd0', 'y', 'd0', 'x']);
});
test('a key in a group in a cell comes before handlers around it', async () => {
  listen();
  page(`<div><div id=g><div role=cell><div id=i><button id=a>A</button><button id=b>B</button></div></div></div></div>`, (o, find) => {
    const g = find('#g');
    g._group = 0, find('#i')._group = 1, g._key = e => { log.push(e.key) };
  });
  document.getElementById('a').focus();
  for (const key of ['ArrowRight', 'ArrowRight', 'ArrowDown']) await input('press', key);
  same([document.activeElement.id, taken()], ['b', ['ArrowRight', 'ArrowDown']]);
});
test('the buttons of a row are stops while Tab goes to that row', async () => {
  listen();
  const row = n => `<div id=r${n} class=g tabindex=0><button id=a${n}>A</button><button id=b${n}>B</button></div>`;
  page(`<div><button id=x>X</button><div id=g>${row(0)}${row(1)}${row(2)}</div><button id=y>Y</button></div>`, (o, find) => {
    find('#g')._group = 0, find('#g').querySelectorAll('.g').forEach(el => { el._group = 1 });
  });
  const went = [];
  document.getElementById('x').focus();
  for (const key of ['Tab', 'Tab', 'ArrowRight', 'Escape', 'ArrowDown', 'Tab', 'Tab', 'Shift+Tab', 'Shift+Tab', 'F2', 'F2', 'F2', 'Escape', 'Enter']) {
    await input('press', key), went.push(document.activeElement.id);
  }
  same(went, ['r0', 'a0', 'b0', 'r0', 'r1', 'a1', 'y', 'a1', 'r1', 'a1', 'b1', 'a1', 'r1', 'a1']);
});
test('a cell that can only have the focus at times hears nothing while keys lead into it and out', async () => {
  listen();
  page(`<div><div id=g><div id=c role=cell tabindex=0><button id=a>A</button><button id=b>B</button></div></div></div>`, (o, find) => {
    const cell = find('#c');
    find('#g')._group = 1;
    cell._focus = () => { log.push('focus') }, cell._blur = () => { log.push('blur') };
    find('#a')._focus = () => { cell.removeAttribute('tabindex') }, find('#a')._blur = () => { cell.tabIndex = 0 };
  });
  const went = [];
  document.getElementById('c').focus();
  for (const key of ['Enter', 'F2', 'Escape', 'F2', 'F2', 'Escape']) await input('press', key), went.push(document.activeElement.id);
  same([went, taken()], [['a', 'b', 'c', 'a', 'b', 'c'], ['focus']]);
  document.activeElement.blur(), taken();
});
test('a switch that is on is not the chosen one', async () => {
  listen();
  const all = role => `<div id=${role}>${[false, true, false].map((on, n) => `<button id=${role}${n} role=${role} aria-checked=${on}>A</button>`).join('')}</div>`;
  page(`<div><button id=x>X</button>${all('switch')}${all('radio')}</div>`, (o, find) => { find('#switch')._group = 0, find('#radio')._group = 0 });
  const press = async key => { await input('press', key); return document.activeElement.id };
  document.getElementById('x').focus();
  same([await press('Tab'), await press('ArrowDown'), await press('ArrowDown'), await press('Tab'), await press('ArrowDown'), await press('Shift+Tab'), await press('Tab')],
    ['switch0', 'switch1', 'switch2', 'radio1', 'radio2', 'switch2', 'radio1']);
});
test('arrows go where they point in a group with lines', async () => {
  listen();
  const cell = id => `<button id=${id} style="position:absolute;width:20px;height:20px;left:${'abc'.indexOf(id[0]) * 20}px;top:${id[1] * 20}px"></button>`;
  page(`<div><div id=g style="position:relative">${['a0', 'b0', 'c0', 'a1', 'b1', 'c1', 'a2', 'b2'].map(cell).join('')}</div></div>`, (o, find) => { find('#g')._group = 2 });
  const press = async key => { await input('press', key); return document.activeElement.id };
  document.getElementById('a0').focus();
  const went = [];
  for (const key of ['Down', 'Down', 'Down', 'Up', 'Right', 'Up', 'Right', 'Down', 'Right', 'Right', 'Right', 'Right', 'Left']) went.push(await press('Arrow' + key));
  same(went, ['a1', 'a2', 'a0', 'a2', 'b2', 'b1', 'c1', 'b2', 'a0', 'b0', 'c0', 'a1', 'c0']);
});
test('a group gets the focus where Tab goes', async () => {
  let g;
  page(`<div><button id=x>X</button><p id=p><span id=g><button id=a>A</button><button id=b aria-selected=true>B</button><button id=c>C</button></span></p></div>`, (o, find) => { g = find('#g'), g._group = 0 });
  const to = el => (m.giveFocus(el), document.activeElement.id), by = id => document.getElementById(id);
  same(to(by('p')), 'b'), same(to(by('c')), 'c'), same(to(by('p')), 'c'), same(to(by('x')), 'x'), same(to(g), 'b'), same(to(by('a')), 'a');
  by('b').removeAttribute('aria-selected'), by('x').focus(), same(to(g), 'a');
});
test('increment and decrement by arrows', async () => {
  listen();
  let a;
  page(`<div id=a role=slider tabindex=0 ${size}></div>`, (o, find) => { a = find('#a'), a._more = say('+'), a._less = say('-') });
  a.focus(), await input('press', 'ArrowUp'), await input('press', 'ArrowRight'), await input('press', 'ArrowDown'), await input('press', 'ArrowLeft'), same(taken(), ['+', '+', '-', '-']);
  document.dir = 'rtl', await input('press', 'ArrowUp'), await input('press', 'ArrowRight'), await input('press', 'ArrowDown'), await input('press', 'ArrowLeft'), same(taken(), ['+', '-', '-', '+']), document.dir = '';
});
test('drop', async () => {
  listen();
  let a;
  page(`<div id=a ${size}><i id=b>x</i></div>`, (o, find) => { a = find('#a'), m.onDrop(a, items => log.push(items.map(i => [i._tag, i._0.$name ?? i._0]))) });
  const data = new DataTransfer();
  data.items.add(new File(['hi'], 'a.txt')), data.setData('text/plain', 'some');
  const go = (type, el) => el.dispatchEvent(new DragEvent(type, { bubbles: true, cancelable: true, dataTransfer: data }));
  go('dragenter', a), go('dragenter', a.firstChild), go('dragleave', a), same([a.hasAttribute('data-targeted'), go('dragover', a.firstChild)], [true, false]);
  go('drop', a.firstChild), await pause(50), same([taken(), a.hasAttribute('data-targeted')], [[[[0, 'some'], [1, 'a.txt']]], false]);
  // Over something disabled in it, it takes nothing.
  const isTargeted = () => a.hasAttribute('data-targeted'), b = a.firstChild;
  b.ariaDisabled = 'true', go('dragenter', a), same(isTargeted(), true), go('dragenter', b), go('dragleave', a), same([isTargeted(), go('dragover', b), go('drop', b)], [false, true, true]);
  go('dragenter', a), go('dragleave', b), same(isTargeted(), true), go('dragleave', a), await pause(50), same([isTargeted(), taken()], [false, []]);
});
test('paste', async () => {
  listen();
  let a, b, field;
  page(`<div id=a><p id=b tabindex=0>x</p><input id=c></div>`, (o, find) => {
    a = find('#a'), b = find('#b'), field = find('#c');
    a._paste = items => log.push(items.map(i => [i._tag, i._0.$name ?? (i._0.length > 9 ? i._0.length : [...i._0].join(''))]));
  });
  const shot = new File([new Uint8Array([1, 2, 3])], 'image.png', { type: 'image/png' }), file = new File(['hi'], 'a.txt');
  const go = async (el, text, ...files) => {
    const data = new DataTransfer();
    files.forEach(file => data.items.add(file)), text && data.setData('text/plain', text);
    const goes = el.dispatchEvent(new ClipboardEvent('paste', { bubbles: true, cancelable: true, clipboardData: data }));
    await pause(50);
    return [goes, ...taken()];
  };
  // Where nothing has the focus, the outermost view hears of it.
  document.activeElement.blur(), same(await go(document.body, 'some'), [false, [[0, 'some']]]);
  b.focus(), same(await go(b, '', shot), [false, [[2, '123']]]), same(await go(b, 'cells', shot), [false, [[0, 'cells']]]);
  same(await go(b, 'a.txt', file, shot), [false, [[1, 'a.txt'], [1, 'image.png']]]), same(await go(b, ''), [true]);
  // A field takes the text, and nobody else hears of it.
  field.focus(), same(await go(field, 'secret'), [true]), same(await go(field, 'secret', shot), [true]), same(await go(field, 'a.txt', file), [false, [[1, 'a.txt']]]);
  same(await go(field, '', shot), [false, [[2, '123']]]), a._paste = undefined, same(await go(field, '', shot), [true]);
});
test('surroundings', async () => {
  let o;
  page(`<div></div>`, p => { o = p, m.follow(o, m.surroundings(), 1 | 4 | 8 | 16, 1), o._u = d => log.push([m.around._dark, m.around._less, m.around._mirrored]) });
  same([m.around._width, m.around._height, m.around._dark], [800, 600, false]);
  await input('media', { colorScheme: 'dark' }), await pause(50), same(taken(), [[true, false, 0]]), turn(() => m.setDark(false)), await pause(10), same(taken(), [[false, false, 0]]), turn(() => m.setDark()), await pause(10), taken();
  await input('media', { colorScheme: 'light', reducedMotion: 'reduce' }), await pause(50), same(taken().at(-1), [false, true, 0]), document.dir = 'rtl', await pause(10), same(taken(), [[false, true, 1]]);
  document.dir = '', await input('media', { reducedMotion: 'no-preference' }), await pause(50), taken();
});
test('whether somebody looks at the window', async () => {
  let o, isHidden = false;
  const see = type => (type === 'visibilitychange' ? document : globalThis).dispatchEvent(new Event(type));
  Object.defineProperty(document, 'hidden', { get: () => isHidden, configurable: true });
  see('focus');
  page('<input>', p => { o = p, m.follow(o, m.sightOf(o), 1 | 2, 1), o._u = () => log.push([m.sight._visible, m.sight._active]) });
  see('focus'), taken();
  see('blur'), same(taken(), [[true, false]]), see('blur'), same(taken(), []), see('focus'), same(taken(), [[true, true]]);
  // The turn is over when the event is, since a phone may stop the page after it.
  isHidden = true, see('visibilitychange'), same(taken(), [[false, false]]), see('blur'), same(taken(), []);
  isHidden = false, see('visibilitychange'), same(taken(), [[true, false]]), see('focus'), same(taken(), [[true, true]]);
  // Elements of the page have such events too.
  o._n.dispatchEvent(new FocusEvent('blur')), same([taken(), m.sightOf(o) === m.lookOut()], [[], true]);
  delete document.hidden;
});
test('a window that fills the screen', async () => {
  const root = document.documentElement, { warn } = console, said = [];
  let o, filled = null, allows = true;
  const change = el => { filled = el, document.dispatchEvent(new Event('fullscreenchange', { bubbles: true })) };
  Object.defineProperty(document, 'fullscreenElement', { get: () => filled, configurable: true });
  root.requestFullscreen = async () => { if (!allows) throw new TypeError('no'); change(root) };
  document.exitFullscreen = async () => change(null);
  console.warn = line => said.push(line.split(':')[0]);
  page('<p></p>', p => { o = p, m.follow(o, m.sightOf(o), 4, 1), o._u = () => log.push(m.sight._full) }), taken();
  const fill = on => new Promise(done => turn(() => m.start(o, function* () { done([yield* m.fillScreen(on), ...taken()]) }())));
  same([await fill(true), await fill(true), await fill(false)], [[true, true], [true], [true, false]]);
  // Escape, without the program.
  await fill(true), change(null), same(taken(), [false]);
  allows = false, same([await fill(true), said], [[false], navigator.userActivation?.isActive ? [] : ['window.refused']]);
  delete document.fullscreenElement, delete root.requestFullscreen, delete document.exitFullscreen, console.warn = warn;
});
test('the number of a slider, and nothing where none was given', () => {
  const el = page('<div role=progressbar></div>').firstChild, at = (...range) => { m.setRange(el, ...range); return ['now', 'min', 'max'].map(n => el.getAttribute('aria-value' + n)) };
  same([at(30, 0, 100), at(0, 0, 100), at(0, 0, 0), at(5, 0, 0), at(0, 7, 7), at(NaN, 0, 1), at(-2.5, -5, Infinity)], [['30', '0', '100'], ['0', '0', '100'], [null, null, null], ['5', '0', '0'], [null, null, null], ['0', '0', '1'], ['-2.5', '-5', '0']]);
});
test('lists in which several can be chosen', async () => {
  const lists = [['true', null, null], ['true', 'false'], ['true', 'true'], [null, null], ['mixed', null]].map(given => {
    const list = page('<ul role=listbox>' + '<li><p role=option></p></li>'.repeat(given.length) + '</ul>').firstChild;
    return given.forEach((is, i) => m.setChosen(list.children[i].firstChild, is)), list;
  });
  const alone = page('<p role=checkbox></p>').firstChild;
  m.setChosen(alone, 'false'), await pause(0);
  same(lists.map(list => list.ariaMultiSelectable), [null, 'true', 'true', null, 'true']);
  same([lists[1].children[1].firstChild.ariaChecked, lists[3].children[0].firstChild.ariaChecked, alone.ariaChecked], ['false', null, 'false']);
  // The program stops asking for several, and what isn't an entry of this list doesn't count.
  m.setChosen(lists[1].children[1].firstChild, null), await pause(0), same(lists[1].ariaMultiSelectable, null);
  lists[1].children[1].innerHTML = '<p role=checkbox aria-checked=true></p><ul role=listbox><li role=option aria-checked=true></ul>';
  m.setChosen(lists[1].children[0].firstChild, 'true'), await pause(0), same(lists[1].ariaMultiSelectable, null);
});
test('live texts are announced', async () => {
  page(`<p>Saved</p>`, o => m.announce(o._n, false));
  await pause(100), same([document.querySelector('#say-polite').textContent, document.querySelector('#say-polite').ariaLive], ['Saved', 'polite']);
});
test('commands: the nearest to the focus, then the order of the page', async () => {
  listen();
  const fits = (word, key) => k => (log.push(word), k.$base === key);
  let field, row;
  const stage = page(`<div id=a><input id=f><div id=r tabindex=0 ${size}><i id=b>b</i></div><i id=c>c</i><i id=d>d</i></div>`, (o, find) => {
    field = find('#f'), row = find('#r');
    m.hearKeys(find('#a'), fits('a', 'q')), m.hearKeys(find('#b'), fits('b', 'k')), m.hearKeys(find('#c'), fits('c', 'k')), m.hearKeys(find('#d'), fits('d', 'x'));
  });
  await input('press', 'Control+k'), same(taken(), ['a', 'c']);
  row.focus(), await input('press', 'Control+k'), same(taken(), ['b']);
  await input('press', 'Control+q'), same(taken(), ['b', 'a']);
  field.focus(), await input('press', 'k'), same([taken(), field.value], [[], 'k']);
  await input('press', 'Control+k'), same(taken(), ['a', 'c']);
  // The field cuts what is chosen.
  await input('press', 'Control+x'), same(taken(), []);
  // What is disabled isn't asked, unless it is so because of its command.
  const c = stage.querySelector('#c');
  c.ariaDisabled = 'true', await input('press', 'Control+k'), same(taken(), ['a', 'd']);
  m.setCommandOff(c, true), await input('press', 'Control+k'), same(taken(), ['a', 'c']);
  stage.querySelector('#a').ariaDisabled = 'true', row.focus(), await input('press', 'Control+k'), same(taken(), []);
});
test('a field stores what was typed before a command runs', async () => {
  listen();
  let field, save;
  page(`<div><p id=p><input id=f></p><p id=q><i id=s>Save</i></p></div>`, (o, find) => {
    field = find('#f'), save = find('#s');
    ['p', 'f', 'q'].forEach(id => { const el = find('#' + id); el._blur = say(id + ' blur'), el._focus = say(id + ' focus') });
    m.hearKeys(save, k => k.$base === 'k' && !!log.push('save')), m.askKeys(save, k => k.$base === 'k' || k.$base === 'j');
  });
  const stored = ['f blur', 'p blur', 'f focus', 'p focus'];
  field.focus(), taken(), await input('press', 'Control+k'), same([taken(), document.activeElement === field], [[...stored, 'save'], true]);
  // Nobody has the first key, and nobody has the second one any more when the field has stored it.
  await input('press', 'Control+y'), same(taken(), []);
  let used;
  const look = e => { used = e.defaultPrevented };
  addEventListener('keydown', look), await input('press', 'Control+j'), removeEventListener('keydown', look), same([taken(), used], [stored, true]);
  // One that goes away.
  field._blur = () => { log.push('gone'), field.remove() }, await input('press', 'Control+k'), same(taken(), ['gone', 'p blur', 'p focus', 'save']);
});
test('a command that can\'t be seen has no keys', async () => {
  listen();
  let save;
  page(`<div><i id=s>Save</i></div>`, (o, find) => { save = find('#s'), m.hearKeys(save, () => !!log.push('save')) });
  save.style.visibility = 'hidden', await input('press', 'Control+k'), same(taken(), []);
  save.style.visibility = '', await input('press', 'Control+k'), same(taken(), ['save']);
});
test('a press on a view with a command leaves the focus in a field', async () => {
  listen();
  let field, save, other;
  page(`<div><input id=f><button id=s>Save</button><button id=o>Other</button></div>`, (o, find) => {
    field = find('#f'), save = find('#s'), other = find('#o'), save._click = say('save'), other._click = say('other'), field._blur = say('blur');
    m.setKeys(save, 'Mod+Alt+S');
  });
  same(['Control+Alt+S', 'Meta+Alt+S'].includes(save.getAttribute('aria-keyshortcuts')), true);
  field.focus(), await click(save), same([taken(), document.activeElement === field], [['blur', 'save'], true]);
  m.setKeys(save, undefined), same(save.hasAttribute('aria-keyshortcuts'), false);
  await click(other), same([taken(), document.activeElement === other], [['blur', 'other'], true]);
});
test('texts that are only said', async () => {
  // What assistive technology would hear: the text of a line that is new in a live element that was there before, and only from inside of a modal view that has the focus.
  const heard = [], known = new Set, watcher = new MutationObserver(changes => {
    for (const { target, addedNodes } of changes) {
      const voice = target.localName === 'p' && target.closest('[aria-live]'), modal = document.activeElement?.closest('[aria-modal]');
      if (voice && known.has(voice) && target.textContent && !voice.closest('[inert]') && (!modal || modal.contains(voice))) heard.push(`${voice.ariaLive}: ${target.textContent}`);
      addedNodes.forEach(n => n.ariaLive && setTimeout(() => known.add(n), 20));
    }
  });
  const next = async () => { await pause(150); return heard.splice(0) };
  const stage = page('<div><p>Mail</p><button id=b>Send</button></div>', () => {}), button = stage.querySelector('#b');
  watcher.observe(document.body, { childList: true, subtree: true });
  same(m.sayText('3 results', false), true), same(await next(), ['polite: 3 results']);
  // The same text again, also twice in one round.
  m.sayText('3 results', false), same(await next(), ['polite: 3 results']);
  m.sayText('Saved', false), m.sayText('Saved', false), same(await next(), ['polite: Saved', 'polite: Saved']);
  m.sayText('Offline', true), same(await next(), ['assertive: Offline']);
  // In the round in which a view goes away.
  m.sayText('Sent', false), button.remove(), same(await next(), ['polite: Sent']);
  // In the round in which a modal view comes, and in the one in which it goes away.
  const modal = document.createElement('dialog');
  modal.setAttribute('aria-modal', true), modal.innerHTML = '<button>Close</button>', modal.style.display = 'block';
  m.sayText('Delete it?', true), stage.append(modal), modal.firstChild.focus(), same(await next(), ['assertive: Delete it?']);
  m.sayText('Deleted', false), modal.remove(), same(await next(), ['polite: Deleted']);
  // It goes away after the place for the text was chosen, at once or with a motion.
  stage.append(modal), modal.firstChild.focus(), m.sayText('Gone', false), await pause(20), modal.remove(), same(await next(), ['polite: Gone']);
  stage.append(modal), modal.firstChild.focus(), m.sayText('Fades', false), await pause(20), modal.inert = true, same(await next(), ['polite: Fades']);
  watcher.disconnect(), modal.remove();
});
