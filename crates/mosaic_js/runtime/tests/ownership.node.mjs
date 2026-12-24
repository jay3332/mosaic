// Random programs, turned into JavaScript by the rules in README.md ("Ownership"), against a model that copies everything all the time.
import * as v from '../src/value.js';
import { dice, same, stops, test } from './check.js';

// Types: 'int', { list: T }, { map: T } (string keys), { fields: { a: T, … } }
const int = 'int', list = of => ({ list: of }), map = of => ({ map: of }), struct = fields => ({ fields });
const tags = struct({ n: int, a: list(int) }), deep = struct({ n: int, t: tags, m: map(list(int)) });
const types = [list(int), list(list(int)), tags, list(tags), map(list(int)), deep, list(deep), map(tags), struct({ x: list(tags), y: list(tags) })];
const id = t => JSON.stringify(t), own = t => t.list ? 'ownList' : t.map ? 'ownMap' : 'ownStruct', ownable = t => t !== int;

const plain = x => Array.isArray(x) ? x.map(plain) : x instanceof Map ? new Map(Array.from(x, ([k, y]) => [k, plain(y)])) : x && typeof x === 'object' ? Object.fromEntries(Object.entries(x).filter(([k]) => k !== '_own').map(([k, y]) => [k, plain(y)])) : x;

