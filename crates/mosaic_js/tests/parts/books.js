const giveBook = x => withoutNone({ name: x.$name, pages: x.$pages });

const takeBook = v => {
  takeObject(v);
  return { $name: takeText(v.name), $pages: (v => v === undefined || v === null ? undefined : takeInt(v, -2147483648, 2147483647))(v.pages) };
};

const sameBookList = (a, b) => sameList(a, b, sameBook);
const sameStrSet = (a, b) => sameSet(a, b);
const sameFloatMap = (a, b) => sameMap(a, b, isSame, Object.is);
const sameIntAndStr = (a, b) => a === b || a[0] === b[0] && a[1] === b[1];
const sameBook = (a, b) => a === b || a.$name === b.$name && a.$pages === b.$pages;

const max = (a, b) => {
  const t = compare(a, b);
  if (t === 0) return b;
  else return a;
};

const min = (a, b) => {
  const t = compare(b, a);
  if (t === 0) return b;
  else return a;
};

const is_off = command => command.$disabled;

const spoken = command => {
  const t = command.$keys;
  if (t === undefined) return '';
  const t2 = t.$named;
  const key = t2 === 0 ? t.$text === '+' ? 'Plus' : t.$text.toUpperCase() : t2 === 4 ? 'Escape' : t2 === 6 ? 'Delete' : t2 === 7 ? 'ArrowUp' : t2 === 8 ? 'ArrowDown' : t2 === 9 ? 'ArrowLeft' : t2 === 10 ? 'ArrowRight' : t2 === 13 ? 'PageUp' : t2 === 14 ? 'PageDown' : t2 === 15 ? 'Insert' : t2 === 16 ? 'ContextMenu' : name_of(t.$named, false);
  const held = [[t.$command, 'Mod'], [t.$alt, 'Alt'], [t.$shift, 'Shift']];
  return map(filter(held, lambda), lambda2).concat([key]).join('+');
};

const has = (commands, k) => any(share(commands), c => fits(c, k));

const any = (self, test) => {
  for (const x of share(self)) {
    if (test(x)) return true;
  }
  return false;
};

const fits = (self, k) => {
  const t = self.$keys;
  const t2 = t !== undefined ? fits2(t, k) : undefined;
  return (t2 ?? false) || any2(share(self.$more_keys), s => fits2(s, k));
};

const fits2 = (self, k) => {
  const held = k.$modifiers;
  const others = self.$command ? held.$control && held.$meta : held.$control || held.$meta;
  if (k.$command !== self.$command || k.$named !== self.$named || others) return false;
  if (self.$named === 0 && k.$base !== self.$text) return k.$text === self.$text;
  return held.$shift === self.$shift && held.$alt === self.$alt;
};

const any2 = (self, test) => {
  for (const x of share(self)) {
    if (test(x)) return true;
  }
  return false;
};

const hears = (commands, k) => {
  for (const command of share(commands)) {
    if (!fits(command, k)) continue;
    const is_held = k.$repeated && (is(k, 1) || is(k, 3));
    if (!command.$disabled && !is_held) command.$run();
    return true;
  }
  return false;
};

const is = (self, key) => self.$named === key && !self.$command && !self.$modifiers.$control && !self.$modifiers.$alt && !self.$modifiers.$meta;
const clicked = command => {
  if (!command.$disabled) command.$run();
};
const name_of = (key, is_apple) => {
  if (key === 1) {
    if (is_apple) return '↩';
    else return 'Enter';
  } else if (key === 2) {
    if (is_apple) return '⇥';
    else return 'Tab';
  } else if (key === 3) return 'Space';
  else if (key === 4) {
    if (is_apple) return '⎋';
    else return 'Esc';
  } else if (key === 5) {
    if (is_apple) return '⌫';
    else return 'Backspace';
  } else if (key === 6) {
    if (is_apple) return '⌦';
    else return 'Del';
  } else if (key === 7) return '↑';
  else if (key === 8) return '↓';
  else if (key === 9) return '←';
  else if (key === 10) return '→';
  else if (key === 11) {
    if (is_apple) return '↖';
    else return 'Home';
  } else if (key === 12) {
    if (is_apple) return '↘';
    else return 'End';
  } else if (key === 13) {
    if (is_apple) return '⇞';
    else return 'Page Up';
  } else if (key === 14) {
    if (is_apple) return '⇟';
    else return 'Page Down';
  } else if (key === 15) return 'Ins';
  else if (key === 16) return 'Menu';
  else if (key === 17) return 'F1';
  else if (key === 18) return 'F2';
  else if (key === 19) return 'F3';
  else if (key === 20) return 'F4';
  else if (key === 21) return 'F5';
  else if (key === 22) return 'F6';
  else if (key === 23) return 'F7';
  else if (key === 24) return 'F8';
  else if (key === 25) return 'F9';
  else if (key === 26) return 'F10';
  else if (key === 27) return 'F11';
  else if (key === 28) return 'F12';
  else return '';
};

