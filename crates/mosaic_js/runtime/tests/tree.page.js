// Instances, blocks and turns: runtime.md, sections 1 to 4.
import * as m from 'mosaic';
import { dice, same, stops, test } from './check.js';
import { program as begin } from './page.js';
import { reserved } from '../names.js';

const { top, turn, mark, child, template, spot, choose, each, eachKeyed, view, viewWith, show, refresh, placeNodes, put, start, watch, load, gone, mount, follow, provide, serve, service, changed, watchSize } = m;
/** Removes an instance, and what it does last runs at once. Between turns, nobody else sees to that. */
const kill = o => { m.kill(o), m.endRemoved() };
let log = [];
const program = make => begin(up => { log = []; return make(up) });
const taken = () => { const l = log; log = []; return l };
const text = () => document.querySelector('#stage').textContent;
const box = template('<div></div>'), line = template('<p> </p>');
/** A component that tells about everything that happens to it. */
const Noisy = (up, name, inside) => {
  const o = child(up);
  log.push('+' + name);
  mount(o, () => log.push('mount ' + name));
  const n = o._n = box();
  mount(o, () => log.push('appear ' + name), n);
  gone(o, () => log.push('disappear ' + name));
  start(o, function* () { try { yield* m.sleep(1e6) } finally { log.push('cancel ' + name) } }());
  inside?.(o, n);
  return o;
};

test('creating and removing an instance: order of effects', () => {
  let show, set;
  const stage = program(up => {
    const o = child(up), n = o._n = box(), r = spot(o, null, n, [b => {
      const a = Noisy(b, 'a', (o, n) => { put(n, Noisy(o, 'a1'), null), put(n, Noisy(o, 'a2'), null) });
      b._n = a._n;
    }]);
    show = true;
    set = v => { show = v, mark(o, 1) };
    choose(r, show ? 0 : 1, 0);
    o._u = d => { if (d & 1) choose(r, show ? 0 : 1, d) };
    return o;
  });
  same(taken(), ['+a', '+a1', '+a2', 'mount a', 'appear a', 'mount a1', 'appear a1', 'mount a2', 'appear a2']);
  turn(set, false);
  same(taken(), ['cancel a2', 'disappear a2', 'cancel a1', 'disappear a1', 'cancel a', 'disappear a']);
  same(stage.innerHTML, '<div></div>');
});

test('a finished mount runs its defers after tasks and disappear', () => {
  let set;
  program(up => {
    const o = child(up), n = o._n = box(), r = spot(o, null, n, [b => {
      const c = child(b);
      mount(c, () => start(c, function* () { try { log.push('mount'); yield m.parked } finally { log.push('defer') } }()));
      mount(c, () => { start(c, function* () { try { yield* m.sleep(1e6) } finally { log.push('task 1') } }()), start(c, function* () { try { yield* m.sleep(1e6) } finally { log.push('task 2') } }()) });
      c._n = b._n = box();
      gone(c, () => log.push('disappear'));
    }]);
    choose(r, 0, 0);
    set = () => mark(o, 1);
    o._u = d => choose(r, 1, d);
    return o;
  });
  same(taken(), ['mount']);
  turn(set);
  same(taken(), ['task 2', 'task 1', 'disappear', 'defer']);
});

test('if: the same branch updates, another replaces', () => {
  let set, made = 0;
  const stage = program(up => {
    const o = child(up), n = o._n = box(), r = spot(0, null, n, [(b, v) => {
      const n = b._n = line(), t = n.firstChild;
      made++;
      t.data = v;
      b._u = (d, w) => { if (v !== w) t.data = v = w };
    }, b => { b._n = line(), b._n.firstChild.data = 'none' }]);
    let value;
    choose(r, value !== undefined ? 0 : 1, 0, value);
    set = v => { value = v, mark(o, 1) };
    o._u = d => { if (d & 1) choose(r, value !== undefined ? 0 : 1, d, value) };
    return o;
  });
  same(text(), 'none');
  turn(set, 'a'), same(text(), 'a');
  const p = stage.querySelector('p');
  turn(set, 'b'), same([text(), made, stage.querySelector('p') === p], ['b', 1, true]);
  turn(set, undefined), same(text(), 'none');
});