/** Makes a program: its JavaScript, and the same for the model, where every read and every store copies everything. */
const program = (seed, { sharing = true } = {}) => {
  const { below, pick, chance } = dice(seed), vars = [];
  // `fixed`: what can only be read: parameters, and the items of loops. `changed`: which variables the statements that are being made change.
  let js = [], model = [], fixed = [], changed = new Set, tmp = 0;
  const share = (t, code) => ownable(t) && sharing ? `share(${code})` : code;
  const copy = code => `plain(${code})`;
  const literal = (t, depth = 0) => {
    if (t === int) { const n = String(below(100)); return [n, n] }
    if (t.fields) {
      const parts = Object.entries(t.fields).map(([k, f]) => [k, value(f, depth + 1)]);
      return [0, 1].map(i => `{ ${parts.map(([k, c]) => `$${k}: ${c[i]}`).join(', ')} }`);
    }
    const parts = Array.from({ length: below(4) }, () => value(t.list || t.map, depth + 1));
    if (t.list) return [0, 1].map(i => `[${parts.map(c => c[i]).join(', ')}]`);
    return [0, 1].map(i => `new Map([${parts.map((c, k) => `['k${k}', ${c[i]}]`).join(', ')}])`);
  };
  /** All ways to something inside a variable, as steps. Indexes and keys may miss: such statements are skipped in both. */
  const paths = (wanted, from = [...vars, ...fixed]) => {
    const found = [];
    const visit = (t, steps, name) => {
      if (id(t) === id(wanted)) found.push({ name, steps, t });
      if (steps.length > 3) return;
      if (t.list) visit(t.list, [...steps, { index: below(4), of: t }], name);
      if (t.map) visit(t.map, [...steps, { key: 'k' + below(4), of: t }], name);
      if (t.fields) for (const k in t.fields) visit(t.fields[k], [...steps, { field: k, of: t }], name);
    };
    from.forEach(x => visit(x.t, [], x.name));
    return found;
  };
  const step = (code, s) => s.field ? `${code}.$${s.field}` : s.key ? `${code}.get('${s.key}')` : `${code}[${s.index}]`;
  const read = p => p.steps.reduce(step, p.name);
  const exists = p => p.steps.map((_, i) => p.steps.slice(0, i + 1).reduce(step, p.name)).filter((_, i) => !p.steps[i].field).map(c => `${c} !== undefined`);
  let guards = [];
  /** An expression that is stored somewhere. */
  const value = (t, depth = 0) => {
    const from = paths(t);
    if (from.length && chance(depth ? .4 : .6)) {
      const p = pick(from), code = read(p), what = below(6);
      guards.push(...exists(p));
      if (t.list && what === 0) return [`shareAll(${code}.slice(1))`, copy(code + '.slice(1)')].map((c, i) => i || ownable(t.list) && sharing ? c : `${code}.slice(1)`);
      if (t.list && what === 1 && guards.push(`${code}.length < 6`)) return [`${ownable(t.list) && sharing ? 'shareAll' : ''}(${code}.concat(${code}))`, copy(`${code}.concat(${code})`)];
      if (t.list && what === 2) return [`${ownable(t.list) && sharing ? 'shareAll' : ''}(${code}.toReversed())`, copy(`${code}.toReversed()`)];
      return [share(t, code), copy(code)];
    }
    return literal(t, depth);
  };
  const emit = (a, b) => {
    const all = guards.length ? `if (${guards.join(' && ')}) ` : '';
    js.push(`${all}{ ${a} }`), model.push(`${all}{ ${b} }`), guards = [];
  };
  /** Statements that make what `p` leads to the only one of its kind, and the name of the constant that has it. */
  const owned = p => {
    const root = vars.find(x => x.name === p.name).t, code = [`${p.name} = ${own(root)}(${p.name}, 1);`];
    let holder = p.name;
    p.steps.forEach((s, i) => {
      const t = i + 1 < p.steps.length ? p.steps[i + 1].of : p.t, name = 't' + tmp++, target = step(holder, s);
      code.push(s.key ? `const ${name} = ${own(t)}(${target}, ${holder}); ${holder}.set('${s.key}', ${name});` : `const ${name} = ${target} = ${own(t)}(${target}, ${holder});`);
      holder = name;
    });
    return [code.join(' '), holder];
  };

  const first = Array.from({ length: 5 }, (_, i) => ({ name: 'v' + i, t: pick(types) }));
  first.forEach(x => {
    const [a, b] = literal(x.t);
    js.push(`let ${x.name} = ${a};`), model.push(`let ${x.name} = ${b};`);
  });
  vars.push(...first);
  js.push('const held = [];'), model.push('const held = [];');
  /** Some statements on their own, for loops and functions: their code, and what they change. */
  const inner = (depth, more) => {
    const outside = [js, model, fixed, changed];
    [js, model, fixed, changed] = [[], [], [...fixed, ...more], new Set];
    for (let n = 1 + below(3); n--;) statement(depth + 1);
    const result = [js.join(' '), model.join(' '), changed];
    [js, model, fixed, changed] = outside;
    result[2].forEach(name => changed.add(name));
    return result;
  };
  const statement = depth => {
    const what = below(depth < 2 ? 13 : 10), x = pick(vars), k = tmp++;
    if (what > 9) {
      const from = paths(pick(types.filter(t => what > 11 || t.list)));
      if (!from.length) return;
      const p = pick(from), code = read(p), late = (code, inside) => sharing && ownable(p.t) && (inside.has(p.name) || !vars.some(x => x.name === p.name)) ? `share(${code})` : code;
      if (what < 12) {
        // A loop over something, with loops and changes in it.
        const [a, b, inside] = inner(depth, [{ name: 'i' + k, t: p.t.list }]);
        guards.push(...exists(p));
        return emit(`let n${k} = 0; for (const i${k} of ${late(code, inside)}) if (n${k}++ < 2) { ${a} }`, `let n${k} = 0; for (const i${k} of ${copy(code)}) if (n${k}++ < 2) { ${b} }`);
      }
      // A function with a variable of its own, that gives back this one or its parameter.
      const own = { name: 'q' + k, t: p.t }, y = vars.find(y => id(y.t) === id(p.t)), param = chance(.2);
      vars.push(own);
      const [a, b, inside] = inner(depth, [{ name: 'p' + k, t: p.t }]);
      vars.splice(vars.indexOf(own), 1);
      if (y) changed.add(y.name);
      guards.push(...exists(p));
      return emit(`const f${k} = p${k} => { let q${k} = ${share(p.t, 'p' + k)}; ${a} return ${param ? share(p.t, 'p' + k) : 'q' + k} }; const r${k} = f${k}(${late(code, inside)}); ${y ? `${y.name} = r${k};` : ''}`,
        `const f${k} = p${k} => { let q${k} = ${copy('p' + k)}; ${b} return ${param ? copy('p' + k) : 'q' + k} }; const r${k} = f${k}(${copy(code)}); ${y ? `${y.name} = r${k};` : ''}`);
    }
    if (what === 0 || what === 1 || what === 3) changed.add(x.name);
    if (what === 0) { const [a, b] = value(x.t); emit(`${x.name} = ${a};`, `${x.name} = ${b};`) }
    // The last use of a variable, which gets something else right after: no `share`.
    else if (what === 1) {
      const y = vars.find(y => y !== x && id(y.t) === id(x.t));
      if (!y) return;
      changed.add(y.name);
      const [a, b] = literal(y.t);
      if (a.includes(y.name) || a.includes(x.name)) { guards = []; return }
      emit(`${x.name} = ${y.name}; ${y.name} = ${a};`, `${x.name} = ${y.name}; ${y.name} = ${b};`);
    }
    // Something remembers a value: a property, a watch, a capture.
    else if (what === 2) emit(`held.push(${share(x.t, x.name)});`, `held.push(${copy(x.name)});`);
    // A loop that changes what it goes through.
    else if (what === 3 && x.t.list) {
      const [a, b] = value(x.t.list), late = sharing ? `share(${x.name})` : x.name;
      emit(`let n = 0; for (const item of ${late}) if (n++ < 2) { const a = ${a}; ${x.name} = ownList(${x.name}, 1); ${x.name}.push(a); }`, `let n = 0; for (const item of ${copy(x.name)}) if (n++ < 2) ${x.name}.push(${b});`);
    } else {
      // Something inside is changed in place.
      const all = [];
      types.concat(tags, list(tags), list(int), map(list(int))).forEach(t => all.push(...paths(t, vars)));
      const p = pick(all), t = p.t;
      changed.add(p.name);
      if (t.list) {
        const op = below(7), [a, b] = value(t.list), code = read(p), i = below(3);
        guards.push(...exists(p));
        if (op > 0 && op < 4) guards.push(`${code}.length > ${i}`);
        const [before, name] = owned(p);
        if (op === 0 || op > 5) emit(`const a = ${a}; ${before} ${name}.push(a);`, `${code}.push(${b});`);
        else if (op === 1) emit(`const a = ${a}; ${before} ${name}[at(${name}, ${i})] = a;`, `${code}[${i}] = ${b};`);
        else if (op === 2) {
          // What is taken out goes to a variable, or nowhere.
          const y = vars.find(y => id(y.t) === id(t.list) && y.name !== p.name);
          if (y) changed.add(y.name);
          emit(`${before} const out = removeAt(${name}, ${i}); ${y ? `${y.name} = out;` : ''}`, `const out = ${code}.splice(${i}, 1)[0]; ${y ? `${y.name} = out;` : ''}`);
        } else if (op === 3) emit(`const a = ${a}; ${before} insert(${name}, a, ${i});`, `${code}.splice(${i}, 0, ${b});`);
        else if (op === 4) emit(`${before} ${name}.reverse();`, `${code}.reverse();`);
        else {
          const [a, b] = value(t);
          guards.push(`${code}.length < 6`);
          emit(`const a = ${a}; ${before} ${name}.push(...${ownable(t.list) && sharing ? 'shareAll(a)' : 'a'});`, `${code}.push(...${b});`);
        }
      } else if (t.map) {
        const [a, b] = value(t.map), code = read(p), key = `'k${below(4)}'`;
        guards.push(...exists(p));
        const [before, name] = owned(p);
        if (chance(.7)) emit(`const a = ${a}; ${before} ${name}.set(${key}, a);`, `${code}.set(${key}, ${b});`);
        else {
          const y = vars.find(y => id(y.t) === id(t.map) && y.name !== p.name);
          if (y) changed.add(y.name);
          emit(`${before} const out = removeKey(${name}, ${key}); ${y ? `if (out) ${y.name} = out;` : ''}`, `const out = ${code}.get(${key}); ${code}.delete(${key}); ${y ? `if (out) ${y.name} = out;` : ''}`);
        }
      } else {
        const k = pick(Object.keys(t.fields)), [a, b] = value(t.fields[k]), code = read(p);
        guards.push(...exists(p));
        const [before, name] = owned(p);
        emit(`const a = ${a}; ${before} ${name}.$${k} = a;`, `${code}.$${k} = ${b};`);
      }
    }
  };
  for (let n = 12 + below(30); n--;) statement(0);
  const check = `check([${vars.map(x => x.name)}, held]);`;
  return [js, model].map(lines => `'use strict'; ${lines.map((l, i) => i < 6 ? l : l + '\n' + check).join('\n')}`);
};
/** What the variables have after each statement. Ends when that gets long, or after `most` statements. */
const runIt = (code, most = 1e9) => {
  const seen = [], end = {};
  try {
    new Function('plain', 'check', ...Object.keys(v), code)(plain, x => {
      seen.push(JSON.stringify(plain(x), (_, y) => y instanceof Map ? [...y] : y));
      if (seen.length === most || seen.at(-1).length > 3000) throw end;
    }, ...Object.values(v));
  } catch (e) { if (e !== end) throw e }
  return seen;
};
const differs = (seed, options) => {
  const [js, model] = program(seed, options);
  let a, b;
  try { b = runIt(model), a = runIt(js, b.length) } catch (e) { return [e.stack, js, model] }
  const i = a.findIndex((x, i) => x !== b[i]);
  return i < 0 ? undefined : [`after statement ${i}`, a[i], b[i], js];
};

