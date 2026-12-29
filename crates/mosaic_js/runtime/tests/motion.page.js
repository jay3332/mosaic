// Enter, exit, places among siblings, springs, shared views.
import * as m from 'mosaic';
import { dice, same, test } from './check.js';
import { frames, listen, page, until } from './page.js';

const { mark } = m;
/** A turn, and what the next frame shows after it. */
const turn = f => { m.turn(f), m.playNow() };
const near = (a, b, by, note) => { if (!(Math.abs(a - b) <= by)) throw Error(`${note || ''}: ${a}, not ${b}`) };
const slow = { _ease: 'linear', _ms: 1000, _wait: 0 }, fade = { _look: { opacity: 0 }, _motion: slow }, folding = { ...fade, _collapse: true };
const seek = ms => document.getAnimations().forEach(a => { a.pause(), a.currentTime = ms }), finish = () => document.getAnimations().forEach(a => a.finish());

/** A column of rows of 20px with a gap of 10px. `use(el, v)` sets up each. */
const column = (use, style = '', start = ['a', 'b', 'c']) => {
  let items = start, o;
  const stage = page(`<div style="display:flex;flex-direction:column;gap:10px;width:200px;${style}"></div>`, p => {
    o = p;
    const r = m.spot(o, undefined, o._n, (b, v) => { const n = b._n = document.createElement('p'); n.style.cssText = 'height:20px;flex:none', n.textContent = v, use(n, v), b._u = () => {} }, 0, v => v);
    m.eachKeyed(r, items, 0), o._u = d => m.eachKeyed(r, items, d);
  }), top = v => { const n = Array.from(stage.querySelectorAll('p')).findLast(n => n.textContent === v); return n && n.getBoundingClientRect().top - stage.getBoundingClientRect().top };
  const change = v => { items = v, mark(o, 1) };
  return { stage, set: Object.assign(v => turn(() => change(v)), { items: change }), top, of: v => Array.from(stage.querySelectorAll('p')).filter(n => n.textContent === v) };
};

test('what is there from the start does not enter, what is added does', () => {
  const { set, of } = column(n => n._enter = fade);
  same(document.getAnimations().length, 0), set(['a', 'x', 'b', 'c']), same(document.getAnimations().length, 1);
  seek(250), near(+getComputedStyle(of('x')[0]).opacity, .25, .01), finish(), same(getComputedStyle(of('x')[0]).opacity, '1');
});
test('exit: stays while it goes away, out of the way of the others, and is gone after that', async () => {
  const { set, top, of } = column(n => n._exit = fade);
  set(['a', 'c']);
  const [b] = of('b');
  same([b.inert, top('b'), top('c')], [true, 30, 30]), seek(750), near(+getComputedStyle(b).opacity, .25, .01);
  finish(), await until(() => !b.isConnected), same(top('c'), 30);
});
test('exit with collapse: the others close up', async () => {
  const { set, top, of } = column(n => n._exit = folding);
  set(['a', 'c']), same(top('c'), 60), seek(500), near(top('c'), 45, .6), seek(999), near(top('c'), 30, .6), finish(), await until(() => !of('b').length), same([top('c'), of('c')[0].getBoundingClientRect().bottom - of('a')[0].getBoundingClientRect().top], [30, 50]);
});
test('enter with collapse: the others make room', () => {
  const { set, top } = column(n => n._enter = folding);
  set(['a', 'x', 'b', 'c']), seek(0), near(top('b'), 30, .6), seek(500), near(top('b'), 45, .6), finish(), same(top('b'), 60);
});
test('one that is added again under the same key turns around', async () => {
  const { set, of } = column(n => { n._enter = fade, n._exit = fade });
  set(['a', 'c']), seek(500), set(['a', 'b', 'c']);
  same(of('b').length, 1), near(+getComputedStyle(of('b')[0]).opacity, .5, .05), seek(500), near(+getComputedStyle(of('b')[0]).opacity, .75, .05), finish(), await frames(), same(of('b').length, 1);
});
test('clearing a list whose items leave', async () => {
  const { stage, set, of } = column(n => n._exit = fade);
  set([]), same([stage.querySelectorAll('p').length, of('a')[0].inert], [3, true]), finish(), await until(() => !stage.querySelector('p'));
});
test('exit with the surroundings only when it is said so', async () => {
  let o, shown = true;
  const stage = page('<div><!></div>', p => {
    o = p;
    const r = m.spot(o, o._n.firstChild, undefined, [b => { b._n = m.template('<section><i id=i data-leave></i><i id=j></i></section>')(), b._n.firstChild._exit = fade, b._n.lastChild._exit = fade }]);
    m.choose(r, 0, 0), o._u = d => m.choose(r, shown ? 0 : 1, d);
  });
  turn(() => { shown = false, mark(o, 1) }), same(document.getAnimations().map(a => a.effect.target.id), ['i']), finish(), await until(() => !stage.querySelector('section'));
});
test('less motion: only the opacity', async () => {
  await input('media', { reducedMotion: 'reduce' });
  const { set, of } = column(n => n._enter = { _look: { opacity: 0, transform: 'translateY(50px)' }, _motion: slow, _collapse: true });
  set(['a', 'x', 'b', 'c']), seek(0), same([getComputedStyle(of('x')[0]).opacity, getComputedStyle(of('x')[0]).transform], ['0', 'none']);
  await input('media', { reducedMotion: 'no-preference' });
});