test('the old block still has its own values when it is removed', () => {
  let set;
  program(up => {
    const o = child(up), n = o._n = box(), r = spot(o, null, n, [(b, v) => {
      b._n = box();
      gone(b, () => log.push('bye ' + v));
      b._u = (d, w) => { v = w };
    }]);
    let value = 'x';
    const update = d => choose(r, value ? 0 : 1, d, value);
    update(0), set = v => { value = v, mark(o, 1) }, o._u = update;
    return o;
  });
  turn(set, 'y'), turn(set, ''), same(taken(), ['bye y']);
});

test('nodes of several blocks beside each other', () => {
  const state = { a: 0, b: 0, list: [] };
  let update;
  const T = template('<i>1</i><!><i>2</i><!><!>', true), two = template('<b>x</b><b>y</b>', true);
  const stage = program(up => {
    const o = child(up), f = T(), n1 = o._n = f.firstChild, m1 = n1.nextSibling, make = b => { const f = two(); b._n = f.firstChild, b._e = f.lastChild };
    const r1 = spot(0, m1, null, [make]), m2 = r1._at.nextSibling.nextSibling, r2 = spot(0, m2, null, (b, v) => { b._n = line(), b._n.firstChild.data = v }, 0, v => v), m3 = r2._at.nextSibling, r3 = spot(0, m3, null, [make]);
    o._e = m3;
    update = d => { choose(r1, state.a ? 0 : 1, d), eachKeyed(r2, state.list, d), choose(r3, state.b ? 0 : 1, d) };
    update(0), o._u = update;
    return o;
  });
  const html = () => stage.innerHTML.replace(/<!---->|<\/?[ip]>/g, '');
  const set = s => { Object.assign(state, s), turn(mark, stage.root, 1) };
  same(html(), '12'), set({ b: 1 }), same(html(), '12<b>x</b><b>y</b>'), set({ list: [5, 6] }), same(html(), '1256<b>x</b><b>y</b>');
  set({ a: 1, list: [6, 7, 5] }), same(html(), '1<b>x</b><b>y</b>2675<b>x</b><b>y</b>'), set({ a: 0, b: 0, list: [] }), same(html(), '12');
});

// Keyed `for` against a model that finds partners one by one, as runtime.md says it.
const listProgram = (sole, owners) => {
  let items = [], changes = 0, serial = 0;
  const live = new Map, T = template(sole ? '<div></div>' : '<div><i></i><!><i></i></div>');
  const stage = program(up => {
    const o = child(up), n = o._n = T(), r = spot(owners && o, sole ? null : n.childNodes[1], sole ? n : null, (b, v) => {
      const id = ++serial, n = b._n = line(), t = n.firstChild;
      const text = () => t.data = `${v.key}:${v.text}#${id} `;
      log.push('+' + id), text();
      if (owners) {
        const c = child(b);
        c._n = n;
        gone(c, () => log.push('-' + id));
      }
      b._u = (d, w) => { v = w, changes++, text() };
    }, 0, v => v.key);
    eachKeyed(r, items, 0);
    o._u = d => { if (d & 1) eachKeyed(r, items, d) };
    return o;
  });
  return { stage, set(next) { items = next, turn(mark, stage.root, 1) }, texts: () => Array.from(stage.querySelectorAll('p'), p => p.textContent.trim()) };
};
for (const [sole, owners] of [[true, false], [false, false], [true, true], [false, true]]) test(`for with keys: thousands of random edits (${sole ? 'alone' : 'between others'}${owners ? ', with components' : ''})`, () => {
  const { below, chance, pick } = dice(sole * 2 + owners + 7), { stage, set, texts } = listProgram(sole, owners);
  let model = [], items = [], serial = 0, edits = 0, wrong = 0;
  for (let round = 0; round < 2500; round++) {
    items = items.slice();
    const duplicates = round % 5 === 0;
    for (let n = 1 + below(4); n--;) {
      const i = below(items.length + 1), what = below(9);
      if (what < 2) items.splice(i, 0, ...Array.from({ length: 1 + below(4) }, () => ({ key: duplicates && items.length ? pick(items).key : 'k' + ++edits, text: 'new' })));
      else if (what === 2) items.splice(i, below(4));
      else if (what === 3 && items.length > 1) { const j = below(items.length), k = below(items.length); [items[j], items[k]] = [items[k], items[j]] }
      else if (what === 4 && items.length) items.splice(below(items.length), 0, ...items.splice(below(items.length), 1));
      else if (what === 5 && items.length) { const j = below(items.length); items[j] = { ...items[j], text: 't' + round } }
      else if (what === 6 && chance(.2)) items.reverse();
      else if (what === 7 && chance(.1)) items = [];
      else if (what === 8 && chance(.2)) items.sort(() => below(3) - 1);
    }
    while (items.length > 40) items.splice(below(items.length), 5);
    // The model: the n-th item with a key belongs to the n-th block with it.
    const old = model.slice(), next = items.map(v => {
      const i = old.findIndex(b => b && b.key === v.key), found = i < 0 ? undefined : old[i];
      if (found) old[i] = undefined;
      return { key: v.key, text: v.text, id: found?.id };
    });
    const removed = old.filter(b => b).map(b => '-' + b.id).reverse(), added = [];
    next.forEach(b => { if (!b.id) b.id = ++serial, added.push('+' + b.id) });
    const before = new Map(Array.from(stage.querySelectorAll('p'), p => [p.textContent.trim().split('#')[1], p]));
    set(items);
    same(texts(), next.map(b => `${b.key}:${b.text}#${b.id}`), 'round ' + round);
    same(taken(), owners ? [...removed, ...added] : added, 'effects of round ' + round);
    stage.querySelectorAll('p').forEach(p => { const id = p.textContent.trim().split('#')[1]; if (before.has(id) && before.get(id) !== p) wrong++ });
    model = next;
  }
  same(wrong, 0);
});

