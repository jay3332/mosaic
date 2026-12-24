import {
  announce, autofocus, changed, child, choose, decode, each, eachKeyed, expect, focusOn, follow, getKept, hint, item, keyData, mark, on, onClick, onComposed, onFocusIn,
  onFocusOut, onHint, onInput, onKeyDown, onMouseDown, onPointerDown, onTransition, openLayer, ownList, placeLayers, add, randomFloat, readField, readList, sameList, service, setField, setKept, share, sleep,
  spot, start, sub, template, top, trim, turn, watch, withAdopted, writeList,
} from 'mosaic';

// Constants: motions and transitions of the theme and the library.
const ease = 'cubic-bezier(.16,1,.3,1)';
const quick = { _ease: ease, _ms: 120, _wait: 0, _spring: undefined };
const entering = { _ease: ease, _ms: 220, _wait: 0, _spring: undefined };
const exiting = { _ease: ease, _ms: 140, _wait: 0, _spring: undefined };
const settling = { _ease: 'linear(0,.0465,.1515,.279,.4078,.5264,.6297,.716,.786,.8414,.8843,.917,.9414,.9594,.9724,.9817,.9882,.9927,.9957,.9976,1)', _ms: 330, _wait: 0, _spring: [420, 38, 1] };
const rowEnter = { _look: { opacity: 0 }, _motion: entering, _collapse: true, _deep: false };
const rowExit = { _look: { opacity: 0 }, _motion: exiting, _collapse: true, _deep: false };
const checkEnter = { _look: { opacity: 0, transform: 'scale(.4)' }, _motion: quick, _collapse: false, _deep: false };
const tipEnter = { _look: { opacity: 0, transform: 'translate(0,4px)' }, _motion: quick, _collapse: false, _deep: false };
const tipExit = { _look: { opacity: 0 }, _motion: quick, _collapse: false, _deep: false };
const toastEnter = { _look: { opacity: 0, transform: 'translate(0,16px) scale(.96)' }, _motion: settling, _collapse: false, _deep: false };
const toastExit = { _look: { opacity: 0, transform: 'scale(.96)' }, _motion: exiting, _collapse: false, _deep: false };

// struct Todo
const sameTodo = (a, b) => a === b || a.$id === b.$id && a.$text === b.$text && a.$done === b.$done;
const writeTodo = t => '{"id":' + JSON.stringify(t.$id) + ',"text":' + JSON.stringify(t.$text) + ',"done":' + t.$done + '}';
const readString = (v, path) => expect(v, path, '');
const readBool = (v, path) => expect(v, path, false);
const readTodo = (v, path) => (expect(v, path, {}), {
  $id: readField(v, path, 'id', readString),
  $text: readField(v, path, 'text', readString),
  $done: readField(v, path, 'done', readBool, () => false),
});

// enum Show
const Show$all = [0, 1, 2];
const Show$title = s => s === 0 ? 'All' : s === 1 ? 'Open' : 'Done';
const Show$accepts = (s, todo) => s === 0 || (s === 1 ? !todo.$done : todo.$done);

const todos = up => {
  const o = child(up), saved = decode(getKept('todos') ?? '[]', (v, path) => readList(v, path, readTodo));
  let items = saved._tag ? [] : saved._0;
  const remove = id => {
    items = items.filter(t => t.$id !== id);
    mark(o, 1);
  };
  o.$items = () => items;
  o.$left = () => items.reduce((n, t) => t.$done ? n : n + 1, 0);
  o.$add = text => {
    const todo = { $id: Array.from({ length: 12 }, () => 'abcdefghijklmnopqrstuvwxyz0123456789'.slice(Math.floor(randomFloat() * 36)).slice(0, 1)).join(''), $text: text, $done: false };
    items = ownList(items, 1);
    items.push(todo);
    mark(o, 1);
  };
  o.$toggle = id => {
    share(items).forEach((t, i) => {
      if (t.$id === id) {
        const v = item(items, i);
        items = ownList(items, 1);
        items[i] = { $id: v.$id, $text: v.$text, $done: !t.$done };
        mark(o, 1);
      }
    });
  };
  o.$rename = (id, text) => {
    if (trim(text) === '') return remove(id);
    share(items).forEach((t, i) => {
      if (t.$id === id) {
        const v = item(items, i);
        items = ownList(items, 1);
        items[i] = { $id: v.$id, $text: trim(text), $done: v.$done };
        mark(o, 1);
      }
    });
  };
  o.$remove = remove;
  o.$clear_done = () => {
    items = items.filter(t => !t.$done);
    mark(o, 1);
  };
  watch(o, () => share(items), () => { setKept('todos', writeList(items, writeTodo)) }, (a, b) => sameList(a, b, sameTodo));
  return o;
};

