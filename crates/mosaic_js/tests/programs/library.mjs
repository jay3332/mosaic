// The library that `foreign.mos` uses.
export const most = 41;
export const moment = (...given) => 'now ' + given.length;
export const start_counter = n => ({ n });
export const stop = c => { c.stopped = true };
export const say = (what, many, mode, tint, letter) => [what, typeof many, many + 1n, mode, tint.toString(16), letter].join('|');
export const move = (points, by) => {
  const moved = points.map(p => ({ x: p.x + by[0], y: p.y + by[1], more: 1 }));
  // Nobody minds what happens to what was made for the call.
  points.length = 0;
  return moved;
};
export const countAll = words => words.reduce((m, w) => m.set(w, (m.get(w) ?? 0) + 1), new Map);
export const maybe = n => n === undefined ? null : `<${n}>`;
export const bytes = data => {
  if (!(data instanceof Uint8Array)) throw Error('no bytes');
  return data.map(b => b + 1);
};
export const parse = text => {
  if (!/^\d+$/.test(text)) throw Error(`"${text}" has no digits`);
  return +text;
};
export const fail = text => { throw Error(text) };
export const each = (items, change) => items.map(n => change(n));
export const later = async n => {
  await new Promise(done => setTimeout(done, 5 / n));
  if (n < 0) throw Error('too late');
  return n;
};
export const visit = (words, options, seen) => {
  if (words === null || words === undefined) return null;
  const { from, name } = options, some = words.slice(from);
  some.forEach((word, i) => { if (seen((name ?? '-') + word, i) !== undefined) throw Error('void gives nothing') });
  return some.map(word => word.charCodeAt(0));
};
export const draw = look => {
  const { size, name, wide } = { size: 1, name: 'a', ...look };
  return `${name}${size}${wide ? '!' : ''}`;
};
const closed = [];
export const open_store = name => ({ name });
export const close_store = store => closed.push(store.name) - 1;
export const first_page = ({ store }) => ({ store, cursors: 0 });
export const open_cursors = pages => pages.filter(page => page).map(page => ({ name: page.store.name + ++page.cursors }));
export const value = cursor => cursor.name;
export const close_cursor = cursor => { closed.push(cursor.name) };
export const closings = () => closed.join();
export const told = (...all) => all.length;
export const walk = (items, visit) => items.reduce((sum, n) => sum + (visit ? visit(n) : n), 0);
