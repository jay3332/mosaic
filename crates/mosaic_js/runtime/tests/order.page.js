// Random programs do the same in the same order as on the specification's model: order.py makes them, and says what must happen.
import * as m from 'mosaic';
import { same, test } from './check.js';
import { program, testClock } from './page.js';
import cases from './order.json';

const { child, start, watch, mount, gone, mark, turn, spot, choose, each, eachKeyed, view, show, refresh, follow, provide, setContext, load, startLoads, service, memo, tried, withArgs, item: itemOf, div } = m;

/**
 * Does with a program what the generator does, but with closures: see README.md for each step. Any cell can be written in the middle of an update here, so
 * conditions and properties are computed only when their own cells are in `d`.
 */
const compile = (comps, log) => {
  const made = comps.map(() => undefined), none = { _v: 0, _subs: undefined };
  const value = (e, env) => {
    const [kind, a, b, c] = e;
    if (kind === 'at') return itemOf(items(b, env), value(a, env));
    if (kind === 'has') return +(value(a, env) < items(b, env).length);
    if (kind === '/') return div(value(a, env), value(b, env));
    if (kind === 'if') return value(value(a, env) ? b : c, env);
    let sum = a;
    for (let i = 2; i < e.length; i += 2) sum += env(e[i]) * e[i + 1];
    return sum % e[0];
  };
  const items = ([n, by, most], env) => { const k = value(n, env); return Array.from({ length: k }, (_, i) => most ? (k + i * by) % most : i) };
  const waits = action => action.some(op => ['wait', 'defer', 'call', 'both', 'join'].includes(op[0]));

  // What all components see: the number from which the shared list is made.
  const makeStore = up => {
    const o = child(up);
    let g = 2;
    o.$g = () => g, o.$put = v => { if (v !== g) g = v, mark(o, 1) };
    return o;
  };

  comps.forEach((c, index) => {
    // Cells and their bits. A name that a `for` binds has a bit too: `names` has these.
    const cells = ['p0', 'p1', ...c.own, 'l0', 'c', 'g'], bound = names => 256 << Object.keys(names).length;
    // A computed value has the bits of what it reads.
    const bit = name => name === 'd0' ? bits(c.computed, {}) : 1 << cells.indexOf(name);
    const bits = (e, names) => {
      const [kind, a, b, c] = e;
      if (kind === 'at' || kind === 'has') return bits(a, names) | bits(b[0], names);
      if (kind === '/') return bits(a, names) | bits(b, names);
      if (kind === 'if') return bits(a, names) | bits(b, names) | bits(c, names);
      let all = 0;
      for (let i = 2; i < e.length; i += 2) all |= names[e[i]] ?? bit(e[i]);
      return all;
    };
    made[index] = (up, p0, p1, on, children) => {
      const o = child(up), cell = { p0, p1, l0: 0 }, named = [];
      c.own.forEach((name, i) => cell[name] = c.state[i]);
      let context, l0, store, d0;
      const root = name => name === 'l0' ? l0._v._tag ? l0._v._0 + 1 : 0 : name === 'c' ? context._v : name === 'g' ? store.$g() : name === 'd0' ? d0() : cell[name];
      const set = (name, v) => { if (name === 'g') store.$put(v); else if (cell[name] !== v) cell[name] = v, mark(o, bit(name)) };
      const step = (op, env) => {
        if (op[0] === 'log') log.push(`${op[1]}=${value(op[2], env)}`);
        else if (op[0] === 'set') set(op[1], value(op[2], env));
        else if (op[0] === 'count') { if (cell[op[1]] < op[2]) set(op[1], cell[op[1]] + 1) }
        else if (op[0] === 'emit') m.emit(o, on?.[op[1]]);
        else if (op[0] === 'start') start(o, steps(op[1], env));
      };
      const steps = function* (action, env, last) {
        if (action[0]?.[0] === 'defer') {
          try {
            yield* steps(action.slice(1), env);
            if (last) yield m.parked;
          } finally { action[0][1].forEach(op => step(op, env)) }
        } else for (const op of action) {
          const [kind, a, b] = op;
          if (kind === 'wait') yield* m.sleep(a);
          else if (kind === 'call') yield* m.call(steps(a, env));
          else if (kind === 'both') yield* m.all([m.begin(o, steps(a, env)), m.begin(o, steps(b, env))]);
          else if (kind === 'join') {
            const t = start(o, steps(a, env));
            if (named[1 - b]) yield* m.join(named[1 - b]), log.push('joined');
            named[b] = t;
          } else step(op, env);
        }
      };
      const run = (action, env) => waits(action) ? start(o, steps(action, env)) : void action.forEach(op => step(op, env));

      if (c.context) context = follow(o, o._scope.c || none, 1, bit('c'));
      if (c.shared) store = follow(o, service(o, 'store', makeStore), 1, bit('g'));
      if (c.computed) d0 = memo(o, bit('d0'), () => value(c.computed, root));
      if (c.load) {
        const [inputs, ms, e, isArgument] = c.load, read = () => value(e, root), reads = inputs.map(name => name === 'd0' ? tried(d0) : () => root(name));
        const call = function* () {
          const given = isArgument && read();
          log.push('load' + index);
          const v = isArgument ? given : read();
          if (ms === null) return v;
          try { yield* m.sleep(ms); return v } finally { log.push('loaded' + index) }
        };
        l0 = load(o, bit('l0'), false, () => reads.map(f => f()), call, (a, b) => a.every((x, i) => x === b[i]));
        if (isArgument) withArgs(l0, read);
        startLoads(o);
      }
      c.mounts.forEach(action => mount(o, () => waits(action) ? start(o, steps(action, root, true)) : run(action, root)));

      // Each of these puts views into `parent`, and gives a function that updates them.
      const deps = (views, names) => views.reduce((all, v) => all | depsOf(v, names), 0);
      const depsOf = (v, names) => {
        const [kind, a, b, c2, d2] = v;
        if (kind === 'text') return bits(a, names);
        if (kind === 'node') return deps(c2, names);
        if (kind === 'if') return bits(a, names) | deps(b, names) | deps(c2, names);
        if (kind === 'for') return bits(a[0], names) | deps(d2, { ...names, [b]: 0 });
        if (kind === 'provide') return bits(a, names) | deps(b, names);
        if (kind === 'slot') return a ? bits(a, names) : 0;
        return b.reduce((all, e) => all | bits(e, names), 0) | (d2 ? deps(d2, names) : 0);
      };
      const all = (views, parent, up, env, names) => { const list = views.map(v => one(v, parent, up, env, names)); return d => list.forEach(f => f(d)) };
      const block = (views, env, names) => b => {
        const f = document.createDocumentFragment();
        b._n = f.appendChild(document.createComment(''));
        const update = all(views, f, b, env, names);
        b._e = f.appendChild(document.createComment(''));
        return update;
      };
      const plain = (views, env, names) => { const make = block(views, env, names); return b => { b._u = make(b) } };
      const one = (v, parent, up, env, names) => {
        const [kind, a, b, c2, d2] = v, uses = depsOf(v, names);
        if (kind === 'text') {
          const n = parent.appendChild(document.createElement('i'));
          n.textContent = value(a, env);
          return d => { if (d & uses) n.textContent = value(a, env) };
        }
        if (kind === 'node') {
          const n = parent.appendChild(document.createElement('div'));
          n.id = a;
          if (b.click) n._click = () => run(b.click, env);
          if (b.appear) mount(up, () => run(b.appear, env), n);
          if (b.disappear) mount(up, () => gone(up, () => run(b.disappear, env)), n);
          return all(c2, n, up, env, names);
        }
        if (kind === 'provide') {
          const p = child(up), holder = provide(p, 'c', value(a, env)), own = bits(a, names), update = all(b, parent, p, env, names);
          return d => { if (d & own) m.upTo(p, d), setContext(holder, value(a, env)); update(d) };
        }
        if (kind === 'use') {
          const slot = d2 && view(plain(d2, env, names)), inside = d2 ? deps(d2, names) : 0, own = bits(b[0], names), own1 = bits(b[1], names);
          let v0 = value(b[0], env), v1 = value(b[1], env);
          const x = made[a](up, v0, v1, c2.map(action => () => run(action, env)), slot);
          m.placeNodes(x, parent, null);
          return d => { if (d & inside) refresh(slot, d); if (d & (own | own1)) m.upTo(x, d), x._p(d & own ? v0 = value(b[0], env) : v0, d & own1 ? v1 = value(b[1], env) : v1) };
        }
        const at = document.createComment(''), place = (make, uses, key) => { const r = spot(up, at, undefined, make, uses, key); parent.append(at); return r };
        if (kind === 'if') {
          const r = place([plain(b, env, names), plain(c2, env, names)]), own = bits(a, names), update = d => choose(r, d & own ? value(a, env) ? 0 : 1 : r._v, d);
          return choose(r, value(a, env) ? 0 : 1, -1), d => { if (d & uses) m.upTo(r, d), update(d) };
        }
        if (kind === 'slot') {
          const r = place(), update = d => show(r, !a || value(a, env) ? children : undefined, d);
          return update(-1), d => { if (d & uses) m.upTo(r, d), update(d) };
        }
        const name = b, mine = bound(names), inner = { ...names, [name]: mine }, loop = c2 ? eachKeyed : each, r = place((b, item) => {
          const update = block(d2, n => n === name ? item : env(n), inner)(b);
          b._u = (d, v) => { if (item !== v) item = v, d |= mine; update(d) };
        }, deps(d2, { ...names, [name]: 0 }), c2 && (x => x)), own = bits(a[0], names);
        let list = items(a, env);
        const update = d => loop(r, d & own ? list = items(a, env) : list, d);
        return update(-1), d => { if (d & uses) m.upTo(r, d), update(d) };
      };
      const n = o._n = document.createElement('div');
      n.id = 'C' + index;
      o._u = all(c.view, n, o, root, {});
      o._p = (a, b) => { const d = (cell.p0 !== (cell.p0 = a) ? 1 : 0) | (cell.p1 !== (cell.p1 = b) ? 2 : 0); m.changed(o, d) };
      c.watches.forEach(([e, action]) => watch(o, () => value(e, root), () => run(action, root)));
      return o;
    };
  });
  return made[0];
};
const picture = n => Array.from(n.children, n => n.localName === 'i' ? n.textContent : `(${[n.id, picture(n)].filter(x => x).join(' ')})`).join(' ');