const toasts = up => {
  const o = child(up);
  let shown = [], next_id = 1;
  const close = id => {
    shown = shown.filter(t => t.$id !== id);
    mark(o, 1);
  };
  const expire = function* (id, after) {
    yield* sleep(after);
    close(id);
  };
  o.$shown = () => shown;
  o.$show = (text, tone, action, run) => {
    const toast = { $id: next_id, $text: text, $tone: tone, $action: action, $run: run };
    next_id = add(next_id, 1);
    shown = ownList(shown, 1);
    shown.push(toast);
    mark(o, 1);
    start(o, expire(toast.$id, action === '' ? 4000 : 8000));
  };
  o.$close = close;
  return o;
};

const Tooltip$t = template('<div popover=manual class="m C L q" aria-hidden=true><div class="m R r"><p class="m"> </p></div></div>');
const Tooltip = (o, text) => {
  const n0 = Tooltip$t(), t0 = n0.firstChild.firstChild.firstChild;
  t0.data = text;
  n0._enter = tipEnter;
  n0._exit = tipExit;
  openLayer(o, n0, { _anchor: 11, _gap: 8, _modal: false, _dismiss: undefined });
  return { _n: n0, _p: v => { if (text !== v) t0.data = text = v } };
};

const App$subtitle = template('<p class="m s"> </p>');
const App$option = template('<button class="m B n fl" role=radio aria-checked=false><span class="m p"> </span></button>');
const App$empty = template('<div class="m C t"><div class="m B u"><svg class="m v" viewBox="0 0 24 24" aria-hidden=true><path d="M13 5h8M13 12h8M13 19h8M3 17l2 2 4-4M3 7l2 2 4-4"/></svg></div><div class="m w"></div><h3 class="m x">Nothing here</h3><p class="m y">Items you add show up in this list.</p><div class="m B z"></div></div>');
const App$list = template('<ul class="m C d" role=list></ul>');
const App$row = template('<li class="m R A"></li>');
const App$edit = template('<div class="m C g fl"><div class="m R h"><div class="m cut fl"><input class="m i" aria-label="Edit item"></div></div></div>');
const App$item = template('<button class="m R S fl" role=checkbox aria-checked=false><span class="m B D"></span><span class="m C fl"><span class="m E"> </span></span></button><button class="m B F"><svg class="m G" viewBox="0 0 24 24" aria-hidden=true><path d="M21.174 6.812a1 1 0 0 0-3.986-3.987L3.842 16.174a2 2 0 0 0-.5.83l-1.321 4.352a.5.5 0 0 0 .623.622l4.353-1.32a2 2 0 0 0 .83-.497zM15 5l4 4"/></svg></button><button class="m B F"><svg class="m G" viewBox="0 0 24 24" aria-hidden=true><path d="M10 11v6M14 11v6M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6M3 6h18M8 6V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2"/></svg></button>', true);
const App$check = template('<svg class="m H" viewBox="0 0 24 24" aria-hidden=true><path d="M20 6 9 17l-5-5"/></svg>');
const App$clear = template('<div class="m R"><button class="m R j I"><span class="m">Clear done</span></button></div>');
const App$toasts = template('<div popover=manual class="m C L"><div class="m C J" aria-live=polite></div></div>');
const App$toast = template('<div class="m R K" role=status><p class="m M"> </p></div>');
const App$success = template('<svg class="m G" viewBox="0 0 24 24" aria-hidden=true><path d="M2 12a10 10 0 1 0 20 0a10 10 0 1 0 -20 0zM16 9l-5.5 5.5L8 12"/></svg>');
const App$problem = template('<svg class="m G" viewBox="0 0 24 24" aria-hidden=true><path d="M2 12a10 10 0 1 0 20 0a10 10 0 1 0 -20 0zM12 8L12 12M12 16L12.01 16"/></svg>');
const App$action = template('<button class="m B N"><span class="m"> </span></button>');

