// Finds icons on their page by name or meaning. Without it, all of them are there, and the browser can look for a name.

const list = document.querySelector('.icons');
const all = new Map([...list.children].map(item => [item.textContent.trim(), { item, words: item.textContent }]));
const field = Object.assign(document.createElement('input'), { type: 'search', placeholder: `Search ${all.size.toLocaleString('en')} icons`, ariaLabel: 'Search icons', autocomplete: 'off', spellcheck: false });
const said = Object.assign(document.createElement('p'), { role: 'status' });
const tile = Object.assign(document.createElement('div'), { className: 'seek' });
tile.append(field, said);
list.before(tile);

function show() {
  const wanted = field.value.toLowerCase().split(/[\s_]+/).filter(Boolean);
  let count = 0;
  for (const { item, words } of all.values()) {
    const text = ` ${words.toLowerCase().replaceAll('_', ' ')}`;
    item.hidden = !wanted.every(word => text.includes(` ${word}`));
    count += !item.hidden;
  }
  said.textContent = wanted.length ? (count === 1 ? '1 icon' : `${count ? count.toLocaleString('en') : 'No'} icons`) : '';
}
field.oninput = show;

// What each icon means is in the Markdown of this page.
field.addEventListener('focus', async () => {
  const text = await (await fetch(document.querySelector('link[type="text/markdown"]').href)).text();
  for (const [, name, words] of text.matchAll(/^- `\.(\w+)`: (.*)$/gm)) {
    const icon = all.get(name);
    icon.words += ` ${words}`;
    icon.item.title = words;
  }
  show();
}, { once: true });
