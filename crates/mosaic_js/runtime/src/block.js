// Nodes and blocks: templates, `if`, `match`, `for`, slots.
import { owner, adopt, kill, flag, now, upTo, top, turn, run, VIEWS } from './tree.js';
import { lastExit, leave, stages, beforeChange, enter, freshNodes } from './motion.js';

/** Gives a function that makes the node in `html`, or with `many` a fragment with all of them. */
export const template = (html, many) => {
  let node;
  return () => {
    if (adopting._nodes) return nextAdopted(html);   //?ADOPT
    return (node ||= parse(html, many)).cloneNode(true);
  };
};
export const parse = (html, many) => {
  const t = document.createElement('template');
  t.innerHTML = html;
  // Nodes that belong to the document are cloned into it, and need not be moved there when they are inserted.
  const nodes = document.adoptNode(t.content);
  return many ? nodes : nodes.firstChild;
};

// The first screen, which is in the HTML already. The first node of each template has an attribute `_`, or is a comment that begins with `_`. Its value is the
// number of the template in the order in which the program makes them, and for one with several nodes `+` and how many nodes further the last one is.
export const adopting = { _nodes: null, _i: 0 };
export const markOf = n => {
  if (isGap(n)) return '';                                      //?GAPS
  if (n.nodeType === 8) return n.data[0] === '_' ? n.data.slice(1) : null;      //?SEVERAL
  return n.nodeType === 1 ? n.getAttribute('_') : null;
};
/** The comment before a place whose blocks aren't in the page, because they depend on the time. They are made anew. */
export const isGap = n => n?.nodeType === 8 && n.data === '?';
export const nodeAfter = (n, count) => {
  while (count--) n = n.nextSibling;
  return n;
};
export const moreOf = mark => +mark.split('+')[1] || 0;
export const nextAdopted = html => {
  const n = adopting._nodes[adopting._i++];
  let start = '<' + n.localName;
  if (n.nodeType === 8) start = '<!';                           //?SEVERAL
  if (!html.startsWith(start)) throw n;
  if (moreOf(markOf(n))) return severalFrom(n, nodeAfter(n, moreOf(markOf(n))));    //?SEVERAL
  return n;
};
/** In place of a fragment. */
export const severalFrom = (n, last) => ({ firstChild: n, lastChild: last, insertBefore: (own, at) => n.parentNode.insertBefore(own, at || last.nextSibling) });
/** The `i`-th node of a template in `parent`, where blocks and components can be before it, which the page has already. */
export const nodeAt = (parent, i) => {
  // What a template with several nodes gives begins with its own first one, which has a mark too.
  let n = parent.firstChild, own = !parent.nodeType;
  for (; ; own = false) {
    const mark = own || !adopting._nodes ? null : markOf(n);
    if (mark !== null) n = nodeAfter(n, moreOf(mark) + 1);
    else if (i--) n = n.nextSibling;
    else return n;
  }
};
export const findAdopted = into => {
  const nodes = adopting._nodes = [];
  let found = into.querySelectorAll('[_]');
  found = marksIn(into);                                        //?SEVERAL
  adopting._i = 0;
  found.forEach((n, i) => {
    const number = parseInt(markOf(n));
    nodes[number >= 0 ? number : i] = n;
  });
};
/** Every node with a mark, comments too. */
export const marksIn = into => {
  const found = document.evaluate('.//*[@_]|.//comment()[starts-with(.,"_")]', into, null, 7);
  return Array.from({ length: found.snapshotLength }, (_, i) => found.snapshotItem(i));
};
/** In `make`, templates give the nodes of `into`. All of them have to be used. */
export const withAdopted = (make, into) => {
  findAdopted(into);
  try {
    make();
    if (adopting._i < adopting._nodes.length) throw into;
    into.querySelectorAll('[_w]').forEach(el => el.style.visibility = '');   //?GAPS
  } finally {
    adopting._nodes = null;
  }
};
/** Starts the program with the nodes that are in `into`. If they aren't those that it makes, because something has changed the page, it begins again with an empty one. */
export const runAdopted = (make, into) => into.firstChild ? turn(() => {
  freshNodes().add(into);                                      //?ENTER
  try {
    withAdopted(() => top._root = make(top), into);
  } catch (error) {
    console.warn('the HTML is not that of this program', error);   //?DEV
    while (top._in.length) kill(top._in.pop());
    top._made = {}, top._services = 0;                         //?SCOPE
    into.textContent = '';
    placeNodes(top._root = make(top), into, null);
  }
}) : run(make, into);
/** Runs `make` for something that depends on the visitor, and is not in the page. */
export const withoutAdopted = make => {
  const nodes = adopting._nodes;
  adopting._nodes = null;
  const result = make();
  adopting._nodes = nodes;
  return result;
};