test('for with keys moves few nodes', () => {
  const { stage, set, texts } = listProgram(true, false), items = Array.from({ length: 100 }, (_, key) => ({ key, text: '' }));
  set(items);
  const moves = next => {
    const seen = new MutationObserver(() => {});
    seen.observe(stage, { childList: true, subtree: true });
    set(next);
    const n = seen.takeRecords().filter(r => r.addedNodes.length).length;
    seen.disconnect();
    return n;
  };
  const swapped = items.slice();
  [swapped[1], swapped[98]] = [swapped[98], swapped[1]];
  same(moves(swapped), 2), same(moves(items), 2);
  same(moves([...items.slice(1), items[0]]), 1), same(moves(items), 1), same(moves(items.toReversed()), 99);
  same(texts()[0], '99:#100'), taken();
});

test('for without keys: the position is the identity', () => {
  let items = [], serial = 0;
  const stage = program(up => {
    const o = child(up), n = o._n = box(), r = spot(0, null, n, (b, v, i) => {
      const id = ++serial, t = (b._n = line()).firstChild, text = () => t.data = `${i}${v}#${id} `;
      text(), b._u = (d, w) => { v = w, text() };
    }, 0);
    each(r, items, 0), o._u = d => each(r, items, d);
    return o;
  });
  const set = v => { items = v, turn(mark, stage.root, 1); return text().trim() };
  same(set(['a', 'b', 'c']), '0a#1 1b#2 2c#3'), same(set(['b', 'c']), '0b#1 1c#2'), same(set(['b', 'x', 'y']), '0b#1 1x#2 2y#4'), same(set([]), '');
});

test('View values: update with the parent that wrote them, live where they are shown', () => {
  let set, open;
  const stage = program(up => {
    const o = child(up);
    let word = 'a', shown = true;
    // A component that shows its children, twice when asked.
    const Card = (up, children, twice) => {
      const o = child(up), n = o._n = box(), r1 = spot(o, n.appendChild(document.createComment('')), null), r2 = spot(o, n.appendChild(document.createComment('')), null);
      const update = d => { show(r1, children, d), show(r2, twice ? children : undefined, d) };
      update(0), o._u = update;
      o._p = v => { if (v !== twice) twice = v, changed(o, 1) };
      return o;
    };
    const children = view(b => {
      const t = (b._n = line()).firstChild;
      t.data = word, log.push('made');
      b._u = d => { if (d & 1) t.data = word };
    });
    const card = Card(o, children, false);
    o._n = card._n, o._e = card._e;
    set = v => { word = v, mark(o, 1) }, open = v => { shown = v, mark(o, 2) };
    o._u = d => { if (d & 2) card._p(shown === 'twice'); if (d & 1) refresh(children, d) };
    return o;
  });
  same([text(), taken()], ['a', ['made']]);
  turn(set, 'b'), same(text(), 'b');
  turn(open, 'twice'), same([text(), taken()], ['bb', ['made']]);
  turn(set, 'c'), same(text(), 'cc');
  turn(open, 'once'), same(text(), 'c'), turn(set, 'd'), same(text(), 'd');
});

