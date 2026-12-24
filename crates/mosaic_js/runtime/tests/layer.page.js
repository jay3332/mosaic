// `Layer`, `hover_only`, text fields, `Scroll`, sizes and lazy lists.
import * as m from 'mosaic';
import { dice, same, test } from './check.js';
import { frames, listen, page, pause, until } from './page.js';
import reference from './reference.json';

const { mark, turn } = m;
let log = [];
const taken = () => { const l = log; log = []; return l };
const say = word => () => { log.push(word) };
const middle = el => { const r = el.getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2] };

test('layers go where mosaic_layout puts them', () => {
  const stage = page('<div><div class=L popover=manual style="background:red"></div></div>'), [parent] = stage.children, el = parent.firstChild;
  el.showPopover();
  for (const [anchor, w, h, x, y, pw, ph, px, py, gap, mirrored, toX, toY, flipped] of reference.layer) {
    document.dir = mirrored ? 'rtl' : '';
    parent.style.cssText = `position:fixed;left:${x}px;top:${y}px;width:${pw}px;height:${ph}px`, el.style.width = w + 'px', el.style.height = h + 'px';
    el._layer = { _anchor: anchor, _gap: gap, _point: { x: px, y: py } };
    m.placeLayer(el);
    const r = el.getBoundingClientRect();
    same([r.x, r.y, el.hasAttribute('data-flipped')], [toX, toY, flipped], `anchor ${anchor}, ${w} by ${h} at ${x},${y},${pw},${ph}, gap ${gap}, ${mirrored}`);
  }
  document.dir = '';
});

