import { createMemo, createSignal, For, onSettled, Show } from 'solid-js';

const filters = { all: () => true, open: item => !item.done(), done: item => item.done() };

function make(name) {
  const [text, setText] = createSignal(name), [done, setDone] = createSignal(false);
  return { text, setText, done, setDone };
}

export default function App() {
  const [items, setItems] = createSignal([]);
  const [filter, setFilter] = createSignal('all');
  const [draft, setDraft] = createSignal('');
  const shown = createMemo(() => items().filter(filters[filter()]));
  const open = createMemo(() => items().filter(filters.open).length);
  const remove = gone => setItems(items => items.filter(item => item !== gone));

  const submit = event => {
    event.preventDefault();
    const text = draft().trim();
    if (!text) return;
    setItems(items => [...items, make(text)]);
    setDraft('');
  };

  const Filter = props => (
    <button type="button" id={`show-${props.name}`} aria-pressed={filter() === props.name ? 'true' : 'false'} onClick={() => setFilter(props.name)}>{props.title}</button>
  );

  return (
    <main class="todo">
      <h1>To do</h1>
      <form id="form" onSubmit={submit}>
        <input id="new" placeholder="What needs doing?" aria-label="New item" autocomplete="off" value={draft()} onInput={event => setDraft(event.target.value)} />
        <button id="add" disabled={!draft().trim()}>Add</button>
      </form>
      <div id="filters">
        <Filter name="all" title="All" />
        <Filter name="open" title="Open" />
        <Filter name="done" title="Done" />
      </div>
      <p id="left">{open()} left</p>
      <ul id="list"><For each={shown()}>{item => <Item item={item} remove={remove} />}</For></ul>
      <Show when={!shown().length}><p id="empty">Nothing here</p></Show>
      <Show when={open() < items().length}>
        <button type="button" id="clear-done" onClick={() => setItems(items => items.filter(filters.open))}>Clear done</button>
      </Show>
    </main>
  );
}

function Item(props) {
  const { item } = props;
  const [editing, setEditing] = createSignal(false);
  let editor;
  const edit = () => {
    setEditing(true);
    onSettled(() => editor.focus());
  };
  const key = event => {
    if (event.key === 'Enter') {
      const text = event.target.value.trim();
      setEditing(false);
      if (text) item.setText(text);
      else props.remove(item);
    } else if (event.key === 'Escape') setEditing(false);
  };
  return (
    <li class={item.done() ? 'item done' : 'item'}>
      <Show when={editing()} fallback={<>
        <label>
          <input type="checkbox" class="toggle" checked={item.done()} onChange={event => item.setDone(event.target.checked)} />
          <span class="text">{item.text()}</span>
        </label>
        <button type="button" class="edit" onClick={edit}>Edit</button>
        <button type="button" class="delete" onClick={() => props.remove(item)}>Delete</button>
      </>}>
        <input class="editor" aria-label="Edit item" value={item.text()} onKeyDown={key} onBlur={() => setEditing(false)} ref={editor} />
      </Show>
    </li>
  );
}