// `PROGRAMS=20000 node run.mjs ownership` tries more.
test('thousands of random programs show no aliasing', () => {
  for (let seed = 1; seed <= (process.env.PROGRAMS || 1000); seed++) {
    const wrong = differs(seed);
    if (wrong) throw Error(`seed ${seed}: ${wrong.join('\n\n')}`);
  }
});
test('without `share`, the same test finds aliasing', () => {
  let found = 0;
  for (let seed = 1; seed <= 300; seed++) if (differs(seed, { sharing: false })) found++;
  if (found < 50) throw Error(`only ${found}`);
});

test('typical changes of a long list copy nothing', () => {
  const { ownList, item, at, share, removeAt } = v;
  let rows = Array.from({ length: 10000 }, (_, i) => ({ $id: i, $label: '' }));
  rows = ownList(rows, 1);
  const first = rows, untouched = rows[7];
  rows = ownList(rows, 1), rows.push({ $id: -1, $label: '' });
  rows = ownList(rows, 1), rows[at(rows, 5)] = { $id: item(rows, 5).$id, $label: 'new' };
  rows = ownList(rows, 1), removeAt(rows, 3);
  same([rows === first, rows.length, rows[6] === untouched], [true, 10000, true]);
  // Somebody holds it: one copy, and none after that.
  const held = share(rows);
  rows = ownList(rows, 1), rows.push({}), same([rows === held, held.length], [false, 10000]);
  const second = rows;
  rows = ownList(rows, 1), rows.push({}), same(rows === second, true);
});
test('a list deep inside is not copied either', () => {
  const { ownList, ownStruct, item } = v;
  let board = [{ $name: 'a', $cards: Array.from({ length: 10000 }, (_, i) => i) }, { $name: 'b', $cards: [] }];
  const push = (i, card) => {
    board = ownList(board, 1);
    const column = board[i] = ownStruct(item(board, i), board), cards = column.$cards = ownList(column.$cards, column);
    cards.push(card);
    return cards;
  };
  const first = push(0, 1);
  same([push(0, 2) === first, push(0, 3) === first, push(1, 1) === push(1, 2), first.length], [true, true, true, 10003]);
});