const map = (self, change) => {
  let out = [];
  for (const x of share(self)) {
    const v = change(x);
    out = ownList(out, 1);
    out.push(v);
  }
  return out;
};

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

const lambda = h => h[0];
const lambda2 = h => h[1];
const compare = (self, other) => compare2(self / 1, other / 1);

const compare2 = (self, other) => {
  if (self < other) return 0;
  if (self > other) return 2;
  if (self === other) return 1;
  if (is_nan(self)) {
    if (is_nan(other)) return 1;
    else return 2;
  } else return 0;
};

const is_nan = self => self !== self;

const indices = self => {
  let t = [];
  for (let t2 = 0, end = self.length; t2 < end; t2++) {
    t = ownList(t, 1);
    t.push(t2);
  }
  return t;
};

const condition = self => self >= 0 && self <= 1;

const Review = (up, title, stars, rate) => {
  const o = child(up);
  const n = o._n = T4(), n2 = n.firstChild.firstChild, n3 = n.lastChild;
  let v;
  const r = spot(o, undefined, n3, (b, i) => {
    const view2 = view(b => {
      const f = T3(), n = f.firstChild, n2 = f.lastChild;
      b._n = n;
      b._e = n2;
      const r = spot(0, n2, undefined, [b => {
        b._n = T();
      }, b => {
        b._n = T2();
      }]);
      (b._u = d => {
        if (d & 10) choose(r, i <= stars ? 0 : 1, d);
      })(-1);
    });
    const c = Button(b, view2, undefined, undefined, undefined, 36, 16, 16, '', undefined, false, () => {
      emit(o, rate, i);
    });
    const n = c._n;
    let v;
    (b._u = (d, v2) => {
      if (i !== v2) {
        i = v2;
        d |= 8;
      }
      if (d & 10) refresh(view2, d);
      if (d & 8) {
        if (v !== (v = 'star' + i)) n.id = v;
      }
    })(-1, i);
    b._n = c._n;
  }, 2);
  o._p = (title2, stars2) => {
    changed(o, (title !== (title = title2) ? 1 : 0) | (stars !== (stars = stars2) ? 2 : 0));
  };
  (o._u = d => {
    if (d & 1) {
      if (v !== (v = title)) n2.data = v;
    }
    if (d & 2) each(r, Array.from({ length: Math.max(5 - 1 + 1, 0) }, (t, i) => 1 + i), d);
  })(-1);
  return o;
};

