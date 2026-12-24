import { reconcile } from './reconcile.js';

const get = id => document.getElementById(id);
const parse = html => {
  const template = document.createElement('template');
  template.innerHTML = html;
  return template.content.firstChild;
};
const blank = parse('<li class="item"><label><input type="checkbox" class="toggle"><span class="text"> </span></label><button type="button" class="edit">Edit</button><button type="button" class="delete">Delete</button></li>');
const editor = parse('<input class="editor" aria-label="Edit item">');
const clearDone = parse('<button type="button" id="clear-done">Clear done</button>');
const form = get('form'), draft = get('new'), list = get('list'), left = get('left').firstChild, empty = get('empty');
const filters = { all: () => true, open: item => !item.done, done: item => item.done };

let items = [], shown = [], filter = 'all';

function show() {
  const next = items.filter(filters[filter]), open = items.filter(filters.open).length;
  reconcile(list, shown, next);
  shown = next;
  left.nodeValue = open + ' left';
  if (next.length) empty.remove();
  else list.after(empty);
  if (open < items.length) list.parentNode.append(clearDone);
  else clearDone.remove();
}

function add(text) {
  const el = blank.cloneNode(true), label = el.firstChild.lastChild.firstChild;
  label.nodeValue = text;
  items.push(el.item = { el, label, text, done: false });
  show();
}

function remove(gone) {
  items = items.filter(item => item !== gone);
  show();
}

function edit(item) {
  const input = editor.cloneNode(), parts = [...item.el.childNodes];
  const finish = () => {
    if (input.isConnected) item.el.replaceChildren(...parts);
  };
  input.value = item.text;
  input.onblur = finish;
  input.onkeydown = ({ key }) => {
    if (key === 'Enter') {
      const text = input.value.trim();
      input.onblur = null;
      finish();
      if (text) item.label.nodeValue = item.text = text;
      else remove(item);
    } else if (key === 'Escape') {
      input.onblur = null;
      finish();
    }
  };
  item.el.replaceChildren(input);
  input.focus();
}

draft.oninput = () => get('add').disabled = !draft.value.trim();
form.onsubmit = event => {
  event.preventDefault();
  const text = draft.value.trim();
  if (!text) return;
  add(text);
  draft.value = '';
  get('add').disabled = true;
};
get('filters').onclick = ({ target }) => {
  if (!target.id) return;
  get('show-' + filter).ariaPressed = false;
  filter = target.id.slice(5);
  get('show-' + filter).ariaPressed = true;
  show();
};
clearDone.onclick = () => {
  items = items.filter(filters.open);
  show();
};
list.onclick = ({ target }) => {
  const { item } = target.closest('li');
  if (target.className === 'toggle') {
    item.done = target.checked;
    item.el.className = item.done ? 'item done' : 'item';
    show();
  } else if (target.className === 'edit') edit(item);
  else if (target.className === 'delete') remove(item);
};