const box = el => { const r = el.getBoundingClientRect(); return [r.x, r.y, r.width, r.height].map(x => Math.round(x * 10) / 10) };
test('exit: painted where it was, whatever its parent does', () => {
  // Centered, in a grid, in a block, in a scroll, from right to left, with margins and limits of size.
  for (const style of [
    'display:flex;flex-direction:column;justify-content:center;height:300px', 'display:flex;gap:10px;justify-content:center;flex-direction:row', 'display:grid;grid-template-columns:repeat(2,1fr);gap:5px', 'display:block',
    'display:grid;place-items:center', 'height:50px;overflow:auto;direction:rtl', 'position:absolute;top:30px;left:20px;border:7px solid;padding:3px 9px', 'display:flex;flex-direction:row;direction:rtl;gap:3px', 'zoom:2',
  ]) {
    const { stage, set, of } = column(n => { n.style.width = '30.5px', n.style.maxWidth = '100px', n.style.margin = style === 'display:block' ? 0 : '4px 2px', n._exit = fade }, style), parent = stage.firstChild;
    parent.scrollTop = 20;
    const [b] = of('b'), before = parent.scrollTop, [px, py] = box(parent), [x, y, w, h] = box(b);
    set(['c']);
    const [qx, qy] = box(parent), [u, v, w2, h2] = box(b);
    same([Math.abs(u - qx - x + px) <= .5, Math.abs(v - qy + parent.scrollTop - y + py - before) <= .5, w2, h2], [true, true, w, h], `${style}: ${[x - px, y - py]}, now ${[u - qx, v - qy]}`), finish();
  }
});
test('exit: from the look of the moment, also when it was still entering', () => {
  const from = { _look: { opacity: 0, transform: 'translate(100px)' }, _motion: slow }, { set, of } = column(n => { n._enter = from, n._exit = { _look: { opacity: 0, transform: 'scale(.5)' }, _motion: slow } });
  set(['a', 'x', 'b', 'c']);
  const [x] = of('x');
  seek(400), set(['a', 'b', 'c']);
  // The one that enters goes on underneath and must not be seen.
  const own = x.getAnimations().at(-1);
  own.pause(), own.currentTime = 0, near(+getComputedStyle(x).opacity, .4, .01), near(new DOMMatrix(getComputedStyle(x).transform).e, 60, .5);
  x.getAnimations()[0].finish(), near(+getComputedStyle(x).opacity, .4, .01), finish();
});
test('exit: what is made and removed before anybody sees it does not exit', () => {
  const { set, of } = column(n => n._exit = fade);
  let o;
  turn(() => {}), set(['a', 'b', 'c', 'x']), same(of('x').length, 1);
  // Two passes in one turn.
  const stage = page('<div><!></div>', p => {
    o = p;
    let n = 0;
    const r = m.spot(o, o._n.firstChild, undefined, [b => { b._n = document.createElement('p'), b._n._exit = fade }]);
    o._u = d => { m.choose(r, n === 1 ? 0 : 1, d) }, m.watch(o, () => n, () => { if (n) n++, mark(o, 1) }), o._go = () => { n = 1, mark(o, 3) };
    o._u(-1);
  });
  same(stage.querySelectorAll('p').length, 0);
});
test('exit: a list that changes twice in one turn: each view goes from where it was seen, and one that was never seen does not exit', async () => {
  let items = ['a', 'b', 'c'], then, o;
  const stage = page('<div></div>', p => {
    o = p;
    const r = m.spot(o, undefined, o._n, (b, v) => { b._n = document.createElement('p'), b._n.style.height = '20px', b._n.textContent = v, b._n._exit = fade, b._u = () => {} }, 0, v => v);
    m.eachKeyed(r, items, 0), o._u = d => { m.eachKeyed(r, items, d), mark(q, d) };
    // The list has changed when this instance is reached, so this changes it again.
    const q = m.child(o);
    q._u = () => {}, m.watch(q, () => items, () => { if (then) items = then, then = undefined, mark(o, 1) });
  }), change = (first, second) => turn(() => { items = first, then = second, mark(o, 1) });
  const seen = () => Array.from(stage.querySelectorAll('p'), p => p.textContent + (p.getBoundingClientRect().top - stage.getBoundingClientRect().top) + (p.inert ? ' goes' : '')).sort();
  await frames(3), change(['b', 'c'], ['c']), same(seen(), ['a0 goes', 'b20 goes', 'c0']), finish(), await frames();
  change(['x', 'c'], ['c']), same(seen(), ['c0']), change(['x', 'c'], ['x']), same(seen(), ['c0 goes', 'x0']), finish();
});
test('exit: worked out once more when the view goes, also from none', async () => {
  let to, runs = 0;
  const { set, of } = column((n, v) => n._goes = () => { runs++, n._exit = to && { _look: { opacity: 0, transform: `translate(${to}px)` }, _motion: slow } });
  set(['a', 'b', 'c']), same(runs, 0);
  turn(() => { to = 40, set.items(['a', 'c']) }), same([runs, of('b').length], [1, 1]);
  seek(500), near(new DOMMatrix(getComputedStyle(of('b')[0]).transform).e, 20, .1), finish(), await until(() => !of('b').length);
  // And back to none.
  turn(() => { to = 0, set.items(['c']) }), same(of('a').length, 0);
});
test('exit: with the surroundings if that is what comes out in the end', () => {
  for (const isAlone of [false, true]) {
    let o, shown = true;
    const stage = page('<div><!></div>', p => {
      o = p;
      const r = m.spot(o, o._n.firstChild, undefined, [b => {
        const n = b._n = m.template('<section><i id=i data-leave></i><div id=l popover=manual data-leave></div></section>')();
        for (const el of n.children) el._exit = { ...fade, _alone: !isAlone }, el._goes = () => el._exit = { ...fade, _alone: isAlone };
        n._exit = fade;
      }]);
      m.choose(r, 0, 0), o._u = d => m.choose(r, shown ? 0 : 1, d);
    }), layer = stage.querySelector('#l');
    layer.showPopover(), turn(() => { shown = false, mark(o, 1) });
    same(document.getAnimations().map(a => a.effect.target.id), isAlone ? [''] : ['', 'i', 'l']), same(layer.matches(':popover-open'), !isAlone), finish();
  }
});
test('exit: several nodes, of which some stay, and one that comes back takes over the one it was', async () => {
  let o, shown = true;
  const stage = page('<div style="display:flex;flex-direction:column"><!></div>', p => {
    o = p;
    const r = m.spot(o, o._n.firstChild, undefined, [b => {
      const n = m.template('<p id=a>a</p><p id=b>b</p><p id=c>c</p>', true)();
      b._n = n.firstChild, b._e = n.lastChild, b._u = () => {};
      for (const el of n.children) el._enter = fade, el.id === 'a' || (el._exit = fade);
      b._e._exit = { ...fade, _collapse: true };
    }]);
    m.choose(r, 0, 0), o._u = d => m.choose(r, shown ? 0 : 1, d);
  }), show = v => turn(() => { shown = v, mark(o, 1) }), ids = () => [...stage.querySelectorAll('p')].map(p => p.id).join('');
  show(false), same(ids(), 'bc'), seek(400), show(true), same(ids(), 'abc');
  const opacity = ['a', 'b', 'c'].map(id => +getComputedStyle(stage.querySelector('#' + id)).opacity);
  near(opacity[0], 0, .05), near(opacity[1], .6, .05), near(opacity[2], .6, .05), finish(), await frames(), same([ids(), stage.querySelector('#c').getBoundingClientRect().height > 10], ['abc', true]);
});
test('nothing enters when a program starts with nodes that are in the page', async () => {
  const stage = page('<p></p>');
  await frames();
  const App = up => {
    const o = m.child(up), n = o._n = m.template('<div><!></div>')();
    const r = m.spot(o, n.firstChild, undefined, [b => { b._n = m.template('<i></i>')(), b._n._enter = fade }]);
    m.withoutAdopted(() => m.choose(r, 0, -1));
    o._u = d => m.choose(r, d & 2 ? 0 : 1, d);
    return o;
  };
  const count = () => stage.querySelector('i').getAnimations().length;
  m.top._in.length = 0, stage.innerHTML = '<div _><!----></div>', await frames(), m.runAdopted(App, stage);
  same([stage.querySelectorAll('i').length, count()], [1, 0]);
  const [o] = m.top._in, set = d => turn(() => m.mark(o, d));
  await frames(3), set(1), set(2), same(count(), 1);
});
test('changes at two levels in one turn: each level enters, exits and moves by itself', () => {
  let outer = ['a', 'b'], inner = ['x', 'y'], o, more;
  const row = m.template('<div style="position:relative;height:40px"></div>'), leaf = m.template('<i style="display:block;height:10px"></i>');
  const stage = page('<section></section>', p => {
    o = p;
    const r = m.spot(o, undefined, o._n, (b, v) => {
      const n = b._n = row(), r1 = m.spot(b, undefined, n, (b, w) => { b._n = leaf(), b._n.id = v + w, b._n._exit = fade, b._n._motion = slow }, 0, w => w);
      n.id = v, n._motion = slow, more?.(n), m.eachKeyed(r1, inner, -1), b._u = d => m.eachKeyed(r1, inner, d);
    }, 1, v => v);
    m.eachKeyed(r, outer, -1), o._u = d => m.eachKeyed(r, outer, d);
  });
  const set = (a, b) => { finish(), turn(() => { outer = a, inner = b, mark(o, 1) }) }, playing = id => [...stage.querySelectorAll('#' + id)].flatMap(n => n.getAnimations().map(a => a.effect.getKeyframes().some(k => 'opacity' in k) ? 'fades' : 'moves'));
  set(['b', 'a'], ['y', 'x']), same(['a', 'b', 'ax', 'ay', 'bx', 'by'].map(playing), Array(6).fill(['moves']));
  set(['b', 'a'], ['y']), same(['a', 'ax', 'ay'].map(playing), [[], ['fades'], []]);
  // The inside changes before what is around it goes.
  more = n => { n._exit = fade }, set([], ['x']), set(['a', 'b', 'c'], ['x', 'y']), set(['b', 'c'], ['x']), same(['a', 'by', 'cy'].map(playing), [['fades'], ['fades'], ['fades']]);
  finish();
});
test('something that has no exit goes in the turn in which its inside has changed', () => {
  let o, open = true, inside = true;
  const stage = page('<section></section>', p => {
    o = p;
    const r = m.spot(o, undefined, o._n, [b => {
      const n = b._n = m.template('<div><!></div>')(), r1 = m.spot(b, n.firstChild, undefined, [b => { b._n = m.template('<i></i>')() }]);
      (b._u = d => m.choose(r1, inside ? 0 : 1, d))(-1);
    }]);
    (o._u = d => { m.choose(r, 0, d), m.choose(r, open ? 0 : 1, d) })(-1);
  });
  turn(() => { open = inside = false, mark(o, 1) }), same(stage.firstChild.childElementCount, 0);
});
test('random changes at two levels while transitions run: the right views are there, and nothing stays behind', async () => {
  const row = m.template('<div><b></b><!></div>'), leaf = m.template('<i></i>');
  for (let seed = 1; seed < 40; seed++) {
    const { below, pick, chance } = dice(seed), styles = { _enter: fade, _exit: pick([fade, folding]), _motion: slow }, places = [];
    const dress = n => { for (const name in styles) if (chance(.5)) n[name] = styles[name]; if (n._exit && chance(.3)) n.dataset.leave = ''; return n };
    const random = names => names.filter(() => chance(.6)).sort(() => below(3) - 1);
    let o, outer = random(['a', 'b', 'c', 'd']), inner = {}, open = true;
    const change = () => { for (const a of 'abcd') if (!inner[a] || chance(.4)) inner[a] = random(['w', 'x', 'y', 'z']) };
    change();
    const stage = page('<section><!><u></u></section>', p => {
      o = p;
      const r = m.spot(o, o._n.firstChild, undefined, (b, v) => {
        const n = b._n = dress(row()), r0 = m.spot(b, n.lastChild, undefined, [b => { b._n = dress(leaf()), b._n.id = v + 'if' }]);
        const r1 = m.spot(b, undefined, n.firstChild, (b, w) => { b._n = dress(leaf()), b._n.id = v + w }, 0, w => w);
        n.id = v, places.push(r0, r1), (b._u = d => { m.eachKeyed(r1, inner[v], d), m.choose(r0, open ? 0 : 1, d) })(-1);
      }, 1, v => v);
      // What is inside may change before what is around it, and the other way round.
      places.push(r), (o._u = d => { if (chance(.5)) m.eachBlock(r, d); m.eachKeyed(r, outer, d) })(-1);
    }), section = stage.firstChild;
    const there = n => [...n.children].filter(n => !n._leaves).map(n => n.id || n.localName);
    for (let step = 0; step < 12; step++) {
      if (chance(.3)) await frames(1);
      if (chance(.2)) finish(), await frames(1);
      // Some turns follow each other within a frame.
      const shown = chance(.7);
      (shown ? turn : m.turn)(() => { if (chance(.7)) outer = random(['a', 'b', 'c', 'd']); change(), open = chance(.5), mark(o, 1) });
      same(there(section), [...outer, 'u'], `seed ${seed}, step ${step}`);
      for (const n of section.children) if (!n._leaves && n.id) same([there(n.firstChild), there(n).slice(1)], [inner[n.id].map(w => n.id + w), open ? [n.id + 'if'] : []], `seed ${seed}, step ${step}, ${n.id}`);
      if (shown) same([[...m.stages.values()].some(x => x), m.seen.size, m.entering.size, m.leaving.length], [false, 0, 0, 0]);
    }
    for (let i = 0; i < 3; i++) finish(), await frames(1);
    same([section.querySelectorAll('[inert]').length, places.filter(r => r._path >= 0 && [...r._leaving?.values() ?? []].flat().some(n => n?.isConnected)).length, section.children.length], [0, 0, outer.length + 1], `seed ${seed}`);
  }
});
test('one that comes back while only something in it was leaving', async () => {
  const { set, of } = column(n => { n._enter = fade, n.append(Object.assign(document.createElement('i'), { _exit: fade })), n.lastChild.dataset.leave = '' });
  set(['a', 'c']), same(of('b').length, 1), set(['a', 'b', 'c']), same([of('b').length, of('b')[0].inert], [1, false]), finish();
});
test('one that comes back without `enter` is there at once', async () => {
  const { set, of } = column(n => n._exit = fade);
  set(['a', 'c']), seek(400), set(['a', 'b', 'c']), same([of('b').length, getComputedStyle(of('b')[0]).opacity], [1, '1']);
});
test('enter: not when the view around it is just as new', async () => {
  const times = [];
  let o, a = false, b = false;
  const stage = page('<div><!></div>', p => {
    o = p;
    const inner = b => { b._n = document.createElement('p'), b._n._enter = fade };
    const r = m.spot(o, o._n.firstChild, undefined, [x => {
      const n = x._n = m.template('<section><!></section>')(), s = m.spot(x, n.firstChild, undefined, [inner], 2);
      n._enter = fade, (x._u = d => m.choose(s, b ? 0 : 1, d))(-1);
    }], 2);
    o._u = d => m.choose(r, a ? 0 : 1, d);
  }), playing = () => document.getAnimations().filter(a => !a.finished.done).map(a => a.effect.target.localName), together = (x, y) => m.turn(() => { a = x, b = y, mark(o, 3) }), set = (x, y) => { together(x, y), m.playNow() };
  await frames(), set(true, true), same(playing(), ['section']), set(false, false);
  // Both in one frame, though in two turns.
  await frames(), together(true, false), set(true, true), same(playing(), ['section']), set(true, false), await frames(), set(true, true), same(playing(), ['section', 'p']), finish();
});
test('enter: not on the first screen, also what `mount` adds to it', async () => {
  document.querySelector('#stage')?.remove();
  const stage = document.body.appendChild(document.createElement('div'));
  stage.id = 'stage';
  let shown = false, o, r;
  m.top._in.slice().forEach(m.kill), m.top._in = [];
  m.run(up => {
    o = m.child(up), o._n = m.template('<div><!></div>')();
    r = m.spot(o, o._n.firstChild, undefined, [b => { b._n = document.createElement('p'), b._n._enter = fade }]);
    m.mount(o, () => { shown = true, mark(o, 1) }), (o._u = d => m.choose(r, shown ? 0 : 1, d))(-1);
    return o;
  }, stage);
  same([stage.querySelectorAll('p').length, document.getAnimations().length], [1, 0]);
  await frames(), turn(() => { shown = false, mark(o, 1) }), turn(() => { shown = true, mark(o, 1) }), same(document.getAnimations().length, 1), finish();
});
test('collapse: padding, borders, limits and weights, in a column and in a row', () => {
  for (const row of [false, true]) for (const more of ['', 'padding:8px;border:2px solid', row ? 'min-width:40px' : 'min-height:40px', 'flex:1 1 0', 'margin:0']) {
    const { stage, set, of } = column(n => { n.style.cssText = `width:20px;height:20px;box-sizing:border-box;margin:0;flex:none;${more}`, n._enter = n._exit = folding, n.textContent = n.textContent && ''; n.textContent = '' }, row ? 'flex-direction:row;width:300px' : 'height:300px');
    const items = () => [...stage.querySelectorAll('p')], at = () => box(items().at(-1))[row ? 0 : 1] - box(items()[0])[row ? 0 : 1];
    const far = at();
    set(['a', 'x', 'b', 'c']), finish();
    const further = at(), way = [];
    set(['a', 'b', 'c']);
    for (const t of [0, 250, 500, 750, 999.9]) seek(t), way.push(at());
    const steps = way.map((x, i) => Math.abs(x - (further + (far - further) * [0, .25, .5, .75, 1][i])));
    // Browsers draw no border thinner than a pixel.
    same(steps.every(x => x < (more.includes('flex') ? 40 : more.includes('border') ? 2.1 : 1)), true, `exit, ${row}, ${more}: ${way}, from ${further} to ${far}`);
    finish(), document.getAnimations().length;
  }
});
test('the focus and the pointer leave what goes away', async () => {
  listen();
  const { set, of } = column(n => { n.tabIndex = 0, n._exit = fade });
  of('b')[0].focus(), same(document.activeElement.textContent, 'b'), set(['a', 'c']), same([document.activeElement === document.body, m.isHere(of('b')[0])], [true, false]), finish();
});
test('exit: a layer inside does not stay behind', async () => {
  let o, shown = true, layer;
  const stage = page('<div><!></div>', p => {
    o = p;
    const r = m.spot(o, o._n.firstChild, undefined, [b => {
      const n = b._n = m.template('<section><div popover=manual style="display:flex">a</div><div popover=manual data-leave style="display:flex">b</div></section>')();
      n._exit = fade, n.lastChild._exit = fade;
      for (const l of n.children) m.openLayer(b, l, { _anchor: 7, _gap: 0 });
    }]);
    m.choose(r, 0, 0), o._u = d => m.choose(r, shown ? 0 : 1, d);
  });
  same([...stage.querySelectorAll('[popover]')].map(l => l.matches(':popover-open')), [true, true]);
  turn(() => { shown = false, mark(o, 1) }), same([[...stage.querySelectorAll('[popover]')].map(l => l.matches(':popover-open')), m.layers.length], [[false, true], 0]), finish(), await until(() => !stage.querySelector('section'));
});
test('enter and exit: many at once lay out the page a few times, not once for each', async () => {
  const items = Array.from({ length: 200 }, (_, i) => 'r' + i), { set } = column(n => { n._enter = n._exit = folding, n._motion = slow }, '', items);
  await frames(3);
  // Out, back while that runs, out again, and in.
  for (const list of [[], items, items.slice(50), [], items]) {
    const before = await input('layouts');
    set(list), near(await input('layouts') - before, 4, 4, 'layouts');
  }
  finish();
});
test('many turns in one frame count as one change, from what was there in the last frame', async () => {
  const { stage, set, top, of } = column(n => { n._enter = n._exit = fade, n._motion = slow }, '', ['a', 'b', 'c', 'd']), once = v => m.turn(() => set.items(v));
  const before = await input('layouts');
  // x is never seen, d comes back, and the others end up where the last turn puts them.
  for (const list of [['d', 'a', 'b', 'c'], ['x', 'a', 'b', 'c'], ['b'], ['c', 'b', 'a', 'd'], ['c', 'b', 'd']]) once(list);
  near(await input('layouts') - before, 3, 3, 'layouts'), m.playNow(), seek(0);
  same([top('b'), of('x').length, of('a').length, of('a')[0].inert, stage.querySelectorAll('p').length], [30, 0, 1, true, 4]);
  // It is another view in the place of the one that was there, which nobody can tell.
  same(+getComputedStyle(of('d')[0]).opacity, 1), finish(), await frames(), same([...stage.querySelectorAll('p')].map(p => p.textContent), ['c', 'b', 'd']);
});
test('what changes while a frame is made is right in that frame', async () => {
  const { set, of } = column(n => { n._enter = n._exit = fade, n._motion = slow });
  const seen = await new Promise(done => requestAnimationFrame(() => {
    const { port1, port2 } = new MessageChannel;
    // This comes after the frame was painted.
    port1.onmessage = () => done([of('x')[0], of('b')[0], of('c')[0]].map(n => n.getAnimations().length)), port2.postMessage(0);
    m.turn(() => set.items(['c', 'a', 'x']));
  }));
  same(seen, [1, 1, 1]), finish();
});
test('nothing moves where nobody can see it, but what is above and changes its size does', async () => {
  const names = Array.from({ length: 400 }, (_, i) => 'r' + i), { set, of, top } = column(n => { n._enter = n._exit = fade, n._motion = slow }, '', names);
  const moving = () => new Set(document.getAnimations().map(a => a.effect.target.textContent));
  set(names.slice(1)), near(moving().size, 2 * innerHeight / 30, 3), same([moving().has('r1'), moving().has('r300')], [true, false]), finish(), await frames();
  set(names.filter(v => v !== 'r300' && v !== 'r0')), same([of('r300').length, moving().size], [0, 0]);
  // From far away to where it is seen.
  set(['r350', ...names.slice(1, 300)]), same([moving().has('r350'), moving().has('r1')], [true, true]), seek(0), same(top('r350') > 9000, true), finish();
  const all = column(n => { n._enter = n._exit = folding }, '', names), scroll = window.scrollY;
  document.querySelector('#stage').style.marginTop = '-6000px', all.set(names.filter(v => v !== 'r3' && v !== 'r390')), same([all.of('r3').length, all.of('r390').length], [1, 0]), finish();
});
test('less motion: all but the opacity is at its end at once', async () => {
  await input('media', { reducedMotion: 'reduce' });
  const out = { _look: { opacity: 0, transform: 'translate(50px)' }, _motion: slow }, slide = { _look: { transform: 'translate(50px)' }, _motion: slow };
  const { set, of } = column((n, v) => n._exit = v === 'a' ? slide : out), [a] = of('a'), [b] = of('b');
  set(['c']), await frames(), same([a.isConnected, new DOMMatrix(getComputedStyle(b).transform).e], [false, 50]), seek(500), near(+getComputedStyle(b).opacity, .5, .01), finish();
  await input('media', { reducedMotion: 'no-preference' });
});
test('animate: moving among siblings', () => {
  const { set, top } = column(n => n._motion = slow);
  set(['c', 'a', 'b']), seek(0), same([top('c'), top('a'), top('b')], [60, 0, 30]), seek(500), same([top('c'), top('a'), top('b')], [30, 15, 45]);
  // Another change on the way: from where they are now.
  set(['a', 'b', 'c']), seek(0), near(top('c'), 30, .6), near(top('a'), 15, .6), finish(), same([top('a'), top('c')], [0, 60]);
});
test('animate: a neighbor that is added pushes', () => {
  const { set, top } = column(n => n._motion = slow);
  set(['x', 'a', 'b', 'c']), seek(0), same([top('x'), top('a')], [0, 0]), seek(500), same(top('a'), 15), finish(), same(top('a'), 30);
});

