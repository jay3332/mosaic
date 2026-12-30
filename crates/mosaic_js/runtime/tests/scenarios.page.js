// The scenarios of the specification, spec/model/scenarios, compiled by hand. What each has to print is in its file; run.mjs puts that into the page.
import * as m from 'mosaic';
import { same, test } from './check.js';
import { frames, program, testClock, realClock } from './page.js';

const { top, turn, mark, child, template, spot, choose, each, eachKeyed, view, show, refresh, put, start, begin, all, join, call, sleep, watch, load, startLoads, loading, reload, kill, gone, mount, emit, follow, serve, service, changed, remember, unknown, watchSize, memo, share, sameList, item, div, tried, withArgs } = m;
let log = [], clock;
const print = text => { log.push(text) }, say = text => (print(text), 0);
const box = template('<div></div>'), button = template('<button> </button>'), line = template('<p> </p>');
const text = (make, words) => { const n = make(); n.firstChild.data = words; return n };
/** `Button(on click { … }) { "…" }` */
const push = (words, f) => { const n = text(button, words); n._click = f; return n };
const click = words => turn([...document.querySelectorAll('#stage button')].find(b => b.textContent === words)._click);
/** `component` whose root is a Column. */
const column = (up, use) => { const o = child(up); use(o, o._n = box()); return o };

const scenarios = {};
// In a browser frames never follow each other without time in between, so this one goes on, and the page can be used.
const notHere = ['sizes_that_never_settle'];
Object.entries(globalThis.scenarios).forEach(([name, lines]) => notHere.includes(name) || test(name.replaceAll('_', ' '), async () => {
  if (!scenarios[name]) throw Error('not compiled yet');
  log = [], clock = testClock();
  const [make, act] = scenarios[name]();
  try {
    program(make), await act?.(), clock.advance(0);
    // The end of the program: each window in a turn, then all services in one.
    while (top._in.length > top._services) turn(() => kill(top._in.pop()));
    turn(() => { while (top._in.length) kill(top._in.pop()) });
  } catch (e) {
    const code = /^([a-z]+\.[a-z_]+): /.exec(e.message)?.[1];
    if (!code) throw e;
    print('stops: ' + code);
    // The tests after it are for a program that goes on.
  }
  realClock(), same(log, lines);
}));

const watching = (state, run, act) => [up => {
  const o = child(up);
  o._n = box(), state.o = o;
  run(o);
  return o;
}, act];

scenarios.watch_writes_what_it_reads = () => {
  let n = 0, add;
  return watching({}, o => {
    add = () => { n++, mark(o, 1) };
    watch(o, () => n, () => { print(`n is ${n}`); if (n < 4) n++, mark(o, 1) });
  }, () => turn(add));
};
scenarios.watch_never_settles = () => {
  let n = 0, add;
  return watching({}, o => {
    add = () => { n++, mark(o, 1) };
    watch(o, () => n, () => { n++, mark(o, 1) });
  }, () => { turn(add), print('never') });
};
scenarios.watch_there_and_back = () => {
  let open = false, go;
  return watching({}, o => {
    go = () => { open = true, mark(o, 1), print(`open is ${open}`), open = false, mark(o, 1) };
    watch(o, () => open, () => print('changed'));
  }, () => turn(go));
};
scenarios.watch_nan = () => {
  let part = 1, go;
  return watching({}, o => {
    go = () => { part = 0 / 0, mark(o, 1) };
    watch(o, () => part, () => { print('changed'), part++, mark(o, 1) });
  }, () => turn(go));
};
scenarios.watch_order = () => {
  let a = 0, b = 0, go;
  return watching({}, o => {
    go = () => { a = 1, b = 1, mark(o, 3) };
    watch(o, () => a, () => { print(`a is ${a}, b is ${b}`), b += 10, mark(o, 2) });
    watch(o, () => b, () => { print(`b is ${b}`); if (a < 3) a++, mark(o, 1) });
  }, () => turn(go));
};

scenarios.await_that_does_not_wait = () => {
  let go;
  return watching({}, o => {
    const quick = function* () { print('quick'); return 1 }, slow = function* () { yield* call(sleep(0)), print('slow') };
    const go_on = function* () { start(o, slow()), print(`got ${yield* call(quick())}`), yield* call(slow()), print('end') };
    go = () => { start(o, go_on()), print('clicked') };
  }, () => { turn(go), clock.advance(0) });
};
scenarios.two_awaits_in_one_turn = () => {
  let go;
  return watching({}, o => {
    const load = function* () { yield* call(sleep(100)), print('loaded'); return 7 };
    go = () => {
      start(o, function* () {
        const t = start(o, load()), wait = function* (name) { const value = yield* join(t); print(`${name} has ${value}`); return value };
        start(o, wait('first')), start(o, wait('second'));
        const [a, b] = yield* all([begin(o, wait('third')), begin(o, wait('fourth'))]);
        print(`both: ${a + b}`), print(`again: ${yield* join(t)}`);
      }());
    };
  }, () => { turn(go), clock.advance(100) });
};
scenarios.cancel_from_the_inside_out = () => {
  let query = '', type;
  return watching({}, o => {
    const wait = function* (name) { print(`${name} waits`); try { yield* sleep(1000), print(`${name} is done`) } finally { print(`${name} ends`) } };
    type = () => { query += 'r', mark(o, 1) };
    watch(o, () => query, () => start(o, function* () {
      print(`search ${query}`);
      try { try { yield* all([begin(o, wait('left')), begin(o, wait('right'))]) } finally { print('second defer') } } finally { print('first defer') }
    }()));
  }, () => { turn(type), clock.advance(500), turn(type), clock.advance(1000) });
};
scenarios.a_defer_that_stops = () => {
  let isOpen = true;
  return [up => column(up, (o, n) => {
    n.append(push('close', () => { isOpen = false, mark(o, 1) }));
    const Panel = up => column(up, o => {
      const work = function* (name) {
        try {
          try {
            try { yield* sleep(1000) } finally { if (!m.stopped._by) print(`${name}: third defer`) }
          } finally {
            if (!m.stopped._by) print(`${name}: second defer`), m.stop('program.panic', "it can't end");
          }
        } finally { if (!m.stopped._by) print(`${name}: first defer`) }
      };
      mount(o, () => { gone(o, () => print('the panel goes')), start(o, work('older')) });
      mount(o, () => start(o, work('newer')));
    });
    const r = spot(o, undefined, n, [b => { b._n = Panel(b)._n }]);
    (o._u = d => choose(r, isOpen ? 0 : 1, d))(-1);
  }), () => click('close')];
};
scenarios.one_of_two_calls_stops_at_its_end = () => {
  let query = '', type;
  return watching({}, o => {
    const wait = function* (name) {
      print(`${name} waits`);
      try { yield* sleep(1000) } finally {
        if (!m.stopped._by) {
          print(`${name} ends`);
          if (name === 'right') m.stop('program.panic', "it can't end");
        }
      }
    };
    type = () => { query += 'r', mark(o, 1) };
    watch(o, () => query, () => start(o, function* () {
      try { yield* all([begin(o, wait('left')), begin(o, wait('right'))]) } finally { if (!m.stopped._by) print('the search ends') }
    }()));
  }, () => { turn(type), turn(type) });
};
scenarios.cancelled_while_it_waits_for_a_task = () => {
  let n = 1, next;
  return watching({}, o => {
    const rest = function* (n) { yield* sleep(100), print(`rested for ${n}`) };
    const data = load(o, 1, false, () => n, function* () { const mine = n; yield* join(start(o, rest(mine))), print(`fetched ${mine}`); return mine });
    startLoads(o);
    next = () => { n++, mark(o, 2) };
    watch(o, () => data._v, () => print(`now it is ${data._v._tag === 2 ? `ready with ${data._v._0}` : 'loading'}`), (a, b) => a === b || a._tag === 2 && b._tag === 2 && a._0 === b._0);
  }, () => { clock.advance(50), turn(next), clock.advance(100) });
};
scenarios.sleeping_for_no_time = () => watching({}, o => {
  mount(o, () => start(o, function* () { for (let i = 1; i <= 3; i++) yield* sleep(0), print(`turn ${i}`) }()));
}, () => { print('--'), clock.advance(0) });
scenarios.sleeping_for_no_time_in_a_test = () => watching({}, o => {
  mount(o, () => start(o, function* () { for (;;) yield* sleep(0) }()));
}, () => clock.advance(1));

