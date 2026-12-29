// Nothing stays behind of what comes and goes a thousand times.
import * as m from 'mosaic';
import { same, test } from './check.js';
import { frames, listen, page, pause } from './page.js';

const { mark, turn, child, start } = m;
const soon = { _ease: 'linear', _ms: 1, _wait: 0 }, fade = { _look: { opacity: 0 }, _motion: soon };
/** Shows and removes what `make(b)` makes, `times` times, and looks at what is left. */
const cycles = async (make, { times = 1000, after = () => {}, frame = 100, html = '<div><!></div>' } = {}) => {
  let o, shown = false, i = 0;
  page(html, p => {
    o = p;
    const r = m.spot(o, o._n.firstChild, undefined, [make]);
    (o._u = d => m.choose(r, shown ? 0 : 1, d))(-1);
  });
  const run = async times => {
    for (let n = 0; n < times; n++) {
      turn(() => { shown = true, mark(o, 1) }), await after(i, true);
      if (n % frame === 0) await frames(1);
      turn(() => { shown = false, mark(o, 1) }), await after(i++, false);
      if (n % frame === 0) await frames(1);
    }
    await frames(3), await pause(20);
    return input('memory');
  };
  await run(Math.max(times / 10, 30));
  const [nodes, listeners, heap] = await run(20), [nodes2, listeners2, heap2] = await run(times);
  same([nodes2 - nodes < times / 20, listeners2 - listeners < times / 20, heap2 - heap < 150 + times / 20], [true, true, true], `${times} times: nodes ${nodes} ${nodes2}, listeners ${listeners} ${listeners2}, heap ${heap} ${heap2} kB`);
};
const div = html => m.template(`<div style="height:20px;width:50px">${html || 'x'}</div>`)();
const inTurn = (o, f) => m.mount(o, f);

test('left behind: components, handlers, effects', () => cycles(b => {
  let n = 0;
  const o = child(b), el = b._n = o._n = div('<button>a</button><i></i>');
  el.firstChild._click = () => { n++, mark(o, 1) }, m.gone(o, () => n--), m.watch(o, () => n, () => {}), inTurn(o, () => { n = 1, mark(o, 1) }), o._u = () => {};
  m.follow(o, m.surroundings(), 31, 1), m.follow(o, m.sightOf(o), 3, 1), m.follow(o, m.provide(o, 'level', 1), 1, 2);
}, { times: 5000 }));
test('left behind: tasks and timers', async () => {
  await cycles(b => {
    b._n = div();
    const forever = function* () { for (;;) yield* m.sleep(1e6) }, asks = function* () { yield m.wait(done => { const t = setTimeout(done, 1e6); return () => clearTimeout(t) }) };
    for (const f of [forever, asks]) start(b, f());
    m.load(b, 1, false, () => [], () => forever()), m.startLoads(b), b._u = () => {};
  }, { times: 2000 });
  same(m.timers._list.length, 0);
});
test('left behind: sizes, scrolls, wheel and drop', () => cycles(b => {
  const el = b._n = div('<p></p>');
  el.style.overflow = 'auto', m.watchSize(b, el, () => {}), m.watchSize(b, el, () => {}, 1), m.onScroll(el, () => {}), m.onPull(el, () => {}), m.stickToEnd(el), m.onWheel(el, () => {}), m.onDrop(el, () => {}), m.mayClaim(el);
}, { times: 1500, frame: 50 }));
test('left behind: layers, with the focus in them', async () => {
  listen();
  for (const modal of [false, true]) await cycles(b => {
    const el = b._n = m.template(modal ? '<dialog><button>a</button></dialog>' : '<div popover=manual><button>a</button></div>')();
    el._exit = fade, m[modal ? 'openModal' : 'openLayer'](b, el, { _anchor: modal ? 0 : 7, _gap: 0, _dismiss: () => {} }), m.autofocus(el.firstChild);
  }, { times: 300, frame: 20 });
  same([m.layers.length, m.placing._runs], [0, false]);
});
test('left behind: layers that are shown on hovering', async () => {
  listen(), m.on('pointerover', m.onHint);
  const over = el => el.dispatchEvent(new PointerEvent('pointerover', { bubbles: true, pointerType: 'mouse' }));
  await cycles(b => {
    b._n = div(), m.hint(b, b._n, c => { c._n = m.template('<div popover=manual>tip</div>')(), m.openLayer(c, c._n, { _anchor: 7, _gap: 0 }) }), m.mount(b, () => over(b._n));
  }, { times: 1000 });
});
test('left behind: transitions, moves, shared views', async () => {
  await cycles(b => { const el = b._n = div('<i data-leave>a</i>'); el._enter = el._exit = el.firstChild._exit = fade }, { times: 600, frame: 20 });
  await cycles(b => { const el = b._n = div(); el._motion = soon, m.undo(b, m.shareView(el, 'photo', soon)) }, { times: 600, frame: 20 });
  same([m.shared._live.size, m.shared._was, m.shared._gone.size, [...m.stages.values()].filter(x => x).length, m.seen.size, m.entering.size, m.leaving.length], [0, undefined, 0, 0, 0, 0, 0]);
});
test('left behind: canvases and pictures', async () => {
  const image = m.imageFrom([...new TextEncoder().encode('<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"/>')]);
  await cycles(b => {
    const el = b._n = document.createElement('canvas');
    el.style.cssText = 'width:20px;height:20px;display:block', m.drawing(el, c => m.coverWith(c, image, { $x: 0, $y: 0, $width: 8, $height: 8 }));
  }, { times: 300, frame: 20 });
});
test('left behind: `layout`, lazy lists', async () => {
  await cycles(b => { const el = b._n = div('<p></p>'); m.arranging(el, 0, all => ({ $width: 10, $height: all.length })) }, { times: 300, frame: 20 });
  const items = Array.from({ length: 200 }, (_, i) => i);
  await cycles(b => {
    b._n = m.template('<div style="height:50px;overflow:auto"><div style="display:flex;flex-direction:column"></div></div>')();
    const r = m.spot(b, undefined, b._n.firstChild, (c, v) => { c._n = div(v) }, 0);
    m.eachLazy(r, items, 0);
  }, { times: 200, frame: 10 });
});
test('left behind: views as values, and keyed rows', async () => {
  let v;
  await cycles(b => {
    b._n = m.template('<div><!></div>')(), v ||= m.view(c => { c._n = div(), c._u = () => {} });
    m.show(m.spot(b, b._n.firstChild), v, -1);
  }, { times: 2000 });
  same(v._live.size, 0);
  let i = 0;
  await cycles(b => {
    b._n = document.createElement('div');
    const r = m.spot(b, undefined, b._n, (c, x) => { c._n = div(x), c._u = () => {} }, 0, x => x);
    m.eachKeyed(r, [i, i + 1, i + 2], 0), m.eachKeyed(r, [i + 2, i++], 0);
  }, { times: 2000 });
});
test('left behind: text fields', async () => {
  listen();
  await cycles(b => { const el = b._n = document.createElement('input'); el._change = () => {}, el._submit = () => {}, m.setField(el, 'a'), m.autofocus(el) }, { times: 1000 });
});
