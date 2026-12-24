// Nodes and blocks: templates, `if`, `match`, `for`, slots.
import { stop } from './stop.js';
import { owner, adopt, kill } from './tree.js';
import { leave, exits, enter, beforeMoves } from './motion.js';

/** Gives a function that makes the nodes: an element, or a fragment when there are several. */
export const template = html => {
  let node;
  return () => {
    if (adopting._nodes) return nextAdopted();   //?ADOPT
    return (node ||= parse(html)).cloneNode(true);
  };
};
export const parse = html => {
  const t = document.createElement('template');
  t.innerHTML = html;
  // Nodes that belong to the document are cloned into it, and need not be moved there when they are inserted.
  const nodes = document.adoptNode(t.content);
  return nodes.firstChild === nodes.lastChild ? nodes.firstChild : nodes;
};

// The first screen, which is in the HTML already. In the order in which the program makes them, the first node of each template has an attribute `_`, or is a
// comment that begins with `_`. Its value is how many nodes further the last one is.
export const adopting = { _nodes: null, _i: 0 };
export const nextAdopted = () => {
  let n = adopting._nodes.snapshotItem(adopting._i++), last = n;
  const count = n.nodeType === 8 ? n.data.slice(1) : n.getAttribute('_');
  for (let i = +count; i--;) last = last.nextSibling;
  return count ? { firstChild: n, lastChild: last } : n;
};
/** Runs `make` with the nodes that are in the page. */
export const withAdopted = make => {
  adopting._nodes = document.evaluate('//*[@_]|//comment()[starts-with(.,"_")]', document, null, 7);
  const result = make();
  adopting._nodes = null;
  return result;
};
/** Runs `make` for something that depends on the visitor, and is not in the page. */
export const withoutAdopted = make => {
  const nodes = adopting._nodes;
  adopting._nodes = null;
  const result = make();
  adopting._nodes = nodes;
  return result;
};

export const lastOf = b => b._e || b._n;
/** Puts the nodes of a block before `at`. */
export const placeNodes = (b, parent, at) => {
  if (adopting._nodes && b._n.parentNode === parent) return;   //?ADOPT
  for (let n = b._n, next; n; n = next) {
    next = b._e && n !== b._e ? n.nextSibling : null;
    parent.insertBefore(n, at);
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
  };
  if (up) adopt(up, r);
  return r;
};
export const parentOf = r => r._parent || r._at.parentNode;
export const insertBlock = (r, b, before) => {
  placeNodes(b, parentOf(r), before);
  enter(b);                                                    //?ENTER
};
/** The marker comes after what was found in the page. */
export const settleMarker = r => { if (adopting._nodes && r._at && r._in.length) r._at = lastOf(r._in.at(-1)).nextSibling };

/** Removes blocks, the last one first. */
export const dropAll = (r, blocks) => {
  if (r._parent
    && !blocks.some(exits)                                     //?EXIT
  ) {
    for (let i = blocks.length; i--;) kill(blocks[i]);
    r._parent.textContent = '';
  } else for (let i = blocks.length; i--;) drop(blocks[i]);
};

/** `if` and `match`. `which` is the number of the block to show; there are none for the numbers behind the last. `v` is what it binds. */
export const choose = (r, which, d, v) => {
  let b = r._in[0];
  if (r._v === which) {
    if (b) b._v = v, b._u?.(d, v);
    return;
  }
  r._v = which;
  r._in = [];
  if (b) drop(b);
  if (r._make[which]) {
    r._in = [b = owner(r, v)];
    r._make[which](b, v);
    insertBlock(r, b, r._at);
    settleMarker(r);                                           //?ADOPT
  }
};

