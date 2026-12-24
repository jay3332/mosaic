// The service `router` and the browser's history. The service stays as it is written in the standard library; its list of visited places is kept the same as
// the browser's. Every entry of the browser's history has the whole list as its state, so that going back and loading the page again find it.
import { turn } from './tree.js';
import { watch } from './watch.js';

export const currentPlace = () => location.pathname + location.search + location.hash;
/** The first value of `router.history`. */
export const visited = () => Array.isArray(history.state) ? history.state : [currentPlace()];
/** `o` is the instance of the service, `read` and `write` give and set its `history`. */
export const followHistory = (o, read, write) => {
  let known = read(), waiting;
  history.replaceState(known, '', known.at(-1));
  const sync = () => {
    const list = read(), last = list.length - 1;
    if (waiting) return;
    let same = 0;
    while (same < known.length && same < list.length && known[same] === list[same]) same++;
    const back = known.length - same;
    if (same === last + 1 && back) {
      // Shorter: back to an entry that is there. The browser does that later, and may already be somewhere else then.
      waiting = true;
      known = list.slice();
      return history.go(-back);
    }
    if (back > 1) {
      waiting = true;
      known = known.slice(0, same + 1);
      return history.go(1 - back);
    }
    for (let i = same; i <= last; i++) history[back && i === same ? 'replaceState' : 'pushState'](list.slice(0, i + 1), '', list[i]);
    known = list.slice();
  };
  watch(o, () => read().join('\n'), sync);
  addEventListener('popstate', () => {
    if (waiting) {
      waiting = false;
      return sync();
    }
    known = visited();
    turn(write, known.slice());
  });
};
/** An address of this site, which the router can show. */
export const isInternal = href => /^\/(?!\/)/.test(href);
/** Gives a function that tests a path against a pattern such as `/notes/:id`: the parameters in order, or `undefined`. */
export const pattern = text => {
  const test = RegExp('^' + text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&').replace(/:\w+/g, '([^/?#]+)').replace(/\/$/, '') + '/?(?:[?#].*)?$');
  return path => {
    const found = test.exec(path);
    try {
      return found && found.slice(1).map(decodeURIComponent) || undefined;
    } catch {}
  };
};
/** The first of some routes that matches, as `[number, parameters]`. */
export const route = (tests, path) => {
  for (let i = 0, found; i < tests.length; i++) if (found = tests[i](path)) return [i, found];
};
