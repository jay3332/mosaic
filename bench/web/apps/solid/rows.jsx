import { batch, createSelector, createSignal, For } from 'solid-js';
import { build } from '../../shared/data.js';

function make(id, text) {
  const [label, setLabel] = createSignal(text);
  return { id, label, setLabel };
}

const Button = props => (
  <div class="col-sm-6 smallpad">
    <button type="button" class="btn btn-primary btn-block" id={props.id} onClick={props.action}>{props.title}</button>
  </div>
);

export default function App() {
  const [rows, setRows] = createSignal([]);
  const [selected, setSelected] = createSignal();
  const isSelected = createSelector(selected);

  const update = () => batch(() => {
    for (let i = 0, list = rows(); i < list.length; i += 10) list[i].setLabel(label => label + ' !!!');
  });
  const swap = () => {
    const next = rows().slice();
    if (next.length < 999) return;
    [next[1], next[998]] = [next[998], next[1]];
    setRows(next);
  };
  const remove = id => setRows(rows().filter(row => row.id !== id));

  return (
    <div class="container">
      <div class="jumbotron">
        <div class="row">
          <div class="col-md-6"><h1>Rows</h1></div>
          <div class="col-md-6">
            <div class="row">
              <Button id="run" title="Create 1,000 rows" action={() => setRows(build(1000, make))} />
              <Button id="runlots" title="Create 10,000 rows" action={() => setRows(build(10000, make))} />
              <Button id="add" title="Append 1,000 rows" action={() => setRows(rows().concat(build(1000, make)))} />
              <Button id="update" title="Update every 10th row" action={update} />
              <Button id="clear" title="Clear" action={() => setRows([])} />
              <Button id="swaprows" title="Swap Rows" action={swap} />
            </div>
          </div>
        </div>
      </div>
      <table class="table table-hover table-striped test-data"><tbody id="tbody">
        <For each={rows()}>{row => {
          const { id } = row;
          return (
            <tr class={isSelected(id) ? 'danger' : ''}>
              <td class="col-md-1" textContent={id} />
              <td class="col-md-4"><a onClick={[setSelected, id]} textContent={row.label()} /></td>
              <td class="col-md-1"><a onClick={[remove, id]}><span class="glyphicon glyphicon-remove" aria-hidden="true" /></a></td>
              <td class="col-md-6" />
            </tr>
          );
        }}</For>
      </tbody></table>
    </div>
  );
}