test('View values with parameters', () => {
  let give;
  const stage = program(up => {
    const o = child(up), n = o._n = box(), r = spot(o, null, n);
    let serial = 0;
    const row = view((b, v) => { const t = (b._n = line()).firstChild, id = ++serial, text = () => t.data = v + '#' + id; text(), b._u = (d, w) => { v = w, text() } }), other = view(b => { b._n = line() });
    let value = viewWith(row, 1);
    show(r, value, 0);
    give = v => { value = v && (v === 'other' ? other : viewWith(row, v)), mark(o, 1) }, o._u = d => show(r, value, d);
    return o;
  });
  same(text(), '1#1'), turn(give, 2), same(text(), '2#1'), turn(give, 'other'), same(text(), ' '), turn(give, undefined), same(text(), ''), turn(give, 3), same(text(), '3#2');
});

test('parents update before children, each at most once', () => {
  let act;
  program(up => {
    const Child = (up, name, v) => {
      const o = child(up);
      let own = 0;
      o._n = line();
      o._u = d => log.push(`${name} ${v}${own}`);
      o._p = w => { let d = 0; if (v !== w) v = w, d = 1; changed(o, d) };
      o._own = () => { own++, mark(o, 2) };
      return o;
    };
    const o = child(up), n = o._n = box(), a = Child(o, 'a', 0), b = Child(o, 'b', 0), a1 = Child(a, 'a1', 0);
    let v = 0;
    n.append(a._n, b._n, a1._n);
    act = which => { if (which & 1) v++, mark(o, 1); if (which & 2) a._own(); if (which & 4) b._own(); if (which & 8) a1._own() };
    o._u = d => { log.push('parent'), a._p(v), b._p(0) };
    return o;
  });
  turn(act, 15), same(taken(), ['parent', 'a 11', 'a1 01', 'b 01']), turn(act, 1), same(taken(), ['parent', 'a 22'.replace('22', '21')]), turn(act, 8), same(taken(), ['a1 02']);
});

test('watches: order, no run at creation, cancelling, triggering each other', () => {
  let a = 0, b = 0, o, inner;
  program(up => {
    o = child(up), o._n = box();
    watch(o, () => a, () => start(o, function* () { try { log.push('a' + a); yield* m.sleep(1e6); log.push('never') } finally { log.push('end') } }()));
    watch(o, () => a + b, () => { log.push('sum ' + (a + b)); if (b < 3) b++, mark(o, 2), mark(inner, 1) });
    inner = child(o), inner._n = o._n, watch(inner, () => b, () => { log.push('b' + b) });
    return o;
  });
  same(taken(), []);
  turn(() => { a = 1, mark(o, 1) }), same(taken(), ['a1', 'sum 1', 'b1', 'sum 2', 'b2', 'sum 3', 'b3', 'sum 4']);
  turn(() => { a = 2, mark(o, 1) }), same(taken(), ['end', 'a2', 'sum 5']);
  turn(() => { a = 3, mark(o, 1), a = 2 }), same(taken(), []);
});

test('watches: structural comparison, and endless ones stop the program', () => {
  let list = [1], n = 0, o;
  program(up => {
    o = child(up), o._n = box();
    watch(o, () => list, () => { log.push('list') }, (a, b) => m.sameList(a, b, Object.is));
    watch(o, () => n, () => { n++, mark(o, 1) });
    return o;
  });
  turn(() => { list = [1], mark(o, 2) }), same(taken(), []);
  turn(() => { list = [2], mark(o, 2) }), same(taken(), ['list']);
  n = 1;
  stops(() => turn(mark, o, 1), 'turn.endless');
  same(n, 101);
  turn(() => log.push('still alive')), same(taken(), []);
});
test('a chain of 99 rounds is fine', () => {
  let n = 0, o;
  program(up => { o = child(up), o._n = box(), watch(o, () => n, () => { if (n < 99) n++, mark(o, 1) }); return o });
  turn(() => { n = 1, mark(o, 1) }), same(n, 99);
});

