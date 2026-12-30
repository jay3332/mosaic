// Finds packages on their page, in the same order as `mosaic search`. Without it, all of them are there.

/**
 * Those that have all of the words, the best ones first. This is `List::search` in `crates/mosaic_package/src/list.rs`, and the tests of both
 * read `search.json` there.
 */
export function search(packages, wanted) {
  const words = wanted.toLowerCase().split(/\p{White_Space}+/u).filter(Boolean);
  const rank = ({ name, about, words: others }) => {
    const low = others.map(word => word.toLowerCase());
    const said = about.toLowerCase().split(/[^\p{Alphabetic}\p{N}]/u);
    const one = word => [name === word, low.includes(word), name.startsWith(word), name.includes(word), low.some(other => other.startsWith(word)), said.some(other => other.startsWith(word))].indexOf(true);
    const ranks = words.map(one);
    return ranks.includes(-1) ? undefined : ranks.reduce((a, b) => a + b, 0);
  };
  const found = packages.map(entry => ({ entry, rank: rank(entry) })).filter(({ rank }) => rank !== undefined);
  return found.sort((a, b) => a.rank - b.rank).map(({ entry }) => entry);
}

const list = globalThis.document?.querySelector('.packages');
if (list) {
  const all = [...list.children].map(item => ({ item, name: item.querySelector('b').textContent, about: item.querySelector('.about').textContent, words: JSON.parse(item.dataset.words) }));
  const field = Object.assign(document.createElement('input'), { type: 'search', placeholder: 'Search packages', ariaLabel: 'Search packages', autocomplete: 'off', spellcheck: false });
  const said = Object.assign(document.createElement('p'), { role: 'status' });
  const tile = Object.assign(document.createElement('div'), { className: 'seek' });
  tile.append(field, said);
  list.before(tile);
  field.oninput = () => {
    const found = search(all, field.value);
    for (const { item } of all) item.hidden = true;
    for (const { item } of found) item.hidden = false;
    list.append(...found.map(({ item }) => item));
    said.textContent = !field.value.trim() ? '' : found.length === 1 ? '1 package' : `${found.length || 'No'} packages`;
  };
  /** Shows all again if the package that a link or the address leads to isn't among those found. */
  const reveal = hash => {
    if (!all.some(({ item }) => item.hidden && `#${item.id}` === hash)) return false;
    field.value = '';
    field.oninput();
    return true;
  };
  // A link to where the address already is changes nothing in it, so its press counts too.
  addEventListener('click', event => void reveal(event.target.closest?.('a')?.hash));
  // The browser has looked for the place already, and has to do it again.
  addEventListener('hashchange', () => reveal(location.hash) && location.replace(location.href));
}
