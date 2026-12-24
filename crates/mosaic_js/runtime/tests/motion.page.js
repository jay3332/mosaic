// Enter, exit, places among siblings, springs, shared views.
import * as m from 'mosaic';
import { same, test } from './check.js';
import { frames, page, until } from './page.js';

const { mark, turn } = m;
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
  return { stage, set: v => turn(() => { items = v, mark(o, 1) }), top, of: v => Array.from(stage.querySelectorAll('p')).filter(n => n.textContent === v) };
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
  await until(() => c._gliding._animation.currentTime > 80);
  set(['a', 'b', 'c']);
  // It was going up: it goes on that way before it turns around.
  if (!(c._gliding._f(.02) < 0)) throw Error('no speed was kept: ' + c._gliding._f(.02));
});
test('springs: interrupted CSS transitions', async () => {
  m.on('transitionrun', m.onTransition);
  const f = m.easingOf(m.spring([100, 12, 1], 0)), stage = page(`<div id=t style="width:100px;transition:width ${f._ms}ms ${f._ease}"></div>`, o => { o._n._motion = { ...f, _wait: 0, _spring: [100, 12, 1] } }), [el] = stage.children;
  await frames(), el.style.width = '300px', await frames(), await until(() => el.offsetWidth > 140);
  el.style.width = '100px', await until(() => el._runs.width._to[0] === 100);
  const old = el._runs.width;
  same([old._to, old._f(.02) < 0], [[100], true]);
});

test('shared: a view moves between places with the same name', () => {
  let where = 0, o;
  const stage = page('<div style="position:relative;height:300px"></div>', p => {
    o = p;
    const place = (left, size) => b => {
      const n = b._n = m.template(`<i style="position:absolute;left:${left}px;top:0;width:${size}px;height:${size}px"></i>`)();
      n._motion = slow, m.gone(b, m.shareView(n, 'photo'));
    }, r = m.spot(o, undefined, o._n, [place(0, 50), place(200, 100)]);
    m.choose(r, 0, 0), o._u = d => m.choose(r, where, d);
  }), box = () => { const r = stage.querySelector('i').getBoundingClientRect(); return [r.x, r.width] };
  turn(() => { where = 1, mark(o, 1) }), same(document.getAnimations().length, 1), seek(0), same(box(), [0, 50]), seek(500), same(box(), [100, 75]), finish(), same(box(), [200, 100]);
  turn(() => { mark(o, 1) }), same([document.getAnimations().length, m.shared._live.size, m.shared._was.size], [0, 1, 0]);
});
test('motions and transitions that the program computes', () => {
  same(m.motionOf({ _tag: 0 }), { _ease: 'linear', _ms: 0, _wait: 0, _spring: undefined });
  const t = m.transitionOf({ $opacity: 0, $scale: .9, $offset_x: 4, $offset_y: 0, $rotate: 0, $motion: undefined, $delay: 50, $collapse: false, $with_parent: true }, slow);
  same([t._look.opacity, t._motion._wait, t._deep], [0, 50, true]);
  const el = document.body.appendChild(document.createElement('i'));
  el.style.display = 'block', el.animate([t._look, {}], 1000).pause(), same(getComputedStyle(el).transform, 'matrix(0.9, 0, 0, 0.9, 4, 0)'), el.remove();
});
