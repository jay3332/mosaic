// Lists, maps and sets as values. README.md, "Ownership", says when generated code calls `share` and the `own…` functions.
import { stop, stopped } from './stop.js';

/** Ends ownership: the value is about to be held in a second place. */
export const share = x => (x && x._own && (x._own = 0), x);
/** After an operation that puts the items of one collection into another, when items can be owned themselves. */
export const shareAll = items => (items.forEach(share), items);

/** The list to change in place: `x` itself when `owner` is the only one who has it, else a copy. */
export const ownList = (x, owner) => x._own === owner ? x : (x = x.slice(), x._own = owner, x);
export const ownMap = (x, owner) => x._own === owner ? x : (x = new Map(x), x._own = owner, x);
export const ownSet = (x, owner) => x._own === owner ? x : (x = new Set(x), x._own = owner, x);
/** For structs that hold collections which are changed in place. */
export const ownStruct = (x, owner) => x._own === owner ? x : { ...x, _own: owner };

/** Hands on something that is changed by a function, and belongs to it meanwhile if it belonged to `owner`. */
export const lend = (x, owner) => (x._own && (x._own = x._own === owner ? 1 : 0), x);
/** Takes back what the function gives. */
export const keep = (x, owner) => (x._own && (x._own = x._own === 1 ? owner : 0), x);

/** Whether the condition of a refinement type is true for a value from outside. It isn't if it stops. */
export const holds = (test, x) => {
  try { return test(x) } catch {
    stopped._by = undefined;
    return false;
  }
};
/** A constant that is computed when it is first used. */
export const lazy = f => {
  let x, known;
  return () => known ? x : (x = f(), known = true, x);
};

/** An index that exists. */
export const at = (list, i) => i >= 0 && i < list.length ? i : stop('list.index', `${i} is outside of a list with ${list.length} items`);
export const item = (list, i) => list[at(list, i)];
export const filled = (n, value) => n < 0 ? stop('list.index', 'a list with a negative number of items') : Array(n).fill(value);
export const sliceList = (list, start, end) => list.slice(Math.max(start, 0), Math.max(end, 0));

// These three change a list that is already owned.
export const insert = (list, value, i) => { list.splice(i === list.length ? i : at(list, i), 0, value) };
export const removeAt = (list, i) => list.splice(at(list, i), 1)[0];
export const removeKey = (map, key) => { const value = map.get(key); map.delete(key); return value };
/** `set.insert`: true when it was not there. */
export const insertItem = (set, value) => !set.has(value) && !!set.add(value);

// "Is the same as the remembered value." `===` where that is enough: ints, strings, bools, enums without payloads.
export const sameNumber = (a, b) => a === b || a !== a && b !== b;
export const sameList = (a, b, same) => a === b || a.length === b.length && a.every((x, i) => same(x, b[i]));
/** Also for sets, whose entries are pairs of the same item. Order counts, because loops can tell. */
export const sameMap = (a, b, sameKey, same) => a === b || a.size === b.size && sameList([...a], [...b], (x, y) => sameKey(x[0], y[0]) && same(x[1], y[1]));

export const isSame = (a, b) => a === b;
/** Also for sets with texts for their items. */
export const sameSet = (a, b) => a === b || a.size === b.size && sameList([...a.keys()], [...b.keys()], isSame);
// `==`, for which order doesn't count. NaN isn't equal to itself, so the same list needn't be equal to itself either.
export const equalList = (a, b, equal) => a.length === b.length && a.every((x, i) => equal(x, b[i]));
export const equalMap = (a, b, equal) => a.size === b.size && [...a].every(([key, x]) => b.has(key) && equal(x, b.get(key)));
export const equalSet = (a, b) => a.size === b.size && [...a.keys()].every(key => b.has(key));

// Maps whose keys are structs, tuples, lists or enums with payloads: a Map from a text that is different for different keys to `[key, value]`.
// `id` makes the text. Sets of such items are Maps from the text to the item.
export const getBy = (map, id, key) => map.get(id(key))?.[1];
export const setBy = (map, id, key, value) => {
  const text = id(key), entry = map.get(text);
  map.set(text, [entry ? entry[0] : key, value]);
};
export const removeBy = (map, id, key) => removeKey(map, id(key))?.[1];
export const keysBy = map => Array.from(map.values(), entry => entry[0]);
export const valuesBy = map => Array.from(map.values(), entry => entry[1]);
export const insertBy = (set, id, value) => !set.has(id(value)) && !!set.set(id(value), value);
export const mapFrom = (pairs, id) => {
  const map = new Map;
  pairs.forEach(([key, value]) => setBy(map, id, key, value));
  return map;
};
/** The text for a map or set in a key. `write` gives one for each entry. */
export const keyOfEntries = (entries, write) => {
  const texts = [];
  entries.forEach((value, key) => texts.push(write(value, key)));
  return '{' + texts.sort() + '}';
};
/** `kernel.over`: the lists have the same number of items. */
export const sameCounts = (first, ...others) => others.forEach(other => other.length === first.length
  || stop('kernel.counts', `\`over\` was given a list with ${first.length} items and one with ${other.length}`));
export const setFrom = (items, id) => {
  const set = new Map;
  items.forEach(x => insertBy(set, id, x));
  return set;
};
