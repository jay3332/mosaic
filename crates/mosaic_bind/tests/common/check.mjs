// Compares declarations with the package itself, in Node or in a page.
//
// Every expression is called, with a module around the real one: what isn't there throws, and what is called there isn't
// really called. So nothing happens, and each path to something is looked at. Then the functions that make a handle without
// needing one are really called, with simple values. What other functions use of a handle is looked for in what they made,
// and what they read there is compared with its type.
//
// A type is a text, such as `int`, or a list: `['list', type]`, `['named', name]`.

const isConstructor = value => {
  try { Reflect.construct(Object, [], value); return true } catch { return false }
};
const isClass = value => /^class\b/.test(Function.prototype.toString.call(value));
const simple = {
  void: undefined, bool: true, int: 1, int64: 1n, float: 1.5, char: '1', string: '1', bytes: new Uint8Array([1]),
};

/** `library`: `{ handles: [[name, foreign]], structs: { name: [[field, type]] }, enums: { name: [case] }, consts: [[name, type]], funcs: [[name, code, [[type, isOptional]], result]], said: [word] }` */
export function check(module, library) {
  const wrong = new Set, unsure = new Set, real = new WeakMap;
  const uses = new Map, sources = new Map(library.handles.map(([name]) => [name, new Set]));
  const foreign = new Map(library.handles);
  let made, isReal = false;

  /** Something about which nothing is known. */
  const any = () => {
    const proxy = new Proxy(function () {}, {
      get: (_, key) => {
        if (key === Symbol.toPrimitive) return () => '1';
        if (key === Symbol.iterator) return function* () {};
        return any();
      },
      set: () => true,
      has: () => true,
      apply: any,
      construct: any,
    });
    return proxy;
  };
  /** The value of a handle, which remembers what is taken from it. */
  const handle = (name, func) => new Proxy(function () {}, {
    get: (_, key) => {
      if (key === Symbol.toPrimitive) return () => '1';
      if (key === Symbol.iterator) return function* () {};
      if (typeof key === 'symbol' || key === 'toJSON') return undefined;
      const use = { member: key, func, isCalled: false };
      uses.set(name, [...uses.get(name) ?? [], use]);
      return new Proxy(function () {}, {
        get: (_, key) => key === Symbol.toPrimitive ? () => '1' : key === Symbol.iterator ? function* () {} : any(),
        set: () => true,
        apply: () => { use.isCalled = true; return any() },
        construct: any,
      });
    },
    set: () => true,
    has: () => true,
    apply: any,
    construct: any,
  });
  /** A part of the package. */
  const part = (value, path) => {
    if (Object(value) !== value || value instanceof Map || value instanceof Set) return value;
    const is = typeof value === 'function';
    const proxy = new Proxy(is && isConstructor(value) ? function () {} : is ? () => {} : {}, {
      get: (_, key) => {
        if (typeof key === 'symbol') return value[key];
        // What isn't there deeper inside can be `none`.
        if (!(key in value) && path === 'module') throw Error(`${path}.${key} isn't there`);
        return part(value[key], `${path}.${key}`);
      },
      set: (_, key) => {
        if (!(key in value)) throw Error(`${path}.${key} isn't there`);
        return true;
      },
      has: (_, key) => key in value,
      apply: () => {
        if (isClass(value)) throw Error(`${path} is a class, which needs \`new\``);
        return any();
      },
      construct: () => { made = value; return any() },
    });
    real.set(proxy, value);
    return proxy;
  };
  /** A value for a type. */
  const sample = (type, func, isAll, depth = 0) => {
    if (typeof type === 'string') return simple[type] ?? 1;
    const [kind, a, b] = type, inside = type => sample(type, func, isAll, depth + 1);
    switch (kind) {
      case 'optional': return isAll && depth < 3 ? inside(a) : undefined;
      case 'result': return inside(a);
      case 'list': return depth < 4 ? [inside(a)] : [];
      case 'set': return new Set([inside(a)]);
      case 'map': return new Map([[inside(a), inside(b)]]);
      case 'tuple': return a.map(inside);
      case 'func': return any;
    }
    if (library.enums[a]) return library.enums[a][0];
    if (library.structs[a]) return Object.fromEntries(library.structs[a].map(([name, type]) => [name, inside(type)]));
    if (!isReal) return handle(a, func);
    if (/^(HTML\w*)?Element$/.test(foreign.get(a)) && globalThis.document) return document.createElement('canvas');
    const [first] = [...sources.get(a) ?? []].filter(it => it.value !== undefined);
    if (!first) throw Error('nothing to give');
    return first.value;
  };
  /** Why a value isn't one of a type. */
  const problem = (type, value, depth = 0) => {
    const shown = () => { try { return typeof value + ' ' + String(value).slice(0, 40) } catch { return typeof value } };
    const is = ok => ok ? undefined : `gives ${shown()}, which isn't ${JSON.stringify(type)}`;
    if (typeof type === 'string') {
      switch (type) {
        case 'void': return;
        case 'bool': return is(typeof value === 'boolean');
        case 'string': return is(typeof value === 'string');
        case 'float': case 'float32': return is(typeof value === 'number');
        case 'int64': return is(typeof value === 'bigint');
        case 'bytes': return is(value instanceof Uint8Array);
        default: return is(Number.isInteger(value));
      }
    }
    const [kind, a, b] = type;
    if (depth > 4) return;
    const inside = (type, value) => problem(type, value, depth + 1);
    switch (kind) {
      case 'optional': return value === undefined || value === null ? undefined : inside(a, value);
      case 'result': return inside(a, value);
      case 'list': return Array.isArray(value) ? value.slice(0, 20).map(it => inside(a, it)).find(Boolean) : is(false);
      case 'set': return is(value instanceof Set);
      case 'map': return value instanceof Map ? [...value].slice(0, 20).map(it => inside(a, it[0]) ?? inside(b, it[1])).find(Boolean) : is(false);
      case 'tuple': return Array.isArray(value) && value.length === a.length ? a.map((type, i) => inside(type, value[i])).find(Boolean) : is(false);
      case 'func': return is(typeof value === 'function');
    }
    if (library.enums[a]) return is(library.enums[a].includes(value));
    if (!library.structs[a]) return is(value !== undefined && value !== null);
    if (Object(value) !== value) return is(false);
    return library.structs[a].map(([name, type]) => {
      const it = inside(type, value[name]);
      return it && `${name} ${it}`;
    }).find(Boolean);
  };
  const handleOf = type => {
    if (!type || typeof type === 'string') return;
    return type[0] === 'named' ? sources.has(type[1]) ? type[1] : undefined
      : type[0] === 'optional' || type[0] === 'result' ? handleOf(type[1]) : undefined;
  };
  const evaluate = (name, code, module) => {
    const func = new Function('module', `return (${code})`)(module);
    if (typeof func !== 'function') throw Error("isn't a function");
    return func;
  };

  const fake = part(module, 'module');
  for (const [name, code, params, result] of library.funcs) {
    for (const isAll of [true, false]) {
      made = undefined;
      try {
        const args = params.map(([type, isOptional]) => !isAll && isOptional ? undefined : sample(type, name, isAll));
        const end = evaluate(name, code, fake)(...args);
        if (made) sources.get(handleOf(result))?.add({ prototype: made.prototype ?? {} });
        // A value of the package itself, which something without parameters reads.
        if (!params.length && (real.has(end) || Object(end) !== end)) {
          const it = problem(result, real.get(end) ?? end);
          if (it) wrong.add(`${name} ${it}`);
        }
      } catch (e) {
        const text = `${name}: ${e?.message ?? e}`;
        (/(document|window) is not defined|Invalid URL/.test(text) ? unsure : wrong).add(text);
      }
    }
  }
  // `(chart) => chart.step()` can do anything to its object, or never end with these values, so it isn't really called.
  const isMethod = ([, code]) => /^\((\w+)[^)]*\) => \1\b/.test(code);
  // What needs one of its kind only changes it. `new Control(options)` can have another one, but doesn't need it.
  const isChange = ([, , [first], result]) => first && !first[1] && handleOf(first[0]) === handleOf(result);
  const makers = library.funcs.filter(it => sources.has(handleOf(it[3])) && !isChange(it));
  const unmade = new Set(makers.filter(it => !isMethod(it)));
  isReal = true;
  // Those that need another handle can get one after the first round.
  for (let round = 0; round < 3; round++) for (const it of unmade) {
    const [name, code, params, result] = it;
    try {
      const value = evaluate(name, code, module)(...params.map(([type, isOptional]) => isOptional ? undefined : sample(type, name, false)));
      if (Object(value) !== value || typeof value.then === 'function') continue;
      sources.get(handleOf(result)).add({ value, prototype: {} });
      unmade.delete(it);
    } catch {}
  }
  // A `ZodType` can be of many classes, and only some have what a function of one of them takes from it. So what was made
  // from another handle can only show that something is there.
  const needsHandle = it => it[2].some(([type, isOptional]) => !isOptional && handleOf(type));
  const uncertain = new Set(makers.filter(it => unmade.has(it) || isMethod(it) || needsHandle(it)).map(it => handleOf(it[3])));
  for (const [name, type] of library.consts) {
    const it = name in module ? problem(type, module[name]) : "isn't there";
    if (it) wrong.add(`${name} ${it}`);
  }

  // What the functions of a handle use, in what the package makes it with.
  let members = 0;
  const funcs = new Map(library.funcs.map(it => [it[0], it]));
  for (const [name, all] of uses) {
    const samples = [...sources.get(name) ?? []].map(({ value, prototype }) =>
      ({ value, has: key => key in prototype || value !== undefined && (key in value || value[key] !== undefined) }));
    const isSure = samples.length && !uncertain.has(name);
    for (const { member, func, isCalled } of all) {
      members += 1;
      const [, code, params, result] = funcs.get(func);
      if (!samples.some(it => it.has(member))) {
        const isNone = !isCalled && result[0] === 'optional';
        if (!isNone) (isSure ? wrong : unsure).add(`${func}: ${name} has no ${member}`);
        continue;
      }
      // Only reads, since nobody knows what a method does.
      if (isCalled || params.length !== 1 || handleOf(params[0][0]) !== name) continue;
      for (const { value } of samples.filter(it => it.value !== undefined && it.has(member))) {
        let it;
        try { it = problem(result, evaluate(func, code, module)(value)) } catch (e) { it = `: ${e?.message ?? e}` }
        if (it) (isSure ? wrong : unsure).add(`${func} ${it}`);
      }
    }
  }
  // What is there, and neither written nor left out with a word. The declarations may not know it either.
  const said = new Set(library.said), silent = new Set;
  const look = (value, path, depth) => {
    if (Object(value) !== value || Array.isArray(value) || ArrayBuffer.isView(value)) return;
    const inner = typeof value === 'function'
      ? [...Object.getOwnPropertyNames(value).filter(it => !['length', 'name', 'prototype', 'arguments', 'caller'].includes(it)), ...Object.getOwnPropertyNames(value.prototype ?? {})]
      : Object.keys(value);
    for (const key of inner) {
      if (/^(_|constructor$|default$|__esModule$|toString$|\d)/.test(key)) continue;
      if (!said.has(key)) silent.add(path + key);
      if (depth) try { look(value[key], `${path}${key}.`, depth - 1) } catch {}
    }
  };
  look({ ...module }, '', 1);
  if (!Object.keys(module).some(it => it !== 'default')) look(module.default, '', 1);
  return { functions: library.funcs.length, members, unsure: [...unsure], wrong: [...wrong], silent: [...silent] };
}
