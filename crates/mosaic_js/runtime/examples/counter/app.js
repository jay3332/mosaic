import { add, child, mark, on, onClick, top, turn } from 'mosaic';

// The first screen is in the HTML and has no blocks, so the program finds its nodes by their place. `step` is constant: the root component gets no properties.
const Counter = up => {
  const o = child(up);
  let count = 0;
  const change = by => {
    count = add(count, by);
    mark(o, 1);
  };
  const n0 = o._n = document.body.firstElementChild, t0 = n0.firstChild.firstChild, n1 = n0.lastChild.firstChild;
  let v0 = true;
  n1._click = () => change(-1);
  n1.nextSibling._click = () => change(1);
  o._u = () => {
    t0.data = count;
    if (v0 !== (v0 = count === 0)) n1.disabled = v0;
  };
};

on('click', onClick);
turn(Counter, top);