test('views update only when nothing is left to start', () => {
  let a = 0, o;
  program(up => {
    o = child(up), o._n = box(), o._u = () => log.push('view ' + a);
    watch(o, () => a, () => { log.push('watch ' + a); if (a < 3) a++, mark(o, 1) });
    return o;
  });
  turn(() => { a = 1, mark(o, 1) }), same(taken(), ['watch 1', 'watch 2', 'watch 3', 'view 3']);
});
test('a watch on a property runs after the views gave it a new value', () => {
  let a = 0, o;
  program(up => {
    o = child(up), o._n = box();
    const c = child(o);
    let v = a;
    c._u = () => log.push('child ' + v), c._n = o._n, watch(c, () => v, () => { log.push('watch ' + v) });
    o._u = () => { log.push('parent'); if (v !== a) v = a, changed(c, 1) };
    return o;
  });
  turn(() => { a = 1, mark(o, 1) }), same(taken(), ['parent', 'child 1', 'watch 1']);
});

test('computed cells run again only when what they read has changed', () => {
  let a = 1, b = 1, sum, o;
  program(up => { o = child(up), o._n = box(), sum = m.memo(o, 1, () => { log.push('sum'); return a * 10 }), sum(), o._u = () => log.push([sum(), sum(), b]); return o });
  same(taken(), ['sum']), turn(() => { b = 2, mark(o, 2) }), same(taken(), [[10, 10, 2]]);
  turn(() => { a = 2, mark(o, 1), log.push(sum()), a = 3, log.push(sum()) }), same(taken(), ['sum', 20, 'sum', 30, 'sum', [30, 30, 2]]);
});

test('a value that nobody asks for is not computed', () => {
  let n = 1;
  const share = m.whenAsked(() => { log.push('share'); return m.div(10, n - 3) });
  same([taken(), share(), share(), taken()], [[], -5, -5, ['share']]);
  n = 3, share(true), same(taken(), []), n = 5, share(true);
  same([share(), share(), taken()], [5, 5, ['share']]);
});

test('contexts and services reach what is below, and services live as long as their provider', () => {
  let set, count, hide, holder, svc;
  program(up => {
    const o = child(up), n = o._n = box();
    let color = 'red', shown = true;
    const p = child(o);
    holder = provide(p, 'color', color);
    serve(p, { counter: up => (svc = Object.assign(child(up), { _value: 0, _add() { this._value++, mark(this, 1) } }), gone(svc, () => log.push('service gone')), svc) });
    const r = spot(p, null, n, [b => {
      const c = child(b), t = (b._n = c._n = line()).firstChild, ctx = follow(c, c._scope.color, 1, 1), s = follow(c, service(c, 'counter'), 1, 2), text = () => t.data = ctx._v + s._value;
      text(), c._u = d => { log.push('update'), text() };
    }]);
    choose(r, 0, 0);
    set = v => { color = v, mark(o, 1) }, hide = () => { shown = false, mark(o, 2) }, o._u = d => { if (d & 1) m.setContext(holder, color); if (d & 2) choose(r, shown ? 0 : 1, d) };
    return o;
  });
  same(text(), 'red0'), turn(set, 'blue'), same([text(), taken()], ['blue0', ['update']]), turn(set, 'blue'), same(taken(), []);
  turn(() => svc._add()), same([text(), taken()], ['blue1', ['update']]);
  turn(hide), same([svc._subs.size, holder._subs.size], [0, 0]), turn(() => svc._add()), same(taken(), []);
  kill(top._in[0]), same(taken(), ['service gone']);
});
test('a default service is made once, when it is first needed', () => {
  let made = 0;
  const make = up => Object.assign(child(up), { _id: ++made });
  program(up => { const o = child(up), a = child(o); o._n = box(), log.push(service(a, 's', make)._id, service(o, 's', make)._id); return o });
  same([taken(), made], [[1, 1], 1]);
});