scenarios.removed_while_another_is_ready = () => [up => column(up, (o, n) => {
  let wait;
  const load = function* () { yield* call(sleep(100)) }, close_after = function* (end) { yield* call(end()), wait = undefined, mark(o, 1), print('closed') };
  n.append(push('go', () => {
    start(o, function* () {
      const t = start(o, load());
      start(o, close_after(function* () { yield* join(t) }));
      wait = function* () { yield* join(t) }, mark(o, 1);
    }());
  }));
  const r = spot(o, undefined, n.appendChild(box()), [(b, wait) => {
    const c = child(b);
    mount(c, () => start(c, function* () {
      try { yield* call(wait()), print('the item goes on'), yield* call(sleep(100)), print('never'), yield m.parked } finally { print('the item ends') }
    }()));
    b._n = c._n = text(line, 'item');
  }]);
  (o._u = d => choose(r, wait ? 0 : 1, d, wait))(-1);
}), () => { click('go'), clock.advance(200) }];

scenarios.load_of_a_load = () => [up => {
  const o = child(up);
  const find_user = function* () { yield* sleep(100); return 'Ana' }, mail_of = function* (name) { print(`mail of ${name ?? 'nobody'}`); return name };
  const mail = load(o, 1, false, () => user._last, () => mail_of(user._last)), user = load(o, 2, false, () => 0, find_user);
  startLoads(o);
  const at = o._n = box(), r = spot(o, undefined, at, [(b, name) => { b._n = text(line, name ?? 'nobody') }]);
  (o._u = d => choose(r, mail._v._tag === 2 ? 0 : 1, d, mail._v._0))(-1);
  return o;
}, () => clock.advance(100)];
scenarios.load_that_counts_its_runs = () => {
  let tries = 0, album = 'a', other;
  return watching({}, o => {
    // `tries` is written by the call, so it is no input.
    load(o, 1, false, () => album, function* () { tries++, mark(o, 2), print(`try ${tries} of ${album}`), yield* sleep(100); return tries });
    startLoads(o);
    other = () => { album = 'b', mark(o, 4) };
  }, () => { clock.advance(100), turn(other), clock.advance(100) });
};
scenarios.load_that_never_waits = () => [up => column(up, (o, n) => {
  let count = 1;
  const data = load(o, 2, false, () => count, function* () { print(`fetch ${count}`); return count * 10 });
  startLoads(o);
  n.append(push('next', () => { count++, mark(o, 1) }));
  const t = n.appendChild(line()).firstChild;
  watch(o, () => data._v, () => print(data._v._tag === 2 ? `ready with ${data._v._0}` : 'loading'), (a, b) => a === b || a._tag === 2 && b._tag === 2 && a._0 === b._0);
  (o._u = () => { t.data = data._v._tag === 2 ? data._v._0 : 'loading' })();
}), () => {
  const shown = () => document.querySelector('#stage p').textContent;
  same(shown(), '10'), click('next'), same(shown(), '20');
}];
scenarios.reload_while_loading = () => {
  let runs = 0, again;
  return watching({}, o => {
    const name = load => load._tag === 2 ? `ready with ${load._0}` : 'loading';
    const data = load(o, 1, false, () => 0, function* () { runs++, mark(o, 2); const run = runs; print(`run ${run}`), yield* sleep(100); return run });
    startLoads(o);
    again = () => { reload(o, data), reload(o, data), print(`asked while it is ${name(data._v)}`) };
    watch(o, () => data._v, () => print(`now it is ${name(data._v)}, and the last value is ${data._last ?? 0}`), (a, b) => a === b || a._tag === 2 && b._tag === 2 && a._0 === b._0);
  }, () => { clock.advance(50), turn(again), clock.advance(100), turn(again), clock.advance(100) });
};
scenarios.reload_in_a_defer = () => {
  let n = 1, asked = 0, next;
  return watching({}, o => {
    const data = load(o, 1, false, () => n, function* () {
      print(`start ${n}`);
      let done = false;
      const mine = n;
      try { yield* sleep(100), done = true; return mine } finally { if (!done && asked < 2) print('stopped'), asked++, mark(o, 4), reload(o, data) }
    });
    startLoads(o);
    next = () => { n++, mark(o, 2) };
  }, () => { turn(next), clock.advance(100) });
};

