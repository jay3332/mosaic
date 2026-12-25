const sameItem = (a, b) => a === b || a.$name === b.$name && a.$done === b.$done;

const filter = (self, test) => {
  let out = [];
  for (const x of share(self)) {
    if (test(x)) {
      out = ownList(out, 1);
      out.push(x);
    }
  }
  return out;
};

const count_where = (self, test) => fold(share(self), 0, (n, x) => {
  if (test(x)) return add(n, 1);
  else return n;
});
const is_empty = self => self.length === 0;

const enumerated = self => {
  let out = [];
  for (let i = 0, end = self.length; i < end; i++) {
    out = ownList(out, 1);
    out.push([i, item(self, i)]);
  }
  return out;
};

const fold = (self, start, combine) => {
  let out = start;
  for (const x of share(self)) out = combine(out, x);
  return out;
};

const List_Main = up => {
  const o = child(up);
  const c = Main(o);
  o._n = c._n;
  return o;
};

const Main = up => {
  const o = child(up);
  let items = [{ $name: 'Milk', $done: false }, { $name: 'Bread', $done: false }];
  let only_open = false;
  const lambda = item => !only_open || !item.$done;
  const shown = memo(o, 3, () => filter(share(items), lambda));
  const toggle = name => {
    for (const item2 of enumerated(items)) {
      const i = item2[0], item3 = item2[1];
      if (item3.$name === name) {
        items = ownList(items, 1);
        items[i] = { $name: item(items, i).$name, $done: !item3.$done };
        mark(o, 1);
      }
    }
  };
  const lambda2 = item => !item.$done;
  const n = o._n = T2(), n2 = n.firstChild.firstChild, n3 = n.firstChild.nextSibling, n4 = n.lastChild;
  let v;
  const r = spot(o, n3, undefined, (b, item) => {
    let c;
    (b._u = (d, v) => {
      if (item !== v) {
        item = v;
        d |= 4;
      }
      if (d & 4) {
        if (d < 0) c = Line(b, item, () => {
          toggle(item.$name);
        });
        else c._p(item);
      }
    })(-1, item);
    b._n = c._n;
  }, 0, item => item.$name);
  let r2;
  n4._click = () => {
    only_open = !only_open;
    mark(o, 2);
  };
  (o._u = d => {
    if (d & 1) {
      if (v !== (v = count_where(share(items), lambda2) + ' left')) n2.data = v;
    }
    if (d & 3) eachKeyed(r, shown(), d);
    if (d < 0) r2 = spot(0, n4, undefined, [b => {
      b._n = T();
    }]);
    if (d & 3) choose(r2, is_empty(shown()) ? 0 : 1, d);
  })(-1);
  return o;
};

const Line = (up, item, toggled) => {
  const o = child(up);
  const n = o._n = T5(), n2 = n.firstChild.firstChild, n3 = n.lastChild;
  let v;
  let v2;
  const r = spot(0, undefined, n3, [b => {
    b._n = T3();
  }, b => {
    b._n = T4();
  }]);
  n3._click = () => {
    emit(o, toggled);
  };
  o._p = item2 => {
    changed(o, !sameItem(item, item = item2) ? 1 : 0);
  };
  (o._u = d => {
    if (d & 1) {
      if (v !== (v = item.$done ? '.5' : '1')) n.style.opacity = v;
      if (v2 !== (v2 = item.$name)) n2.data = v2;
    }
    if (d & 1) choose(r, item.$done ? 0 : 1, d);
  })(-1);
  return o;
};

const T = template('<p class="m tx">Nothing to do</p>');
const T2 = template('<div class="m C main"><p class="m tx"> </p><\!----><button class="m tx">Only open ones</button></div>');
const T3 = template('<span class="m tx">Open</span>');
const T4 = template('<span class="m tx">Done</span>');
const T5 = template('<div class="m R line"><p class="m tx e"> </p><button class="m R"></button></div>');
on('click', onClick);
on('keydown', onRepeat);
run(List_Main, document.body);
