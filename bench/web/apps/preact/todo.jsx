import { Component } from 'preact';
import { useCallback, useState } from 'preact/hooks';

const filters = { all: () => true, open: item => !item.done, done: item => item.done };
let lastId = 0;

export default function App() {
  const [items, setItems] = useState([]);
  const [filter, setFilter] = useState('all');
  const [draft, setDraft] = useState('');
  const shown = items.filter(filters[filter]);
  const open = items.filter(filters.open).length;

  const change = useCallback((id, fields) => setItems(items => items.map(item => item.id === id ? { ...item, ...fields } : item)), []);
  const remove = useCallback(id => setItems(items => items.filter(item => item.id !== id)), []);

  const submit = event => {
    event.preventDefault();
    const text = draft.trim();
    if (!text) return;
    const id = ++lastId;
    setItems(items => [...items, { id, text, done: false }]);
    setDraft('');
  };

  return (
    <main class="todo">
      <h1>To do</h1>
      <form id="form" onSubmit={submit}>
        <input id="new" placeholder="What needs doing?" aria-label="New item" autocomplete="off" value={draft} onInput={event => setDraft(event.target.value)} />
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

const focus = input => input?.focus();

class Item extends Component {
  state = { editing: false };
  edit = () => this.setState({ editing: true });
  stop = () => this.setState({ editing: false });
  toggle = event => this.props.change(this.props.item.id, { done: event.target.checked });
  remove = () => this.props.remove(this.props.item.id);
  key = event => {
    if (event.key === 'Enter') {
      const text = event.target.value.trim();
      this.stop();
      if (text) this.props.change(this.props.item.id, { text });
      else this.remove();
    } else if (event.key === 'Escape') this.stop();
  };
  shouldComponentUpdate({ item }, { editing }) {
    return item !== this.props.item || editing !== this.state.editing;
  }
  render({ item }, { editing }) {
    return (
      <li class={item.done ? 'item done' : 'item'}>
        {editing
          ? <input class="editor" aria-label="Edit item" value={item.text} ref={focus} onKeyDown={this.key} onBlur={this.stop} />
          : <>
            <label>
              <input type="checkbox" class="toggle" checked={item.done} onChange={this.toggle} />
              <span class="text">{item.text}</span>
            </label>
            <button type="button" class="edit" onClick={this.edit}>Edit</button>
            <button type="button" class="delete" onClick={this.remove}>Delete</button>
          </>}
      </li>
    );
  }
}
