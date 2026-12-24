import { memo, useState } from 'react';

const filters = { all: () => true, open: item => !item.done, done: item => item.done };


export default function App() {
  const [items, setItems] = useState([]);
  const [filter, setFilter] = useState('all');
  const [draft, setDraft] = useState('');
  const shown = items.filter(filters[filter]);
  const open = items.filter(filters.open).length;

  const change = (id, fields) => setItems(items => items.map(item => item.id === id ? { ...item, ...fields } : item));
  const remove = id => setItems(items => items.filter(item => item.id !== id));

  const submit = event => {
    event.preventDefault();
    const text = draft.trim();
    if (!text) return;
    const id = Math.max(0, ...items.map(item => item.id)) + 1;
    setItems(items => [...items, { id, text, done: false }]);
    setDraft('');
  };

  return (
    <main className="todo">
      <h1>To do</h1>
      <form id="form" onSubmit={submit}>
        <input id="new" placeholder="What needs doing?" aria-label="New item" autoComplete="off" value={draft} onChange={event => setDraft(event.target.value)} />
        <button id="add" disabled={!draft.trim()}>Add</button>
      </form>
      <div id="filters">
        <Filter name="all" title="All" filter={filter} setFilter={setFilter} />
        <Filter name="open" title="Open" filter={filter} setFilter={setFilter} />
        <Filter name="done" title="Done" filter={filter} setFilter={setFilter} />
      </div>
      <p id="left">{open} left</p>
      <ul id="list">{shown.map(item => <Item key={item.id} item={item} change={change} remove={remove} />)}</ul>
      {shown.length === 0 && <p id="empty">Nothing here</p>}
      {open < items.length && <button type="button" id="clear-done" onClick={() => setItems(items => items.filter(filters.open))}>Clear done</button>}
    </main>
  );
}

function Filter({ name, title, filter, setFilter }) {
  return <button type="button" id={`show-${name}`} aria-pressed={filter === name} onClick={() => setFilter(name)}>{title}</button>;
}

const Item = memo(function Item({ item, change, remove }) {
  const [editing, setEditing] = useState(false);
  const key = event => {
    if (event.key === 'Enter') {
      const text = event.target.value.trim();
      setEditing(false);
      if (text) change(item.id, { text });
      else remove(item.id);
    } else if (event.key === 'Escape') setEditing(false);
  };
  return (
    <li className={item.done ? 'item done' : 'item'}>
      {editing
        ? <input className="editor" aria-label="Edit item" autoFocus defaultValue={item.text} onKeyDown={key} onBlur={() => setEditing(false)} />
        : <>
          <label>
            <input type="checkbox" className="toggle" checked={item.done} onChange={event => change(item.id, { done: event.target.checked })} />
            <span className="text">{item.text}</span>
          </label>
          <button type="button" className="edit" onClick={() => setEditing(true)}>Edit</button>
          <button type="button" className="delete" onClick={() => remove(item.id)}>Delete</button>
        </>}
    </li>
  );
});