/** A `for` without keys: the position is the identity. */
export const each = (r, items, d) => {
  const blocks = r._in, kept = Math.min(blocks.length, items.length);
  if (blocks.length > kept) dropAll(r, blocks.splice(kept));
  for (let i = kept; i < items.length; i++) makeItem(r, items[i], i, r._at);
  settleMarker(r);                                             //?ADOPT
  for (let i = 0; i < kept; i++) renew(r, blocks[i], items[i], i, d);
};
export const makeItem = (r, v, i, before) => {
  const b = r._in[i] = owner(r, v);
  r._make(b, v, i);
  insertBlock(r, b, before);
};
/** Updates a block that stays. Loops that use the position have all bits in `_uses`. */
export const renew = (r, b, v, i, d) => {
  if (b._v !== v || d & r._uses) b._u?.(d, b._v = v, i);
};

/** A `for` with keys. The n-th item with a key is matched to the n-th block that has it. */
export const eachKeyed = (r, items, d) => {
  const key = r._key, old = r._in, n = items.length, m = old.length, blocks = r._in = Array(n), same = (b, v) => b._v === v || key(b._v) === key(v);
  let start = 0, end = n, oldEnd = m, i, j, b, k, found, matched = 0, last = -1, moved = false;
  if (new Set(items.map(key)).size < n) stop('two items of a `for` have the same key');   //?DEV
  while (start < n && start < m && same(old[start], items[start])) blocks[start] = old[start++];
  while (end > start && oldEnd > start && same(old[oldEnd - 1], items[end - 1])) blocks[--end] = old[--oldEnd];
  if (start < end || start < oldEnd) {
    beforeMoves(r);                                            //?PLACES
    for (;;) {
      found = new Map;
      for (i = start; i < end; i++) found.set(key(items[i]), undefined);
      for (i = oldEnd; i-- > start; found.set(k, b)) {
        b = old[i], k = key(b._v);
        b._next = found.get(k);
        b._was = ~i;
      }
      // An equal start changes nothing about which blocks belong together. An equal end does when a key occurs in it and before.
      for (i = end; i < n && !found.has(key(items[i]));) i++;
      if (i >= n) break;
      end = n, oldEnd = m;
    }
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
    if (m && !matched && !start && oldEnd === m) dropAll(r, old);
    else for (i = oldEnd; i-- > start;) if (old[i]._was < 0) drop(old[i]);

    const after = end < n ? blocks[end]._n : r._at;
    for (i = j = start; i < end; i++) if (!blocks[i]) {
      if (j < i) j = i;
      while (j < end && !blocks[j]) j++;
      b = blocks[i] = owner(r, items[i]);
      b._was = -2;
      r._make(b, items[i], i);
      if (!moved) insertBlock(r, b, j < end ? blocks[j]._n : after);
    }
    if (moved) {
      keepLongest(blocks.slice(start, end).filter(b => b._was >= 0));
      for (i = end, k = after; i-- > start; k = b._n) {
        b = blocks[i];
        b._was === -2 ? insertBlock(r, b, k) : b._was === -1 || placeNodes(b, parentOf(r), k);
      }
    }
    settleMarker(r);                                           //?ADOPT
  }
  for (i = 0; i < n; i++) {
    b = blocks[i];
    if (b._was === -2) b._was = 0;
    else renew(r, b, items[i], i, d);
  }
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
  const v = { _make: make, _live: new Set, _view: undefined, _args: args };
  v._view = v;
  return v;
};
export const viewWith = (v, args) => ({ _view: v, _args: args });
/** Shows a `View` value, or nothing for `undefined`. */
export const show = (r, v, d) => {
  let b = r._in[0];
  if (b && v && b._of === v._view) {
    if (b._v !== v._args) b._u?.(0, b._v = v._args);
    return;
  }
  r._in = [];
  if (b) drop(b);
  if (v) {
    r._in = [b = owner(r, v._args)];
    b._of = v._view;
    b._of._live.add(b);
    b._of._make(b, b._v);
    insertBlock(r, b, r._at);
    settleMarker(r);                                           //?ADOPT
  }
};
/** Cells that the block of a `View` value depends on have changed. */
export const refresh = (v, d) => v._live.forEach(b => b._u?.(d, b._v));
