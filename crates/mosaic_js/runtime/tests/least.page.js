// without WATCH, ASYNC, TASKS, SETTLE, MOUNT, FIRST, SHARED, PLACES, SPRING, COLLAPSE, MOTIONS, LAYER, STACK, HINT, MODAL, DISMISS, POINTER, FOCUS, GROUP, ROUTER, DEV
// Programs that use little: what is left out must not be missing.
import * as m from 'mosaic';
import { same, test } from './check.js';
import { program } from './page.js';

const { turn, mark, child, template, spot, choose, eachKeyed, show, view, refresh, gone } = m, box = template('<div></div>'), line = template('<p> </p>');
let log = [];
const taken = () => { const l = log; log = []; return l };

test('state that `disappear` writes, for what comes before and after', () => {
  let set;
  const stage = program(up => {
    const o = child(up), n = o._n = template('<div><p> </p><!><p> </p></div>')(), first = n.firstChild.firstChild, last = n.lastChild.firstChild;
    let open = true, left = 0;
    const r = spot(o, n.childNodes[1], undefined, [b => { b._n = line(), gone(b, () => { left++, mark(o, 2) }) }]);
    (o._u = d => { if (d & 2) first.data = 'a' + left; if (d & 1) choose(r, open ? 0 : 1, d); if (d & 2) last.data = 'z' + left })(-1);
    set = v => { open = v, mark(o, 1) };
    return o;
  });
  same(stage.textContent, 'a0 z0'), turn(set, false), same(stage.textContent, 'a1z1'), turn(set, true), same(stage.textContent, 'a1 z1'), turn(set, false), same(stage.textContent, 'a2z2');
});
test('an event that a child sends in `disappear`', () => {
  let set, shown = [1, 2, 3], count = 0;
  const stage = program(up => {
    const o = child(up), n = o._n = template('<div><b> </b><!></div>')(), t = n.firstChild.firstChild, r = spot(o, n.lastChild, undefined, (b, v) => {
      b._n = line(), b._n.firstChild.data = v, gone(b, () => { count++, mark(o, 2) });
    }, 0, v => v);
    (o._u = d => { if (d & 2) t.data = count; if (d & 1) eachKeyed(r, shown, d) })(-1);
    set = v => { shown = v, mark(o, 1) };
    return o;
  });
  turn(set, [2]), same(stage.textContent, '22'), turn(set, []), same(stage.textContent, '3');
});
test('blocks, components and views without any of the parts', () => {
  let set, word = 'a', on = true;
  const stage = program(up => {
    const o = child(up), n = o._n = box(), r = spot(o, undefined, n), v = view(b => { const t = (b._n = line()).firstChild; t.data = word, b._u = d => { if (d & 1) t.data = word } });
    show(r, v, -1), o._u = d => { if (d & 1) refresh(v, d); if (d & 2) show(r, on ? v : undefined, d) };
    set = (w, s) => { word = w, on = s, mark(o, 3) };
    return o;
  });
  turn(set, 'b', true), same(stage.textContent, 'b'), turn(set, 'c', false), same(stage.textContent, ''), turn(set, 'd', true), same(stage.textContent, 'd');
});
