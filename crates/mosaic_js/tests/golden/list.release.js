const sameItem = (a, b) => a === b || a.$name === b.$name && a.$done === b.$done;

const List_Main = up => {
  const o = child(up);
  return o._n = Main(o)._n, o;
};

const Main = up => {
  const o = child(up), items = [{ $name: 'Milk', $done: false }, { $name: 'Bread', $done: false }], only_open = false, shown = memo(o, 3, () => {
    let out = [];
    for (const x of items) (!only_open || !x.$done) && (out = ownList(out, 1), out.push(x));
    return out;
  }), toggle = name => {
    const self = share(items), out = [];
    for (let i = 0, end = self.length; i < end; i++) out = ownList(out, 1), out.push([i, self[i]]);
    for (const item of out) {
      const item2 = item[1];
      if (item2.$name === name) {
        const i = item[0];
        items = ownList(items, 1), items[i] = { $name: items[i].$name, $done: !item2.$done }, mark(o, 1);
      }
    }
  }, n = o._n = T2(), n2 = n.firstChild.firstChild, n3 = nodeAt(n, 1), n4 = n.lastChild, v, r = spot(o, n3, undefined, (b, item) => {
    let c;
    (b._u = (d, v) => {
      item !== v && (item = v, d |= 4), d & 4 && (d < 0 ? c = Line(b, item, () => {
        toggle(item.$name);
      }) : c._p(item));
    })(-1, item), b._n = c._n;
  }, 0, item => item.$name), r2;
  return n4._click = () => {
    only_open = !only_open, mark(o, 2);
  }, (o._u = d => {
    if (d & 1) {
      let out = 0;
      for (const x of items) {
        const n = out;
        out = x.$done ? n : n + 1;
      }
      v !== (v = out + ' left') && (n2.data = v);
    }
    d & 3 && eachKeyed(r, shown(), d), d < 0 && (r2 = spot(0, n4, undefined, [b => {
      b._n = T();
    }])), d & 3 && choose(r2, shown().length === 0 ? 0 : 1, d);
  })(-1), o;
};

const Line = (up, item, toggled) => {
  const o = child(up), n = o._n = T5(), n2 = n.firstChild.firstChild, n3 = n.lastChild, v, v2, r = spot(0, undefined, n3, [b => {
    b._n = T3();
  }, b => {
    b._n = T4();
  }]);
  return n3._click = () => {
    emit(o, toggled);
  }, o._p = item2 => {
    changed(o, sameItem(item, item = item2) ? 0 : 1);
  }, (o._u = d => {
    d & 1 && (v !== (v = item.$done ? '.5' : '1') && (n.style.opacity = v), v2 !== (v2 = item.$name) && (n2.data = v2)), d & 1 && choose(r, item.$done ? 0 : 1, d);
  })(-1), o;
};

const T = template('<p class="m tx">Nothing to do</p>');
const T2 = template('<div class="m C a"><p class="m tx e"> </p><\!----><button class="m tx">Only open ones</button></div>');
const T3 = template('<span class="m tx">Open</span>');
const T4 = template('<span class="m tx">Done</span>');
const T5 = template('<div class="m R b"><p class="m tx e"> </p><button class="m R"></button></div>');
on('click', onClick), on('keydown', onRepeat), runAdopted(List_Main, document.body);