test('springs: the movement, by its equation', () => {
  for (const [k, c, mass, speed] of [[200, 10, 1, 0], [200, 10, 1, 5], [100, 20, 1, 0], [100, 60, 1, 2], [50, 14.142, 2, -3]]) {
    // Small steps of x'' = (k (1 - x) - c x') / m.
    const f = m.spring([k, c, mass], speed);
    let x = 0, v = speed;
    for (let i = 0; i < 20000; i++) {
      const a = (k * (1 - x) - c * v) / mass, mid = v + a * .00005, xm = x + v * .00005;
      v += (k * (1 - xm) - c * mid) / mass * .0001, x += mid * .0001;
      if (i % 2000 === 1999) near(f((i + 1) * .0001), x, 1e-3, `spring ${[k, c, mass, speed]} at ${(i + 1) * .0001}`);
    }
  }
  const e = m.easingOf(m.spring([200, 20, 1], 0));
  same([CSS.supports('transition-timing-function', e._ease), e._ms > 300 && e._ms < 1000], [true, true]);
});
test('springs: an interrupted movement goes on with its speed', async () => {
  const motion = { ...m.easingOf(m.spring([100, 12, 1], 0)), _wait: 0, _spring: [100, 12, 1] }, { set, of } = column(n => n._motion = motion, 'gap:100px');
  set(['c', 'a', 'b']);
  const [c] = of('c');
  await until(() => c._gliding);
  // It stays where it was after 80 ms: on a slow machine it could already be on its way back in the next frame, and on a quick one not have begun.
  c._gliding._animation.pause(), c._gliding._animation.currentTime = 80;
  Object.defineProperty(c._gliding, '_start', { get: () => document.timeline.currentTime - 80 });
  await frames();
  set(['a', 'b', 'c']);
  // It was going up: it goes on that way before it turns around.
  if (!(c._gliding._f(.02) < 0)) throw Error('no speed was kept: ' + c._gliding._f(.02));
});
test('springs: interrupted CSS transitions', async () => {
  m.on('transitionrun', m.onTransition);
  const f = m.easingOf(m.spring([100, 12, 1], 0)), stage = page(`<div id=t style="width:100px;transition:width ${f._ms}ms ${f._ease}"></div>`, o => { o._n._motion = { ...f, _wait: 0, _spring: [100, 12, 1] } }), [el] = stage.children;
  await frames(), el.style.width = '300px', await frames(), await until(() => el.offsetWidth > 140);
  el.style.width = '100px', await until(() => el._runs.width._way[0] < 0);
  const old = el._runs.width;
  same([old._way[0] < -40, old._f(.02) < 0], [true, true]);
});

