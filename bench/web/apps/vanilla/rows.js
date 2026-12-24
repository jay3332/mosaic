import { build } from '../../shared/data.js';
import { reconcile } from './reconcile.js';

const template = document.createElement('template');
template.innerHTML = '<tr><td class="col-md-1"> </td><td class="col-md-4"><a> </a></td><td class="col-md-1"><a><span class="glyphicon glyphicon-remove" aria-hidden="true"></span></a></td><td class="col-md-6"></td></tr>';
const blank = template.content.firstChild;
const tbody = document.getElementById('tbody');
let rows = [], selected;

function make(id, label) {
  const el = blank.cloneNode(true), cell = el.firstChild, text = cell.nextSibling.firstChild.firstChild;
  cell.firstChild.nodeValue = id;
  text.nodeValue = label;
  return el.row = { el, text, label };
}

function show(next) {
  reconcile(tbody, rows, next);
  rows = next;
}

function select(row) {
  if (selected) selected.el.className = '';
  if (selected = row) row.el.className = 'danger';
}

const actions = {
  run() { select(); show(build(1000, make)); },
  runlots() { select(); show(build(10000, make)); },
  add() { show(rows.concat(build(1000, make))); },
  update() { for (let i = 0; i < rows.length; i += 10) rows[i].text.nodeValue = rows[i].label += ' !!!'; },
  clear() { select(); show([]); },
  swaprows() {
    if (rows.length < 999) return;
    const next = rows.slice();
    [next[1], next[998]] = [next[998], next[1]];
    show(next);
  },
};
for (const id in actions) document.getElementById(id).onclick = actions[id];

tbody.onclick = ({ target }) => {
  const link = target.closest('a');
  if (!link) return;
  const cell = link.parentNode, { row } = cell.parentNode;
  if (cell.cellIndex === 1) select(row);
  else show(rows.filter(other => other !== row));
};