/** A page with a button that a layer is attached to. `open()` shows it. */
const withLayer = (inside, at = {}, tag = 'div popover=manual') => {
  let o, r, open = false, el;
  const stage = page('<div style="width:400px"><button id=before>before</button><div id=host style="width:100px;height:30px"><i>host</i><!></div><button id=after>after</button></div>', (p, find) => {
    o = p;
    r = m.spot(o, find('#host').lastChild, undefined, [b => {
      el = b._n = m.template(`<${tag} class=L style="background:#eee">${inside}</${tag.split(' ')[0]}>`)();
      m.openLayer(b, el, { _anchor: 7, _gap: 4, _modal: false, _dismiss: () => { log.push('dismiss'), open = false, mark(o, 1) }, ...at });
    }]);
    find('#host')._click = say('host clicked');
    o._u = d => m.choose(r, open ? 0 : 1, d);
  });
  return { stage, open: v => turn(() => { open = v, mark(o, 1) }), el: () => el };
};
test('a layer is above everything, next to what it is attached to, and follows it', async () => {
  listen();
  const { stage, open, el } = withLayer('<p style="height:40px">inside</p>');
  open(true);
  const host = stage.querySelector('#host').getBoundingClientRect(), r = el().getBoundingClientRect();
  same([r.x, r.y, el().matches(':popover-open')], [host.x, host.bottom + 4, true]);
  stage.style.paddingTop = '50px', turn(() => {}), same(el().getBoundingClientRect().y, r.y + 50);
  open(false), same([stage.querySelector('.L'), m.layers.length], [null, 0]);
});
test('dismiss: Escape, a press outside, and not one inside or on what it is attached to', async () => {
  listen();
  const { stage, open, el } = withLayer('<p style="height:40px">inside</p>');
  open(true), await input('press', 'Escape'), same([taken(), m.layers.length], [['dismiss'], 0]);
  open(true), await input('click', ...middle(el())), await frames(), same(taken(), []);
  await input('click', ...middle(stage.querySelector('#host'))), await frames(), same(taken(), ['host clicked']);
  await input('click', 700, 500), await frames(), same([taken(), m.layers.length], [['dismiss'], 0]);
  await input('press', 'Escape'), same(taken(), []);
});
test('events inside a layer do not reach what it is attached to', async () => {
  listen();
  const { open, el } = withLayer('<p id=p style="height:40px">inside</p>');
  open(true), await input('click', ...middle(el())), await frames(), same(taken(), []), open(false);
});
test('a modal layer: focus inside and back, nothing else can be used, Escape and the scrim', async () => {
  listen();
  const { stage, open, el } = withLayer('<button id=in>ok</button><input id=text>', { _anchor: 0, _modal: true }, 'dialog');
  const before = stage.querySelector('#before'), after = stage.querySelector('#after');
  before._click = say('before'), after.focus();
  open(true), same([document.activeElement.id, el().matches(':modal')], ['in', true]);
  const r = el().getBoundingClientRect();
  same([Math.round(r.x + r.width / 2), Math.round(r.y + r.height / 2)], [400, 300]);
  await input('press', 'Tab'), same(document.activeElement.id, 'text');
  await input('click', ...middle(el())), await frames(), same(taken(), []);
  await input('click', ...middle(before)), await frames(), same([taken(), m.layers.length, document.activeElement.id], [['dismiss'], 0, 'after']);
  open(true), await input('press', 'Escape'), await frames(), same([taken(), m.layers.length], [['dismiss'], 0]);
});
test('a modal layer without `dismiss` stays', async () => {
  listen();
  const { stage, open, el } = withLayer('<p>wait</p>', { _anchor: 0, _modal: true, _dismiss: undefined }, 'dialog');
  open(true), await input('press', 'Escape'), await input('press', 'Escape'), await input('click', 700, 550), await frames(), same([el().open, m.layers.length], [true, 1]), open(false);
});
test('two layers: the one in front goes first', async () => {
  listen();
  let a = true, b = true, o;
  const stage = page('<div style="width:50px;height:20px"><!><!></div>', p => {
    o = p;
    const layer = (at, name, close) => m.spot(o, at, undefined, [n => { n._n = m.template('<div popover=manual class=L>text</div>')(), m.openLayer(n, n._n, { _anchor: 7, _gap: 0, _modal: false, _dismiss: () => { log.push(name), close(), mark(o, 1) } }) }]);
    const r = layer(o._n.firstChild, 'a', () => a = false), s = layer(o._n.lastChild, 'b', () => b = false);
    m.choose(r, 0, 0), m.choose(s, 0, 0), o._u = d => { m.choose(r, a ? 0 : 1, d), m.choose(s, b ? 0 : 1, d) };
  });
  same(m.layers.length, 2), await input('press', 'Escape'), same(taken(), ['b']), await input('press', 'Escape'), same([taken(), stage.querySelectorAll('.L').length], [['a'], 0]);
});
test('hover_only', async () => {
  listen();
  ['pointerover', 'pointerout', 'focusin', 'focusout', 'pointerdown'].forEach(t => m.on(t, m.onHint));
  await input('move', 700, 500);
  let made = 0, when;
  const stage = page('<div><button id=a style="width:80px;height:30px">A</button></div>', (o, find) => {
    const a = find('#a'), at = a.appendChild(document.createComment(''));
    m.hint(o, a, n => { made++, when = performance.now(), n._n = m.template('<div popover=manual class=L>tip</div>')(), m.openLayer(n, n._n, { _anchor: 7, _gap: 4, _modal: false }) });
  }), a = stage.querySelector('#a');
  let over;
  a.addEventListener('pointerover', () => over = performance.now());
  await input('move', ...middle(a)), await until(() => made), same([made, m.layers.length, when - over > 395], [1, 1, true]);
  await input('move', 700, 500), await until(() => !m.layers.length);
  await input('press', 'Tab'), await until(() => m.layers.length), same(document.activeElement.id, 'a'), a.blur(), await until(() => !m.layers.length);
});

