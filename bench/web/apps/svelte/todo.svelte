<script>
  import Item from './Item.svelte';

  const filters = { all: () => true, open: item => !item.done, done: item => item.done };
  class Todo {
    text = $state.raw();
    done = $state.raw(false);
    constructor(text) {
      this.text = text;
    }
  }

  let items = $state.raw([]);
  let filter = $state.raw('all');
  let draft = $state.raw('');
  const shown = $derived(items.filter(filters[filter]));
  const open = $derived(items.filter(filters.open).length);

  const submit = event => {
    event.preventDefault();
    const text = draft.trim();
    if (!text) return;
    items = [...items, new Todo(text)];
    draft = '';
  };
  const remove = gone => items = items.filter(item => item !== gone);
</script>

{#snippet show(name, title)}
  <button type="button" id="show-{name}" aria-pressed={filter === name} onclick={() => filter = name}>{title}</button>
{/snippet}

<main class="todo">
  <h1>To do</h1>
  <form id="form" onsubmit={submit}>
    <input id="new" placeholder="What needs doing?" aria-label="New item" autocomplete="off" bind:value={draft}>
    <button id="add" disabled={!draft.trim()}>Add</button>
  </form>
  <div id="filters">
    {@render show('all', 'All')}
    {@render show('open', 'Open')}
    {@render show('done', 'Done')}
  </div>
  <p id="left">{open} left</p>
  <ul id="list">
    {#each shown as item (item)}<Item {item} {remove} />{/each}
  </ul>
  {#if !shown.length}<p id="empty">Nothing here</p>{/if}
  {#if open < items.length}
    <button type="button" id="clear-done" onclick={() => items = items.filter(filters.open)}>Clear done</button>
  {/if}
</main>