const App = up => {
  // Cells: 1 draft, 2 show, 4 todos.items, 8 toasts.shown
  const o = child(up), l = follow(o, service(o, 'todos', todos), 1, 4), q = follow(o, service(o, 'toasts', toasts), 1, 8);
  let draft = '', show = 0, shown, subtitle, v0 = true;
  const submit = () => {
    if (trim(draft) === '') return;
    l.$add(trim(draft));
    draft = '';
    mark(o, 1);
  };
  const clear = () => {
    const before = share(l.$items());
    l.$clear_done();
    q.$show('Cleared ' + sub(before.length, l.$items().length) + ' done', 0, '', () => {});
  };

  const n0 = o._n = document.body.firstElementChild, n1 = n0.firstChild.firstChild, n2 = n1.firstChild.nextSibling, n3 = n2.firstChild, n4 = n3.firstChild, n5 = n4.firstChild.firstChild, n6 = n3.nextSibling, n7 = n2.nextSibling;
  const r0 = spot(o, undefined, n1.firstChild.firstChild, [b => {
    const n0 = b._n = App$subtitle(), t0 = n0.firstChild;
    (b._u = () => { t0.data = subtitle })();
  }]);
  n4._down = () => focusOn(n5);
  n5._change = v => {
    draft = v;
    mark(o, 1);
  };
  n5._submit = submit;
  autofocus(n3);
  n6._click = submit;
  n7._group = 1;
  const r1 = spot(o, undefined, n7, (b, option) => {
    const n0 = b._n = App$option(), name = Show$title(option);
    let v0 = false;
    n0.ariaLabel = name;
    n0.firstChild.firstChild.data = name;
    n0._click = () => {
      show = option;
      mark(o, 2);
    };
    (b._u = () => {
      if (v0 !== (v0 = option === show)) {
        n0.ariaChecked = v0;
        n0.classList.toggle('o', v0);
      }
    })();
  }, 2);
  withAdopted(() => each(r1, Show$all, 0));
  const r2 = spot(o, n7.nextSibling, undefined, [b => { b._n = App$empty() }, b => {
    const n0 = b._n = App$list(), r0 = spot(b, undefined, n0, (b, todo) => {
      // TodoRow. Cells: 1 todo, 2 draft
      const c = child(b), n0 = b._n = c._n = App$row();
      let draft;
      n0._motion = settling;
      n0._enter = rowEnter;
      n0._exit = rowExit;
      const r0 = spot(c, undefined, n0, [(b, text) => {
        const n0 = b._n = App$edit(), n1 = n0.firstChild, n2 = n1.firstChild.firstChild;
        n0._blur = () => {
          draft = undefined;
          mark(c, 2);
        };
        n0._key = e => {
          const k = keyData(e);
          if (k.$named === 4 && !k.$command && !k.$modifiers.$control && !k.$modifiers.$alt && !k.$modifiers.$meta) {
            draft = undefined;
            mark(c, 2);
            return true;
          }
        };
        autofocus(n0);
        n1._down = () => focusOn(n2);
        n2._change = v => {
          draft = v;
          mark(c, 2);
        };
        n2._submit = () => {
          l.$rename(todo.$id, text);
          draft = undefined;
          mark(c, 2);
        };
        (b._u = (d, v) => { setField(n2, text = v) })(-1, text);
      }, b => {
        const f = App$item(), n0 = b._n = f.firstChild, n1 = n0.firstChild, t0 = n1.nextSibling.firstChild.firstChild, n2 = n0.nextSibling, n3 = b._e = n2.nextSibling;
        let v0, v1 = false;
        n0._click = () => l.$toggle(todo.$id);
        const r0 = spot(b, undefined, n1, [b => {
          const n0 = b._n = App$check();
          n0._enter = checkEnter;
        }]);
        n2._click = () => {
          draft = todo.$text;
          mark(c, 2);
        };
        const r1 = hint(b, n2, b => {
          const c = Tooltip(b, 'Edit ' + todo.$text);
          b._n = c._n;
          b._u = () => c._p('Edit ' + todo.$text);
        });
        n3._click = () => l.$remove(todo.$id);
        const r2 = hint(b, n3, b => {
          const c = Tooltip(b, 'Delete ' + todo.$text);
          b._n = c._n;
          b._u = () => c._p('Delete ' + todo.$text);
        });
        (b._u = d => {
          if (v0 !== (v0 = todo.$text)) {
            n0.ariaLabel = t0.data = v0;
            n2.ariaLabel = 'Edit ' + v0;
            n3.ariaLabel = 'Delete ' + v0;
            choose(r1, r1._v, d);
            choose(r2, r2._v, d);
          }
          if (v1 !== (v1 = todo.$done)) {
            n0.ariaChecked = v1;
            n0.classList.toggle('O', v1);
            n1.classList.toggle('P', v1);
            choose(r0, v1 ? 0 : 1, d);
          }
        })(-1);
      }]);
      (c._u = d => choose(r0, draft === undefined ? 1 : 0, d, draft))(-1);
      b._u = (d, v) => changed(c, sameTodo(todo, todo = v) ? 0 : 1);
    }, 0, todo => todo.$id);
    (b._u = d => { if (d & 6) eachKeyed(r0, shown, d) })(-1);
  }]);
  const r3 = spot(o, undefined, n1, [b => {
    const n0 = b._n = App$clear();
    n0.firstChild._click = clear;
  }]);
  const r4 = spot(o, undefined, n0, [b => {
    const n0 = b._n = App$toasts(), n1 = n0.firstChild, r0 = spot(b, undefined, n1, (b, toast) => {
      const n0 = b._n = App$toast(), n1 = n0.firstChild, t0 = n1.firstChild;
      n0._motion = settling;
      n0._enter = toastEnter;
      n0._exit = toastExit;
      const r0 = spot(b, n1, undefined, [b => { b._n = App$success() }, b => { b._n = App$problem() }]);
      const r1 = spot(b, undefined, n0, [b => {
        const n0 = b._n = App$action(), t0 = n0.firstChild.firstChild;
        n0._click = () => {
          q.$close(toast.$id);
          toast.$run();
        };
        (b._u = () => { t0.data = toast.$action })();
      }]);
      (b._u = (d, v) => {
        toast = v;
        n0.classList.toggle('Q', toast.$action !== '');
        choose(r0, toast.$tone === 2 ? 0 : toast.$tone === 3 || toast.$tone === 4 ? 1 : 2, d);
        t0.data = toast.$text;
        choose(r1, toast.$action !== '' ? 0 : 1, d);
      })(-1, toast);
    }, 0, toast => toast.$id);
    openLayer(b, n0, { _anchor: 2, _gap: 16, _modal: false, _dismiss: undefined });
    (b._u = d => { if (d & 8) eachKeyed(r0, q.$shown(), d) })(-1);
    announce(n1);
  }]);
  (o._u = d => {
    if (d & 4) {
      subtitle = l.$left() + ' left';
      choose(r0, subtitle !== '' ? 0 : 1, d);
    }
    if (d & 1) {
      setField(n5, draft);
      if (v0 !== (v0 = trim(draft) === '')) n6.disabled = v0;
    }
    if (d & 2) each(r1, Show$all, d);
    if (d & 6) {
      shown = l.$items().filter(t => Show$accepts(show, t));
      choose(r2, shown.length ? 1 : 0, d);
    }
    if (d & 4) choose(r3, l.$items().some(t => t.$done) ? 0 : 1, d);
    if (d & 8) choose(r4, q.$shown().length ? 0 : 1, d);
  })(-1);
};

on('click', onClick);
on('pointerdown', onPointerDown);
on('mousedown', onMouseDown);
on('keydown', onKeyDown);
on('focusin', onFocusIn);
on('focusout', onFocusOut);
on('input', onInput);
on('compositionend', onComposed);
on('transitionrun', onTransition);
['pointerover', 'pointerout', 'pointerdown', 'focusin', 'focusout'].forEach(type => on(type, onHint));
addEventListener('resize', placeLayers);
document.addEventListener('scroll', placeLayers, true);
turn(App, top);
