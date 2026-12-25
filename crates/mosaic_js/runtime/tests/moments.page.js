// What a test with `motion: true` sees on the way: `settle`, `shown`, `bounds`, `drag` with a time, and `advance`.
import * as m from 'mosaic';
import { same, stops, test } from './check.js';
import { listen } from './page.js';

const near = (a, b, by, note) => { if (!(Math.abs(a - b) <= by)) throw Error(`${note || ''}: ${a}, not ${b}`) };
const slow = { _ease: 'linear', _ms: 160, _wait: 0, _spring: undefined }, fade = { _look: { opacity: 0 }, _motion: slow };
const moments = (name, f) => test(name, () => {
  m.emptyInside();
  listen();
  f();
});
/** A window with this HTML, whose settings are set by `use(o, element)`. */
const show = (moves, html, use) => {
  let o;
  const view = m.renderTest(m.child(m.top), up => {
    m.setAround('motion', moves);
    return () => {
      o = m.child(up);
      o._n = m.template(html)();
      use?.(o, o._n);
      return o;
    };
  }, [400, 300]);
  return { view, el: view._el.firstChild, turn: f => { m.turn(f), m.rest() } };
};
const clock = () => m.child(m.top), advance = (o, ms) => m.advance(o, 0, ms);
/** A column of rows of 20px. */
const column = (moves, use) => {
  let items = ['a', 'b', 'c'], o;
  const page = show(moves, '<div style="display:flex;flex-direction:column;width:200px"></div>', (p, el) => {
    o = p;
    const r = m.spot(o, undefined, el, (b, v) => {
      const n = b._n = document.createElement('p');
      n.style.cssText = 'height:20px;flex:none;margin:0', n.textContent = v, use(n), b._u = () => {};
    }, 0, v => v);
    m.eachKeyed(r, items, 0), o._u = d => m.eachKeyed(r, items, d);
  });
  return { ...page, set: list => page.turn(() => { items = list, m.mark(o, 1) }), of: v => [...page.el.children].findLast(n => n.textContent === v) };
};

moments('a transition goes by the clock', () => {
  const o = clock(), { view, el, turn } = show(true, '<div style="width:100px;height:20px;transition:width 160ms linear"></div>');
  advance(o, 0), turn(() => { el.style.width = '200px' });
  same([m.shownOf(el).$box.$width, m.boundsOf(el).$width], [100, 200]);
  advance(o, 40), near(m.shownOf(el).$box.$width, 125, .1);
  advance(o, 40), near(m.shownOf(el).$box.$width, 150, .1), same(m.boundsOf(el).$width, 200);
  // Looking at rest has changed nothing. One that turns around goes on from where it is.
  near(m.shownOf(el).$box.$width, 150, .1), turn(() => { el.style.width = '100px' }), near(m.shownOf(el).$box.$width, 150, .1);
  m.settleAll(view), same([m.shownOf(el).$box.$width, m.onTheirWay().length], [100, 0]);
});
moments('without motion all is at the end at once', () => {
  const o = clock(), { el, turn } = show(false, '<div style="width:100px;height:20px;transition:width 160ms linear"></div>');
  advance(o, 0), turn(() => { el.style.width = '200px' }), same([m.shownOf(el).$box.$width, document.getAnimations().length], [200, 0]);
});
moments('enter, exit and those beside it', () => {
  const o = clock(), { view, set, of } = column(true, n => { n._enter = fade, n._exit = fade, n._motion = slow });
  same([m.shownOf(of('a')).$opacity, m.onTheirWay().length], [1, 0]);
  set(['a', 'x', 'b', 'c']), advance(o, 40), near(m.shownOf(of('x')).$opacity, .25, .01), near(m.shownOf(of('b')).$box.$y, 25, .1), same(m.boundsOf(of('b')).$y, 40);
  m.settleAll(view), same([m.shownOf(of('x')).$opacity, m.shownOf(of('b')).$box.$y], [1, 40]);
  const x = of('x');
  set(['a', 'b', 'c']), advance(o, 120), near(m.shownOf(x).$opacity, .25, .01), same(m.boundsOf(of('b')).$y, 20);
  advance(o, 40), same(x.isConnected, false), stops(() => m.shownOf(x), 'removed');
});
moments('scale and turns', () => {
  const o = clock(), { el, turn } = show(true, '<div style="width:100px;height:100px;opacity:.5;transition:scale 160ms linear,rotate 160ms linear"><i style="opacity:.5"></i></div>');
  turn(() => { el.style.scale = 2, el.style.rotate = '90deg' }), advance(o, 80);
  const now = m.shownOf(el);
  near(now.$scale, 1.5, .001), near(now.$rotate, 45, .001), same([now.$opacity, m.shownOf(el.firstChild).$opacity], [.5, .25]);
});
moments('less motion leaves the opacity', () => {
  m.setAround('reduced_motion', true);
  const o = clock(), look = { _look: { opacity: 0, transform: 'translateY(50px)' }, _motion: slow }, { set, of } = column(true, n => n._enter = look);
  set(['a', 'x', 'b', 'c']), advance(o, 80), near(m.shownOf(of('x')).$opacity, .5, .01), same(m.shownOf(of('x')).$box.$y, 20);
  m.setAround('reduced_motion', undefined), m.followMedia();
});
moments('a drag that takes time has a speed', () => {
  const o = clock(), told = [], { el } = show(true, '<div style="width:100px;height:100px"></div>', (_, el) => { el._drag = e => told.push(e) });
  advance(o, 0), m.dragBy(el, { $x: 100, $y: 0 }, 200);
  same(o._moved, 200), near(told.at(-1).$velocity.$x, 500, 5);
});
moments('finding inside of a view', () => {
  const { el } = show(false, '<div><button aria-label="Save"></button><div role="group" aria-label="Answers"><button aria-label="Save"></button><p data-text>a</p></div><p data-text>empty</p></div>');
  const [button, group] = ['button', 'group'].map(role => m.ROLES.indexOf(role)), [, answers, empty] = el.children;
  same(m.findWithin(answers, button, 'Save') === answers.firstChild, true), same(m.findAllWithin(answers, button).length, 1);
  // The view itself isn't inside of it.
  same(m.findAllWithin(answers, group).length, 0);
  stops(() => m.findWithin(answers, button, 'Send'), 'there is no button "Send" in this group "Answers". In it are:\n  button "Save"\n  text "a"');
  stops(() => m.findWithin(empty, button, ''), 'there is no button in this text "empty". Nothing is in it');
});
moments('what never ends is no reason to wait', () => {
  const { view, el } = show(true, '<div style="width:10px;height:10px;animation:moments-turn 100ms linear infinite"></div>');
  document.head.insertAdjacentHTML('beforeend', '<style>@keyframes moments-turn{to{rotate:360deg}}</style>');
  m.rest(), m.settleAll(view), same(document.getAnimations().length, 1), m.passTime(25), near(m.shownOf(el).$rotate, 90, .01);
});
moments('one that takes too long', () => {
  const { view, el, turn } = show(true, '<button style="width:10px;transition:width 20s linear">Slow</button>');
  turn(() => { el.style.width = '20px' }), stops(() => m.settleAll(view), 'after 10s, something still moves: the button');
});