scenarios.mount_changes_state = () => [up => column(up, (o, n) => {
  let ready = false;
  mount(o, () => { print('app is mounted'), ready = true, mark(o, 1) });
  const Panel = up => {
    const o = child(up), n = o._n = box();
    let known = 0, width = innerWidth;
    n.style.width = '300px';
    const r = spot(o, undefined, n, [b => { b._n = text(line, 'wide') }, b => { b._n = text(line, 'narrow') }]);
    watchSize(o, n, w => { known = 1, width = w, mark(o, 1) }, 1);
    mount(o, () => print(`panel is ${Math.round(width)} wide`));
    (o._u = d => choose(r, known ? width >= 200 ? 0 : 1 : 2, d))(-1);
    return o;
  };
  const r = spot(o, undefined, n, [b => { b._n = Panel(b)._n }, b => { b._n = text(line, 'wait') }]);
  (o._u = d => choose(r, ready ? 0 : 1, d))(-1);
}), () => same(document.querySelector('#stage').textContent, 'wide')];
scenarios.mounts_that_never_end = () => [up => column(up, (o, n) => {
  let count = 0;
  const Item = (up, made) => { const o = child(up); mount(o, () => emit(o, made)), o._n = text(line, 'item'); return o };
  n.append(push('go', () => { count = 1, mark(o, 1) }));
  const r = spot(o, undefined, n.appendChild(box()), b => { b._n = Item(b, () => { count++, mark(o, 1) })._n });
  (o._u = d => each(r, Array.from({ length: count }, (_, i) => i), d))(-1);
}), () => { click('go'), print('never') }];
scenarios.branches_that_depend_on_the_width = () => [up => {
  const o = child(up);
  let known = 0, width = innerWidth;
  const Page = (up, name) => {
    const o = child(up);
    load(o, 1, false, () => 0, function* () { print(`load the ${name} page`); return 0 }), startLoads(o);
    o._n = text(line, name), gone(o, () => print(`the ${name} page goes`));
    return o;
  };
  // The root statement waits, so there is a box in place of the root view, and whatever is there is measured.
  const size = w => { if (!known || w !== width) known = 1, width = w, mark(o, 1) };
  const measured = (b, n) => (watchSize(b, n, size, 1), b._n = n);
  const n = o._n = document.createComment(''), last = o._e = document.createComment('');
  document.createDocumentFragment().append(n, last);
  const r = spot(o, last, undefined, [b => put(measured(b, box()), Page(b, 'wide'), null), b => put(measured(b, box()), Page(b, 'narrow'), null), b => measured(b, box())]);
  (o._u = d => choose(r, known ? width >= 800 ? 0 : 1 : 2, d))(-1);
  return o;
}];
scenarios.a_root_that_is_replaced = () => [up => {
  const o = child(up);
  let known, width = innerWidth;
  const Page = (up, name) => {
    const o = child(up);
    mount(o, () => { print(`the ${name} page is mounted`), gone(o, () => print(`the ${name} page goes`)) }), o._n = text(line, name);
    return o;
  };
  const size = w => { known = 1, width = w, mark(o, 1) };
  const measured = (b, wide) => {
    const n = b._n = box();
    if (wide) n.style.width = wide + 'px';
    return watchSize(b, n, size, 1), n;
  };
  const root = (wide, name) => b => put(measured(b, wide), Page(b, name), null);
  o._n = document.createComment('');
  const last = o._e = document.createComment('');
  document.createDocumentFragment().append(o._n, last);
  const r = spot(o, last, undefined, [root(500, 'wide'), root(300, 'middle'), root(200, 'narrow'), b => { measured(b) }]);
  (o._u = d => choose(r, known ? width >= 800 ? 0 : width >= 400 ? 1 : 2 : 3, d))(-1);
  return o;
}, () => frames(5)];
scenarios.a_height_that_nobody_uses = () => [up => column(up, (o, n) => {
  let high = 100, wide = 200;
  const Panel = (up, children) => {
    const o = child(up), n = o._n = box();
    let known, width = innerWidth;
    n.style.width = '100%';
    watchSize(o, n, w => { known = 1, width = w, mark(o, 1), remember(w0) }, 1);
    put(n, children(o), null);
    const w0 = watch(o, () => known ? width : unknown, () => print(`panel is ${Math.round(width)} wide`));
    return o;
  };
  const Low = (up, high, told) => {
    const o = child(up), n = o._n = box();
    let known, height = innerHeight;
    n.style.width = '100%';
    watchSize(o, n, (_, h) => { known = 1, height = h, mark(o, 1), remember(w0) }, 2);
    const w0 = watch(o, () => known ? height : unknown, () => { print(`low is ${Math.round(height)} high`), emit(o, told) });
    o._p = v => changed(o, high === (high = v) ? 0 : 1);
    (o._u = () => { n.style.height = high + 'px' })();
    return o;
  };
  const New = up => {
    const o = child(up);
    mount(o, () => print('new is mounted')), o._n = text(line, 'new');
    return o;
  };
  let low;
  n.append(push('grow', () => { high = 150, mark(o, 1) }));
  const inner = n.appendChild(box());
  put(inner, Panel(o, up => low = Low(up, high, () => { wide = 300, mark(o, 2) })), null);
  const r = spot(o, undefined, n.appendChild(box()), [b => { b._n = New(b)._n }]);
  (o._u = d => { if (d & 2) inner.style.width = wide + 'px'; if (d & 1) low._p(high), choose(r, high > 100 ? 0 : 1, d) })(-1);
}), () => click('grow')];
scenarios.sizes_that_depend_on_sizes = () => [up => column(up, (o, n) => {
  let size = 600;
  const Part = (up, name, children) => {
    const o = child(up), n = o._n = box();
    let known, width = innerWidth;
    n.style.width = '100%';
    if (children) put(n, children(o), null);
    watchSize(o, n, w => { known = 1, width = w, mark(o, 1), remember(w0) }, 1);
    const w0 = watch(o, () => known ? width : unknown, () => print(`${name} is ${Math.round(width)} wide`));
    (o._u = () => { n.style.padding = `0 ${width > 500 ? 10 : 20}px` })();
    return o;
  };
  n.append(push('shrink', () => { size = 520, mark(o, 1) }));
  const inner = n.appendChild(box());
  put(inner, Part(o, 'a', o => Part(o, 'b', o => Part(o, 'c', o => Part(o, 'd')))), null);
  (o._u = () => { inner.style.width = size + 'px' })();
}), async () => { click('shrink'), await frames(5) }];
scenarios.a_rule_in_a_view_that_is_given = () => [up => column(up, (o, n) => {
  let size = 600;
  const Inside = (up, name) => {
    const o = child(up), n = o._n = box();
    let known, width = innerWidth;
    n.style.width = '100%';
    watchSize(o, n, w => { known = 1, width = w, mark(o, 1), remember(w0) }, 1);
    mount(o, () => print(`${name} gives ${Math.round(width)}`));
    const w0 = watch(o, () => known ? width : unknown, () => print(`${name} gives ${Math.round(width)} now`));
    return o;
  };
  const Shown = (up, name) => {
    const o = child(up), n = o._n = box();
    n.style.width = '100%', put(n, Inside(o, name), null);
    return o;
  };
  const Half = (up, children) => {
    const o = child(up), n = o._n = box();
    let width = innerWidth;
    n.style.cssText = 'width: 300px; container-type: inline-size';
    watchSize(o, n, w => { width = w, mark(o, 1) }, 1);
    children(o, n), mount(o, () => print(`half is ${Math.round(width)} wide`));
    return o;
  };
  const Page = up => {
    const o = child(up), n = o._n = box();
    let width = innerWidth;
    // The rules name the view whose width they mean, because `Half` has one of its own around them.
    n.style.cssText = 'width: 100%; container: page / inline-size';
    n.append(document.createElement('style')), n.firstChild.textContent = '#stage .a { width: 100%; padding: 10px } @container page (width < 500px) { #stage .a { padding: 20px } }';
    watchSize(o, n, w => { width = w, mark(o, 1) }, 1);
    let code;
    put(n, Half(o, (o, n) => {
      const rule = n.appendChild(box());
      put(rule, Shown(o, 'a rule'), null);
      const call = Shown(o, 'a call');
      rule.className = call._n.className = 'a', put(n, call, null);
      code = n.appendChild(box()), put(code, Shown(o, 'code'), null);
    }), null);
    (o._u = () => { code.style.cssText = `width: 100%; padding: ${width < 500 ? 20 : 10}px` })();
    return o;
  };
  n.append(push('shrink', () => { size = 400, mark(o, 1) }));
  const inner = n.appendChild(box());
  put(inner, Page(o), null);
  (o._u = () => { inner.style.width = size + 'px' })();
}), async () => { click('shrink'), await frames(5) }];
scenarios.things_that_wait_for_a_size = () => [up => column(up, (o, n) => {
  let size = 200;
  const Cell = (up, number) => {
    const o = child(up);
    load(o, 1, false, () => number, function* () { print(`make cell ${number}`); return 0 }), startLoads(o), o._n = text(line, number);
    o._p = v => changed(o, number === (number = v) ? 0 : 1), o._u = () => { o._n.firstChild.data = number };
    return o;
  };
  const Panel = up => {
    const o = child(up), n = o._n = box(), columns = () => Math.floor(width / 100);
    let known, width = innerWidth;
    n.style.width = '100%';
    watchSize(o, n, w => { known = 1, width = w, mark(o, 1), remember(w0) }, 1);
    mount(o, () => print(`${Math.round(width)} wide`));
    load(o, 2, false, () => known ? columns() : unknown, function* () { print(`load ${columns()} columns`); return 0 }), startLoads(o);
    const r0 = spot(o, undefined, n.appendChild(box()), (b, number) => { b._n = Cell(b, number)._n });
    // A call of a component that needs the size is a place with one block.
    const r1 = spot(o, undefined, n.appendChild(box()), [b => { const c = Cell(b, columns() * 10); b._n = c._n, b._u = () => c._p(columns() * 10) }]);
    put(n, Cell(o, 99), null);
    const w0 = watch(o, () => known ? width : unknown, () => print(`now ${Math.round(width)} wide`));
    o._u = d => { if (known) each(r0, Array.from({ length: columns() }, (_, i) => i), d), choose(r1, 0, d) };
    return o;
  };
  n.append(push('grow', () => { size = 300, mark(o, 1) }));
  const inner = n.appendChild(box());
  put(inner, Panel(o), null);
  (o._u = () => { inner.style.width = size + 'px' })();
}), async () => { click('grow'), await frames(3) }];

