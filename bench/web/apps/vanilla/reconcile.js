/**
 * Makes the children of `parent`, which are the elements (`.el`) of `old`, those of `next`. The objects are the keys.
 * Moves are not minimal for every permutation, but are for inserting, removing, filtering and swapping.
 */
export function reconcile(parent, old, next) {
  let start = 0, oldEnd = old.length, end = next.length;
  while (start < oldEnd && start < end && old[start] === next[start]) start++;
  while (start < oldEnd && start < end && old[oldEnd - 1] === next[end - 1]) oldEnd--, end--;
  while (start < oldEnd - 1 && start < end - 1 && old[start] === next[end - 1] && old[oldEnd - 1] === next[start]) {
    const first = old[start].el, last = old[oldEnd - 1].el, after = last.nextSibling;
    parent.insertBefore(last, first);
    parent.insertBefore(first, after);
    start++, oldEnd--, end--;
    while (start < oldEnd && start < end && old[start] === next[start]) start++;
  }
  if (start < oldEnd) {
    const kept = start < end && new Set(next.slice(start, end));
    const gone = kept ? old.slice(start, oldEnd).filter(item => !kept.has(item)) : old.slice(start, oldEnd);
    if (gone.length === old.length) parent.textContent = '';
    else for (const item of gone) item.el.remove();
  }
  if (start < end) {
    let at = start ? next[start - 1].el.nextSibling : parent.firstChild;
    const added = at ? parent : document.createDocumentFragment();
    for (; start < end; start++) {
      const { el } = next[start];
      if (el === at) at = at.nextSibling;
      else added.insertBefore(el, at);
    }
    if (added !== parent) parent.append(added);
  }
}