const BookList = (up, books, is_new, size, share, wait, copies, note, tags, prices, place, count, choose, click, play_all, tell) => {
  const o = child(up);
  const count2 = memo(o, 2049, () => {
    const t = count;
    return t ?? add(books.length, 1);
  });
  let clicks = 0;
  const view2 = view(b => {
    b._n = T6();
  });
  const view3 = view(b => {
    b._n = T7();
  });
  const view4 = view(b => {
    b._n = T8();
  });
  const n = o._n = T9(), n2 = n.firstChild.firstChild, n3 = n.firstChild.nextSibling.firstChild, n4 = n.lastChild.previousSibling, n5 = n.lastChild, n6 = n5.firstChild;
  let v;
  let v2;
  const r = spot(o, n4, undefined, (b, i) => {
    const view2 = view(b => {
      const n = b._n = T5(), n2 = n.firstChild;
      let v;
      (b._u = d => {
        if (d & 4097) {
          const t = item(books, i).$name;
          const t2 = item(books, i).$pages;
          if (v !== (v = t + ' ' + (t2 ?? 0))) n2.data = v;
        }
      })(-1);
    });
    const c = Button(b, view2, undefined, undefined, undefined, 36, 16, 16, '', undefined, false, () => {
      clicks = add(clicks, 1);
      mark(o, 1024);
      emit(o, choose, item(books, i), i);
    });
    (b._u = (d, v) => {
      if (i !== v) {
        i = v;
        d |= 4096;
      }
      if (d & 4097) refresh(view2, d);
    })(-1, i);
    b._n = c._n;
  }, 1);
  let c;
  let n7;
  let c2;
  let n8;
  let c3;
  let n9;
  let v3;
  o._p = (books2, is_new2, size2, share2, wait2, copies2, note2, tags2, prices2, place2, count2) => {
    changed(o, (!sameBookList(books, books = books2) ? 1 : 0) | (is_new !== (is_new = is_new2) ? 2 : 0) | (size !== (size = size2) ? 4 : 0) | (!Object.is(share, share = share2) ? 8 : 0) | (!Object.is(wait, wait = wait2) ? 16 : 0) | (copies !== (copies = copies2) ? 32 : 0) | (note !== (note = note2) ? 64 : 0) | (!sameStrSet(tags, tags = tags2) ? 128 : 0) | (!sameFloatMap(prices, prices = prices2) ? 256 : 0) | (!sameIntAndStr(place, place = place2) ? 512 : 0) | (count !== (count = count2) ? 2048 : 0));
  };
  (o._u = d => {
    if (d & 2111) {
      const t = is_new;
      const t2 = size;
      if (v !== (v = `new ${t} size ${t2 === 0 ? 'small' : 'large'} share ${share} wait ${wait}ms copies ${copies} count ${count2()}`)) n2.data = v;
    }
    if (d & 960) {
      const t = note;
      if (v2 !== (v2 = 'note ' + (t ?? 'none') + ' tags ' + tags.size + ' prices ' + prices.size + ' place ' + place[0] + place[1])) n3.data = v2;
    }
    if (d & 1) each(r, indices(books), d);
    if (d < 0) {
      c = Button(o, view2, undefined, undefined, undefined, 36, 16, 16, '', undefined, false, click);
      put(n, c, n5);
      n7 = c._n;
      n7.setAttribute('id', 'own');
      c2 = Button(o, view3, undefined, undefined, undefined, 36, 16, 16, '', undefined, false, play_all);
      put(n, c2, n5);
      n8 = c2._n;
      n8.setAttribute('id', 'play');
      c3 = Button(o, view4, undefined, undefined, undefined, 36, 16, 16, '', undefined, false, () => {
        emit(o, tell, note);
      });
      put(n, c3, n5);
      n9 = c3._n;
      n9.setAttribute('id', 'tell');
    }
    if (d & 1024) {
      if (v3 !== (v3 = 'clicks ' + clicks)) n6.data = v3;
    }
  })(-1);
  return o;
};

const Note = up => {
  const o = child(up);
  let text = 'Dear Ana';
  let selection = { $start: 0, $end: 0, $caret_first: false };
  let said = '-';
  const lambda = () => {
    said = 'saved ' + text;
    mark(o, 4);
  };
  const save = memo(o, 1, () => ({
    $title: 'Save',
    $group: '',
    $icon: undefined,
    $keys: { $text: 's', $command: true, $shift: false, $alt: false, $named: 0 },
    $more_keys: [],
    $words: '',
    $disabled: false,
    $run: () => lambda(),
  }));
  const view2 = view(b => {
    b._n = T10();
  });
  const n = o._n = T11(), n2 = n.firstChild.firstChild, n3 = n.firstChild.nextSibling, n4 = n3.firstChild;
  let t;
  n2._change = t => {
    text = t;
    mark(o, 1);
  };
  n2._select = t => {
    selection = t;
    mark(o, 2);
  };
  const c = Button(o, view2, undefined, undefined, undefined, 36, 16, 16, '', undefined, false, () => {
    said = 'clicked';
    mark(o, 4);
  });
  put(n, c, n3);
  const n5 = c._n;
  n5.setAttribute('id', 'button');
  let v;
  n._paste = items => {
    said = 'pasted ' + items.length;
    mark(o, 4);
  };
  hearKeys(n, t2 => hears(share(t), t2));
  askKeys(n, t2 => has(t, t2));
  (o._u = d => {
    if (d & 1) {
      t = [save()];
      setField(n2, text);
    }
    if (d & 2) setSelection(n2, selection.$start, selection.$end, selection.$caret_first);
    if (d & 6) {
      if (v !== (v = said + ', ' + selection.$start + ' to ' + selection.$end)) n4.data = v;
    }
  })(-1);
  return o;
};

const Pick = (up, at) => {
  const o = child(up);
  const n = o._n = T12(), n2 = n.firstChild;
  const names = ['one', 'two', 'three'];
  let v;
  o._p = at2 => {
    changed(o, at !== (at = at2) ? 1 : 0);
  };
  (o._u = d => {
    if (d & 1) {
      if (v !== (v = item(names, at))) n2.data = v;
    }
  })(-1);
  return o;
};

const Inside = up => {
  const o = child(up);
  const c = Pick(o, 1);
  o._n = c._n;
  return o;
};