export const lastOf = b => b._e || b._n;
/** Puts the nodes of a block before `at`. `how` is a method of nodes. */
export const placeNodes = (b, parent, at, how = 'insertBefore') => {
  if (adopting._nodes && b._n.isConnected) return;             //?ADOPT
  for (let n = b._n, next; n; n = next) {
    next = b._e && n !== b._e ? n.nextSibling : null;
    parent[how](n, at);
  }
};
/** Puts a component before `at`, a node of the template, and gives the node that the template goes on with. */
export const put = (parent, b, at) => {
  placeNodes(b, parent, at);
  if (adopting._nodes) return lastOf(b).nextSibling;           //?ADOPT
  return at;
};
export const removeNodes = b => {
  if (b._e) while (b._n.nextSibling !== b._e) b._n.nextSibling.remove();
  b._e?.remove();
  b._n.remove();
};
/** Removes a block: effects first, then its nodes, which may stay a while for an exit transition. */
export const drop = b => {
  lastExit(b);                                                 //?EXIT
  kill(b);
  if (leave(b)) return;                                        //?EXIT
  removeNodes(b);
};

/**
 * A place where blocks appear. `at` is the node that they are put before, or there is none and they are everything inside of `parent`.
 * When nothing in the blocks has to be removed or marked, `up` is 0.
 */
export const spot = (up, at, parent, make, uses, key) => {
  const r = {
    _up: up,
    _in: [],
    _n: undefined,
    _e: undefined,
    _u: undefined,
    _v: undefined,
    _dirty: 0,
    _path: 0,
    _scope: up && up._scope,   //?SCOPE
    _at: at,
    _parent: parent,
    _make: make,
    _uses: uses,          // cells that the contents of its blocks depend on
    _key: key,            //?KEYS
    _keyOf: undefined,    //?KEYS
    _leaving: undefined,  //?EXIT
    _looked: false,       //?STAGE
    _gap: adopting._nodes && isGap(at ? at.previousSibling : parent.lastChild),   //?GAPS
  };
  if (up) adopt(up, r);
  return r;
};
export const parentOf = r => r._parent || r._at.parentNode;
export const insertBlock = (r, b, before) => {
  placeNodes(b, parentOf(r), before);
  // The marker comes after what was found in the page.
  if (adopting._nodes && r._at) r._at = lastOf(b).nextSibling;   //?ADOPT
  if (adopting._nodes && r._at && r._sure) r._at._forBefore = r;   //?CARRY
  now._at &&= r;                                               //?ORDER
  enter(b);                                                    //?ENTER
};
/** The `i`-th block of a place. `id` is what it has in common with a later one that takes its place while it is still going away. */
export const makeBlock = (r, i, id, v, make) => {
  const b = r._in[i] = owner(r, v);
  b._id = id;                                                  //?EXIT
  if (r._gap) withoutAdopted(() => make(b, v, i)); else        //?GAPS
  make(b, v, i);
  return b;
};

/** Removes all blocks of a place, the last one first, and empties the list. */
export const dropAll = (r, blocks) => {
  if (r._parent
    && !stages.get(r._parent)                                  //?EXIT
    && ![...r._parent.children].some(el => el._layer)          //?EXIT
  ) {
    while (blocks.length) kill(blocks.pop());
    r._parent.textContent = '';
  } else while (blocks.length) drop(blocks.pop());
};

