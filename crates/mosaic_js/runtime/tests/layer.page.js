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
const withLayer = (inside, at = {}, tag = 'div popover=manual', dress) => {
  let o, r, open = false, el;
  const stage = page('<div style="width:400px"><button id=before>before</button><div id=host style="width:100px;height:30px"><i>host</i><!></div><button id=after>after</button></div>', (p, find) => {
    o = p;
    r = m.spot(o, find('#host').lastChild, undefined, [b => {
      el = b._n = m.template(`<${tag} class=L style="background:#eee">${inside}</${tag.split(' ')[0]}>`)(), dress?.(el);
      m[at._modal ? 'openModal' : 'openLayer'](b, el, { _anchor: 7, _gap: 4, _dismiss: () => { log.push('dismiss'), open = false, mark(o, 1) }, ...at });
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
  stage.style.paddingTop = '50px', turn(() => {}), await frames(), same(el().getBoundingClientRect().y, r.y + 50);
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
test('dismiss: what a layer is attached to is outside when it is in the window or where the pointer was, or modal', async () => {
  listen();
  for (const [at, tag] of [[{ _anchor: 6 }], [{ _anchor: 0 }], [{ _anchor: 14 }], [{ _anchor: 8, _modal: true }, 'dialog']]) {
    const { stage, open, el } = withLayer('<p style="height:40px">inside</p>', at, tag), host = stage.querySelector('#host');
    host.style.marginLeft = '600px', m.pointed._at = { x: 300, y: 400 }, open(true), await input('click', ...middle(el())), await frames(), same(taken(), [], `inside, ${at._anchor}`);
    await input('click', ...middle(host)), await frames(), same([taken(), m.layers.length], [at._modal ? ['dismiss'] : ['dismiss', 'host clicked'], 0], `anchor ${at._anchor}`);
  }
});
test('dismiss: a press is outside only if it begins and ends outside', async () => {
  listen();
  const { open, el } = withLayer('<p style="height:40px">inside</p>', { _anchor: 6 }), press = async (from, to) => {
    open(true);
    const at = { in: middle(el()), out: [700, 100], also: [600, 200] };
    await input('move', ...at[from]), await input('down'), await input('move', ...at[to]), await input('up'), await frames();
    return taken();
  };
  same([await press('in', 'out'), await press('out', 'in'), await press('out', 'also')], [[], [], ['dismiss']]);
});
test('dismiss: a press does not close a layer that it opens', async () => {
  listen();
  const { stage, open } = withLayer('<p style="height:40px">inside</p>', { _anchor: 0 }), host = stage.querySelector('#host');
  host._down = () => open(true), await input('click', ...middle(host)), await frames(), same([taken(), m.layers.length], [['host clicked'], 1]);
  await input('click', 700, 100), await frames(), same([taken(), m.layers.length], [['dismiss'], 0]);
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
  open(true), same([document.activeElement.id, el().ariaModal, stage.nextElementSibling.matches(':popover-open')], ['in', 'true', true]);
  const r = el().getBoundingClientRect();
  same([Math.round(r.x + r.width / 2), Math.round(r.y + r.height / 2)], [400, 300]);
  await input('press', 'Tab'), same(document.activeElement.id, 'text'), await input('press', 'Tab'), same(document.activeElement.id, 'in');
  const field = el().querySelector('#text'), chosen = () => [field.selectionStart, field.selectionEnd];
  field.value = 'abc', field.setSelectionRange(1, 1), await input('press', 'Shift+Tab'), same([document.activeElement.id, chosen()], ['text', [0, 3]]);
  // Neither the program nor the browser gives the focus to something behind it, and assistive technology clicks nothing there.
  before.focus(), same(document.activeElement.id, 'in'), turn(() => m.focusOn(before)), same(document.activeElement.id, 'in'), before.click(), same(taken(), []);
  await input('click', ...middle(el())), await frames(), same(taken(), []);
  await input('click', ...middle(before)), await frames(), same([taken(), m.layers.length, document.activeElement.id], [['dismiss'], 0, 'after']);
  open(true), await input('press', 'Escape'), await frames(), same([taken(), m.layers.length], [['dismiss'], 0]);
});
test('a modal layer without `dismiss` stays', async () => {
  listen();
  const { stage, open, el } = withLayer('<p>wait</p>', { _anchor: 0, _modal: true, _dismiss: undefined }, 'dialog');
  open(true), await input('press', 'Escape'), await input('press', 'Escape'), await input('click', 700, 550), await frames(), same([el().matches(':popover-open'), m.layers.length], [true, 1]), open(false);
});
test('two layers: the one in front goes first', async () => {
  listen();
  let a = true, b = true, o;
  const stage = page('<div style="width:50px;height:20px"><!><!></div>', p => {
    o = p;
    const layer = (at, name, close) => m.spot(o, at, undefined, [n => { n._n = m.template('<div popover=manual class=L>text</div>')(), m.openLayer(n, n._n, { _anchor: 7, _gap: 0, _dismiss: () => { log.push(name), close(), mark(o, 1) } }) }]);
    const r = layer(o._n.firstChild, 'a', () => a = false), s = layer(o._n.lastChild, 'b', () => b = false);
    m.choose(r, 0, 0), m.choose(s, 0, 0), o._u = d => { m.choose(r, a ? 0 : 1, d), m.choose(s, b ? 0 : 1, d) };
  });
  same(m.layers.length, 2), await input('press', 'Escape'), same(taken(), ['b']), await input('press', 'Escape'), same([taken(), stage.querySelectorAll('.L').length], [['a'], 0]);
});
test('a layer in a view that scrolls, moves, grows or is scaled stays beside it', async () => {
  listen();
  const { stage, open, el } = withLayer('<p id=p style="height:40px;width:50px">inside</p>');
  const box = document.createElement('div'), root = stage.firstChild, host = stage.querySelector('#host');
  box.style.cssText = 'height:200px;width:500px;overflow:auto;position:absolute;top:50px;left:100px', box.append(root), stage.append(box), root.style.height = '900px';
  const beside = async (what, x = 'left') => {
    await frames(2);
    const h = host.getBoundingClientRect(), r = el().getBoundingClientRect();
    same([r[x], r.top].map(Math.round), [h[x], h.bottom + 4].map(Math.round), what);
  };
  open(true), await beside('at first'), box.scrollTop = 15, await beside('scrolled');
  root.style.paddingTop = '40px', await beside('something above has grown'), host.style.height = '50px', await beside('it has grown');
  box.style.transform = 'scale(.5) rotate(180deg)', await beside('turned'), box.style.transform = '';
  host.animate([{ transform: 'translateX(80px)' }, { transform: 'none' }], 1000), await frames(3);
  const at = host.getBoundingClientRect().x;
  same([at > 110, Math.abs(el().getBoundingClientRect().x - at) < 8], [true, true]), host.getAnimations()[0].finish(), await beside('when it has moved');
  document.dir = 'rtl', await beside('from right to left', 'right'), document.dir = '';
  open(false), box.remove();
});
test('a layer in the window follows its own size and that of the window', async () => {
  listen();
  const { open, el } = withLayer('<p id=p style="height:40px;width:50px">inside</p>', { _anchor: 5, _gap: 10 });
  const p = () => el().firstChild, corner = async () => { await frames(2); const r = el().getBoundingClientRect(), { clientWidth: w, clientHeight: h } = document.documentElement; return [w - r.right, h - r.bottom] };
  open(true), same(await corner(), [10, 10]), p().style.width = '120.5px', same(await corner(), [10, 10]), p().style.height = '90px', same(await corner(), [10, 10]);
  // Percentages are of the room, which the style sheet knows. Beside a view they are of the view.
  same(el().style.getPropertyValue('--aw'), ''), open(false);
  const beside = withLayer('<p>inside</p>');
  beside.open(true), same([beside.el().style.getPropertyValue('--aw'), beside.el().style.getPropertyValue('--ah')], ['100px', '30px']), beside.open(false);
  // One that is as wide as its parent, and ends where that does, is right at once.
  const wide = withLayer('x', { _anchor: 8 }), host = document.querySelector('#host');
  document.querySelector('#stage style')?.remove(), host.append(Object.assign(document.createElement('style'), { textContent: '#host > .L { width: calc(var(--aw, 300px) / 2) }' }));
  wide.open(true), same([wide.el().getBoundingClientRect().width, wide.el().getBoundingClientRect().right], [50, host.getBoundingClientRect().right]), wide.open(false);
});
test('nothing is measured when all layers are gone', async () => {
  listen();
  const { open } = withLayer('<p>inside</p>'), { requestAnimationFrame: real } = globalThis;
  let asked = 0;
  open(true), await frames(2), open(false), await frames(1);
  globalThis.requestAnimationFrame = f => (asked++, real(f)), await pause(100), globalThis.requestAnimationFrame = real, same(asked, 0);
});
test('a modal layer that fades out does not block the page, is seen, and can come back', async () => {
  listen();
  const fade = { _look: { opacity: 0 }, _motion: { _ease: 'linear', _ms: 300, _wait: 0 } };
  const { stage, open, el } = withLayer('<button id=in>ok</button>', { _anchor: 0, _modal: true }, 'dialog', el => { el._exit = el._enter = fade }), before = stage.querySelector('#before');
  before._click = say('before'), before.focus(), open(true), await frames();
  const first = el();
  open(false), await frames(2), same([first.isConnected, getComputedStyle(first).display !== 'none', first.matches(':popover-open'), document.activeElement.id], [true, true, true, 'before']);
  await input('click', ...middle(before)), same(taken(), ['before']);
  open(true), same([m.layers.length, document.activeElement.id], [1, 'in']), await pause(400), same([first.isConnected, stage.querySelectorAll('dialog').length], [false, 1]);
  open(false), await pause(400), same(stage.querySelectorAll('dialog').length, 0);
});
test('what a phone closes with its button to go back is still up to the program', async () => {
  listen();
  const { open, el } = withLayer('<button id=in>ok</button>', { _anchor: 0, _modal: true }, 'dialog');
  open(true), el()._layer._back.requestClose(), await pause(30), same([taken(), m.layers.length], [['dismiss'], 0]);
  const stays = withLayer('<button id=in>ok</button>', { _anchor: 0, _modal: true, _dismiss: undefined }, 'dialog');
  stays.open(true);
  for (let i = 0; i < 2; i++) stays.el()._layer._back.requestClose(), await pause(30), same([stays.el().matches(':popover-open'), m.layers.length], [true, 1]);
  stays.open(false);
});
test('z: messages in front of a dialog, whichever comes first', async () => {
  listen();
  let o, shown = [0, 0, 0], at, list;
  const stage = page('<div><button id=behind>behind</button><!><!><!></div>', p => {
    o = p;
    const layer = (i, html, options, open) => m.spot(o, list[i], undefined, [b => {
      const el = b._n = m.template(html)();
      m[open](b, el, { _gap: 10, _dismiss: undefined, ...options });
      if (!i) at = el._layer;
    }]);
    list = [...o._n.childNodes].slice(1);
    const toasts = layer(0, '<div popover=manual class=L><button id=undo>undo</button></div>', { _anchor: 5, _z: 1 }, 'openLayer');
    const dialog = layer(1, '<dialog class=L style="width:200px;height:100px"><input id=name><div id=box style="height:20px;overflow:auto"><p style="height:90px">x</p></div></dialog>', { _anchor: 0, _dismiss: say('dismiss') }, 'openModal');
    const menu = layer(2, '<div popover=manual class=L><button id=item>item</button></div>', { _anchor: 1, _z: -1 }, 'openLayer');
    (o._u = d => [toasts, dialog, menu].forEach((r, i) => m.choose(r, shown[i] ? 0 : 1, d)))(-1);
  }), show = (...s) => turn(() => { shown = s, mark(o, 1) }), find = id => stage.querySelector('#' + id), focus = () => document.activeElement.id;
  const top = el => { const [x, y] = middle(el), found = document.elementFromPoint(x, y); return found === el || el.contains(found) };
  for (const id of ['behind']) find(id)._click = say(id), find(id)._focus = say('focus ' + id), find(id)._blur = say('blur ' + id);
  for (const first of [[1, 0, 0], [0, 1, 0]]) {
    find('behind').focus(), show(...first), show(1, 1, 0), taken();
    find('undo')._click = say('undo'), find('name')._blur = say('blur');
    same([focus(), top(find('undo')), top(find('name')), top(find('behind'))], ['name', true, true, false]);
    // It can be used, and that is no press outside of the dialog. The focus goes there and back.
    find('undo')._click = say('undo'), await input('click', ...middle(find('undo'))), await frames(), same(taken(), ['blur', 'undo']);
    find('name').focus(), await input('press', 'Tab'), same(focus(), 'undo'), await input('press', 'Tab'), same(focus(), 'name'), await input('press', 'Shift+Tab'), same(focus(), 'undo');
    find('name').focus(), find('name').value = 'abc', find('name').setSelectionRange(1, 2), find('box').scrollTop = 15, taken();
    // One that comes behind both of them changes nothing in them.
    show(1, 1, 1), same([focus(), find('name').selectionStart, find('box').scrollTop, taken()], ['name', 1, 15, []]);
    same([top(find('item')), m.layers.map(el => el._layer._z || 0)], [false, [-1, 0, 1]]), find('item').focus(), same(focus(), 'name');
    // Another `z`, now the dialog is in front.
    turn(() => { at._z = 0, find('undo').blur(), at._nr = 0, m.orderLayers() }), same([top(find('undo')), focus(), m.layers.length], [false, 'name', 3]);
    turn(() => { at._z = 1, m.orderLayers() }), same([top(find('undo')), focus()], [true, 'name']), taken();
    // A press on the wall closes only the dialog.
    await input('click', 5, 500), await frames(), same(taken().filter(what => what !== 'blur'), ['dismiss']);
    show(0, 0, 0), same([focus(), document.body.querySelectorAll('body > [popover]').length], ['behind', 0]), taken();
  }
  find('behind').blur(), taken();
});
/** A modal layer with a button, to which a menu with a button is attached. */
const twoLayers = () => {
  let o, dialog = false, menu = false;
  const stage = page('<div><button id=opener>open</button><div id=other tabindex=0>other</div><!></div>', p => {
    o = p;
    const r = m.spot(o, o._n.lastChild, undefined, [b => {
      const n = b._n = m.template('<dialog class=L><button id=more>more</button><p id=p>text</p><!></dialog>')();
      m.openModal(b, n, { _anchor: 0, _gap: 0, _dismiss: () => { log.push('dialog'), dialog = false, mark(o, 1) } });
      const s = m.spot(b, n.lastChild, undefined, [b => {
        b._n = m.template('<div popover=manual class=L><button id=item>item</button></div>')();
        m.openLayer(b, b._n, { _anchor: 7, _gap: 0, _dismiss: () => { log.push('menu'), menu = false, mark(o, 1) } }), m.autofocus(b._n.firstChild);
      }]);
      (b._u = d => m.choose(s, menu ? 0 : 1, d))(-1);
    }]);
    (o._u = d => m.choose(r, dialog ? 0 : 1, d))(-1);
  }), focus = () => document.activeElement.id;
  return { stage, focus, set: (a, b) => turn(() => { dialog = a, menu = b, mark(o, 1) }), opener: stage.querySelector('#opener') };
};
test('layers in layers: the focus goes back step by step, or all the way', async () => {
  listen();
  const { focus, set, opener } = twoLayers();
  opener.focus(), set(true, false), same(focus(), 'more'), set(true, true), same(focus(), 'item'), set(true, false), same(focus(), 'more'), set(false, false), same(focus(), 'opener');
  set(true, false), set(true, true), same(focus(), 'item'), set(false, false), same([focus(), m.layers.length], ['opener', 0]);
  set(true, true), same(focus(), 'item'), set(false, true), same(focus(), 'opener'), set(false, false);
});
test('layers in layers: one that is ready before the one around it is in front of it', async () => {
  listen();
  let o, open = false;
  page('<div><!></div>', p => {
    o = p;
    const r = m.spot(o, o._n.lastChild, undefined, [b => {
      const n = b._n = m.template('<dialog class=L id=out style="width:200px;height:200px"><div class=L popover=manual id=mid><div class=L popover=manual id=in><button id=item>item</button></div></div></dialog>')();
      const at = () => ({ _anchor: 0, _gap: 0, _dismiss: () => {} });
      m.openLayer(b, n.querySelector('#in'), at()), m.openLayer(b, n.firstChild, at()), m.openModal(b, n, at());
    }]);
    (o._u = d => m.choose(r, open ? 0 : 1, d))(-1);
  });
  turn(() => { open = true, mark(o, 1) });
  same([m.layers.map(el => el.id), m.frontLayers().length], [['out', 'mid', 'in'], 3]);
  turn(() => { open = false, mark(o, 1) }), same(m.layers.length, 0);
});
test('layers in layers: Escape and presses', async () => {
  listen();
  const { stage, set, focus, opener } = twoLayers();
  opener.focus(), set(true, true), await input('press', 'Escape'), same([taken(), focus()], [['menu'], 'more']), await input('press', 'Escape'), same([taken(), focus()], [['dialog'], 'opener']);
  // Inside of the dialog, but outside of the menu. The menu's parent is the dialog, so it counts as inside.
  set(true, true), await input('click', ...middle(stage.querySelector('#p'))), await frames(), same(taken(), []);
  // On the scrim: outside of both. The dialog is not told, because the menu was.
  await input('click', 790, 590), await frames(), same(taken(), ['menu']), await input('click', 790, 590), await frames(), same([taken(), m.layers.length], [['dialog'], 0]);
});
test('the focus goes nowhere when what had it is gone, disabled or on its way out', async () => {
  listen();
  const { focus, set, opener } = twoLayers();
  opener.focus(), set(true, false), opener.disabled = true, set(false, false), same([focus(), document.activeElement === document.body], ['', true]), opener.disabled = false;
  opener.focus(), set(true, false), opener.inert = true, set(false, false), same(document.activeElement === document.body, true), opener.inert = false;
  opener.focus(), set(true, false), opener.remove(), set(false, false), same(document.activeElement === document.body, true);
});
test('hover_only: what it is attached to is removed', async () => {
  listen();
  ['pointerover', 'pointerout', 'focusin', 'focusout', 'pointerdown'].forEach(t => m.on(t, m.onHint));
  await input('move', 700, 500);
  let o, shown = true, made = 0;
  const stage = page('<div style="height:100px"><!></div>', p => {
    o = p;
    const r = m.spot(o, o._n.firstChild, undefined, [b => {
      const n = b._n = m.template('<button style="width:80px;height:30px">A</button>')();
      m.hint(b, n, c => { made++, c._n = m.template('<div popover=manual class=L>tip</div>')(), m.openLayer(c, c._n, { _anchor: 7, _gap: 4 }) });
    }]);
    (o._u = d => m.choose(r, shown ? 0 : 1, d))(-1);
  }), show = v => turn(() => { shown = v, mark(o, 1) });
  // Before it is shown, and while it is.
  await input('move', 20, 15), await pause(50), show(false), await pause(500), same([made, m.layers.length], [0, 0]);
  show(true), await input('move', 700, 500), await input('move', 20, 15), await until(() => made), show(false), same([m.layers.length, stage.querySelector('.L')], [0, null]);
  show(true), await input('move', 700, 500), await input('move', 20, 15), await until(() => made === 2), await input('down'), await until(() => !m.layers.length), await input('up'), await input('move', 700, 500);
});
test('hover_only', async () => {
  listen();
  ['pointerover', 'pointerout', 'focusin', 'focusout', 'pointerdown'].forEach(t => m.on(t, m.onHint));
  await input('move', 700, 500);
  let made = 0, when;
  const stage = page('<div><button id=a style="width:80px;height:30px">A</button></div>', (o, find) => {
    const a = find('#a'), at = a.appendChild(document.createComment(''));
    m.hint(o, a, n => { made++, when = performance.now(), n._n = m.template('<div popover=manual class=L>tip</div>')(), m.openLayer(n, n._n, { _anchor: 7, _gap: 4 }) });
  }), a = stage.querySelector('#a');
  let over;
  a.addEventListener('pointerover', () => over = performance.now());
  await input('move', ...middle(a)), await until(() => made), same([made, m.layers.length, when - over > 395], [1, 1, true]);
  // It stays while the pointer goes slowly through the gap and is on it, but not beside it.
  const [x, y] = middle(m.layers[0]), from = middle(a)[1];
  for (let i = 1; i <= 20; i++) await input('move', x, from + (y - from) * i / 20);
  await pause(50), same([made, m.layers.length], [1, 1]);
  const { bottom } = m.layers[0].getBoundingClientRect();
  await input('move', x, bottom + 3), await until(() => !m.layers.length), await input('move', ...middle(a)), await until(() => m.layers.length);
  await input('move', 700, 500), await until(() => !m.layers.length);
  // Escape closes it alone, and nothing else hears of that.
  const heard = [];
  document.addEventListener('keydown', e => heard.push(e.key), { once: true });
  await input('move', ...middle(a)), await until(() => m.layers.length), await input('press', 'Escape'), await until(() => !m.layers.length), same(heard, []);
  await input('press', 'Escape'), await until(() => heard.length), await input('move', 700, 500);
  await input('press', 'Tab'), await until(() => m.layers.length), same(document.activeElement.id, 'a');
  // What comes under a mouse that rests leaves it there, until the mouse moves on.
  stage.appendChild(document.createElement('div')).style.cssText = 'position:fixed;left:650px;top:450px;width:100px;height:100px';
  await pause(100), same(m.layers.length, 1), await input('move', 400, 300), await until(() => !m.layers.length), a.blur();
});
test('hover_only: only for a focus that somebody moves', async () => {
  listen();
  ['pointerover', 'pointerout', 'focusin', 'focusout', 'pointerdown'].forEach(t => m.on(t, m.onHint));
  await input('move', 700, 500);
  let o, open = false;
  const tip = (o, n, name) => m.hint(o, n, c => { c._n = m.template(`<div popover=manual class=L id=${name}>tip</div>`)(), m.openLayer(c, c._n, { _anchor: 7, _gap: 4 }) });
  const stage = page('<div><button id=opener>open</button><button id=other>other</button><!></div>', p => {
    o = p, tip(o, o._n.firstChild, 'first');
    const r = m.spot(o, o._n.lastChild, undefined, [b => {
      const n = b._n = m.template('<dialog class=L id=dialog><button id=cross>x</button><button id=more>more</button></dialog>')();
      tip(b, n.firstChild, 'second'), m.openModal(b, n, { _anchor: 0, _gap: 0, _dismiss: () => { log.push('dialog'), open = false, mark(o, 1) } });
    }]);
    (o._u = d => m.choose(r, open ? 0 : 1, d))(-1);
  }), find = name => stage.querySelector('#' + name), here = () => [document.activeElement.id, ...m.layers.map(el => el.id)];
  const escape = async () => { await input('press', 'Escape'), await pause(50); return [taken(), here()] };
  find('opener')._click = () => { open = true, mark(o, 1) };
  await input('press', 'Tab'), await until(() => m.layers.length), same(here(), ['opener', 'first']);
  // The hint doesn't keep the focus.
  await input('press', 'Tab'), await pause(50), same(here(), ['other']), await input('press', 'Shift+Tab'), await until(() => m.layers.length), same(here(), ['opener', 'first']);
  // A dialog that begins at its cross, and the way back.
  await input('press', 'Enter'), await pause(50), same([here(), find('cross').matches(':focus-visible')], [['cross', 'dialog'], true]);
  same(await escape(), [['dialog'], ['opener']]);
  await input('press', 'Enter'), await input('press', 'Tab'), await pause(50), same(here(), ['more', 'dialog']);
  await input('press', 'Tab'), await until(() => m.layers.length === 2), same(here(), ['cross', 'dialog', 'second']);
  same(await escape(), [[], ['cross', 'dialog']]), same(await escape(), [['dialog'], ['opener']]);
  // The program.
  turn(() => m.focusOn(find('other'))), await pause(50), same(here(), ['other']), turn(() => m.focusOn(find('opener'))), await pause(50), same(here(), ['opener']);
  find('opener').blur();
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
const compose = (text, at = text.length) => input('compose', 'Input.imeSetComposition', { text, selectionStart: at, selectionEnd: at });
test('input methods: when composing ends, the program hears nothing that it knows', async () => {
  listen();
  // One that takes everything, one that takes nothing.
  const { el } = field();
  el.focus(), await compose('n'), await compose('ni'), await input('compose', 'Input.insertText', { text: 'ni' }), same([el.value, taken()], ['ni', ['n', 'ni']]);
  const stubborn = field((v, old) => old).el;
  stubborn.focus(), await compose('n'), await compose('ni'), same([stubborn.value, taken()], ['ni', ['n', 'ni']]);
  await input('compose', 'Input.insertText', { text: 'ni' }), same([stubborn.value, taken()], ['', []]);
  // The same can be typed again.
  await input('type', 'n'), same([stubborn.value, taken()], ['', ['n']]);
});
test('input methods: max_length counts when composing ends, and cuts what was composed', async () => {
  listen();
  const { el, set } = field(undefined, '<input id=f>', el => el._limit = 4);
  set('abc'), el.focus(), el.setSelectionRange(1, 1), await compose('x'), await compose('xyz'), same([el.value, taken()], ['axyzbc', ['axbc', 'axyzbc']]);
  await input('compose', 'Input.insertText', { text: 'xyz' }), same([el.value, el.selectionStart, taken()], ['axbc', 2, ['axbc']]);
});
test('a value that the field cannot show as it is, and one that is set again', async () => {
  listen();
  const { el, set } = field(undefined, '<textarea id=f style="field-sizing:content"></textarea>');
  set('a\r\nbcd'), el.focus(), el.setSelectionRange(3, 5), set('a\r\nbcd'), same([el.value, el.selectionStart, el.selectionEnd, taken()], ['a\nbcd', 3, 5, []]);
  el.setSelectionRange(3, 3), await input('type', 'x'), same([el.value, el.selectionStart, taken()], ['a\nbxcd', 4, ['a\nbxcd']]);
  set('12\r\n34\r\nbxcd'), same([el.value, el.selectionStart], ['12\n34\nbxcd', 8]);
  const line = field(undefined, '<input id=f>');
  line.set('one\ntwo'), line.el.focus(), await input('press', 'End'), await input('type', '!'), same([line.el.value, line.el.selectionStart, taken()], ['onetwo!', 7, ['onetwo!']]);
});
test('undo calls change', async () => {
  listen();
  const { el, text } = field();
  el.focus(), await input('type', 'ab c'), taken(), document.execCommand('undo'), same([taken().at(-1), text()], [el.value, el.value]), same(el.value.length < 4, true);
  document.execCommand('redo'), same([taken().at(-1), el.value], ['ab c', 'ab c']);
});
test('undo where the program shows something else than what was typed', async () => {
  listen();
  const spaced = v => v.replace(/ /g, '').replace(/(..)(?=.)/g, '$1 '), { el, text } = field(spaced);
  el.focus(), await input('type', 'abcde'), same(el.value, 'ab cd e');
  for (const how of ['undo', 'undo', 'redo', 'undo', 'undo', 'redo', 'redo']) document.execCommand(how), same([el.value, spaced(text())], [text(), text()], how);
  el.setSelectionRange(9, 9), await input('type', 'f'), same([el.value, text()], [text(), spaced(text())]), taken();
});
test('submit, and lines', async () => {
  listen();
  const { el } = field(undefined, '<textarea id=f style="field-sizing:content"></textarea>', el => el._submit = say('submit'));
  const low = el.offsetHeight;
  el.focus(), await input('type', 'ab'), await input('press', 'Enter'), await input('press', 'Shift+Enter'), await input('type', 'c'), same(taken().includes('submit'), false), await input('press', m.isApple() ? 'Meta+Enter' : 'Control+Enter');
  same([el.value, taken()], ['ab\n\nc', ['submit']]), same(el.offsetHeight > low, true);
  const line = field(undefined, '<input id=f>', el => el._submit = say('submit')).el;
  line.focus(), await input('press', 'Control+Enter'), same(taken(), []), await input('press', 'Enter'), same(taken(), ['submit']);
});


/** A field whose program has the text and the selection. `take` gives both, from what it is told and what it had. */
const selecting = (take = (text, range) => [text, range], html = '<input id=f>', start = '') => {
  let text = start, range = { $start: 0, $end: 0, $caret_first: false }, was, o, el;
  const show = () => { m.setField(el, text), m.setSelection(el, range.$start, range.$end, range.$caret_first) };
  page(`<div>${html}</div>`, p => {
    o = p, el = o._n.firstChild;
    el._select = r => { log.push([r.$start, r.$end]), was = range, range = r, mark(o, 1) };
    el._change = v => { log.push(v), [text, range] = take(v, range, text, was), mark(o, 1) };
    show(), o._u = show;
  });
  return { el, set: (t, from, to = from, first = false) => turn(() => { text = t, range = { $start: from, $end: to, $caret_first: first }, mark(o, 1) }), range: () => [range.$start, range.$end, range.$caret_first] };
};
const hearSelection = () => { listen(), m.on('selectionchange', m.onSelect) };
const selected = el => [el.value, el.selectionStart, el.selectionEnd];
test('selection: typing tells the place, and then the text', async () => {
  hearSelection();
  const { el, range } = selecting();
  el.focus(), await input('type', 'a😀'), await frames(), same(taken(), [[1, 1], 'a', [2, 2], 'a😀']), same(selected(el), ['a😀', 3, 3]);
  await input('press', 'ArrowLeft'), await frames(), same([taken(), el.selectionStart], [[[1, 1]], 1]);
  await input('press', 'Shift+ArrowLeft'), await frames(), same([taken(), range()], [[[0, 1]], [0, 1, true]]);
});
test('selection: pasting tells the place, and then the text', async () => {
  hearSelection();
  const { el, set } = selecting();
  set('abcd', 1, 3), el.focus(), await frames(), taken();
  document.execCommand('insertText', false, 'x😀z'), await frames(), same([selected(el), taken()], [['ax😀zd', 5, 5], [[4, 4], 'ax😀zd']]);
});
test('selection: the program moves it, and hears nothing of that', async () => {
  hearSelection();
  const { el, set } = selecting();
  el.focus(), set('a😀bc', 1, 3), await frames(), same([selected(el), taken()], [['a😀bc', 1, 4], []]);
  set('a😀bc', 9), await frames(), same([selected(el), taken()], [['a😀bc', 5, 5], []]);
  // Not inside of what people see as one character.
  set('a👩‍🚀b', 2), same(el.selectionStart, 1), set('a👩‍🚀b', 0, 2), same([el.selectionStart, el.selectionEnd], [0, 6]);
  await frames(), same(taken(), []);
});
test('selection: a program that writes something else puts the caret where it wants', async () => {
  hearSelection();
  const { el } = selecting((text, range) => text.endsWith(':)') ? ['🙂!', { $start: 1, $end: 1, $caret_first: false }] : [text, range]);
  el.focus(), await input('type', ':)'), await frames(), same(selected(el), ['🙂!', 2, 2]), taken();
});
test('selection: a text that is not taken gives the place back', async () => {
  hearSelection();
  const { el, set, range } = selecting((text, range, old) => [old, range]);
  set('abc', 1, 2), el.focus(), await frames(), taken();
  await input('type', 'x'), await frames(), same([selected(el), taken(), range()], [['abc', 1, 2], [[2, 2], 'axc', [1, 2]], [1, 2, false]]);
});
test('selection: composing tells where the text ends', async () => {
  hearSelection();
  const { el, set } = selecting();
  set('ab', 1), el.focus(), await frames(), taken(), await compose('n'), await compose('ni'), await frames(), same(taken(), [[2, 2], 'anb', [3, 3], 'anib']);
  await input('compose', 'Input.insertText', { text: '你' }), await frames(), same([selected(el), taken()], [['a你b', 2, 2], [[2, 2], 'a你b']]);
});
test('enter_submits: Enter submits, and with Shift it begins a line', async () => {
  listen();
  const { el } = field(undefined, '<textarea id=f enterkeyhint=send></textarea>', el => el._submit = say('submit'));
  el.focus(), await input('type', 'a'), await input('press', 'Enter'), same([el.value, taken()], ['a', ['a', 'submit']]);
  await input('press', 'Shift+Enter'), same([el.value, taken()], ['a\n', ['a\n']]), await input('press', 'Control+Enter'), same(taken(), ['submit']);
});
test('a layer at the caret goes with it, and a press in it leaves the focus in the field', async () => {
  listen(), m.on('mousedown', m.onCommandPress);
  let el;
  const stage = page('<div style="position:fixed;left:50px;top:40px;width:300px"><textarea id=f style="display:block;width:100%;height:90px;box-sizing:border-box;padding:5px;border:0;font:16px/20px monospace"></textarea></div>', (o, find) => {
    const field = find('#f');
    field._change = () => {}, m.setField(field, 'abc\nabcdef');
    el = m.template('<div popover=manual class=L><button>one</button></div>')();
    o._n.append(el), m.openLayer(o, el, { _anchor: 7, _caret: true, _gap: 4 });
  }), field = stage.querySelector('#f'), at = () => { m.placeLayer(el); const r = el.getBoundingClientRect(); return [Math.round(r.x), Math.round(r.y)] };
  // Without the focus it is below the parent.
  same(at(), [50, 134]);
  field.focus(), field.setSelectionRange(0, 0), same(at(), [55, 69]);
  field.setSelectionRange(3, 3);
  const [x, y] = at();
  same([x > 70 && x < 95, y], [true, 69]), field.setSelectionRange(7, 7), same(at(), [x, 89]);
  await input('click', ...middle(el.firstChild)), same(document.activeElement, field);
});

test('a field with several lines grows with its text, also where the browser needs help', () => {
  const real = CSS.supports, high = sizing => {
    CSS.supports = () => sizing === 'content';
    const { el, set } = field(undefined, `<textarea rows=1 id=f style="field-sizing:${sizing};box-sizing:content-box;padding:7px 0 9px;border:0;line-height:20px"></textarea>`);
    return ['a', 'a\nb\nc', 'a\nb'].map(text => { set(text), m.growField(el); return el.offsetHeight });
  };
  same([high('fixed'), high('content')], [[36, 76, 56], [36, 76, 56]]), CSS.supports = real;
});
test('Scroll: events and stick_to_end', async () => {
  // The first place is told before anything is painted, also when it is 0.
  const said = p => log.push([p.$offset.$y, p.$viewport.$height, p.$content.$height].join(' '));
  const [plain] = page('<div style="height:100px;overflow:auto"><p style="height:200px"></p><p style="height:100px"></p></div>', o => m.onScroll(o._n, said)).children;
  same(taken(), ['0 100 300']), await frames(3), same(taken(), []);
  // Then everything that changes: what is inside, how much of it there is, and what can be seen.
  plain.firstChild.style.height = '250px', await frames(3), same(taken(), ['0 100 350']), plain.lastChild.remove(), await frames(3), same(taken(), ['0 100 250']);
  plain.style.height = '80px', await frames(3), same(taken(), ['0 80 250']), plain.scrollTop = 170, await frames(3), same(taken(), ['170 80 250']);
  // Without a box it has no place, and it isn't told of one.
  plain.style.display = 'none', await frames(3), same(taken(), []);
  const stage = page('<div style="height:100px;width:100px;overflow:auto"><div><p style="height:300px"></p></div></div>', o => { m.onScroll(o._n, p => log.push(p)), m.stickToEnd(o._n) }), [el] = stage.children;
  await frames(3), same(el.scrollTop, 200), same(log.length, 1), same(taken().at(-1), { $offset: { $x: 0, $y: 200 }, $viewport: { $width: 100, $height: 100 }, $content: { $width: 100, $height: 300 }, $goal: 0, $name: '', $align: 0 });
  el.firstChild.firstChild.style.height = '500px', await frames(4), same(el.scrollTop, 400);
  el.scrollTop = 100, await frames(3), el.firstChild.firstChild.style.height = '700px', await frames(4), same(el.scrollTop, 100), taken();
});
test('Scroll: some that go sideways together', async () => {
  const add = m.inStep(), wide = '<div style="width:100px;overflow:auto"><p style="margin:0;height:9px;width:500px"></p></div>';
  const [box] = page(`<div>${wide}${wide}</div>`, o => [...o._n.children].forEach(add)).children, all = box.children, at = () => [...all].map(el => el.scrollLeft);
  await frames(3), all[0].scrollLeft = 120, await frames(3), same(at(), [120, 120]), all[1].scrollLeft = 30, await frames(3), same(at(), [30, 30]);
  // The one that is scrolled is already further on when the browser tells of the one that it has moved.
  all[0].scrollLeft = 40, all[0]._tell(), all[0].scrollLeft = 60, await frames(3), same(at(), [60, 60]);
  // One that comes later begins where the others are.
  box.append(all[0].cloneNode(true)), m.turn(() => add(all[2])), await frames(3), same(at(), [60, 60, 60]);
});
test('Scroll: Tab gets to one that goes sideways while there is more to see', () => {
  const inner = '<p style="margin:0;height:9px;width:500px"></p>', box = (more, inside) => `<div class=scroll ${more}><div class=Sx style="width:100px;overflow:auto hidden">${inside}</div></div>`;
  const section = box('aria-label=Rooms', inner).replace(/^<div(.*)div>$/, '<section$1section>');
  const [a, b, c, d, e] = page(`<div>${box('aria-label=Plan', inner)}${box('', `<div role=table aria-label=Prices>${inner}</div>`)}${box('role=list aria-label=Few', inner)}${box('', inner + '<button>x</button>')}${section}</div>`)
    .querySelectorAll('.Sx'), said = el => ['tabindex', 'role', 'aria-label'].map(name => el.getAttribute(name));
  const look = key => m.stopSideways({ key });
  // Other keys change nothing. The event when the page is loaded has no key.
  look('a'), same(said(a), [null, null, null]);
  look(), same([a, b, c, d, e].map(said), [['0', 'group', 'Plan'], ['0', 'group', 'Prices'], ['0', null, null], [null, null, null], ['0', null, null]]), same(a.style.outlineOffset, '-2px');
  // All of it can be seen, or a control in it is gone.
  a.firstChild.style.width = '50px', d.lastChild.remove(), look('Tab'), same([said(a)[0], said(d)[0]], [null, '0']);
  // One that the program wants stays.
  a.tabIndex = -1, a.firstChild.style.width = '500px', look('Tab'), same(said(a)[0], '-1');
  // The rows of a table are a part of it, and its titles, which move along, are no second stop.
  const [head, rows] = page(`<div role=table aria-label=Bills>${box('', `<div role=row>${inner}</div>`).replace('class=Sx', 'class=Sx tabindex=-1')}${box('', `<div role=row>${inner}</div>`)}</div>`).querySelectorAll('.Sx');
  look('Tab'), same([head, rows].map(said), [['-1', 'rowgroup', null], ['0', 'rowgroup', 'Bills']]);
  // The same in one that arrow keys go through.
  const [line] = page(`<div role=grid aria-label=Bills>${box('', `<div role=row>${inner}</div>`)}</div>`).querySelectorAll('.Sx');
  look('Tab'), same(said(line), ['0', 'rowgroup', 'Bills']);
});
test('Scroll: keys move one that goes sideways while there is more to see, also without the focus', async () => {
  const [el] = page('<div><div class=Sx style="width:100px;overflow:auto hidden"><p style="margin:0;height:9px;width:500px"></p></div></div>').querySelectorAll('.Sx');
  document.activeElement?.blur(), m.pressed._on = undefined, await frames(2);
  same([el.hasAttribute('tabindex'), m.scrollFor('ArrowLeft'), m.scrollFor('ArrowRight')?.[1]], [false, undefined, { left: 40 }]), same(m.scrollFor('ArrowRight')[0] === el, true);
  // At its end, only back.
  el.scrollLeft = 400, same([m.scrollFor('ArrowRight'), m.scrollFor('ArrowLeft')?.[1]], [undefined, { left: -40 }]);
  el.firstChild.style.width = '50px', await frames(2), same([m.scrollFor('ArrowRight'), m.scrollFor('ArrowLeft')], [undefined, undefined]);
});
test('Scroll: a finger pulls it beyond its start', async () => {
  const touch = (el, type, ...at) => {
    const touches = at.map(([x, y], i) => new Touch({ identifier: i, target: el, clientX: x, clientY: y }));
    return el.dispatchEvent(new TouchEvent(type, { bubbles: true, cancelable: true, touches, targetTouches: touches, changedTouches: touches }));
  };
  const said = p => log.push(`${Math.round(p.$distance)}${p.$let_go ? ' and let go' : ''}`);
  for (const height of [50, 1000]) {
    const [el] = page(`<div style="height:100px;overflow:auto"><p style="margin:0;height:${height}px"></p></div>`, o => m.onPull(o._n, said)).children, inside = el.firstChild;
    const top = () => Math.round(inside.getBoundingClientRect().top - el.getBoundingClientRect().top);
    // Not before the finger has gone some way, and then as far as the scene says: 100 * (1 - 1 / (50 * 0.55 / 100 + 1)).
    touch(inside, 'touchstart', [10, 10]), same(touch(inside, 'touchmove', [10, 15]), true), same(taken(), []);
    same(touch(inside, 'touchmove', [10, 70]), false), same([taken(), top()], [['22'], 22]);
    // Something new moves along, once the finger moves on.
    const word = el.appendChild(document.createElement('p')), high = () => Math.round(word.getBoundingClientRect().top - inside.getBoundingClientRect().bottom);
    word.style.cssText = 'margin:0;height:1px', touch(inside, 'touchmove', [10, 71]), same(high(), 0), same(taken().length, 1), word.remove();
    touch(inside, 'touchmove', [10, 20]), same([taken(), top()], [['0'], 0]);
    touch(inside, 'touchmove', [10, 70]), touch(inside, 'touchend'), same(taken(), ['22', '22 and let go']);
    // Caught on its way back, it goes on from there, and not from the start.
    await pause(30), touch(inside, 'touchstart', [10, 10]), touch(inside, 'touchmove', [10, 21]);
    const [caught] = taken().map(Number);
    if (!(caught > 1 && caught < 24 && Math.abs(top() - caught) < 2)) throw Error(`caught at ${caught}, which is seen at ${top()}`);
    touch(inside, 'touchend'), same(taken(), [`${caught} and let go`]);
    await pause(400), same([taken(), top()], [[], 0]);
    // Taken away.
    touch(inside, 'touchstart', [10, 10]), touch(inside, 'touchmove', [10, 70]), touch(inside, 'touchcancel'), same(taken(), ['22', '0 and let go']), await pause(400);
    // Sideways, up, or with two fingers it is about something else.
    for (const to of [[[90, 30]], [[10, -40]]]) touch(inside, 'touchstart', [10, 10]), same(touch(inside, 'touchmove', ...to), true), touch(inside, 'touchend');
    same(taken(), []);
    if (height < 100) continue;
    // What is scrolled goes back to the start first.
    el.scrollTop = 40, touch(inside, 'touchstart', [10, 10]), same(touch(inside, 'touchmove', [10, 40]), true), same(taken(), []);
    el.scrollTop = 0, touch(inside, 'touchmove', [10, 50]), touch(inside, 'touchmove', [10, 100]), same([taken(), top()], [['22'], 22]);
    // And it scrolls on where the browser doesn't any more.
    touch(inside, 'touchmove', [10, 20]), same([taken(), el.scrollTop], [['0'], 30]), touch(inside, 'touchend'), same(taken(), []);
  }
});
test('keys that nobody used scroll: around the focus, else inside of it, else what was pressed last, else the front layer or the window', async () => {
  listen();
  const area = (id, inside, more = '') => `<div id=${id} class=Sy style="overflow:hidden auto;height:200px;width:300px${more}">${inside}</div>`, high = '<p style="height:1000px;margin:0">x</p>';
  const stage = page(`<div><div id=outer tabindex=0>${area('a', high)}${area('b', `<button style="display:block;height:20px;margin:0">in b</button>${high}`)}</div>
    <div id=wide class=Sx style="overflow:auto hidden;width:300px"><p tabindex=0 style="width:2000px;height:20px;margin:0">wide</p></div>${area('c', high)}<input id=field></div>`, (o, find) => {
    find('#outer')._key = e => e.key === 'Home';
  });
  const at = id => { const el = document.getElementById(id); return el.className === 'Sx' ? Math.round(el.scrollLeft) : Math.round(el.scrollTop) }, all = () => ['a', 'b', 'wide', 'c'].map(at);
  const press = async key => { await input('press', key), await pause(60); for (let i = 0, old; i < 50 && old !== (old = String(all())); i++) await pause(60); return all() };
  const reset = () => stage.querySelectorAll('.Sy,.Sx').forEach(el => el.scrollTo(0, 0)), browser = (found, wanted) => same(found.map(v => v > 0), wanted);
  // Nothing has the focus, and nothing was pressed: the first one in the window, until it can't move on.
  document.activeElement.blur(), m.pressed._on = undefined, same(await press('PageDown'), [160, 0, 0, 0]), same(await press('Space'), [320, 0, 0, 0]), same(await press('Shift+Space'), [160, 0, 0, 0]);
  same(await press('ArrowDown'), [200, 0, 0, 0]), same(await press('ArrowRight'), [200, 0, 40, 0]), same(await press('End'), [800, 0, 40, 0]), same(await press('End'), [800, 820, 40, 0], 'the next one that can still move');
  // The view with the focus has none around it, but some inside. A handler that uses the key comes first, and so does the shortcut key.
  reset(), document.getElementById('outer').focus(), same(await press('ArrowDown'), [40, 0, 0, 0]), same(await press('Home'), [40, 0, 0, 0]), same(await press('Control+ArrowDown'), [40, 0, 0, 0]);
  // Around the focus. The browser does it, by its own steps, but pages don't go sideways there. A button is clicked by Space.
  reset(), stage.querySelector('button').focus(), browser(await press('PageDown'), [false, true, false, false]), reset(), browser(await press('Space'), [false, false, false, false]);
  stage.querySelector('#wide p').focus(), same(await press('PageDown'), [0, 0, 260, 0]), same(await press('Home'), [0, 0, 0, 0]), browser(await press('ArrowRight'), [false, false, true, false]);
  // In a field the keys are for the text.
  reset(), document.getElementById('field').focus(), same(await press('ArrowDown'), [0, 0, 0, 0]), same(await press('End'), [0, 0, 0, 0]);
  // What was pressed last takes the place of the focus.
  document.activeElement.blur(), await input('click', ...middle(document.querySelector('#c p')).map((v, i) => i ? stage.querySelector('#c').getBoundingClientRect().top + 20 : v)), browser(await press('PageDown'), [false, false, false, true]);
  // A layer in front takes keys from what is behind it.
  reset();
  let o;
  turn(() => {
    o = m.child(m.top._root);
    const el = m.template(`<dialog>${area('d', high)}</dialog>`)();
    stage.append(el), o._n = el, m.openModal(o, el, { _anchor: 0, _gap: 0, _dismiss: () => {} });
  });
  const d = document.getElementById('d');
  same(await press('PageDown'), [0, 0, 0, 0]), await until(() => d.scrollTop > 100);
});
test('stick_to_end where the content scrolls itself: any child can grow, come and go', async () => {
  const [el] = page('<div style="height:100px;overflow:auto"><p style="height:80px"></p><p style="height:80px"></p></div>', o => m.stickToEnd(o._n)).children, [a, b] = el.children;
  await frames(3), same(el.scrollTop, 60), b.style.height = '100px', await frames(4), same(el.scrollTop, 80), a.style.height = '100px', await frames(4), same(el.scrollTop, 100);
  const c = document.createElement('p');
  c.style.height = '30px', el.append(c), await frames(4), same(el.scrollTop, 130), c.style.height = '50px', await frames(4), same(el.scrollTop, 150);
  el.scrollTop = 20, await frames(3), c.style.height = '70px', await frames(4), same(el.scrollTop, 20);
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
    m.watchSize(o, p, a => of('p', a)), m.watchSize(o, o._n, a => of('div', a)), m.watchSize(o, o._n, a => { w = a }, 1);
  });
  same(taken().map(s => s.slice(0, -3)), ['div 400, 400', 'p 200, 400']), stage.style.width = '600px', await frames(3), same(taken().map(s => s.slice(0, -3)), ['div 300, 300', 'p 150, 300']);
  stage.firstChild.firstChild.style.cssText = 'width: auto; padding: 0 5px', await frames(3), same(taken().map(s => s.slice(0, -3)), ['p 300, 300']);
});
test('sizes: a change of the side that an instance does not use is none, for each instance by itself', async () => {
  let updates = 0;
  const [el] = page('<div style="width:50%;height:100px"></div>', o => {
    // Components with the same root node, which use different sides.
    [['wide', 1], ['high', 2], ['both', 3]].forEach(([name, sides]) => {
      const c = m.child(o);
      c._n = o._n, c._u = () => { updates++ }, m.watchSize(c, o._n, (w, h) => { log.push(`${name} ${w} x ${h}`), mark(c, 1) }, sides);
    });
    m.watchSize(o, o._n, (w, h) => log.push(`resize ${w} x ${h}`));
  }).children;
  same(taken(), ['wide 400 x 100', 'high 400 x 100', 'both 400 x 100', 'resize 400 x 100']), updates = 0, await frames(3), same([taken(), updates], [[], 0]);
  el.style.height = '50px', await frames(3), same([taken(), updates], [['high 400 x 50', 'both 400 x 50', 'resize 400 x 50'], 2]);
  el.style.width = '300px', await frames(3), same([taken(), updates], [['wide 300 x 50', 'both 300 x 50', 'resize 300 x 50'], 4]);
});
test('sizes: no turn when nobody uses the side that changes', async () => {
  const [el] = page('<div style="width:200px;height:100px"></div>', o => { m.watchSize(o, o._n, w => { log.push(w) }, 1) }).children;
  await frames(3), taken();
  // Every turn forgets this.
  m.now._clock = 1, el.style.height = '20px', await frames(3), same([m.now._clock, taken()], [1, []]);
  el.style.width = '100px', await frames(3), same([m.now._clock, taken()], [undefined, [100]]);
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
test('lazy lists whose average height is a fraction end where their last item ends', async () => {
  const { el, shown } = lazy(100, i => i < 5 ? 300 : 21);
  for (let i = 0; i < 5; i++) el.scrollTop = el.scrollHeight, await frames(3);
  const last = Array.from(el.querySelectorAll('p')).at(-1), left = el.getBoundingClientRect().bottom - last.getBoundingClientRect().bottom;
  same([shown().at(-1), left, el.scrollTop % 1], [99, 10, 0]);
});
/** A lazy list where each item may have state, several views and a place in the list. */
const listed = (items, { key = v => v.id, uses = 0, height = () => 20, style = '', dress, body } = {}) => {
  let o, made = [], gone = [];
  const stage = page(`<div style="height:200px;width:200px;overflow:auto;overflow-anchor:none;${style}"><div style="display:flex;flex-direction:column;gap:4px;padding:10px 0"></div></div>`, p => {
    o = p;
    const r = m.spot(o, undefined, o._n.firstChild, body || ((b, v, i) => {
      let taps = 0;
      const n = b._n = m.template('<p style="flex:none;margin:0" tabindex=0> </p>')();
      made.push(v.id), dress?.(n), n.style.height = height(v) + 'px', n._click = () => { taps++, m.mark(b, 1) }, m.gone(b, () => gone.push(v.id));
      (b._u = (d, w, j) => { v = w, i = j, n.style.height = height(v) + 'px', n.firstChild.data = `${v.id} ${i} ${taps}` })(-1, v, i);
    }), uses, key);
    m.eachLazy(r, items, 0), o._u = d => m.eachLazy(r, items, d);
  }), [el] = stage.children, rows = () => [...el.querySelectorAll('p')];
  return {
    el, rows, set: f => turn(() => { items = f(items), mark(o, 1) }), texts: () => rows().map(p => p.textContent), taken: () => [made.splice(0), gone.splice(0)], root: () => o,
    shown: () => { const v = el.getBoundingClientRect(); return rows().filter(p => { const r = p.getBoundingClientRect(); return r.bottom > v.top + 1 && r.top < v.bottom - 1 }).map(p => p.textContent) },
    top: id => rows().find(p => +p.textContent.split(' ')[0] === id).getBoundingClientRect().top - el.getBoundingClientRect().top,
  };
};
const numbered = (n, more) => Array.from({ length: n }, (_, id) => ({ id, ...more?.(id) }));
test('lazy lists: an item keeps its state and knows its place, with and without keys', async () => {
  for (const key of [v => v.id, null]) {
    const { el, rows, texts, set } = listed(numbered(1000), { key, uses: -1 });
    el.scrollTop = 240, await frames(3);
    const row = rows().find(p => p.textContent === '10 10 0');
    m.turn(row._click), same(row.textContent, '10 10 1'), el.scrollTop = 300, await frames(3), el.scrollTop = 100, await frames(3);
    same([row.isConnected, row.textContent], [true, '10 10 1']), same(texts().map(t => +t.split(' ')[1]), texts().map((_, i) => i));
    // One less before it: with keys the state goes with the item, without it stays at the place.
    set(items => items.slice(1)), same(texts().find(t => t.endsWith(' 1')), key ? '10 9 1' : '11 10 1');
  }
});
test('lazy lists: what has the focus or is pressed stays, however far away, in its place', async () => {
  listen();
  const { el, rows, texts, shown, top, taken } = listed(numbered(1000)), row = id => rows().find(p => +p.textContent.split(' ')[0] === id);
  await frames(2);
  const five = row(5), nine = row(9), { height } = five.getBoundingClientRect(), all = el.scrollHeight;
  five.focus(), send(nine, 'pointerdown'), taken(), el.scrollTop = 12000, await frames(3);
  same([five.isConnected, nine.isConnected, document.activeElement === five, texts().filter(text => /^[59] /.test(text))], [true, true, true, ['5 5 0', '9 9 0']]);
  same([shown()[0], Math.round(top(5)), Math.round(top(9)), el.scrollHeight], ['499 499 0', 10 + 5 * 24 - 12000, 10 + 9 * 24 - 12000, all]);
  send(nine, 'pointerup'), five.blur(), el.scrollTop = 12100, await frames(3), same([five.isConnected, nine.isConnected], [false, false]);
  const last = row(500);
  last.focus(), el.scrollTop = 0, await frames(3), same([shown()[0], Math.round(top(500)), el.scrollHeight], ['0 0 0', 10 + 500 * 24, all]), last.blur();
});
test('lazy lists: what holds a gesture, or a drag has started from, stays too, but nothing else', async () => {
  listen();
  const { el, rows } = listed(numbered(1000)), row = id => rows().find(p => +p.textContent.split(' ')[0] === id), at = (el, type, pointerId, clientX) => el.dispatchEvent(new PointerEvent(type, { bubbles: true, pointerId, clientX }));
  await frames(2);
  const [three, five, seven] = [3, 5, 7].map(row), drags = [], g = { _el: five, _down: () => m.claim(g), _up() {} };
  three._drag = d => drags.push(d.$phase), five._gestures = [g], [three, five].forEach(n => n.setPointerCapture = () => {});
  at(three, 'pointerdown', 1, 0), at(five, 'pointerdown', 2, 0), at(three, 'pointermove', 1, 50), el.scrollTop = 12000, await frames(3);
  same([three.isConnected, five.isConnected, seven.isConnected, m.holding(g), m.holding(three)], [true, true, false, true, true]);
  // The drag goes on, and the item that it has come from is still the same.
  at(three, 'pointermove', 1, 60), at(three, 'pointerup', 1, 60), same(drags, [0, 1, 1, 2]), el.scrollTop = 12100, await frames(3), same([three.isConnected, five.isConnected], [false, true]);
  at(five, 'pointercancel', 2, 0), el.scrollTop = 12000, await frames(3), same(five.isConnected, false);
  // What was pressed is replaced while the press goes on.
  const last = row(500), inside = last.appendChild(document.createElement('b'));
  at(inside, 'pointerdown', 3, 0), inside.remove(), el.scrollTop = 0, await frames(3), same(last.isConnected, true), at(last, 'pointerup', 3, 0);
});
const send = (el, type) => el.dispatchEvent(new PointerEvent(type, { bubbles: true, pointerId: 7 }));
test('lazy lists: nothing on the screen moves when only guesses change, and all moves when something above really changes', async () => {
  const { el, set, top, shown } = listed(numbered(2000, id => ({ h: id % 7 ? 20 : 90 })), { height: v => v.h });
  await frames(2), el.scrollTop = 20000, await frames(3);
  const id = +shown()[2].split(' ')[0], at = top(id);
  set(items => items.map(v => ({ ...v }))), same(top(id), at), await frames(3), same(top(id), at);
  // One more above, and one that is on the screen gets higher.
  set(items => [{ id: 5000, h: 50 }, ...items]), await frames(3), same(Math.abs(top(id) - at - 40) < 20, true, `${top(id)} was ${at}`);
  const now = top(id), before = +shown()[0].split(' ')[0];
  set(items => items.map(v => v.id === before ? { ...v, h: v.h + 30 } : v)), same(top(id), now + 30);
});
test('lazy lists: items far smaller than guessed fill the screen at once', async () => {
  const { el, rows } = listed(numbered(3000), { height: () => 1, style: 'height:500px' });
  same(rows().at(-1).getBoundingClientRect().bottom > el.getBoundingClientRect().bottom, true), el.scrollTop = 6000, await frames(3), same(rows().at(-1).getBoundingClientRect().bottom > el.getBoundingClientRect().bottom, true);
});
test('lazy lists: items of no view, of several, and with a layer', async () => {
  const { el, rows, shown } = listed(numbered(600), {
    body: (b, v) => {
      if (v.id % 3 === 0) return void (b._n = document.createComment(''));
      const f = m.template('<p style="flex:none;margin:0;height:20px"> </p><div popover=manual>layer</div>' + (v.id % 3 === 1 ? '<p style="flex:none;margin:0;height:30px"> </p>' : '<!>'), true)();
      b._n = f.firstChild, b._e = f.lastChild, f.querySelector('[popover]')._layer = {}, f.querySelectorAll('p').forEach((p, i) => p.textContent = `${v.id} ${i}`);
    },
  });
  await frames(2);
  // 200 times one of 20 and 30, and one of 20, with gaps of 4.
  const all = 200 * (20 + 30 + 20 + 3 * 4) - 4 + 20;
  for (const at of [0, 3000, 100, all]) {
    el.scrollTop = at, await frames(3);
    const list = shown();
    same([list.length > 3, new Set(rows().map(r => r.textContent)).size === rows().length], [true, true]);
  }
  for (let i = 0; i < all; i += 150) el.scrollTop = i, await frames(1);
  await frames(2), same(Math.abs(el.scrollHeight - all) < 2, true, `${el.scrollHeight}, not ${all}`);
});
test('lazy lists: items that the program adds, moves or removes do so with transitions, but not those that a scroll brings or takes', async () => {
  const slow = { _ease: 'linear', _ms: 5000, _wait: 0 }, fade = { _look: { opacity: 0 }, _motion: slow }, { el, set, rows, top } = listed(numbered(500), { dress: n => { n._enter = n._exit = fade, n._motion = slow } });
  const id = p => +p.textContent.split(' ')[0], playing = () => rows().filter(p => p.getAnimations().length).map(id);
  await frames(3), same(playing(), []), el.scrollTop = 6000, await frames(4), same([rows().filter(p => p.inert).length, playing(), rows().some(p => id(p) === 260)], [0, [], true]);
  set(items => items.filter(v => v.id !== 252)), same(rows().filter(p => p.inert).map(id), [252]), await frames(3);
  // What is behind it, or comes near because of it, moves up or is there, and what is before it stays.
  const moved = playing();
  same([moved.includes(252), moved.includes(253), moved.includes(251), top(251)], [true, true, false, 10 + 251 * 24 - 6000]);
  document.getAnimations().forEach(a => a.finish()), await frames(3), set(items => [...items.slice(0, 255), { id: 1000 }, ...items.slice(255)]), await frames(3);
  same([playing().includes(1000), playing().includes(251), rows().find(p => id(p) === 1000).getAnimations()[0].effect.getKeyframes()[0].opacity], [true, false, '0']);
  // A scroll in the same frame isn't a movement.
  document.getAnimations().forEach(a => a.finish()), await frames(3), el.scrollTop += 100, await frames(3), same(playing(), []);
});
test('lazy lists: nothing listens when the list is gone', async () => {
  const { el } = listed(numbered(500)), real = globalThis.getComputedStyle;
  await frames(2), el.firstChild.remove(), await frames(3);
  let looked = 0;
  globalThis.getComputedStyle = (...a) => (looked++, real(...a)), el.append(document.createElement('div')), el.lastChild.style.height = '900px', el.scrollTop = 50, await frames(3), globalThis.getComputedStyle = real;
  same(looked, 0);
});