scenarios.child_that_tells_its_parent_at_once = () => [up => column(up, (o, n) => {
  let count = 0;
  const add = name => { print(`${name} is ready`), count++, mark(o, 1) };
  const Child = (up, name, ready) => {
    const o = child(up);
    load(o, 1, false, () => 0, function* () { emit(o, ready, name); return 0 }), startLoads(o);
    o._n = text(line, name);
    return o;
  };
  const t = n.appendChild(line()).firstChild;
  put(n, Child(o, 'a', add), null), put(n, Child(o, 'b', add), null);
  const r = spot(o, undefined, n.appendChild(box()), [b => { b._n = Child(b, 'c', add)._n }]);
  (o._u = d => { t.data = `${count} ready`, choose(r, count >= 2 ? 0 : 1, d) })(-1);
  watch(o, () => count, () => print(`count is ${count}`));
}), () => same(document.querySelector('#stage p').textContent, '3 ready')];
const Noisy = (up, name) => { const o = child(up); say(name), o._n = text(line, 'noisy'); return o };
scenarios.children_of_something_that_closes = () => [up => column(up, (o, n) => {
  let open = true, more = false;
  const Panel = (up, open, children) => {
    const o = child(up), n = o._n = box(), r = spot(o, undefined, n, [b => {
      const n = b._n = box(), r = spot(b, undefined, n);
      show(r, children, -1);
    }]);
    (o._u = d => choose(r, open ? 0 : 1, d))(-1);
    o._p = v => changed(o, open === (open = v) ? 0 : 1);
    return o;
  };
  n.append(push('both', () => { open = false, more = true, mark(o, 3) }), push('open', () => { open = true, mark(o, 1) }));
  const children = view(b => {
    const n = b._n = box(), r = spot(b, undefined, n, [b => { b._n = Noisy(b, 'made')._n }]);
    (b._u = d => choose(r, more ? 0 : 1, d))(-1);
  }), panel = Panel(o, open, children);
  put(n, panel, null);
  o._u = d => { if (d & 1) panel._p(open); if (d & 2) refresh(children, d) };
}), () => { click('both'), print('--'), click('open') }];
scenarios.disappearing_changes_what_comes_later = () => [up => column(up, (o, n) => {
  let open = true, count = 0;
  n.append(push('close', () => { open = false, mark(o, 1) }));
  const place = make => spot(o, undefined, n.appendChild(box()), [make]);
  const r0 = place(b => { b._n = text(line, 'old'), gone(b, () => { count = 1, mark(o, 2) }) }), r1 = place(b => { b._n = Noisy(b, 'make first')._n }), r2 = place(b => { b._n = Noisy(b, 'make second')._n });
  (o._u = d => { if (d & 1) choose(r0, open ? 0 : 1, d); if (d & 2) choose(r1, count > 0 ? 0 : 1, d); if (d & 1) choose(r2, open ? 1 : 0, d) })(-1);
}), () => click('close')];
scenarios.a_condition_names_more_than_it_reads = () => [up => column(up, (o, n) => {
  let open = true, visible = false, ready = false, both = false;
  n.append(push('close', () => { open = false, ready = true, mark(o, 5) }));
  const place = make => spot(o, undefined, n.appendChild(box()), [make]), panel = name => place(b => { b._n = Noisy(b, `load ${name}`)._n });
  const r0 = place(b => { b._n = text(line, 'old'), gone(b, () => { visible = true, mark(o, 2) }) }), r1 = panel('third'), r2 = panel('first'), r3 = panel('second');
  (o._u = d => {
    if (d & 6 && both !== (both = visible && ready)) d |= 8;
    if (d & 1) choose(r0, open ? 0 : 1, d); if (d & 8) choose(r1, both ? 0 : 1, d); if (d & 6) choose(r2, visible && ready ? 0 : 1, d); if (d & 1) choose(r3, open ? 1 : 0, d);
  })(-1);
}), () => click('close')];
scenarios.values_that_nobody_needs = () => [up => column(up, (o, n) => {
  let marks = [5, 1];
  const average = m.memo(o, 1, () => m.div(marks.reduce((a, b) => a + b, 0), marks.length)), grade = () => average() > 3 ? 'good' : 'poor';
  const change = f => () => { marks = f(), mark(o, 1) };
  n.append(push('less', change(() => marks.slice(0, -1))), push('more', change(() => [...marks, 3])), push('ask', () => print(`${average()} on average`)));
  const words = (b, f) => { const t = b._n = text(line, ''); (b._u = d => { if (d & 1) t.firstChild.data = f() })(-1) };
  const place = make => spot(o, undefined, n.appendChild(box()), make);
  const r0 = place([b => words(b, () => `second ${m.item(marks, 1)}`)]), r1 = place([b => words(b, () => `${grade()} with ${average()}`)]);
  const r2 = place((b, i) => { words(b, () => `mark ${m.item(marks, i)}`), gone(b, () => print(`${i} goes`)) });
  (o._u = d => { if (d & 1) choose(r0, marks.length > 1 ? 0 : 1, d), choose(r1, marks.length ? 0 : 1, d), each(r2, marks.map((_, i) => i), d) })(-1);
}), () => {
  for (const name of ['less', 'less', 'more', 'less', 'ask']) {
    click(name);
    print(`${name}: ${[...document.querySelectorAll('#stage p')].map(p => p.textContent).join(', ') || 'nothing'}`);
  }
}];
scenarios.event_for_something_that_is_gone = () => [up => column(up, (o, n) => {
  let open = true;
  n._down = () => print('app');
  const r = spot(o, undefined, n, [b => {
    const n = b._n = template('<section><b id="inner"></b></section>')();
    n._down = () => print('never'), n.firstChild._down = () => { print('inner'), open = false, mark(o, 1) };
  }]);
  (o._u = d => choose(r, open ? 0 : 1, d))(-1);
}), () => {
  m.onPointerDown({ target: document.querySelector('#inner'), pointerId: 1, button: 0, pointerType: 'mouse', clientX: 0, clientY: 0, timeStamp: 0, preventDefault() {} });
}];
scenarios.items_of_a_list = () => [up => column(up, (o, n) => {
  let names = ['a', 'b', 'c', 'd'];
  const Item = (up, name, at) => {
    const o = child(up);
    say(`make ${name}`), o._n = text(line, name), gone(o, () => print(`remove ${name}`));
    watch(o, () => at, () => print(`${name} is at ${at}`));
    o._p = v => changed(o, at === (at = v) ? 0 : 1);
    return o;
  };
  n.append(push('change', () => { names = ['e', 'd', 'b', 'f'], mark(o, 1) }));
  const r = spot(o, undefined, n.appendChild(box()), (b, name, i) => { const c = Item(b, name, i); b._n = c._n, b._u = (d, name, i) => c._p(i) }, -1, name => name);
  (o._u = d => eachKeyed(r, names, d))(-1);
}), () => { print('--'), click('change') }];

