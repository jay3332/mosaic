import { build } from './data.js';

const height = 32;
// Rows outside of the visible part that are there already, so that scrolling doesn't show gaps before the script runs.
const spare = 8;

const get = id => document.getElementById(id);
const filter = get('filter'), count = get('count'), list = get('list'), all = get('all');
const rows = build(10000, (id, label) => ({ id, label }));
let shown = rows;

// Elements are used again for other rows: the one with the index i is in views[i % views.length].
let views = [];

function createView() {
  const el = document.createElement('div'), number = document.createElement('span'), label = document.createElement('span');
  el.className = 'row';
  el.role = 'listitem';
  number.className = 'number';
  el.append(number, label);
  all.append(el);
  return { el, number, label, row: null, index: -1 };
}

function draw() {
  const top = Math.floor(list.scrollTop / height);
  for (let index = Math.max(0, top - spare), end = index + views.length; index < end; index++) {
    const view = views[index % views.length], row = shown[index];
    if (view.row !== row) {
      view.row = row;
      view.el.hidden = !row;
      if (row) {
        view.number.textContent = row.id;
        view.label.textContent = row.label;
      }
    }
    if (view.index !== index) {
      view.index = index;
      view.el.style.transform = `translateY(${index * height}px)`;
    }
  }
}

function show() {
  count.textContent = `${shown.length} of ${rows.length}`;
  all.style.height = `${shown.length * height}px`;
  list.scrollTop = 0;
  draw();
}

filter.oninput = () => {
  const wanted = filter.value.toLowerCase();
  shown = rows.filter(row => row.label.includes(wanted));
  show();
};
list.onscroll = draw;
new ResizeObserver(() => {
  const wanted = Math.ceil(list.clientHeight / height) + 1 + 2 * spare;
  if (wanted <= views.length) return;
  while (views.length < wanted) views.push(createView());
  for (const view of views) view.row = null;
  draw();
}).observe(list);
show();