test('shared: a view moves between places with the same name', () => {
  let where = 0, o;
  const stage = page('<div style="position:relative;height:300px"></div>', p => {
    o = p;
    const place = (left, size) => b => {
      const n = b._n = m.template(`<i style="position:absolute;left:${left}px;top:0;width:${size}px;height:${size}px"></i>`)();
      m.undo(b, m.shareView(n, 'photo', slow));
    }, r = m.spot(o, undefined, o._n, [place(0, 50), place(200, 100)]);
    m.choose(r, 0, 0), o._u = d => m.choose(r, where, d);
  }), box = () => { const r = stage.querySelector('i').getBoundingClientRect(); return [r.x, r.width] };
  turn(() => { where = 1, mark(o, 1) }), same(document.getAnimations().length, 1), seek(0), same(box(), [0, 50]), seek(500), same(box(), [100, 75]), finish(), same(box(), [200, 100]);
  turn(() => { mark(o, 1) }), same([document.getAnimations().length, m.shared._live.size, m.shared._was], [0, 1, undefined]);
});
/** Two places, and in each a photo or none, with a name. */
const photos = (names, more) => {
  let shows = [0, undefined], o;
  const stage = page('<div style="position:relative;height:300px"><!><!></div>', p => {
    o = p;
    const place = left => b => {
      const n = b._n = m.template(`<i style="position:absolute;left:${left}px;top:0;width:50px;height:50px"></i>`)(), name = shows[left / 100];
      more?.(n), m.undo(b, m.shareView(n, name, slow));
    }, at = [o._n.firstChild, o._n.lastChild].map((at, i) => m.spot(o, at, undefined, [place(i * 100), place(i * 100), place(i * 100)]));
    (o._u = d => at.forEach((r, i) => m.choose(r, shows[i] === undefined ? 9 : names.indexOf(shows[i]), d)))(-1);
  });
  return { stage, set: (...v) => turn(() => { shows = v, mark(o, 1) }), xs: () => [...stage.querySelectorAll('i')].map(n => Math.round(n.getBoundingClientRect().x) - (getComputedStyle(n).visibility === 'hidden' ? 1000 : 0)) };
};
test('shared: only one that is removed is linked', async () => {
  // A second one with the name of one that stays.
  const { set, xs } = photos(['s', 't', '']);
  set('s', undefined), await frames(), set('s', 's'), same([xs(), document.getAnimations().length], [[0, 100], 0]), set('s', undefined), same(xs(), [0]);
  // Two without a name.
  await frames(), set('', undefined), await frames(), set(undefined, ''), same([xs(), document.getAnimations().length], [[100], 0]);
  await frames(), set('s', undefined), await frames(), set(undefined, 's'), seek(0), same(xs(), [0]), finish(), same([xs(), m.shared._live.size], [[100], 1]);
  // Another name isn't linked.
  await frames(), set('t', undefined), same(document.getAnimations().length, 0);
});
test('shared: neither of the two enters or exits', async () => {
  const { set, xs, stage } = photos(['s', 't', ''], n => { n._enter = n._exit = fade });
  set('s', undefined), finish(), await frames(3), same(xs(), [0]), set(undefined, 's'), same([stage.querySelectorAll('i').length, document.getAnimations().length], [1, 1]), seek(0), same([xs(), getComputedStyle(stage.querySelector('i')).opacity], [[0], '1']), finish();
  // Without the name it does both.
  await frames(), set('t', undefined), same(stage.querySelectorAll('i').length, 2), finish(), await until(() => stage.querySelectorAll('i').length === 1);
});
test('shared: a new name for a view that stays', async () => {
  let o, name = 's', stop;
  page('<i style="display:block"></i>', p => { o = p, m.undo(o, () => stop()), stop = m.shareView(o._n, name, slow), o._u = () => { stop(), stop = m.shareView(o._n, name, slow) } });
  await frames(), turn(() => { name = 't', mark(o, 1) }), same([document.getAnimations().length, [...m.shared._live.values()]], [0, ['t']]);
});
test('from right to left: a view that stays on the screen does not seem to move', () => {
  document.dir = 'rtl';
  let items = ['a', 'b'], o;
  const stage = page('<div style="display:inline-flex;gap:10px"></div>', p => {
    o = p;
    const r = m.spot(o, undefined, o._n, (b, v) => { const n = b._n = document.createElement('p'); n.style.cssText = 'width:30px;height:20px;flex:none', n._motion = slow, n.id = v, b._u = () => {} }, 0, v => v);
    m.eachKeyed(r, items, 0), o._u = d => m.eachKeyed(r, items, d);
  });
  turn(() => { items = ['a', 'b', 'c'], mark(o, 1) }), same(document.getAnimations().length, 0);
  turn(() => { items = ['c', 'a', 'b'], mark(o, 1) }), same(document.getAnimations().length, 3), finish(), document.dir = '';
});
test('motions and transitions that the program computes', () => {
  same(m.motionOf({ _tag: 0 }), { _ease: 'linear', _ms: 0, _wait: 0, _spring: undefined });
  same(m.motionOf({ _tag: 3, _0: 4, _1: 200, _2: 10 }), { _ease: 'steps(4)', _ms: 200, _wait: 10, _spring: undefined });
  same(m.motionOf({ _tag: 3, _0: 0, _1: 200, _2: 0 })._ms, 0);
  // Each part has its own, or that for all, or none.
  const steps = { _tag: 3, _0: 4, _1: 200, _2: 10 };
  const color = { $color: steps }, all = { $all: steps, $color: { _tag: 0 } };
  same([0, 2].flatMap(i => [m.motionOf(all, i)._ms, m.motionOf(color, i)._ms, m.motionOf({}, i)._ms]), [200, 0, 0, 0, 200, 0]);
  same(m.motionsOf(color, slow, 5)._parts.map(p => [p._ms, p._wait]), [0, 1, 2, 3].map(i => i === 2 ? [200, 15] : [slow._ms, slow._wait + 5]));
  const both = { ...slow, _parts: [slow, slow, slow, { ...slow, _ms: 100 }] }, view = document.body.appendChild(document.createElement('i'));
  same(m.playParts(view, { opacity: 0, transform: 'scale(.5)' }, {}, both, {}).map(a => [['transform', 'opacity'].filter(name => name in a.effect.getKeyframes()[0]).join(), a.effect.getTiming().duration]), [['transform', 1000], ['opacity', 100]]);
  same(m.playParts(view, { opacity: 0, transform: 'scale(.5)' }, {}, slow, {}).length, 1), view.remove();
  const t = m.transitionOf({ $opacity: 0, $scale: .9, $offset_x: { $length: 4, $part: .5 }, $offset_y: { $length: 0, $part: 0 }, $rotate: 0, $motion: undefined, $delay: 50, $collapse: false, $with_parent: true }, slow);
  same([t._look.opacity, t._motion._wait, t._collapse], [0, 50, false]);
  const el = document.body.appendChild(document.createElement('i'));
  el.style.cssText = 'display:block;width:20px', el.animate([t._look, {}], 1000).pause(), same(getComputedStyle(el).transform, 'matrix(0.9, 0, 0, 0.9, 14, 0)');
  el.style.cssText = 'opacity:.5;--fade:.5', el.animate([m.transitionOf({ ...t, $opacity: .5, $scale: 1, $offset_x: { $length: 0, $part: 0 }, $offset_y: { $length: 0, $part: 0 }, $rotate: 0, $delay: 0 }, slow)._look, {}], 1000).pause(), same(getComputedStyle(el).opacity, '0.25'), el.remove();
});