test('services stand after those that they use and before the windows, whoever gives them, and end in one turn from the last to the first', () => {
  for (let seed = 0; seed < 60; seed++) {
    const { below, pick, chance } = dice(seed), names = [...'abcdef'], uses = {}, wanted = [], done = new Set;
    // Each uses some of those that follow it, and one that is given may use the one that it stands for.
    names.forEach((name, i) => { uses[name] = names.slice(i + 1).filter(() => chance(.4)) });
    const given = names.filter(() => chance(.4)), around = given.filter(() => chance(.5));
    const place = (name, isOuter) => {
      const id = isOuter ? name + ' by default' : name;
      if (done.has(id)) return;
      done.add(id);
      if (!isOuter && around.includes(name)) place(name, true);
      uses[name].forEach(n => place(n));
      wanted.push(id);
    };
    const make = (name, isOuter) => up => {
      const o = child(up), id = isOuter ? name + ' by default' : name;
      if (!isOuter && around.includes(name)) service(o, name, make(name, true));
      uses[name].forEach(n => service(o, n, make(n)));
      o._name = id, gone(o, () => log.push([id, m.now._pass]));
      return o;
    };
    const given_too = Object.fromEntries(given.map(name => [name, make(name)])), first = pick(names), second = pick(names);
    // In a test, what `with` gives belongs to what `render` makes, and there can be several of those.
    const isInTest = chance(.5);
    let home = top, root;
    begin(up => {
      log = [];
      if (isInTest) m.newHome(home = up = child(top));
      serve(home, given_too), root = child(up), root._n = box(), root._name = 'window', service(root, first, make(first));
      return root;
    });
    place(first), turn(() => service(root, second, make(second))), place(second);
    same([home._in.map(o => o._name ?? o._in.at(-1)._name), home._services], [[...wanted, 'window'], wanted.length], `seed ${seed}`);
    turn(() => { while (home._in.length) kill(home._in.pop()) });
    same(log.map(l => l[0]), wanted.toReversed(), `seed ${seed}`), same(new Set(log.map(l => l[1])).size, 1);
    if (isInTest) top._in.length = 0;
  }
});
test('views update in tree order: what is in a child comes before what follows it', () => {
  let act;
  program(up => {
    const o = child(up), n = o._n = box(), log2 = name => log.push(name), cells = {};
    let a = 0;
    // Each has something that comes and goes, for itself, and says so.
    const Part = (up, name, children) => {
      const c = child(up), n = c._n = box();
      let on = 0, given = 0;
      const r0 = spot(c, undefined, n.appendChild(box()), [b => { b._n = box(), log2('+' + name), gone(b, () => log2('-' + name)) }]);
      if (children) put(n, children(c), null);
      const r1 = spot(c, undefined, n.appendChild(box()), [b => { b._n = box(), log2('+' + name + ' end') }]);
      cells[name] = () => { on ^= 1, mark(c, 1) };
      c._p = v => changed(c, given === (given = v) ? 0 : 2);
      (c._u = d => { choose(r0, on ? 0 : 1, d), choose(r1, on + given ? 0 : 1, d) })(-1);
      return c;
    };
    const p1 = Part(o, 'p1', c => Part(c, 'p2')), list = [1, 2, 3], p5 = [];
    const r0 = spot(o, undefined, n.appendChild(box()), (b, v) => {
      b._n = box();
      const p = p5[v] = Part(b, 'item' + v), r = spot(b, undefined, b._n.appendChild(box()), [b => { b._n = box(), log2('+after ' + v) }]);
      (b._u = d => choose(r, a ? 0 : 1, d))(-1);
    }, 1);
    each(r0, list, -1);
    const p3 = Part(o, 'p3'), r1 = spot(o, undefined, n.appendChild(box()), [b => { b._n = box(), log2('+last') }]);
    o._u = d => { if (d & 1) p1._p(a), each(r0, list, d), p3._p(a), choose(r1, a ? 0 : 1, d) };
    act = (...names) => { names.forEach(name => cells[name]()), a ^= 1, mark(o, 1) };
    return o;
  });
  turn(act, 'p3', 'item2', 'item1', 'p2'), same(taken(), ['+p2', '+p2 end', '+p1 end', '+item1', '+item1 end', '+after 1', '+item2', '+item2 end', '+after 2', '+after 3', '+p3', '+p3 end', '+last']);
  turn(act, 'item3'), same(taken(), ['+item3', '+item3 end']);
});

