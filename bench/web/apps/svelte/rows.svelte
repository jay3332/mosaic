<script>
  import { build } from '../../shared/data.js';

  class Row {
    label = $state.raw();
    constructor(id, label) {
      this.id = id;
      this.label = label;
    }
  }
  const make = (id, label) => new Row(id, label);

  let rows = $state.raw([]);
  let selected = $state.raw();

  const run = () => rows = build(1000, make);
  const runlots = () => rows = build(10000, make);
  const add = () => rows = rows.concat(build(1000, make));
  const update = () => {
    for (let i = 0; i < rows.length; i += 10) rows[i].label += ' !!!';
  };
  const clear = () => rows = [];
  const swap = () => {
    if (rows.length < 999) return;
    const next = rows.slice();
    [next[1], next[998]] = [next[998], next[1]];
    rows = next;
  };
  const remove = row => rows = rows.filter(other => other !== row);
</script>

{#snippet button(id, title, action)}
  <div class="col-sm-6 smallpad"><button type="button" class="btn btn-primary btn-block" {id} onclick={action}>{title}</button></div>
{/snippet}

<div class="container">
  <div class="jumbotron">
    <div class="row">
      <div class="col-md-6"><h1>Rows</h1></div>
      <div class="col-md-6">
        <div class="row">
          {@render button('run', 'Create 1,000 rows', run)}
          {@render button('runlots', 'Create 10,000 rows', runlots)}
          {@render button('add', 'Append 1,000 rows', add)}
          {@render button('update', 'Update every 10th row', update)}
          {@render button('clear', 'Clear', clear)}
          {@render button('swaprows', 'Swap Rows', swap)}
        </div>
      </div>
    </div>
  </div>
  <table class="table table-hover table-striped test-data"><tbody id="tbody">
    {#each rows as row (row.id)}
      <tr class={selected === row.id ? 'danger' : ''}>
        <td class="col-md-1">{row.id}</td>
        <td class="col-md-4"><a onclick={() => selected = row.id}>{row.label}</a></td>
        <td class="col-md-1"><a onclick={() => remove(row)}><span class="glyphicon glyphicon-remove" aria-hidden="true"></span></a></td>
        <td class="col-md-6"></td>
      </tr>
    {/each}
  </tbody></table>
</div>
