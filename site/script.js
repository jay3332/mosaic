// What the pages can do beyond reading: change between light and dark, copy a program, and search. Without it everything can still be read.

const root = new URL(document.currentScript.dataset.root, location.href);
const tools = document.querySelector('.tools');
const make = (tag, properties = {}, ...children) => {
  const element = Object.assign(document.createElement(tag), properties);
  element.append(...children);
  return element;
};
const icon = path => {
  const span = make('span', { className: 'icon' });
  span.innerHTML = `<svg viewBox="0 0 24 24" width=20 height=20 fill=none stroke=currentColor stroke-width=1.75 stroke-linecap=round stroke-linejoin=round aria-hidden=true>${path}</svg>`;
  return span;
};

// --- Light and dark

const dark = matchMedia('(prefers-color-scheme:dark)');
const page = document.documentElement;
const isDark = () => (page.dataset.theme ? page.dataset.theme === 'dark' : dark.matches);
const look = make('button', { type: 'button', className: 'mode' }, icon('<circle cx=12 cy=12 r=9 /><path d="M12 3a9 9 0 0 1 0 18z" fill=currentColor />'));
const word = make('span');
look.append(word);
const name = () => (look.ariaLabel = look.title = word.textContent = isDark() ? 'Light' : 'Dark');
look.onclick = () => {
  const next = isDark() ? 'light' : 'dark';
  // Whoever goes back to what the system says follows the system again.
  page.dataset.theme = (next === 'dark') === dark.matches ? '' : next;
  try {
    localStorage.theme = page.dataset.theme;
  } catch {}
  name();
};
dark.addEventListener('change', name);
name();

// --- Search

let index;
const find = make('button', { type: 'button', className: 'find', title: 'Search (/)' }, icon('<circle cx=11 cy=11 r=7 /><path d="m20 20-4-4"/>'), make('span', {}, 'Search'));
const input = make('input', { type: 'search', placeholder: 'Search', autocomplete: 'off', spellcheck: false, role: 'combobox', ariaExpanded: 'true', ariaLabel: 'Search' });
input.setAttribute('aria-controls', 'the-found');
input.setAttribute('aria-autocomplete', 'list');
const found = make('ul', { id: 'the-found', role: 'listbox', ariaLabel: 'Found' });
const note = make('p', { className: 'note', role: 'status' });
const dialog = make('dialog', { className: 'search', ariaLabel: 'Search' }, input, found, note);
document.body.append(dialog);
tools.append(find);
document.querySelector('.links').append(look);

async function openSearch() {
  if (dialog.open) return;
  dialog.showModal();
  input.select();
  if (index) return;
  note.textContent = 'Loading …';
  try {
    index = await (await fetch(new URL('search.json', root))).json();
    index.pages.forEach(p => p.push(p[1].toLowerCase(), p[3].map(([, title, text]) => [title.toLowerCase(), text.toLowerCase()])));
    show();
  } catch {
    note.textContent = 'The list of pages could not be loaded.';
  }
}

/** How well a word fits: as a whole, as a beginning, or somewhere. */
function fit(text, word) {
  const at = text.indexOf(word);
  if (at < 0) return 0;
  if (text === word) return 4;
  const starts = at === 0 || /[^\p{L}\p{N}]/u.test(text[at - 1]);
  const ends = at + word.length === text.length || /[^\p{L}\p{N}]/u.test(text[at + word.length]);
  return starts ? (ends ? 3 : 2) : word.length > 2 ? 1 : 0;
}

function search(words) {
  const out = [];
  for (const [path, title, section, parts, lowTitle, low] of index.pages) {
    let best;
    const names = words.map(w => fit(lowTitle, w));
    const whole = lowTitle === words.join(' ') ? 60 : 0;
    parts.forEach(([id, heading, text], i) => {
      let score = whole;
      for (const [n, word] of words.entries()) {
        const one = Math.max(names[n] * 10, fit(low[i][0], word) * (id ? 6 : 10), fit(low[i][1], word) * 1.5);
        if (!one) return;
        score += one;
      }
      // The page itself comes before one of its parts, unless the part has more of the words.
      score -= i * 0.02 + title.length * 0.01;
      if (!best || score > best.score) best = { score, path, id, title, heading: score > whole + names.reduce((a, b) => a + b * 10, 0) ? heading : '', text, section };
    });
    if (best) out.push(best);
  }
  return out.sort((a, b) => b.score - a.score).slice(0, 12);
}