test('events in the middle of a turn run after it', () => {
  let o;
  program(up => { o = child(up), o._n = box(), o._u = () => { log.push('view'), turn(() => log.push('later')), log.push('view done') }; return o });
  turn(() => { log.push('a'), turn(() => log.push('b')), mark(o, 1) }), same(taken(), ['a', 'view', 'view done', 'b', 'later']);
});
test('an exception stops the program for good', () => {
  let o, n = 0;
  program(up => { o = child(up), o._n = box(); return o });
  stops(() => turn(() => m.stop('boom')), 'boom'), turn(() => n++), same(n, 0);
});
test('mount: in tree order, also for what it makes, not for what is gone', () => {
  let open = false, o, r;
  program(up => {
    o = child(up);
    const n = o._n = box();
    r = spot(o, null, n, [b => { b._n = Noisy(b, 'x')._n }]);
    mount(o, () => { log.push('open'), open = true, mark(o, 1) });
    o._u = d => choose(r, open ? 0 : 1, d);
    return o;
  });
  same(taken(), ['open', '+x', 'mount x', 'appear x']);
  turn(() => { open = false, mark(o, 1) }), taken();
  // Made and removed in the same turn.
  watch(o, () => open, () => {});
  turn(() => { const c = child(o); mount(c, () => log.push('no')), kill(c), o._in.pop() }), same(taken(), []);
});

test('an event of an instance that is removed is not heard', () => {
  let o, heard = 0, c;
  program(up => {
    o = child(up), o._n = document.createElement('div');
    const r = spot(o, undefined, o._n, [b => { c = child(b), c._n = b._n = document.createElement('p'), gone(b, () => m.emit(c, () => heard++)) }]);
    let shown = true;
    o.$close = () => { shown = false, mark(o, 1) }, (o._u = d => choose(r, shown ? 0 : 1, d))(-1);
    return o;
  });
  m.emit(c, () => heard++), m.emit(c, undefined), same(heard, 1), turn(o.$close), same(heard, 1);
});

test('what is removed before it could appear does not disappear', () => {
  let open = false, quick = false;
  const o = program(up => {
    const o = child(up), n = o._n = box(), r = spot(o, undefined, n, [b => {
      const n1 = b._n = box();
      mount(b, () => log.push('appear'), n1), mount(b, () => gone(b, () => log.push('disappear')), n1), gone(b, () => log.push('gone'));
      // Its size is known before it appears.
      watchSize(b, n1, () => { if (quick) open = false, mark(o, 1) }, 1);
    }]);
    o._u = d => choose(r, open ? 0 : 1, d);
    return o;
  }).root;
  const set = v => turn(() => { open = v, mark(o, 1) });
  set(true), same(taken(), ['appear']);
  set(false), same(taken(), ['disappear', 'gone']);
  quick = true, set(true), same([taken(), open], [['gone'], false]);
});

test('arguments of a slot reach places inside of what it shows', () => {
  let give;
  program(up => {
    const o = child(up), n = o._n = box(), r = spot(o, null, n);
    // slot(a, b) => { if a > 1 { "more" }; for i in [1, 2] { "$i$b" } }
    const v = view((b, args) => {
      const f = template('<i><!><!></i>')(), r0 = spot(b, f.firstChild, undefined, [b => { b._n = line(), b._n.firstChild.data = 'more' }]), r1 = spot(b, f.lastChild, undefined, (b, i) => {
        const t = (b._n = line()).firstChild;
        (b._u = () => { t.data = i + args[1] })();
      }, 1), list = [1, 2];
      b._n = f, (b._u = (d, v) => { args = v, choose(r0, args[0] > 1 ? 0 : 1, d), each(r1, list, d) })(-1, args);
    });
    show(r, viewWith(v, [1, 'a']), 0), give = args => { o._args = args, mark(o, 1) }, o._u = d => show(r, viewWith(v, o._args), d);
    return o;
  });
  same(text(), '1a2a'), turn(give, [1, 'b']), same(text(), '1b2b'), turn(give, [2, 'c']), same(text(), 'more1c2c');
});