/** `if` and `match`. `which` is the number of the block to show; there are none for the numbers behind the last. `v` is what it binds. */
export const choose = (r, which, d, v) => {
  const b = r._in[0];
  if (r._v === which) {
    if (b) b._v = v, b._u?.(d, v);
    return;
  }
  upTo(r, d);                                                  //?ORDER
  beforeChange(r);                                             //?STAGE
  r._v = which;
  r._in = [];
  if (b) drop(b);
  if (r._make[which]) insertBlock(r, makeBlock(r, 0, which, v, r._make[which]), r._at);
};

/** A `for` without keys: the position is the identity. */
export const each = (r, items, d) => {
  const blocks = r._in, kept = Math.min(blocks.length, items.length);
  if (blocks.length !== items.length) {
    upTo(r, d);                                                //?ORDER
    beforeChange(r);                                           //?STAGE
  }
  if (!kept && blocks.length) dropAll(r, blocks);
  while (blocks.length > kept) drop(blocks.pop());
  for (let i = kept; i < items.length; i++) insertBlock(r, makeBlock(r, i, i, items[i], r._make), r._at);
  for (let i = 0; i < kept; i++) renew(r, blocks[i], items[i], i, d);
};
/** Updates a block that stays. Loops that use the position have all bits in `_uses`. */
export const renew = (r, b, v, i, d) => {
  if (b._v !== v || d & r._uses) b._u?.(d, b._v = v, i);
};
/** For cells that change nothing about the items themselves. */
export const eachBlock = (r, d) => { for (const b of r._in) b._u(d, b._v) };