const Button = (up, children, command, icon, icon_end, height, icon_size, room, href, active, busy, click) => {
  const o = child(up);
  const is_line = () => height <= {
    $family: 'system',
    $size: 14,
    $line: 20,
    $weight: 500,
    $tracking: 0,
    $italic: false,
    $tabular: false,
    $ligatures: true,
  }.$line;
  const mark_size = () => min(icon_size, is_line() ? max(height - 2, 0) : 64);
  const side = () => min(room, 64);
  const n = o._n = T16();
  let t;
  const t2 = command;
  if (t2 !== undefined) {
    const t3 = t2;
    t = {
      $title: t3.$title,
      $group: t3.$group,
      $icon: t3.$icon,
      $keys: t3.$keys,
      $more_keys: share(t3.$more_keys),
      $words: t3.$words,
      $disabled: t3.$disabled,
      $run: () => {
        if (!busy) t2.$run();
      },
    };
  } else t = undefined;
  const t3 = t;
  n.classList.toggle('button-true-13', !busy);
  n.classList.toggle('button-true-14', active === true);
  n.classList.toggle('button-true-15', active === true && !busy);
  n.classList.toggle('button-true-16', busy);
  n.classList.toggle('button-tag3-4', is_line() ? { _tag: 3, _0: height }?._tag === 3 : false);
  const t4 = icon;
  n.style.paddingInlineStart = t4 === undefined ? lengthText(side()) : lengthText(side() - 4);
  const t5 = icon_end;
  n.style.paddingInlineEnd = t5 === undefined ? lengthText(side()) : lengthText(side() - 4);
  n.style.setProperty('--its-height', is_line() ? lengthText({ _tag: 3, _0: height }._0) : '0px');
  n.style.minHeight = lengthText(height);
  n.style.paddingBlock = is_line() ? '0' : '2px';
  [
    null,
    'button',
    'link',
    'heading',
    null,
    'img',
    'textbox',
    'searchbox',
    'checkbox',
    'switch',
    'radio',
    'radiogroup',
    'slider',
    'spinbutton',
    'progressbar',
    'combobox',
    'listbox',
    'option',
    'list',
    'listitem',
    'tree',
    'treeitem',
    'table',
    'row',
    'cell',
    'columnheader',
    'tablist',
    'tab',
    'tabpanel',
    'menu',
    'menubar',
    'menuitem',
    'dialog',
    'alertdialog',
    'alert',
    'status',
    'tooltip',
    'group',
    'toolbar',
    'form',
    'separator',
    'main',
    'navigation',
    'banner',
    'contentinfo',
    'complementary',
    'article',
    'region',
    'search',
  ][href === '' ? 1 : 2] ?? null ? n.setAttribute('role', [
    null,
    'button',
    'link',
    'heading',
    null,
    'img',
    'textbox',
    'searchbox',
    'checkbox',
    'switch',
    'radio',
    'radiogroup',
    'slider',
    'spinbutton',
    'progressbar',
    'combobox',
    'listbox',
    'option',
    'list',
    'listitem',
    'tree',
    'treeitem',
    'table',
    'row',
    'cell',
    'columnheader',
    'tablist',
    'tab',
    'tabpanel',
    'menu',
    'menubar',
    'menuitem',
    'dialog',
    'alertdialog',
    'alert',
    'status',
    'tooltip',
    'group',
    'toolbar',
    'form',
    'separator',
    'main',
    'navigation',
    'banner',
    'contentinfo',
    'complementary',
    'article',
    'region',
    'search',
  ][href === '' ? 1 : 2] ?? null) : n.removeAttribute('role');
  (busy ? 'Loading' : '') || null ? n.setAttribute('aria-description', (busy ? 'Loading' : '') || null) : n.removeAttribute('aria-description');
  const t6 = active;
  setChosen(n, [null, 'false', 'true', 'mixed'][(t6 !== undefined ? t6 ? 2 : 1 : 0) ?? 0]);
  const t7 = t3;
  n.ariaDisabled = (t7 !== undefined ? is_off(t7) : false) ? 'true' : null;
  const t8 = t3;
  setKeys(n, t8 !== undefined ? spoken(t8) : undefined);
  const t9 = t3;
  setCommandOff(n, t9 !== undefined ? is_off(t9) : undefined);
  setLink(n, (busy ? '' : href) ?? '');
  const r = spot(o, undefined, n, [b => {
    const n = b._n = T14(), n2 = n.firstChild, n3 = n2.firstChild, n4 = n2.lastChild;
    const r = spot(b, n3, undefined, undefined);
    let r2;
    let w;
    let v;
    let c;
    let n5;
    (b._u = d => {
      if (d < 0) {
        show(r, children, d);
        r2 = spot(0, n4, undefined, [(b, mark) => {
          const n = b._n = T13(), n2 = n.firstChild;
          let v = false;
          n.style.setProperty('--its-height', lengthText({ _tag: 3, _0: mark_size() }._0));
          let v2;
          let v3;
          let v4;
          (b._u = (d, v5) => {
            if (mark !== v5) {
              mark = v5;
              d |= 2;
            }
            if (d & 2) {
              if (v !== (v = !(mark.$stroke > 0))) n.classList.toggle('button-icon-filled-1', v);
              if (v2 !== (v2 = 'nonzero evenodd'.split(' ')[mark.$fill_rule])) n.style.setProperty('--its-fill-rule', v2);
              const v5 = mark;
              if (v3 !== (v3 = v5.$stroke > 0 ? v5.$stroke : 0)) n.style.setProperty('--its-stroke-width', v3);
              if (v4 !== (v4 = mark)) setIcon(n, n2, v4);
            }
          })(-1, mark);
        }]);
      }
      if (d < 0) {
        const t = icon_end;
        if (t !== undefined) {
          w = 0;
          v = t;
        } else w = 1;
        choose(r2, w, d, v);
        c = Spinner(b, 'Loading');
        put(n, c);
        n5 = c._n;
        n5.classList.add('spinner-2');
        n5.style.setProperty('--its-height', lengthText({ _tag: 3, _0: mark_size() }._0));
        n5.setAttribute('aria-hidden', 'true');
      }
    })(-1);
  }, b => {
    const f = T15(), n = f.firstChild, n2 = n.nextSibling, n3 = n2.nextSibling, n4 = f.lastChild;
    b._n = n;
    b._e = n4;
    const r = spot(b, n2, undefined, [b => {
      const c = Spinner(b, 'Loading');
      const n = c._n;
      n.classList.add('spinner-2');
      n.style.setProperty('--its-height', lengthText({ _tag: 3, _0: mark_size() }._0));
      n.setAttribute('aria-hidden', 'true');
      b._n = c._n;
    }, b => {
      const f = T3(), n = f.firstChild, n2 = f.lastChild;
      b._n = n;
      b._e = n2;
      const r = spot(0, n2, undefined, [(b, mark) => {
        const n = b._n = T13(), n2 = n.firstChild;
        let v = false;
        n.style.setProperty('--its-height', lengthText({ _tag: 3, _0: mark_size() }._0));
        let v2;
        let v3;
        let v4;
        (b._u = (d, v5) => {
          if (mark !== v5) {
            mark = v5;
            d |= 2;
          }
          if (d & 2) {
            if (v !== (v = !(mark.$stroke > 0))) n.classList.toggle('button-icon-filled-1', v);
            if (v2 !== (v2 = 'nonzero evenodd'.split(' ')[mark.$fill_rule])) n.style.setProperty('--its-fill-rule', v2);
            const v5 = mark;
            if (v3 !== (v3 = v5.$stroke > 0 ? v5.$stroke : 0)) n.style.setProperty('--its-stroke-width', v3);
            if (v4 !== (v4 = mark)) setIcon(n, n2, v4);
          }
        })(-1, mark);
      }]);
      let w;
      let v;
      (b._u = d => {
        if (d < 0) {
          const t = icon;
          if (t !== undefined) {
            w = 0;
            v = t;
          } else w = 1;
          choose(r, w, d, v);
        }
      })(-1);
    }]);
    let r2;
    let r3;
    let w;
    let v;
    (b._u = d => {
      if (d < 0) {
        choose(r, busy ? 0 : 1, d);
        r2 = spot(b, n3, undefined, undefined);
      }
      if (d < 0) {
        show(r2, children, d);
        r3 = spot(0, n4, undefined, [(b, mark) => {
          const n = b._n = T13(), n2 = n.firstChild;
          let v = false;
          n.style.setProperty('--its-height', lengthText({ _tag: 3, _0: mark_size() }._0));
          let v2;
          let v3;
          let v4;
          (b._u = (d, v5) => {
            if (mark !== v5) {
              mark = v5;
              d |= 2;
            }
            if (d & 2) {
              if (v !== (v = !(mark.$stroke > 0))) n.classList.toggle('button-icon-filled-1', v);
              if (v2 !== (v2 = 'nonzero evenodd'.split(' ')[mark.$fill_rule])) n.style.setProperty('--its-fill-rule', v2);
              const v5 = mark;
              if (v3 !== (v3 = v5.$stroke > 0 ? v5.$stroke : 0)) n.style.setProperty('--its-stroke-width', v3);
              if (v4 !== (v4 = mark)) setIcon(n, n2, v4);
            }
          })(-1, mark);
        }]);
      }
      if (d < 0) {
        const t = icon_end;
        if (t !== undefined) {
          w = 0;
          v = t;
        } else w = 1;
        choose(r3, w, d, v);
      }
    })(-1);
  }]);
  n._click = () => {
    const t = t3;
    if (t !== undefined) clicked(t);
    if (!busy) emit(o, click);
  };
  hearKeys(n, t => {
    const t2 = t3;
    if (t2 !== undefined) return hears([t2], t);
    else return false;
  });
  askKeys(n, t => {
    const t2 = t3;
    if (t2 !== undefined) return has([t2], t);
    else return false;
  });
  n._motion = motion;
  (o._u = d => {
    if (d < 0) {
      let t = busy;
      if (t) {
        const t2 = icon;
        t = t2 === undefined;
      }
      choose(r, t ? 0 : 1, d);
    }
  })(-1);
  return o;
};

