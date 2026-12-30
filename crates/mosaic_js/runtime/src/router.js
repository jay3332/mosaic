// The service `router` and the browser's history. The service stays as it is written in the standard library; its list of visited places is kept the same as
// the browser's. Every entry of the browser's history has the whole list as its state, so that going back and loading the page again find it.
import { turn } from './tree.js';
import { watch } from './watch.js';
import { viewWith } from './block.js';

/**
 * Where the program lives on its site, without the last slash, such as `/shop`: places in the program don't have it, and addresses in the page do. And the
 * places of files that the program has written.
 */
export const site = {
  _path: '',
  _files: [],                                                 //?FILES
};
export const currentPlace = () => (location.pathname.slice(site._path.length) || '/') + location.search + location.hash;
/** The first value of `router.history`. */
export const visited = () => Array.isArray(history.state) ? history.state : [currentPlace()];
/**
 * `o` is the instance of the service, `read` gives its `history`, and `visit` wants to set it: the program may keep the page, and ask first. Then the browser goes
 * back to where it was.
 */
export const followHistory = (o, read, visitAll) => {
  // Without any, the place is "/".
  const wanted = () => read().length ? read().slice() : ['/'], visit = (how, list) => {
    // A place that is no address of this site is only in the list.
    try { history[how](list, '', site._path + list.at(-1)) } catch { history[how](list, '') }
  };
  const isSame = (a, b) => a.length === b.length && a.every((place, i) => place === b[i]);
  // `refused` is what the program has kept the browser from. Its entries are still there.
  let known = wanted(), waiting, refused;
  visit('replaceState', known);
  const sync = () => {
    const list = wanted(), last = list.length - 1;
    if (waiting || isSame(known, list)) return;
    const by = list.length - known.length, isThere = refused && by > 0 && isSame(refused, list);
    refused = undefined;
    if (isThere) {
      waiting = true;
      known = list;
      return history.go(by);
    }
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
    const before = known, to = known = visited();
    turn(visitAll, to.slice());
    // It has another list now, and `sync` has seen that, or it wants to stay.
    if (known !== to || isSame(wanted(), to)) return;
    known = before;
    if (before.length === to.length) return visit('replaceState', before);
    refused = to;
    waiting = true;
    history.go(before.length - to.length);
  });
};
/**
 * Whether an address is a place in the program, which the router can show, or something that the system opens. No link leads anywhere else, whoever has written
 * the address: the rule is `Address` in `mosaic_abi`, for all targets, with `addresses.txt` as its test.
 */
export const isInternal = href => /^ *(\/(?![/\\])|#(?! *$))[^\0-\x1f\x7f-\x9f]*$/.test(href);
export const isExternal = href => /^ *(https?|mailto|tel|sms):(?! *$| )[^\0-\x1f\x7f-\x9f]*$/i.test(href);
/** Whether it is a part of the page that is shown, such as `#prices`. */
const isPart = href => /^ *#/.test(href);
/** Gives a link an address that isn't known when the program is built. One that leads nowhere is taken away. */
export const setLink = (n, href) => isInternal(href) ? n.setAttribute('href', isPart(href) ? href.trim() : site._path + href.trim())
  : isExternal(href) ? n.setAttribute('href', href) : n.removeAttribute('href');
/** The same for an element that isn't one of the browser's links, and can have the focus only while it leads somewhere or a use of its component gave it a `click`. `isNamed`: only then it is called a link, too. */
export const setOnlyLink = (n, href, isNamed) => {
  setLink(n, href);
  const leads = n.hasAttribute('href');
  leads || n._click ? n.tabIndex = 0 : n.removeAttribute('tabindex');
  if (isNamed) n.role = leads ? 'link' : n._click ? 'button' : null;
};
/** The place in the program that a link leads to, if it stays there. */
export const insideOf = link => {
  const href = link.getAttribute('href');
  const place = isInternal(href) && (isPart(href) ? href : href.slice(site._path.length));
  if (place && site._files.includes(place.replace(/[?#].*/s, ''))) return;   //?FILES
  if (place) return place;
};
/**
 * The first of some patterns such as `/notes/:id` and `/files/*rest` that matches a place, as `[number, values of its names]`. A rest that is empty may come
 * without its slash. A list in place of a pattern has the places of all items of a `for`. Then the number of the item comes after the values.
 */
export const route = (patterns, place) => {
  const parts = place.replace(/[?#].*/s, '').replace(/(.)\/$/, '$1').split('/');
  const fits = pattern => {
    const wanted = pattern.split('/'), missing = wanted.length - parts.length, values = [];
    try {
      if ((wanted.at(-1)[0] === '*' ? missing < 2 : !missing) && wanted.every((name, i) => {
        const kind = name[0], part = decodeURIComponent(kind === '*' ? parts.slice(i).join('/') : parts[i]);
        return kind === '*' || kind === ':' && part ? values.push(part) : part === decodeURIComponent(name);
      })) return values;
    } catch {}
  };
  for (let i = 0; i < patterns.length; i++) {
    const all = [patterns[i]].flat();
    for (let item = 0; item < all.length; item++) {
      const values = fits(all[item]);
      if (values) return [i, Array.isArray(patterns[i]) ? [...values, item] : values];
    }
  }
};
/** The view of a place: `pages` has the views for the patterns, whose arguments are the values of the names. Nothing for a place that no pattern fits. */
export const routeView = (patterns, pages, place) => {
  const found = route(patterns, place);
  if (found) return viewWith(pages[found[0]], found[1]);
  console.warn(`no route fits \`${place}\``);                  //?DEV
};
