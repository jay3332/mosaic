import { add, choose, eachKeyed, item, mark, mul, on, onClick, owner, ownList, at, child, eachBlock, rem, run, spot, template, top, turn } from 'mosaic';

const adjectives = ['pretty', 'large', 'big', 'small', 'tall', 'short', 'long', 'handsome', 'plain', 'quaint', 'clean', 'elegant', 'easy', 'angry', 'crazy', 'helpful', 'mushy', 'odd', 'unsightly', 'adorable', 'important', 'inexpensive', 'cheap', 'expensive', 'fancy'],
  colours = ['red', 'yellow', 'blue', 'green', 'pink', 'brown', 'purple', 'brown', 'white', 'black', 'orange'],
  nouns = ['table', 'chair', 'house', 'bbq', 'desk', 'car', 'pony', 'cookie', 'sandwich', 'burger', 'pizza', 'mouse', 'keyboard'];

const App$row = template('<div class="m R fx f" role=row aria-selected=false><p class="m w g"> </p><button class="m B box fl k"> </button><button class="m B box w g k" aria-label=Remove><svg class="m pic icon w h i" viewBox="0 0 24 24" aria-hidden=true><path d="M18 6 6 18M6 6l12 12"/></svg></button></div>');

const App = up => {
  const o = child(up);
  let rows = [], selected, seed = 1, last_id = 0;

  const pick = words => {
    seed = mul(seed, 2141) % 1000003;
    return item(words, rem(seed, words.length));
  };
  const build = count => {
    const made = [];
    for (let i = 0; i < count; i++) {
      last_id = add(last_id, 1);
      made.push({ $id: last_id, $label: pick(adjectives) + ' ' + pick(colours) + ' ' + pick(nouns) });
    }
    return made;
  };
  const create = count => {
    rows = build(count);
    selected = undefined;
    mark(o, 3);
  };
  const update = () => {
    for (let i = 0, n = rows.length; i < n; i++) if (i % 10 === 0) {
      rows = ownList(rows, 1);
      const r = item(rows, i);
      rows[i] = { $id: r.$id, $label: r.$label + ' !!!' };
      mark(o, 1);
    }
  };
  const swap = () => {
    if (rows.length < 999) return;
    const second = item(rows, 1);
    rows = ownList(rows, 1);
    rows[at(rows, 1)] = item(rows, 998);
    rows[at(rows, 998)] = second;
    mark(o, 1);
  };

  const n0 = o._n = document.getElementById('app'), n1 = n0.firstChild.firstChild.nextSibling, n2 = n1.firstChild, n3 = n2.nextSibling, n4 = n3.nextSibling, n5 = n4.nextSibling, n6 = n5.nextSibling, n7 = n6.nextSibling;
  n2._click = () => create(1000);
  n3._click = () => create(10000);
  n4._click = () => {
    rows = rows.concat(build(1000));
    mark(o, 1);
  };
  n5._click = update;
  n6._click = () => create(0);
  n7._click = swap;
  const r0 = spot(0, undefined, n1.nextSibling, (b, row) => {
    const n0 = b._n = App$row(), n1 = n0.firstChild, n2 = n1.nextSibling, t0 = n2.firstChild;
    let v0 = false;
    n1.firstChild.data = row.$id;
    t0.data = row.$label;
    if (row.$id === selected) n0.ariaSelected = v0 = true;
    n2._click = () => {
      selected = row.$id;
      mark(o, 2);
    };
    n2.nextSibling._click = () => {
      rows = rows.filter(r => r.$id !== row.$id);
      mark(o, 1);
    };
    b._u = (d, v) => {
      if (row.$label !== v.$label) t0.data = v.$label;
      row = v;
      if (v0 !== (v0 = row.$id === selected)) n0.ariaSelected = v0;
    };
  }, 2, row => row.$id);
  o._u = d => {
    if (d & 1) eachKeyed(r0, rows, d);
    else if (d & 2) eachBlock(r0, d);
  };
};

on('click', onClick);
turn(App, top);