scenarios.order_of_making_and_removing = () => [up => column(up, (o, n) => {
  let open = true;
  const Part = (up, name, children) => {
    const o = child(up);
    say(`${name}: state`);
    const wait = function* (what) { print(`${name}: ${what} starts`); try { yield* sleep(1000) } finally { print(`${name}: ${what} ends`) } };
    load(o, 1, false, () => 0, () => wait('load')), startLoads(o);
    mount(o, () => start(o, function* () {
      try { try { print(`${name}: mount`), yield m.parked } finally { print(`${name}: second defer`) } } finally { print(`${name}: first defer`) }
    }()));
    mount(o, () => start(o, function* () { yield* wait('task') }()));
    const n = o._n = box();
    gone(o, () => print(`${name}: column disappears`));
    if (children) show(spot(o, undefined, n.appendChild(box())), children, -1);
    const t = n.appendChild(text(line, name));
    gone(o, () => print(`${name}: disappear`)), mount(o, () => print(`${name}: appear`), t);
    return o;
  };
  n.append(push('close', () => { open = false, mark(o, 1) }));
  const r = spot(o, undefined, n.appendChild(box()), [b => {
    b._n = Part(b, 'outer', view(b => {
      const a = Part(b, 'a'), last = document.createComment('');
      b._n = a._n, b._e = last, document.createDocumentFragment().append(a._n, last);
      const r = spot(b, last, undefined, [b => {
        const n = b._n = text(line, 'text'), c = Part(b, 'b');
        gone(b, () => print('text: disappear')), document.createDocumentFragment().append(n, c._n), b._e = c._n;
      }]);
      (b._u = d => choose(r, open ? 0 : 1, d))(-1);
    }))._n;
  }]);
  (o._u = d => choose(r, open ? 0 : 1, d))(-1);
}), () => { print('--'), click('close') }];