/** A `for` with keys. The n-th item with a key is matched to the n-th block that has it. */
export const eachKeyed = (r, items, d) => {
  const key = r._key, old = r._in, n = items.length, m = old.length;
  let start = 0, from = d & r._uses ? 0 : n, b, v;
  if (new Set(items.map(key)).size < n) console.warn('view.duplicate_key: two items of a `for` have equal keys');   //?DEV
  for (; start < n && start < m; start++) if ((v = items[start]) !== (b = old[start])._v) {
    if (key(v) !== key(b._v)) break;
    if (start < from) from = start;
  }
  if (start < n || start < m) {
    upTo(r, d);                                                //?ORDER
    from = Math.min(from, rearrange(r, items, start));
  }
  for (; from < n; from++) {
    b = r._in[from];
    if (b._was === -2) b._was = 0;
    else renew(r, b, items[from], from, d);
  }
};
/** `each`, which is `eachKeyed` or `eachLazy`, for keys that change with more than the item. Each block keeps the one it has, in a pair with the item. */
export const eachVarying = (r, each, items, d) => {
  if (!r._keyOf) {
    const make = r._make;
    r._keyOf = r._key;
    r._key = p => p[1];
    r._make = (b, p, i) => {
      make(b, p[0], i);
      const update = b._u;
      b._u = update && ((d, p, i) => update(d, p[0], i));
    };
  }
  each(r, items.map(v => [v, r._keyOf(v)]), d);
};
/** Removes, makes and moves blocks, behind the first `start` that stay. Gives the number of the first one that may have to be updated. */
export const rearrange = (r, items, start) => {
  const key = r._key, old = r._in, n = items.length, m = old.length;
  let end = n, oldEnd = m, i, j, b, k, found, matched = 0, last = -1, moved = false;
  while (end > start && oldEnd > start && ((b = old[oldEnd - 1])._v === items[end - 1] || key(b._v) === key(items[end - 1]))) end--, oldEnd--;
  beforeChange(r);                                             //?STAGE
  for (;;) {
    found = new Map;
    // An equal start changes nothing about which blocks belong together. An equal end does when a key occurs in it and before.
    for (i = start; i < end; i++) found.set(key(items[i]), undefined);
    for (i = oldEnd; i-- > start; found.set(k, b)) {
      b = old[i], k = key(b._v);
      b._next = found.get(k);
      b._was = ~i;
    }
    for (i = end; i < n && !found.has(key(items[i]));) i++;
    if (i >= n) break;
    end = n, oldEnd = m;
  }
  const blocks = r._in = Array(n);
  for (i = 0; i < start; i++) blocks[i] = old[i];
  for (i = end; i < n; i++) blocks[i] = old[i - n + m];
  for (i = start; i < end; i++) {
    b = blocks[i] = found.get(k = key(items[i]));
    if (b) {
      found.set(k, b._next);
      matched++;
      b._was = ~b._was;
      if (b._was < last) moved = true;
      last = b._was;
    }
  }
  // Without holes, in case a first screen is given up in the middle.
  if (!m) blocks.length = 0;                                   //?ADOPT
  if (m && !matched && !start && oldEnd === m) dropAll(r, old);
  else for (i = oldEnd; i-- > start;) if (old[i]._was < 0) drop(old[i]);

  const after = end < n ? blocks[end]._n : r._at;
  for (i = j = start; i < end; i++) if (!blocks[i]) {
    if (j < i) j = i;
    while (j < end && !blocks[j]) j++;
    b = makeBlock(r, i, key(items[i]), items[i], r._make);
    b._was = -2;
    if (!moved) insertBlock(r, b, j < end ? blocks[j]._n : after);
  }
  if (moved) {
    keepLongest(blocks.slice(start, end).filter(b => b._was >= 0));
    const parent = parentOf(r), active = document.activeElement;
    for (i = end, k = after; i-- > start; k = b._n) {
      b = blocks[i];
      b._next = undefined;
      // `moveBefore` keeps the focus, animations, layers and what is scrolled.
      b._was === -2 ? insertBlock(r, b, k) : b._was === -1 || placeNodes(b, parent, k, parent.moveBefore ? 'moveBefore' : 'insertBefore');
    }
    active === document.activeElement || active.focus({ preventScroll: true });
  }
  return start;
};
/** Finds a longest run of blocks that are in the old order: they stay, with `_was` -1, and the others move around them. */
export const keepLongest = blocks => {
  const ends = [];
  for (const b of blocks) {
    let low = 0, high = ends.length;
    while (low < high) {
      const middle = low + high >> 1;
      ends[middle]._was < b._was ? low = middle + 1 : high = middle;
    }
    b._next = ends[low - 1];
    ends[low] = b;
  }
  for (let b = ends.at(-1); b; b = b._next) b._was = -1;
};

/** A `View` value. `make` is a block maker, `args` are the values of its parameters. A block of a component is one object per instance, and the others are made from it. */
export const view = (make, args) => {
  const v = {
    _make: make,
    _live: new Set,                                            //?FRESH
    _view: undefined,
    _args: args,
  };
  v._view = v;
  return v;
};
export const viewWith = (v, args) => ({ _view: v, _args: args });
/** The bits of all cells. Not -1, which is for what is new. */
export const EVERY = 0x7fffffff;
/** Shows a `View` value, or nothing for `undefined`. */
export const show = (r, v, d) => {
  const b = r._in[0];
  if (b && v && b._of === v._view) {
    // Whoever shows it has cells of its own, so all that depends on the arguments is looked at.
    if (b._v !== v._args) b._u?.(EVERY, b._v = v._args);
    return;
  }
  upTo(r, d);                                                  //?ORDER
  beforeChange(r);                                             //?STAGE
  r._in = [];
  if (b) drop(b);
  if (v) {
    const of = v._view, b = makeBlock(r, 0, of, v._args, of._make);
    b._of = of;
    of._live.add(b);                                           //?FRESH
    insertBlock(r, b, r._at);
  }
};
/** Cells that the block of a `View` value depends on have changed. It is updated where it is shown, and only if it still is then. */
export const refresh = (v, d) => d < 0 || v._live.forEach(b => {
  b._dirty |= d;
  flag(b, VIEWS);
});