test('random programs', () => {
  for (const [seed, comps, script, expected] of globalThis.orders || cases) {
    const log = [], time = testClock();
    let stopped = false;
    const go = (i, f) => {
      let end = [], why = '';
      try { f() } catch (e) {
        why = e.stack;
        const [code] = /^(turn\.endless|list\.index|int\.divide_by_zero)(?=:)/.exec(e.message) || [];
        if (!code) throw e;
        stopped = true, end = ['stops: ' + code];
      }
      const [effects, shown] = expected[i], where = `program ${seed}, step ${i}${i ? ' ' + script[i - 1].join(' ') : ''}`;
      same([...log.splice(0), ...end], effects, `${where} ${why}`);
      if (!stopped) same(picture(document.querySelector('#stage')), shown, where + ': what is shown');
    };
    go(0, () => program(up => compile(comps, log)(up, 1, 2)));
    script.forEach(([what, n], i) => go(i + 1, () => {
      if (what === 'advance') return time.advance(n);
      // First the views, and then the services, which have no nodes.
      if (what === 'end') return turn(() => { while (m.top._in.length > m.top._services) m.drop(m.top._in.pop()) }), turn(() => { while (m.top._in.length) m.kill(m.top._in.pop()) });
      const el = Array.from(document.querySelectorAll('#stage *')).filter(n => n._click)[n];
      turn(el._click);
    }));
  }
});