// What a row keeps when it is moved.
const movable = html => {
  let items = ['a', 'b', 'c', 'd'], o;
  const stage = program(up => {
    o = child(up);
    const r = spot(o, undefined, o._n = box(), (b, v) => { b._n = template(html)(), b._n.dataset.key = v, b._u = () => {} }, 0, v => v);
    eachKeyed(r, items, 0), o._u = d => eachKeyed(r, items, d);
    return o;
  });
  return { stage, set: v => turn(() => { items = v, mark(o, 1) }), row: v => stage.querySelector(`[data-key=${v}]`), order: () => Array.from(stage.firstChild.children, n => n.dataset.key).join('') };
};
test('rows that move keep the focus, the selection and what is scrolled', () => {
  const { set, row, order } = movable('<p><input value=hello><b style="display:block;height:20px;overflow:auto"><i style="display:block;height:90px"></i></b></p>'), seen = [];
  for (const v of ['a', 'd']) {
    const input = row(v).firstChild;
    row(v).lastChild.scrollTop = 30, input.focus(), input.setSelectionRange(1, 3), input.onblur = () => seen.push('blur');
    set(['d', 'c', 'b', 'a']), same([order(), document.activeElement === input, input.selectionStart, input.selectionEnd, row(v).lastChild.scrollTop], ['dcba', true, 1, 3, 30]);
    set(['b', 'c', 'x', 'a', 'd']), same([order(), document.activeElement === input, input.selectionStart, row(v).lastChild.scrollTop], ['bcxad', true, 1, 30]);
    input.onblur = null, set(['a', 'b', 'c', 'd']);
  }
  same(seen, []);
});
test('rows that move keep animations, transitions and layers', async () => {
  const { set, row } = movable('<p style="opacity:0;transition:opacity 1s linear"><i style="display:block;animation:turn 5s linear"></i><b popover=manual>menu</b></p>');
  const style = document.head.appendChild(document.createElement('style'));
  style.textContent = '@keyframes turn { to { rotate: 1turn } }';
  await new Promise(requestAnimationFrame);
  for (const v of ['a', 'd']) row(v).offsetWidth, row(v).style.opacity = 1, row(v).offsetWidth, row(v).lastChild.showPopover();
  document.getAnimations().forEach(a => { a.pause(), a.currentTime = 400 });
  const n = document.getAnimations().length;
  set(['d', 'c', 'b', 'a']);
  for (const v of ['a', 'd']) same([row(v).lastChild.matches(':popover-open'), getComputedStyle(row(v)).opacity, row(v).firstChild.getAnimations().map(a => a.currentTime)], [true, '0.4', [400]], v);
  same(document.getAnimations().length, n), style.remove();
});

test('keyed items that a handler changes in place', () => {
  // state rows = [{ label, tags }], changed in place. The block keeps copies of what it shows.
  let rows = [1, 2, 3].map(i => ({ $id: i, $label: 'r' + i, $tags: ['t'] })), o, change;
  program(up => {
    o = child(up);
    const r = spot(o, undefined, o._n = box(), (b, v) => {
      const t = (b._n = line()).firstChild;
      let label, tags;
      (b._u = (d, v) => { if (label !== (label = v.$label) | tags !== (tags = v.$tags.join())) t.data = label + ':' + tags + ' ', log.push(v.$id) })(-1, v);
    }, 1, v => v.$id);
    (o._u = d => eachKeyed(r, rows, d))(-1);
    change = (i, tag) => { rows = m.ownList(rows, 1); const v = rows[i] = m.ownStruct(rows[i], rows), tags = v.$tags = m.ownList(v.$tags, v); tags.push(tag), mark(o, 1) };
    return o;
  });
  taken(), turn(change, 1, 'x'), same([text(), taken()], ['r1:t r2:t,x r3:t ', [2]]), turn(change, 1, 'y'), same([text(), taken()], ['r1:t r2:t,x,y r3:t ', [2]]);
});
test('short names for properties are none that elements, lists, sets and maps have', () => {
  const found = new Set;
  for (const name of Object.getOwnPropertyNames(window)) {
    const { prototype: p } = typeof window[name] === 'function' ? window[name] : {};
    if (p && [Node, Array, Set, Map].some(c => p === c.prototype || p instanceof c)) Object.getOwnPropertyNames(p).filter(n => n.length < 3).forEach(n => found.add(n));
  }
  same([...found].filter(n => !reserved.includes(n)), []), same(found.size > 20, true);
});
