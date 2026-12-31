// What a browser opens with a page that is installed: addresses that begin with one of the program's `schemes`, and files of its `file_types`. `manifest.json` names
// them, and only a program with one of these settings has this.
import { putChosen } from './files.js';
import { site } from './router.js';
import { ownName } from './service.js';
import { now, top, turn } from './tree.js';

/** The place that one of the program's own addresses leads to, if it leads to one. The rule is `Address::of_program` in `mosaic_abi`. */
export const placeOfAddress = (address, schemes) => {
  const text = address.replace(/^ +| +$/g, ''), lower = scheme => scheme.replace(/[A-Z]/g, letter => letter.toLowerCase());
  const [, scheme, place = ''] = /^([^:\0-\x1f\x7f-\x9f]*):\/*([^\/\\\0-\x1f\x7f-\x9f][^\0-\x1f\x7f-\x9f]*)?$/.exec(text) || [];
  if (scheme != null && schemes.includes(lower(scheme)) && new TextEncoder().encode(text).length <= 65536) return '/' + place;
};
/**
 * The address that the browser was asked for. It puts it behind this `#`, as the manifest says: no server hears of it there, and an address can have a secret in it.
 * One that can't be read leads nowhere.
 */
export const addressBehind = hash => {
  if (hash.startsWith('#opened=')) try { return decodeURIComponent(hash.slice(8)) } catch { return '' }
};
/** A number for an address, so that nothing keeps the address itself. A server may have added a slash to its path. */
export const launchMark = url => [...url.replace(/\/(?=[?#]|$)/, '')].reduce((mark, c) => Math.imul(mark, 31) + c.codePointAt() | 0, 0);
const keptMark = 'launch';
/**
 * Tells the program what the browser opens with its page, with `go(o, place)` and `take(o, paths)`, if it has them. This comes before the program starts: it begins
 * as always, without the address that the page was loaded with, and shows that place right after its first turn, so there is a way back.
 *
 * The browser also says what it has loaded the page for, and says the last thing again when somebody loads the page anew. Files are wanted then, but a place is
 * there already: `old` is its mark.
 */
export const hearLaunches = (schemes, go, take) => {
  const show = address => {
    const place = placeOfAddress(address, schemes);
    if (go && place) go(top._root, place);
  };
  const address = addressBehind(location.hash);
  let old = launchMark(location.href);
  if (address != null) {
    history.replaceState(null, '', location.pathname + location.search);
    now._later.push([show, address]);
  } else if (performance.getEntriesByType('navigation')[0]?.type === 'reload') {
    // Some people let no page keep anything.
    try { old = +(sessionStorage.getItem(ownName(keptMark)) ?? old) } catch {}
  }
  // What waits there comes at once, and has to find the program.
  now._later.push([() => globalThis.launchQueue?.setConsumer(({ targetURL, files }) => {
    if (take && files?.length) putChosen([...files]).then(all => { if (all.length) turn(take, top._root, all.map(file => file.$path)) });
    if (!targetURL) return;
    const mark = launchMark(targetURL), isOld = mark === old;
    old = undefined;
    try { sessionStorage.setItem(ownName(keptMark), mark) } catch {}
    if (isOld) return;
    const { hash } = new URL(targetURL), address = addressBehind(hash);
    if (address != null) return turn(show, address);
    // Another address of the site, whose link somebody has followed. The first page only stands for the program, which is there.
    const place = '/' + targetURL.slice(new URL('.', document.baseURI).href.length);
    if (place === '/') return;
    if (site._files.includes(place.replace(/[?#].*/s, ''))) return location.assign(targetURL);   //?FILES
    if (go) turn(go, top._root, place);
    else location.assign(targetURL);
  })]);
};