const Spinner = (up, label) => {
  const o = child(up);
  const n = o._n = T17();
  n.ariaLabel = label || null;
  return o;
};

const T = template('<span class="m tx">★</span>');
const T2 = template('<span class="m tx">☆</span>');
const T3 = template('<\!----><\!---->', true);
const T4 = template('<div class="m C review" id=all><p class="m tx review-text e"> </p><p class="m tx review-text-2">A quiet town, a clever heroine and a good many wrong matches.</p><div class="m R stars" id=stars></div></div>');
const T5 = template('<span class="m tx"> </span>');
const T6 = template('<span class="m tx">own</span>');
const T7 = template('<span class="m tx">play</span>');
const T8 = template('<span class="m tx">tell</span>');
const T9 = template('<div class="m C book-list" id=list><p class="m tx" id=said> </p><p class="m tx" id=more> </p><\!----><p class="m tx" id=clicks> </p></div>');
const T10 = template('<span class="m tx">button</span>');
const T11 = template('<div class="m C book-list" id=note><div class="m cut area"><input id=text aria-label=Note></div><p class="m tx" id=said> </p><div class="m cut scroll w note-scroll"><div class=Sx><div class="m R X"><div class="m B box w note-box"></div></div></div></div></div>');
const T12 = template('<p class="m tx e" id=picked> </p>');
const T13 = template('<svg class="m w pic icon button-icon" aria-hidden=true><path></path></svg>');
const T14 = template('<span class="m B box button-box"><span class="m R button-row"><\!----><\!----></span></span>');
const T15 = template('<\!----><\!----><\!----><\!---->', true);
const motion = { _ease: 'cubic-bezier(.16,1,.3,1)', _ms: 120, _wait: 0, _spring: void 0 };
const T16 = template('<a class="m R hy button" tabindex=0></a>');
const T17 = template('<svg class="m w pic icon spinner" role=img viewBox="0 0 24 24"><path d="M21 12a9 9 0 1 1-6.219-8.56"></path></svg>');
startParts({
  _about: 'books 1.0.0',
  _language: 'en',
  _begin: () => {
    on('click', onClick);
    on('keydown', onKeyDown);
    on('keydown', onCommandKey);
    on('mousedown', onCommandPress);
    on('input', onInput);
    on('compositionend', onComposed);
    on('selectionchange', onSelect);
    on('keydown', onScrollKey);
    on('mousedown', onPressed);
    on('paste', onPaste);
  },
  _page: [['keydown', stopSideways]],
  _css: `@layer {
  * { unicode-bidi: plaintext; }
  m-body { all: initial; -webkit-text-size-adjust: 100%; text-size-adjust: 100%; height: 100%; font: 16px/24px system-ui,sans-serif; text-align: left; white-space: pre-wrap; overflow-wrap: break-word; color: #000; -webkit-tap-highlight-color: transparent; }
  :focus-visible { outline: 2px solid var(--ring,currentColor); outline-offset: 2px; }
  a { color: inherit; text-decoration: inherit; }
  button, input, textarea { appearance: none; background: none; color: inherit; font: inherit; letter-spacing: inherit; text-align: inherit; }
  button { cursor: inherit; user-select: none; }
  input, textarea { resize: none; caret-color: var(--caret,auto); }
  textarea { overflow-wrap: break-word; }
  ::placeholder { color: var(--hint,inherit); opacity: 1; }
  ::selection { background: var(--picked,Highlight); }
  input::-webkit-search-cancel-button, input::-webkit-inner-spin-button { appearance: none; }
  img, canvas, svg { display: block; outline: none; }
  .icon { fill: none; stroke: currentColor; stroke-width: 2; stroke-linecap: round; stroke-linejoin: round; }
  .e:empty::before { content: "\\200b"; }
  :host { display: block; }
  :host([hidden]) { display: none; }
  /* Every view. */
  .m { box-sizing: border-box; margin: 0; padding: 0; border: 0 solid; flex: none; }
  /* Containers: rows, columns, and boxes and grids, whose children have cells. */
  .R { display: flex; align-items: center; }
  .C { display: flex; flex-direction: column; align-items: stretch; }
  .B { display: grid; align-items: normal; justify-items: stretch; }
  .box { grid-template: minmax(0,1fr)/100%; }
  .box>.m { grid-area: 1/1!important; }
  .cut { display: grid; grid-template-columns: minmax(0,1fr); grid-auto-rows: max-content; }
  .cut>input, .cut>textarea { display: block; box-sizing: content-box; width: 160px; min-width: 100%; max-width: 100%; min-height: 100%; max-height: 100%; margin: 0; padding: inherit; border: 0; }
  .cut>textarea { field-sizing: content; }
  .area { grid-auto-rows: minmax(0,1fr); }
  .Sx { overflow: auto hidden; }
  .Sx>.X { width: max-content; min-width: 100%; height: 100%; }
  .X { align-items: stretch; }
  .scroll { display: flex; }
  .scroll.cut { display: grid; grid-template-rows: 100%; }
  .scroll>* { flex: 1 1 auto; }
  /* Widths. */
  .R>.m { flex: 0 1 auto; }
  .R>.w { flex-shrink: 0; }
  /* Heights. A picture's follows from its width, in Safari only with \`auto\`. That would be stretched in a row with \`str\`. */
  .hy { height: fit-content; }
  /* A word that is longer than its place breaks. */
  .R>.tx, .C>.tx:not(.w), .B>.tx { max-width: 100%; }
  /* Content of scrolls is never narrower than it wants to be along the axis. */
  .X>.m { flex-shrink: 0; }
  /* Pictures. */
  .pic { min-width: 0; max-width: 100%; }
  .pic.w { max-width: none; }
  .icon { contain: size; contain-intrinsic-size: var(--icon); }
  .Sx { --kt: auto; --kb: auto; --ks: 0px; --ke: 0px; }
}
.root { --color-focus: #2d74e8; --color-on-accent-soft: #1d4587; --color-text: #151a20; --color-text-muted: #595f69; --derived-122: #fff; --derived-123: #d0d1d2; --derived-128: #b4b5b7; --derived-129: #f3f3f4; --derived-130: #e7e8e8; --derived-131: #83aced; --derived-132: #e5efff; --derived-133: #538be5; --derived-134: #dae4f4; --derived-135: #d0d9e8; --shadow-md: 0 1px 2px #050b180d,0 4px 12px -2px #050b1814; --shadow-sm: 0 1px 2px #050b180f; color-scheme: light dark; interpolate-size: allow-keywords; }
[data-dark="1"] { --color-focus: #6ca4ff; --color-on-accent-soft: #b7d3ff; --color-text: #eceff3; --color-text-muted: #a4aab3; --derived-122: #171b20; --derived-123: #42454a; --derived-128: #5b5f64; --derived-129: #282c31; --derived-130: #33363b; --derived-131: #224b8e; --derived-132: #1b2a43; --derived-133: #255bb3; --derived-134: #2b3951; --derived-135: #36435a; --shadow-md: 0 1px 2px #050b1826,0 4px 12px -2px #050b183d; --shadow-sm: 0 1px 2px #050b182e; color-scheme: dark; }
[data-dark="0"] { color-scheme: light; }
m-body { color: var(--color-text); font: 16px/24px system-ui,sans-serif; letter-spacing: 0; --ring: var(--color-focus); }
@media(prefers-reduced-motion:reduce) {
  * { transition-property: opacity!important; }
}
.review { background: var(--derived-122); border-radius: 12px; box-shadow: var(--shadow-md); gap: 8px; padding: 16px; }
.review-text { font: 650 28px/34px system-ui,sans-serif; letter-spacing: -.5px; }
.review-text-2 { color: var(--color-text-muted); }
.stars { gap: 4px; position: relative; }
.button { -webkit-user-select: none; background: var(--derived-122); border: 1px solid var(--derived-123); border-radius: 8px; box-shadow: var(--shadow-sm); color: var(--color-text); cursor: pointer; font: 500 14px/20px system-ui,sans-serif; gap: 8px; justify-content: safe center; letter-spacing: 0; text-align: center; transition: .12s cubic-bezier(.16,1,.3,1); transition-property: height,min-height,padding,gap,background,border-width,border-color,border-radius,box-shadow,opacity,color; user-select: none; }
.button-tag3-4 { height: var(--its-height); }
@media(hover:hover) {
  .button-true-13:where(:hover:not([aria-disabled=true])) { background: var(--derived-129); border-color: var(--derived-128); }
}
.button-true-13:where(:active:not([aria-disabled=true])) { background: var(--derived-130); box-shadow: none; }
.button-true-14 { background: var(--derived-132); border-color: var(--derived-131); box-shadow: none; color: var(--color-on-accent-soft); }
@media(hover:hover) {
  .button-true-15:hover:not([aria-disabled=true]) { background: var(--derived-134); border-color: var(--derived-133); }
}
.button-true-15:active:not([aria-disabled=true]) { background: var(--derived-135); }
.button-true-16 { cursor: default; }
.button[aria-disabled=true] { box-shadow: none; cursor: not-allowed; opacity: .5; }
.book-list { position: relative; }
.note-scroll { width: 100px; }
.note-box { height: 10px; width: 500px; }
.button-box { place-items: center; }
.button-row { gap: 8px; opacity: 0; }
.button-icon { height: var(--its-height); stroke-width: var(--its-stroke-width); width: var(--its-height); --icon: 1lh; }
.button-icon-filled-1 { fill: currentColor; fill-rule: var(--its-fill-rule); stroke: none; stroke-width: 2; }
.spinner { height: 18px; position: relative; width: 18px; --icon: 1lh; }
@media(prefers-reduced-motion:no-preference) {
  .spinner { animation: .9s linear infinite move; }
}
.spinner-2 { height: var(--its-height); width: var(--its-height); }
@keyframes move{0%{transform:rotate(-360deg)}}
`,
});
define(
  'books-review',
  (up, values, send) => Review(up, ...values, stars => send('rate', stars)),
  () => [null, 0],
  [
    {
      _name: 'title',
      _attribute: 'title',
      _kind: 0,
      _take: takeText,
      _type: 'a `string`',
      _needed: true,
    },
    { _name: 'stars', _attribute: 'stars', _kind: 2, _take: v => takeInt(v, -2147483648, 2147483647), _type: 'an `int`' },
  ],
  ['rate'],
);
define(
  'book-list',
  (up, values, send) => BookList(up, ...values, (book, at) => send('choose', { book: giveBook(book), at }), () => send('click'), () => send('play-all'), note => send('tell', note)),
  () => [[], false, 0, 0.5, 1000, 1n, undefined, new Set(), new Map(), [0, ''], undefined],
  [
    { _name: 'books', _take: v => takeList(v, takeBook), _give: x => x.map(x => giveBook(x)), _type: 'a `List<Book>`' },
    { _name: 'isNew', _attribute: 'is-new', _kind: 1, _take: takeBool, _type: 'a `bool`' },
    {
      _name: 'size',
      _attribute: 'size',
      _kind: 0,
      _take: v => takeCase(v, ['small', 'large']),
      _give: x => ['small', 'large'][x],
      _type: 'a `Size`',
    },
    { _name: 'share', _attribute: 'share', _kind: 2, _take: v => takeIf(takeNumber(v), condition), _type: 'a `Share`' },
    { _name: 'wait', _attribute: 'wait', _kind: 2, _take: takeNumber, _type: 'a `Duration`' },
    { _name: 'copies', _attribute: 'copies', _kind: 3, _take: v => takeBig(v, -9223372036854775808n, 9223372036854775807n), _type: 'an `int64`' },
    { _name: 'note', _attribute: 'note', _kind: 0, _take: v => v === undefined || v === null ? undefined : takeText(v), _type: 'a `string?`' },
    { _name: 'tags', _take: v => new Set(takeSet(v, takeText)), _give: x => new Set(x), _type: 'a `Set<string>`' },
    { _name: 'prices', _take: v => new Map(takeMap(v, takeText, takeNumber)), _give: x => new Map(x), _type: 'a `Map<string, float>`' },
    { _name: 'place', _take: v => (takeTuple(v, 2), [takeInt(v[0], -2147483648, 2147483647), takeText(v[1])]), _give: x => [x[0], x[1]], _type: 'a `(int, string)`' },
    { _name: 'count', _attribute: 'count', _kind: 2, _take: v => takeInt(v, -2147483648, 2147483647), _type: 'an `int`' },
  ],
  ['choose', 'click', 'play-all', 'tell'],
);
define('books-note', (up, values, send) => Note(up), () => [], [], []);
define('books-pick', (up, values, send) => Pick(up, ...values), () => [0], [{ _name: 'at', _attribute: 'at', _kind: 2, _take: v => takeInt(v, -2147483648, 2147483647), _type: 'an `int`' }], []);
define('books-inside', (up, values, send) => Inside(up), () => [], [], []);