const make_notes = up => { const o = child(up); let run = () => {}; o.$keep = f => { run = f, mark(o, 1) }, o.$call = () => run(); return o };
scenarios.callback_after_the_end = () => [up => column(up, (o, n) => {
  const notes = service(o, 'notes', make_notes);
  let open = true;
  const Editor = (up, changed) => {
    const o = child(up), notes = service(o, 'notes', make_notes);
    let undone = 0;
    const late = function* () { print('late starts'); try { yield* sleep(1), print('never') } finally { print('late ends') } };
    mount(o, () => notes.$keep(() => { undone++, mark(o, 1), print(`undone ${undone}`), emit(o, changed), start(o, late()) }));
    o._n = text(line, 'editor'), watch(o, () => undone, () => print('never'));
    return o;
  };
  n.append(push('close', () => { open = false, mark(o, 1) }), push('undo', () => notes.$call()));
  const r = spot(o, undefined, n.appendChild(box()), [b => { b._n = Editor(b, () => print('never'))._n }]);
  (o._u = d => choose(r, open ? 0 : 1, d))(-1);
}), () => { click('close'), click('undo'), click('undo'), clock.advance(10) }];
scenarios.tasks_of_the_removed = () => {
  const saving = function* (name) { print(`${name} starts`); try { yield* sleep(100), print(`${name} is saved`) } finally { print(`${name} ends`) } };
  const make_store = up => { const o = child(up); o.$keep = name => { start(o, saving(name)) }; return o };
  const both = function* (o) { try { yield* all([begin(o, saving('one')), begin(o, saving('two'))]) } finally { print('both end') } };
  return [up => column(up, (o, n) => {
    let open = true;
    n.append(push('close', () => { open = false, mark(o, 1) }));
    const r = spot(o, undefined, n.appendChild(box()), [b => {
      const o = child(b), store = service(o, 'store', make_store);
      b._n = o._n = box();
      gone(o, () => { start(o, function* () { print('noted') }()), start(o, saving('the draft')), start(o, both(o)), store.$keep('the copy') });
    }]);
    (o._u = d => choose(r, open ? 0 : 1, d))(-1);
  }), () => { click('close'), clock.advance(100) }];
};
scenarios.gone_before_it_appears = () => {
  const Panel = (up, refused) => {
    const o = child(up), ask = function* () { print('asks to be closed'), emit(o, refused); return 0 };
    load(o, 1, false, () => 0, ask);
    mount(o, () => start(o, function* () { try { print('panel: mount'), yield* sleep(1000) } finally { print('panel: defer') } }()));
    const n = o._n = text(line, 'panel');
    mount(o, () => { print('panel: appear'), gone(o, () => print('panel: disappear')) }, n), startLoads(o);
    return o;
  };
  return [up => column(up, (o, n) => {
    let open = false, shy = true;
    n.append(push('open', () => { open = true, mark(o, 1) }), push('dare', () => { shy = false }), push('close', () => { open = false, mark(o, 1) }));
    const r = spot(o, undefined, n.appendChild(box()), [b => {
      const n = b._n = text(line, 'before'), c = Panel(b, () => { if (shy) open = false, mark(o, 1) });
      mount(b, () => { print('before: appear'), gone(b, () => print('before: disappear')) }, n), document.createDocumentFragment().append(n, c._n), b._e = c._n;
    }]);
    (o._u = d => choose(r, open ? 0 : 1, d))(-1);
  }), () => {
    click('open'), same(document.querySelector('#stage p'), null, 'still there');
    print('--'), click('dare'), click('open'), print('--'), click('close');
  }];
};
scenarios.the_end_of_the_program = () => {
  const make_store = up => { const o = child(up); o.$start = () => { start(o, function* () { try { yield* sleep(1000) } finally { print('service ends') } }()) }; return o };
  return [up => {
    const o = child(up), store = service(o, 'store', make_store);
    mount(o, () => start(o, function* () { try { yield m.parked } finally { print('window: defer of mount') } }()));
    mount(o, () => store.$start());
    mount(o, () => start(o, function* () { try { yield* sleep(1000) } finally { print('window ends') } }()));
    o._n = text(line, 'app'), gone(o, () => print('window: disappear'));
    return o;
  }];
};
scenarios.replaced_services_see_each_other = () => {
  const make_clock = up => { const o = child(up); print('the real clock'); return o }, test_clock = up => { const o = child(up); o.$sleep = sleep; return o };
  const Bank = up => { const o = child(up), clock = service(o, 'clock', make_clock); o.$pay = function* () { yield* clock.$sleep(1000); return 'paid' }; return o };
  const make_ticker = up => { const o = child(up), clock = service(o, 'clock', make_clock); o.$start = () => { start(o, function* () { for (;;) yield* clock.$sleep(400), print('tick') }()) }; return o };
  return [up => {
    serve(top, { payments: Bank, clock: test_clock });
    const o = child(up), payments = service(o, 'payments'), ticker = service(o, 'ticker', make_ticker);
    o._n = push('pay', () => { start(o, function* () { ticker.$start(), print(yield* payments.$pay()) }()) });
    return o;
  }, () => { click('pay'), clock.advance(1000) }];
};
scenarios.services_around_services = () => {
  const make_bank = up => { const o = child(up); say('make default'), o.$ask = () => 'default'; return o };
  const Around = (up, name) => { const o = child(up), bank = service(o, 'bank', make_bank); say(`make ${name}`), o.$ask = () => `${bank.$ask()} ${name}`; return o };
  const Asks = (up, at) => { const o = child(up), bank = service(o, 'bank', make_bank); mount(o, () => print(`${at}: ${bank.$ask()}`)), o._n = text(line, 'asks'); return o };
  // `provide` is a place in the tree with a block that is always there.
  const provided = (up, parent, name, make) => { const b = child(up); serve(b, { bank: up => Around(up, name) }), make(b, parent) };
  return [up => {
    serve(top, { bank: up => Around(up, 'with') });
    return column(up, (o, n) => {
      const bank = service(o, 'bank', make_bank);
      provided(o, n, 'outer', (b, n) => { put(n, Asks(b, 'outer'), null), provided(b, n, 'inner', (b, n) => put(n, Asks(b, 'inner'), null)) });
      provided(o, n, 'unused', (b, n) => n.append('nobody asks'));
      const children = view(b => { const n = b._n = box(); put(n, Asks(b, 'slot'), null), n.append(push('app', () => print(`app: ${bank.$ask()}`))) });
      const c = child(o);
      c._n = box(), provided(c, c._n, 'slot', (b, n) => show(spot(b, undefined, n), children, -1)), put(n, c, null);
    });
  }, () => click('app')];
};
scenarios.services_take_their_places = () => {
  const Numbered = up => {
    const o = child(up), lines = [];
    say('make journal'), o.$write = line => { lines.push(line), mark(o, 1) };
    watch(o, () => lines.at(-1), () => print(`${lines.length}: ${lines.at(-1) ?? ''}`));
    mount(o, () => start(o, function* () { try { print('journal'), yield m.parked } finally { print(`journal ends with ${lines.length} lines`) } }()));
    return o;
  };
  const make_store = up => {
    const o = child(up), journal = service(o, 'journal');
    let count = 0;
    say('make store'), o.$add = () => { count++ };
    mount(o, () => start(o, function* () {
      try { print('store'), journal.$write('store is there'), yield m.parked } finally { print(`store ends with ${count}`), journal.$write('store is gone') }
    }()));
    return o;
  };
  return [up => {
    serve(top, { journal: Numbered });
    const o = child(up), store = service(o, 'store', make_store);
    mount(o, () => start(o, function* () { try { print('window'), yield m.parked } finally { print('window ends') } }()));
    o._n = push('add', () => store.$add());
    return o;
  }, () => click('add')];
};
scenarios.tasks_of_a_service = () => {
  const make_store = up => {
    const o = child(up), items = [];
    o.$add = function* (name) { let end = 'cancelled'; try { yield* sleep(400), items.push(name), end = 'saved' } finally { print(`${name}: ${end}`) } };
    o.$read = function* () { try { yield* sleep(1000); return items.length } finally { print('reading ends') } };
    return o;
  };
  // It runs for its caller, `o`, and what it calls in the store belongs to the store.
  const later = function* (o, name) {
    const store = service(o, 'store', make_store);
    try { yield* sleep(100), start(store, store.$add(name)), yield* sleep(1000) } finally { print('later ends') }
  };
  const Screen = (up, close) => column(up, (o, n) => {
    const store = service(o, 'store', make_store), save = function* (name) { yield* store.$add(name) };
    load(o, 1, false, () => 0, () => store.$read()), startLoads(o);
    n.append(
      push('call', () => { start(store, store.$add('called')) }), push('spawn', () => { start(store, store.$add('spawned')) }),
      push('await', () => { start(o, function* () { yield* store.$add('awaited') }()) }), push('own', () => { start(o, save('by its own function')) }),
      push('module', () => { start(o, later(o, 'from a module')) }), push('close', () => emit(o, close)),
    );
  });
  return [up => column(up, (o, n) => {
    let open = true;
    n.append(push('open', () => { open = true, mark(o, 1) }));
    const r = spot(o, undefined, n.appendChild(box()), [b => { b._n = Screen(b, () => { open = false, mark(o, 1) })._n }]);
    (o._u = d => choose(r, open ? 0 : 1, d))(-1);
  }), () => {
    for (const name of ['call', 'spawn', 'await', 'own', 'module']) print(`-- ${name}`), click(name), clock.advance(200), click('close'), clock.advance(400), click('open');
    print('-- the end'), click('call');
  }];
};
scenarios.a_lambda_that_names_the_width = () => {
  const Part = (up, start) => {
    const o = child(up), get = function* () { print('load the part from ' + start); return start };
    load(o, 1, false, () => start, get), startLoads(o), o._n = text(line, 'from ' + start);
    o._p = v => changed(o, start === (start = v) ? 0 : 1);
    return o;
  };
  const Table = up => {
    const o = child(up), n = o._n = box();
    let known = 0, width = innerWidth;
    n.style.width = '100%';
    const r = spot(o, undefined, n, (b, start) => {
      let c;
      (b._u = (d, v) => { start === v || (start = v, d |= 4); if (d < 0) c = Part(b, start); else if (d & 4) c._p(start) })(-1, start);
      b._n = c._n;
    }, 0, start => start);
    (o._u = d => { if (d & 2) eachKeyed(r, known ? [0, 200, 600].filter(start => start < width) : [], d) })(-1);
    watchSize(o, n, w => { known = 1, width = w, mark(o, 2) }, 1);
    return o;
  };
  return [up => column(up, (o, n) => { n.style.width = '300px', put(n, Table(o), null) })];
};
scenarios.gone_in_the_same_turn = () => {
  const make_store = up => {
    const o = child(up);
    let items = ['a', 'b', 'c'];
    o.$items = () => items, o.$drop_last = () => { items = items.slice(0, -1), mark(o, 1) };
    return o;
  };
  const Line = (up, i) => {
    const o = child(up), store = follow(o, service(o, 'store', make_store), 1, 8), own = memo(o, 9, () => item(store.$items(), i));
    const measure = function* (item) { print('measure ' + item); return item.length };
    const look = function* () { print('look at ' + own()); return own() };
    const same = (a, b) => a[0] === b[0] && sameList(a[1], b[1], (a, b) => a === b);
    const given = withArgs(load(o, 2, false, () => [i, share(store.$items())], () => measure(item(store.$items(), i)), same), () => [item(store.$items(), i)]);
    const named = load(o, 4, false, tried(own), look);
    startLoads(o);
    const n = o._n = text(line, '');
    mount(o, () => gone(o, () => print(`line ${i} goes`)), n);
    o._p = v => changed(o, i === (i = v) ? 0 : 1);
    (o._u = d => { if (d & 15) n.firstChild.data = `${item(store.$items(), i)} ${given._last ?? 0} ${named._last ?? '-'}` })(-1);
    watch(o, () => item(store.$items(), i), () => print('another item in line ' + i));
    return o;
  };
  let lines;
  return [up => column(up, (o, n) => {
    const store = follow(o, service(o, 'store', make_store), 1, 2);
    let chosen = 2;
    n.append(push('less', () => store.$drop_last())), lines = n.appendChild(box());
    const r = spot(o, undefined, lines, (b, i) => {
      let c;
      (b._u = (d, v) => { i === v || (i = v, d |= 4); if (d < 0) c = Line(b, i); else if (d & 4) c._p(i) })(-1, i);
      b._n = c._n;
    }, 0);
    (o._u = d => { if (d & 2) each(r, store.$items().map((_, i) => i), d) })(-1);
    watch(o, () => item(store.$items(), chosen), () => print(item(store.$items(), chosen) + ' is chosen'));
    watch(o, () => store.$items().length, () => { if (chosen >= store.$items().length && chosen > 0) chosen = store.$items().length - 1, mark(o, 1) });
  }), () => {
    for (let i = 0; i < 3; i++) click('less'), print([...lines.querySelectorAll('p')].map(n => n.textContent).join(', '));
  }];
};
scenarios.inputs_that_are_computed = () => {
  const make_session = up => {
    const o = child(up);
    let name = 'nobody';
    o.$name = () => name, o.$sign_in = () => { name = 'Ana', mark(o, 1) };
    return o;
  };
  return [up => column(up, (o, n) => {
    const session = follow(o, service(o, 'session', make_session), 1, 64);
    let words = 'a', searches = 0, marks = [4];
    const query = memo(o, 1, () => words.trim()), next = () => searches + 1;
    const average = memo(o, 4, () => div(marks.reduce((a, b) => a + b, 0), marks.length));
    const search = function* () { searches = next(), mark(o, 2), print(`search ${searches}: ${query()}`); return query() };
    const write_report = function* () {
      if (!marks.length) { print('no marks'); return 'no marks' }
      print('report ' + average());
      return 'average ' + average();
    };
    const greet = function* () { print('hello ' + session.$name()); return session.$name() };
    const same = (a, b) => sameList(a[0], b[0], (a, b) => a === b) && a[1] === b[1];
    const found = load(o, 8, false, () => query(), search), report = load(o, 16, false, () => [share(marks), tried(average)()], write_report, same);
    const greeting = load(o, 32, false, () => session.$name(), greet);
    startLoads(o);
    n.append(push('space', () => { words += ' ', mark(o, 1) }), push('letter', () => { words += 'b', mark(o, 1) }));
    n.append(push('less', () => { marks = marks.slice(0, -1), mark(o, 4) }), push('more', () => { marks = [...marks, 2], mark(o, 4) }));
    n.append(push('sign in', () => session.$sign_in()), push('ask', () => print(average() + ' on average')));
    const shown = n.appendChild(text(line, ''));
    (o._u = d => { if (d & 56) shown.firstChild.data = [found, report, greeting].map(of => of._last ?? '-').join(', ') })(-1);
  }), () => {
    for (const name of ['space', 'letter', 'space', 'less', 'sign in', 'more', 'less', 'ask']) print(name), click(name);
  }];
};
scenarios.the_time_between_two_frames = () => [up => {
  const o = child(up), tell = time => print(`${time}, at ${m.clock._now()}`);
  o._n = text(line, 'turning');
  // The frames of a test come after 16ms, whatever the browser does.
  const frame = function* () { yield* sleep(16); return 16 };
  mount(o, () => start(o, function* () { for (let i = 0; i < 3; i++) tell(yield* frame()); yield* sleep(10), tell(yield* frame()) }()));
  return o;
}, () => { clock.advance(20), print('20'), clock.advance(100) }];
/** The code of a `defer`, which doesn't run in a program that has stopped. */
const unlessStopped = f => { if (!m.stopped._by) f() };
scenarios.a_defer_that_stops = () => [up => column(up, (o, n) => {
  let open = true;
  const work = function* (name) {
    try {
      try {
        try { yield* sleep(1000) } finally { unlessStopped(() => print(`${name}: third defer`)) }
      } finally { unlessStopped(() => { print(`${name}: second defer`), m.stop('program.panic', "it can't end") }) }
    } finally { unlessStopped(() => print(`${name}: first defer`)) }
  };
  const Panel = up => {
    const o = child(up);
    o._n = text(line, 'panel'), gone(o, () => print('the panel goes'));
    for (const name of ['older', 'newer']) mount(o, () => start(o, work(name)));
    return o;
  };
  n.append(push('close', () => { open = false, mark(o, 1) }));
  const r = spot(o, undefined, n.appendChild(box()), [b => { b._n = Panel(b)._n }]);
  (o._u = d => choose(r, open ? 0 : 1, d))(-1);
}), () => click('close')];
scenarios.one_of_two_calls_stops_at_its_end = () => {
  let query = '';
  return [up => {
    const o = child(up);
    const wait = function* (name) {
      print(`${name} waits`);
      try { yield* sleep(1000) } finally { unlessStopped(() => { print(`${name} ends`); if (name === 'right') m.stop('program.panic', "it can't end") }) }
    };
    o._n = push('type', () => { query += 'r', mark(o, 1) });
    watch(o, () => query, () => start(o, function* () {
      try { yield* all([begin(o, wait('left')), begin(o, wait('right'))]) } finally { unlessStopped(() => print('the search ends')) }
    }()));
    return o;
  }, () => { click('type'), click('type') }];
};
