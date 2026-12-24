// The service `router` and the browser's history. The service stays as it is written in the standard library; its list of visited places is kept the same as
// the browser's. Every entry of the browser's history has the whole list as its state, so that going back and loading the page again find it.
import { turn } from './tree.js';
import { watch } from './watch.js';

export const currentPlace = () => location.pathname + location.search + location.hash;
/** The first value of `router.history`. */
export const visited = () => Array.isArray(history.state) ? history.state : [currentPlace()];
/** `o` is the instance of the service, `read` and `write` give and set its `history`. */
export const followHistory = (o, read, write) => {
  // Without any, the place is "/".
  const wanted = () => read().length ? read().slice() : ['/'], visit = (how, list) => {
    // A place that is no address of this site is only in the list.
    try { history[how](list, '', list.at(-1)) } catch { history[how](list, '') }
  };
  let known = wanted(), waiting;
  visit('replaceState', known);
  const sync = () => {
    const list = wanted(), last = list.length - 1;
    if (waiting) return;
    let same = 0;
    while (same < known.length && same < list.length && known[same] === list[same]) same++;
    const back = known.length - same;
    if (same === last + 1 && back) {
      // Shorter: back to an entry that is there. The browser does that later, and may already be somewhere else then.
      waiting = true;
      known = list;
      return history.go(-back);
    }
    if (back > 1) {
      waiting = true;
      known = known.slice(0, same + 1);
      return history.go(1 - back);
    }
    for (let i = same; i <= last; i++) visit(back && i === same ? 'replaceState' : 'pushState', list.slice(0, i + 1));
    known = list;
  };
  watch(o, () => read().join('\n'), sync);
  addEventListener('popstate', () => {
    if (waiting) {
      waiting = false;
      return sync();
    }
    // Without a state, the browser has added a place itself, or replaced the last one by the same: only what is behind the # has changed.
    if (!history.state) history.replaceState([...known.at(-1) === currentPlace() ? known.slice(0, -1) : known, currentPlace()], '');
    known = visited();
    turn(write, known.slice());
  });
};
/** An address of this site, which the router can show. */
export const isInternal = href => /^\/(?!\/)/.test(href);
/**
 * The first of some patterns such as `/notes/:id` and `/files/*rest` that matches a place, as `[number, values of its names]`. A rest that is empty may come
 * without its slash.
 */
export const route = (patterns, place) => {
  const parts = place.replace(/[?#].*/s, '').replace(/(.)\/$/, '$1').split('/');
  for (let i = 0; i < patterns.length; i++) {
    const wanted = patterns[i].split('/'), missing = wanted.length - parts.length, values = [];
    try {
      if ((wanted.at(-1)[0] === '*' ? missing < 2 : !missing) && wanted.every((name, i) => {
        const kind = name[0], part = decodeURIComponent(kind === '*' ? parts.slice(i).join('/') : parts[i]);
        return kind === '*' || kind === ':' && part ? values.push(part) : part === name;
      })) return [i, values];
    } catch {}
  }
};