/** A text field whose program changes what is typed with `take`. */
const field = (take = v => v, html = '<input id=f>', more) => {
  let text = '', o, el;
  page(`<div>${html}</div>`, p => {
    o = p, el = o._n.firstChild, el._change = v => { log.push(v), text = take(v, text), mark(o, 1) };
    m.setField(el, text), o._u = () => m.setField(el, text), more?.(el);
  });
  return { el, set: v => turn(() => { text = v, mark(o, 1) }), text: () => text };
};
test('typing', async () => {
  listen();
  const { el, set, text } = field();
  el.focus(), await input('type', 'abc'), same([taken(), text(), el.value], [['a', 'ab', 'abc'], 'abc', 'abc']);
  await input('press', 'ArrowLeft'), await input('type', 'x'), same([el.value, el.selectionStart], ['abxc', 3]), set('abxcd'), same([el.value, el.selectionStart], ['abxcd', 4]);
  taken();
});
test('a program that changes or refuses what is typed keeps the caret behind it', async () => {
  listen();
  const { el } = field(v => v.replace(/\d/g, '').toUpperCase());
  el.focus(), await input('type', 'ab1c'), same(el.value, 'ABC'), await input('press', 'Home'), await input('type', 'x2y'), same([el.value, el.selectionStart], ['XYABC', 2]), taken();
});
test('a program that takes nothing', async () => {
  listen();
  const { el } = field((v, old) => old);
  el.focus(), await input('type', 'q'), same([el.value, taken()], ['', ['q']]);
});
test('max_length counts characters', async () => {
  listen();
  const { el } = field(undefined, '<input id=f>', el => el._limit = 3);
  el.focus(), await input('type', 'a😀bcd'), same([el.value, taken()], ['a😀b', ['a', 'a😀', 'a😀b']]);
  await input('press', 'Home'), await input('type', 'z'), same([el.value, el.selectionStart, taken()], ['a😀b', 0, []]);
});
test('max_length: only what is added is cut, whole clusters at a time', async () => {
  listen();
  const { el, set } = field(undefined, '<input id=f>', el => el._limit = 4);
  const paste = text => { document.execCommand('insertText', false, text) };
  set('abcdef'), el.focus(), el.setSelectionRange(6, 6), await input('press', 'Backspace'), same([el.value, taken()], ['abcde', ['abcde']]);
  el.setSelectionRange(1, 4), paste('xyz'), same([el.value, el.selectionStart, taken()], ['axye', 3, ['axye']]);
  el.setSelectionRange(0, 3), paste('😀👩‍🚀q'), same([el.value, taken()], ['😀e', ['😀e']]);
  el.setSelectionRange(0, 2), paste('😁😁😁😁'), same([el.value, el.selectionStart, taken()], ['😁😁😁e', 6, ['😁😁😁e']]);
});
test('input methods are not disturbed', async () => {
  listen();
  const { el, set } = field(v => v.toUpperCase());
  el.focus(), await input('compose', 'Input.imeSetComposition', { text: 'ni', selectionStart: 2, selectionEnd: 2 });
  same([el.value, taken()], ['ni', ['ni']]), await input('compose', 'Input.imeSetComposition', { text: 'nih', selectionStart: 3, selectionEnd: 3 }), same(el.value, 'nih');
  await input('compose', 'Input.insertText', { text: 'nihao' }), same([el.value, taken().at(-1)], ['NIHAO', 'nihao']);
});
test('submit, and lines', async () => {
  listen();
  const { el } = field(undefined, '<textarea id=f></textarea>', el => el._submit = say('submit'));
  const low = el.offsetHeight;
  el.focus(), await input('type', 'ab'), await input('press', 'Enter'), await input('type', 'c'), taken(), await input('press', m.isApple() ? 'Meta+Enter' : 'Control+Enter');
  same([el.value, taken()], ['ab\nc', ['submit']]), same(el.offsetHeight > low, true);
  const line = field(undefined, '<input id=f>', el => el._submit = say('submit')).el;
  line.focus(), await input('press', 'Control+Enter'), same(taken(), []), await input('press', 'Enter'), same(taken(), ['submit']);
});