/** Text with the words marked, from a little before the first one. */
function excerpt(text, words) {
  const low = text.toLowerCase();
  const first = Math.min(...words.map(w => low.indexOf(w)).filter(at => at >= 0), text.length);
  const from = first === text.length || first < 60 ? 0 : text.lastIndexOf(' ', first - 30) + 1;
  const part = text.slice(from, from + 150);
  const out = make('small', {}, from ? '… ' : '');
  let done = 0;
  const lower = part.toLowerCase();
  while (done < part.length) {
    const next = words.map(w => [lower.indexOf(w, done), w.length]).filter(([at]) => at >= 0).sort((a, b) => a[0] - b[0])[0];
    if (!next) break;
    out.append(part.slice(done, next[0]), make('mark', {}, part.slice(next[0], next[0] + next[1])));
    done = next[0] + next[1];
  }
  out.append(part.slice(done));
  return out;
}

function show() {
  if (!index) return;
  const words = input.value.toLowerCase().split(/\s+/).filter(Boolean);
  const results = words.length ? search(words) : [];
  found.replaceChildren(
    ...results.map((r, i) => {
      const link = make('a', { href: new URL(r.path + (r.heading && r.id ? `#${r.id}` : ''), root).href, tabIndex: -1 }, make('b', {}, r.title), r.heading ? make('span', {}, r.heading) : '', make('i', {}, index.sections[r.section]), excerpt(r.text, words));
      const item = make('li', { id: `the-found-${i}`, role: 'option' }, link);
      item.onpointermove = () => choose(i);
      return item;
    }),
  );
  note.textContent = words.length && !results.length ? 'Nothing has all of these words.' : '';
  choose(0);
}

let chosen = 0;
function choose(i, scroll) {
  const items = [...found.children];
  chosen = Math.max(0, Math.min(i, items.length - 1));
  items.forEach((item, n) => (item.ariaSelected = String(n === chosen)));
  if (items[chosen]) input.setAttribute('aria-activedescendant', items[chosen].id);
  else input.removeAttribute('aria-activedescendant');
  if (scroll) items[chosen]?.scrollIntoView({ block: 'nearest' });
}

find.onclick = openSearch;
input.oninput = show;
input.onkeydown = event => {
  if (event.isComposing) return;
  if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
    choose(chosen + (event.key === 'ArrowDown' ? 1 : -1), true);
    event.preventDefault();
  } else if (event.key === 'Enter') {
    found.children[chosen]?.firstChild.click();
    event.preventDefault();
  }
};
// These have braces because a handler that gives `false` keeps the link from being followed.
found.onclick = event => {
  if (event.target.closest('a') && !event.metaKey && !event.ctrlKey) dialog.close();
};
dialog.onclick = event => {
  if (event.target === dialog) dialog.close();
};
addEventListener('keydown', event => {
  const typing = event.target.closest?.('input,textarea,select,[contenteditable]');
  if ((event.key === '/' && !typing && !event.metaKey && !event.ctrlKey && !event.altKey) || (event.key === 'k' && (event.metaKey || event.ctrlKey))) {
    event.preventDefault();
    openSearch();
  }
});

// --- Programs

for (const figure of document.querySelectorAll('figure.code')) {
  const copy = make('button', { type: 'button', className: 'copy' }, 'Copy');
  copy.onclick = async () => {
    try {
      await navigator.clipboard.writeText(figure.querySelector('pre').textContent + '\n');
      copy.textContent = 'Copied';
    } catch {
      getSelection().selectAllChildren(figure.querySelector('pre'));
      copy.textContent = 'Marked';
    }
    setTimeout(() => (copy.textContent = 'Copy'), 1500);
  };
  figure.append(copy);
}

// The first page shows the command for the system that one has.
const windows = document.getElementById('windows');
if (windows && /^Win/.test(navigator.platform)) windows.checked = true;

// --- What scrolls sideways can be reached with the keyboard

const wide = new ResizeObserver(entries => entries.forEach(({ target }) => (target.scrollWidth > target.clientWidth ? (target.tabIndex = 0) : target.removeAttribute('tabindex'))));
document.querySelectorAll('pre,.table,.scroll').forEach(element => wide.observe(element));

// --- Which part of the page is being read

const list = document.querySelector('.toc ul');
if (list) {
  const links = new Map([...list.querySelectorAll('a')].map(a => [decodeURIComponent(a.hash.slice(1)), a]));
  const heads = [...links.keys()].map(id => document.getElementById(id));
  let waiting = false;
  const mark = () => {
    waiting = false;
    const now = heads.findLast(h => h.getBoundingClientRect().top < innerHeight * 0.3);
    for (const [id, a] of links) a.ariaCurrent = now?.id === id ? 'true' : null;
  };
  addEventListener('scroll', () => waiting || ((waiting = true), requestAnimationFrame(mark)), { passive: true });
  mark();
}
