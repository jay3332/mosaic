<script>
  let { item, remove } = $props();
  let editing = $state.raw(false);

  const key = event => {
    if (event.key === 'Enter') {
      const text = event.target.value.trim();
      editing = false;
      if (text) item.text = text;
      else remove(item);
    } else if (event.key === 'Escape') editing = false;
  };
  const focus = input => input.focus();
</script>

<li class={item.done ? 'item done' : 'item'}>
  {#if editing}
    <input class="editor" aria-label="Edit item" value={item.text} onkeydown={key} onblur={() => editing = false} {@attach focus}>
  {:else}
    <label>
      <input type="checkbox" class="toggle" bind:checked={item.done}>
      <span class="text">{item.text}</span>
    </label>
    <button type="button" class="edit" onclick={() => editing = true}>Edit</button>
    <button type="button" class="delete" onclick={() => remove(item)}>Delete</button>
  {/if}
</li>
