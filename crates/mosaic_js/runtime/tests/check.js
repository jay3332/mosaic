// What tests are made of, in node and in the browser.
import { stopped } from '../src/stop.js';

export const tests = [];
export const test = (name, f) => { tests.push([name, f]) };
export const show = x => JSON.stringify(x, (_, v) =>
  typeof v === 'bigint' ? v + 'n' : v === undefined ? '(undefined)' : typeof v === 'number' && !(v * 0 === 0) ? `(${v})` : Object.is(v, -0) ? '(-0)'
    : v instanceof Uint8Array ? ['Bytes', ...v] : v instanceof Map ? ['Map', ...v] : v instanceof Set ? ['Set', ...v] : v);
export const same = (found, wanted, note = '') => {
  if (show(found) !== show(wanted)) throw Error(`${note}\n    found  ${show(found)}\n    wanted ${show(wanted)}`);
};
export const stops = (f, part = '') => {
  let error;
  try { f() } catch (e) { error = e }
  // The tests after it are for a program that goes on.
  stopped._by = undefined;
  if (!error) throw Error('should have stopped');
  if (!error.message.includes(part)) throw Error(`stopped with "${error.message}" and not with "${part}"`);
};
/** Runs the tests, and gives the names of those that passed and the messages of those that failed. `begins`, if there is one, hears the name of each before it runs. */
export const runTests = async (filter, begins) => {
  const failed = [], passed = [];
  let n = 0;
  for (const [name, f] of tests) if (!filter || name.includes(filter)) {
    n++, begins?.(name);
    try { await f(), passed.push(name) } catch (e) { failed.push(`${name}: ${e.stack?.includes(e.message) ? e.stack : e.message + '\n' + e.stack}`) }
  }
  return { n, failed, passed };
};
/** Random numbers that are the same each time. */
export const dice = seed => {
  const step = () => {
    seed = seed + 0x6d2b79f5 | 0;
    let t = Math.imul(seed ^ seed >>> 15, 1 | seed);
    t = t + Math.imul(t ^ t >>> 7, 61 | t) ^ t;
    return ((t ^ t >>> 14) >>> 0) / 4294967296;
  };
  const below = n => Math.floor(step() * n);
  return { below, pick: list => list[below(list.length)], chance: p => step() < p };
};
