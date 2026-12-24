import { memo, useReducer } from 'react';
import { build } from '../../shared/data.js';

const make = (id, label) => ({ id, label });
const empty = { rows: [] };

function reduce({ rows, selected }, { type, id }) {
  switch (type) {
    case 'run': return { rows: build(1000, make) };
    case 'runlots': return { rows: build(10000, make) };
    case 'add': return { rows: rows.concat(build(1000, make)), selected };
    case 'update': {
      const next = rows.slice();
      for (let i = 0; i < next.length; i += 10) next[i] = { id: next[i].id, label: next[i].label + ' !!!' };
      return { rows: next, selected };
    }
    case 'clear': return empty;
    case 'swaprows': {
      if (rows.length < 999) return { rows, selected };
      const next = rows.slice();
      [next[1], next[998]] = [next[998], next[1]];
      return { rows: next, selected };
    }
    case 'select': return { rows, selected: id };
    case 'remove': return { rows: rows.filter(row => row.id !== id), selected };
  }
}

const Row = memo(function Row({ row, selected, send }) {
  return (
    <tr className={selected ? 'danger' : ''}>
      <td className="col-md-1">{row.id}</td>
      <td className="col-md-4"><a onClick={() => send({ type: 'select', id: row.id })}>{row.label}</a></td>
      <td className="col-md-1"><a onClick={() => send({ type: 'remove', id: row.id })}><span className="glyphicon glyphicon-remove" aria-hidden="true" /></a></td>
      <td className="col-md-6" />
    </tr>
  );
});

function Button({ id, title, send }) {
  return (
    <div className="col-sm-6 smallpad">
      <button type="button" className="btn btn-primary btn-block" id={id} onClick={() => send({ type: id })}>{title}</button>
    </div>
  );
}

export default function App() {
  const [{ rows, selected }, send] = useReducer(reduce, empty);
  return (
    <div className="container">
      <div className="jumbotron">
        <div className="row">
          <div className="col-md-6"><h1>Rows</h1></div>
          <div className="col-md-6">
            <div className="row">
              <Button id="run" title="Create 1,000 rows" send={send} />
              <Button id="runlots" title="Create 10,000 rows" send={send} />
              <Button id="add" title="Append 1,000 rows" send={send} />
              <Button id="update" title="Update every 10th row" send={send} />
              <Button id="clear" title="Clear" send={send} />
              <Button id="swaprows" title="Swap Rows" send={send} />
            </div>
          </div>
        </div>
      </div>
      <table className="table table-hover table-striped test-data"><tbody id="tbody">
        {rows.map(row => <Row key={row.id} row={row} selected={row.id === selected} send={send} />)}
      </tbody></table>
    </div>
  );
}