test('Scroll: events and stick_to_end', async () => {
  const stage = page('<div style="height:100px;width:100px;overflow:auto"><div><p style="height:300px"></p></div></div>', o => { m.onScroll(o._n, p => log.push(p)), m.stickToEnd(o._n) }), [el] = stage.children;
  await frames(3), same(el.scrollTop, 200), same(taken().at(-1), { $offset: { $x: 0, $y: 200 }, $viewport: { $width: 100, $height: 100 }, $content: { $width: 100, $height: 300 } });
  el.firstChild.firstChild.style.height = '500px', await frames(4), same(el.scrollTop, 400);
  el.scrollTop = 100, await frames(3), el.firstChild.firstChild.style.height = '700px', await frames(4), same(el.scrollTop, 100), taken();
});
test('self.width is known before mount, and changes', async () => {
  let w, o;
  const stage = page('<div style="width:50%;padding:0 5px;box-sizing:border-box;height:20px"></div>', p => {
    o = p, m.watchSize(o, o._n, (a, b) => { w = a, mark(o, 1) }, 1), m.mount(o, () => { log.push('mount ' + w) }), o._u = () => log.push('width ' + w);
  });
  same(taken(), ['width 400', 'mount 400']), stage.style.width = '600px', await frames(3), same(taken(), ['width 300']);
});
test('sizes: cells before `resize`, outer before inner, all in one turn, and padding counts', async () => {
  const stage = page('<div style="width:50%"><p style="width:50%"></p></div>', (o, find) => {
    let w;
    const p = find('p'), of = (name, a) => log.push(`${name} ${a}, ${w}, ${m.now._starts++}`);
    m.watchSize(o, p, a => of('p', a), 2), m.watchSize(o, o._n, a => of('div', a), 2), m.watchSize(o, o._n, a => { w = a }, 1);
  });
  same(taken().map(s => s.slice(0, -3)), ['p 200, 400', 'div 400, 400']), stage.style.width = '600px', await frames(3), same(taken().map(s => s.slice(0, -3)), ['div 300, 300', 'p 150, 300']);
  stage.firstChild.firstChild.style.cssText = 'width: auto; padding: 0 5px', await frames(3), same(taken().map(s => s.slice(0, -3)), ['p 300, 300']);
});

const lazy = (count, height) => {
  let items = Array.from({ length: count }, (_, i) => ({ $id: i, $h: height(i) })), o, made = 0, removed = 0;
  const stage = page('<div style="height:200px;width:200px;overflow:auto;padding:0"><div style="display:flex;flex-direction:column;gap:4px;padding:10px 0"></div></div>', p => {
    o = p;
    const r = m.spot(o, undefined, o._n.firstChild, (b, v) => { made++, b._n = document.createElement('p'), b._n.textContent = v.$id, b._n.style.height = v.$h + 'px', b._n.style.flex = 'none', m.gone(b, () => removed++) }, 0, v => v.$id);
    m.eachLazy(r, items, 0), o._u = d => m.eachLazy(r, items, d);
  }), [el] = stage.children;
  return { el, set: v => turn(() => { items = v(items), mark(o, 1) }), count: () => [made, removed], shown: () => { const v = el.getBoundingClientRect(); return Array.from(el.querySelectorAll('p')).filter(p => { const r = p.getBoundingClientRect(); return r.bottom > v.top && r.top < v.bottom }).map(p => +p.textContent) } };
};
test('lazy lists make only what is near', async () => {
  const { el, set, count, shown } = lazy(10000, () => 20);
  await frames(3), same([shown(), count()[0] < 40], [[0, 1, 2, 3, 4, 5, 6, 7], true]), same(el.scrollHeight, 10000 * 24 - 4 + 20);
  el.scrollTop = 24 * 5000 + 10, await frames(4), same([shown()[0], el.querySelectorAll('p').length < 50], [5000, true]);
  set(items => items.filter(v => v.$id !== 5003)), await frames(3), same(shown().slice(0, 5), [5000, 5001, 5002, 5004, 5005]);
  el.scrollTop = el.scrollHeight, await frames(4), same(shown().at(-1), 9999), set(() => []), await frames(2), same([el.querySelectorAll('p').length, count()[0] - count()[1]], [0, 0]);
});
test('lazy lists with items of different height keep what is on the screen in its place', async () => {
  const { below } = dice(3), heights = Array.from({ length: 2000 }, () => 10 + below(80)), { el, shown } = lazy(2000, i => heights[i]);
  await frames(3);
  el.scrollTop = 40000, await frames(4);
  for (let i = 0; i < 40; i++) {
    const [first] = shown(), p = Array.from(el.querySelectorAll('p')).find(p => +p.textContent === first), before = p.getBoundingClientRect().top;
    el.scrollTop -= 60, await frames(2);
    const moved = p.isConnected ? p.getBoundingClientRect().top - before : NaN;
    if (Math.abs(moved - 60) > 1) throw Error(`step ${i}: moved by ${moved}`);
    const all = Array.from(el.querySelectorAll('p'), p => +p.textContent);
    same(all, all.map((_, i) => all[0] + i));
  }
});
