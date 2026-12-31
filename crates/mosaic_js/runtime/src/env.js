// Facts about the surroundings, as cells that components follow, and the theme.
import { inside } from './outside.js';
import { child, notify, top, turn } from './tree.js';

/** Follows cells of a service, a context or the surroundings: when those in `mask` change, `bit` of `o` is marked. */
export const follow = (o, from, mask, bit) => {
  const f = { _o: o, _from: from, _mask: mask, _bit: bit };
  (from._subs ||= new Set).add(f);
  (o._follows ||= []).push(f);
  return from;
};
/** `provide context = value { … }`: `at` is the owner of the block. Consumers find `{ _v }` under the name of the context. */
export const provide = (at, name, value) => {
  const holder = { _v: value, _subs: undefined };
  at._scope = { __proto__: at._scope, [name]: holder };
  return holder;
};
export const setContext = (holder, value) => {
  if (holder._v !== value) {
    holder._v = value;
    notify(holder, 1);
  }
};
/**
 * `provide s = Impl(…) { … }`, and with `top` what `app` gives, or `render … with`. `makes` has a function for each service, which gets the owner. An implementation is made when it
 * is first needed, in the owner of the block, before its views. Those for a whole program stand among the default ones. It sees the others in `makes`, and for the service that it implements the one outside.
 */
export const serve = (at, makes) => {
  const level = at._scope = { __proto__: at._scope };
  Object.keys(makes).forEach(name => {
    const outer = level[name], make = () => {
      const up = child(at);
      up._scope = { __proto__: level, [name]: outer };
      return up;
    }, up = at !== top
      && !at._made                     //?HOME
      && make();
    let made;
    level[name] = () => made ||= up ? makes[name](up) : keepService(() => makes[name](make()), at)();
  });
};
/** A service in the scope of `o`, or the default one. Those come first in the tree, each after those that it uses. */
export const service = (o, name, make) => {
  let home = top;
  home = o._scope._home || top;       //?HOME
  return usedBy(o, (o._scope[name] || (home._made[name] ||= keepService(make, home)))());   //?RESTART
  return (o._scope[name] || (home._made[name] ||= keepService(make, home)))();
};
/** Whoever uses a service, for a test that closes a window and opens it again. */
export const usedBy = (o, made) => ((made._users ||= new Set).add(o), made);
export const keepService = (make, home = top) => {
  const made = make(home);
  home._in.splice(home._services++, 0, home._in.pop());
  return () => made;
};
/** What `render` gives in a test is around the default services too, so there are others than outside of it. */
export const newHome = o => {
  o._scope = { __proto__: o._scope, _home: o };
  o._made = {};
  o._services = 0;
};

/** Bits of the cells: 1 `window.width`, 2 `window.height`, 4 `dark`, 8 `reduced_motion`, 16 `direction`, 32 `can_hover`. */
export const around = { _on: false, _subs: undefined, _width: 0, _height: 0, _dark: false, _less: false, _mirrored: 0, _hovers: false };
/** Gives the cells, and starts to look after them. */
export const surroundings = () => {
  if (!around._on) {
    around._on = true;
    lookAround();
    const again = () => turn(lookAround);
    addEventListener('resize', again);                                                          //?$_width
    addEventListener('resize', again);                                                          //?$_height
    const hear = query => matchMedia(query).addEventListener('change', again);
    hear('(prefers-color-scheme:dark)');
    hear('(prefers-reduced-motion:reduce)');                                                    //?$_less
    hear('(hover:hover)');                                                                      //?$_hovers
    new MutationObserver(again).observe(document.documentElement, { attributeFilter: ['dir', 'data-dark'] });
  }
  return around;
};
export const lookAround = () => {
  let changed = 0;
  Object.entries({
    _width: [1, innerWidth],                                                                    //?$_width
    _height: [2, innerHeight],                                                                  //?$_height
    _dark: [4, isDark()],
    _less: [8, surroundings._less ?? matchMedia('(prefers-reduced-motion:reduce)').matches],    //?$_less
    // The number of the case of `TextDirection`.
    _mirrored: [16, +(document.dir === 'rtl')],                                                 //?$_mirrored
    _hovers: [32, surroundings._hovers ?? matchMedia('(hover:hover)').matches],                 //?$_hovers
  }).forEach(([name, [bit, value]]) => {
    if (around[name] !== value) around[name] = value, changed |= bit;
  });
  notify(around, changed);
  if (ownTheme._of) setContext(ownTheme, ownTheme._of[+around._dark]);   //?THEME
};
/**
 * Whether somebody can see the window, whether it has the keyboard, and whether it fills the screen: `window.visible`, bit 1, `window.active`, bit 2, and
 * `window.full_screen`, bit 4. With several windows, as in tests, it is so for any of them, for services; `_all` has what each of them knows.
 */
export const sight = { _on: false, _subs: undefined, _visible: true, _active: true, _full: false, _all: [] };
/** What components of the window that `o` is in follow. */
export const sightOf = o => o._scope._sight || lookOut();
/** Gives `sight`, and starts to look after it. When a phone stops the page, the turn of `visibilitychange` ends before that. */
export const lookOut = () => {
  if (!sight._on) {
    sight._on = true;
    let hasKeys = document.hasFocus();
    const look = () => setSight(sight, !document.hidden, hasKeys);
    look();
    document.addEventListener('visibilitychange', () => turn(look));
    // First of all, so that views hear that keys are let go when this is known. On the way down there are also the events of elements.
    ['focus', 'blur'].forEach(type => addEventListener(type, e => {
      if (e.target === globalThis) hasKeys = type === 'focus', turn(look);
    }, true));
    const fill = () => setFull(sight, !!document.fullscreenElement);           //?FULL
    fill(), addEventListener('fullscreenchange', () => turn(fill));            //?FULL
  }
  return sight;
};
export const setSight = (of, isShown, hasKeys) => {
  const isActive = isShown && hasKeys, changed = (of._visible !== isShown) + 2 * (of._active !== isActive);
  of._visible = isShown;
  of._active = isActive;
  notify(of, changed);
};
export const setFull = (of, on) => {
  if (of._full !== on) of._full = on, notify(of, 4);
};
/** In a test, after something about one of its windows has changed. */
export const lookOver = () => setSight(sight, sight._all.some(one => one._visible), sight._all.some(one => one._active));
export const isDark = () => document.documentElement.dataset.dark ? document.documentElement.dataset.dark === '1' : matchMedia('(prefers-color-scheme:dark)').matches;
/** True or false for a dark or light theme, `undefined` for the choice of the device. */
export const setDark = dark => {
  const { dataset } = document.documentElement;
  if (dark === undefined) delete dataset.dark;
  else dataset.dark = dark ? '1' : '0';
};

// Themes. The value of a `Theme` is an object that the program has once for each: `_name` is that of its rule `[data-theme=…]` in the style sheet, and with it are
// values of the theme that code reads, for example `_dark` for `look.dark`.
/** The argument `theme` of a view, for its styles and those of everything inside. `undefined` for none. */
export const setTheme = (el, theme) => { theme ? el.dataset.theme = theme._name : delete el.dataset.theme };
/** The argument `direction` of a view: the number of the case, or `undefined` for that of what is around it. */
export const setDirection = (el, way) => { way === undefined ? el.removeAttribute('dir') : el.dir = way ? 'rtl' : 'ltr' };
/** The theme where no view around has that argument, for code: a context that follows the device. */
export const ownTheme = { _v: undefined, _subs: undefined, _of: undefined };
/** Before a program that reads values of its theme is made. */
export const startThemes = (light, dark) => {
  const { _dark: now } = surroundings();
  ownTheme._of = [light, dark];
  ownTheme._v = ownTheme._of[+now];
};
/** The context with the theme in force for the code of `o`: `follow(o, themeOf(o), 1, bit)._v`. */
export const themeOf = o => o._scope.theme || ownTheme;
/** The argument `theme` of a view, for the code of everything that has `at` around it, an owner made for this. Gives a function that sets another one. */
export const provideTheme = (at, theme) => {
  const outer = follow(at, themeOf(at), 1, 1), holder = provide(at, 'theme', theme || outer._v);
  at._u = () => setContext(holder, theme || outer._v);
  return to => {
    theme = to;
    at._u();
  };
};
/**
 * For a program with themes that lie on each other, after `startThemes`: the theme of the page. Then a theme can have `_on`, a function that tells what it gives in
 * a part with another one. And what gives two themes, because something around it follows the page, is an object with `_l` for the light one and `_d` for the dark
 * one. Its rule in the style sheet does the same, so `data-theme` stays as it is.
 */
export const layThemes = all => { ownTheme._all = all };
/** `provideTheme` for such a program. The context also has `_all`, which what lies on it looks at, and `_said` if it isn't just what is around it. */
export const layTheme = (at, theme) => {
  const outer = follow(at, themeOf(at), 1, 1), holder = provide(at, 'theme');
  (at._u = () => {
    const all = theme ? theme._on ? theme._on(outer._all) : theme : outer._all, now = all._l ? [all._l, all._d][+around._dark] : all;
    if (holder._all === all && holder._v === now && holder._said === !!theme) return;
    holder._all = all, holder._v = now, holder._said = !!theme;
    notify(holder, 1);
  })();
  return to => {
    theme = to;
    at._u();
  };
};
/** Puts the theme that `at` got from `layTheme` on an element. The root of a component can have several, its own one first, and those of calls around it. */
export const showTheme = (at, el) => {
  const holder = at._scope.theme, o = child(at), all = el._themes ||= [];
  all.push(holder);
  follow(o, holder, 1, 1);
  (o._u = () => setTheme(el, all.some(one => one._said) && all[0]._all))();
};

/** What a test has given in place of the choice of the device: `dark`, `reduced_motion`, `can_hover`, `direction` or `theme`. Or `motion`: whether things take time to move. */
export const setAround = (name, value) => {
  const root = document.documentElement;
  if (name === 'motion') inside._moves = value;
  else if (name === 'dark') setDark(value);
  else if (name === 'direction') document.dir = value ? 'rtl' : 'ltr';
  else if (name === 'theme') {
    setTheme(root, value);
    if (value) ownTheme._of = [value, value];                  //?THEME
    if (value) ownTheme._all = value;                          //?LAID
  } else if (name === 'can_hover') surroundings._hovers = value;
  else surroundings._less = value;
  if (around._on) lookAround();
};

/** `value_now`, `value_min` and `value_max`. Nothing was given if there is no room between the last two and the first is 0. */
export const setRange = (el, now, min, max) => ['Now', 'Min', 'Max'].forEach((name, i) => {
  const x = [now, min, max][i];
  el['ariaValue' + name] = now || min !== max ? x * 0 === 0 ? x : 0 : null;
});

/** Entries that have just said whether they are chosen. */
export const chosen = [];
/**
 * Whether an entry of a list is chosen. When one says that it isn't, or two are, people can choose several there.
 * Where only the chosen one says so, as in a list that belongs to a field, choosing another takes its place.
 */
export const setChosen = (el, is) => {
  el.ariaChecked = is;
  // An entry isn't in its list before the view around it is ready, and many can change at once.
  if (chosen.push(el) === 1) queueMicrotask(() => {
    const listOf = el => el.closest('[role=listbox],[role=tree]'), lists = new Set(chosen.splice(0).map(listOf));
    lists.delete(null);
    for (const list of lists) {
      const entries = [...list.querySelectorAll('[role=option][aria-checked],[role=treeitem][aria-checked]')].filter(el => listOf(el) === list);
      list.ariaMultiSelectable = entries[1] || entries[0] && entries[0].ariaChecked !== 'true' ? 'true' : null;
    }
  });
};

/** Says the text of a `live` view that has just appeared: assistive technology only notices changes in places that it knows already. */
export const announce = (el, urgent) => {
  // What is there when a page opens is read with everything else.
  if (!top._root) return;
  const how = urgent ? 'assertive' : 'polite', id = 'say-' + how;
  if (!document.getElementById(id)) document.body.insertAdjacentHTML('beforeend', `<div id=${id} class=away aria-live=${how}></div>`);
  const line = document.getElementById(id).appendChild(document.createElement('p'));
  setTimeout(() => line.textContent = el.textContent, 50);
  setTimeout(() => line.remove(), 5000);
};
/**
 * `window.announce`: says something that isn't on the screen. Each text is an element of its own, so the same one is said again. It is chosen after the round where
 * it stands: assistive technology hears nothing from outside of a modal view, and views come and go in the round that says something about them.
 */
export const sayText = (words, urgent) => {
  setTimeout(() => {
    if (!guests._all.size) return;                               //?GUEST
    const how = urgent ? 'assertive' : 'polite', place = document.activeElement?.closest('[aria-modal]:not([inert])') ?? document.body;
    let voice = [...place.children].find(el => el._says === how);
    if (!voice) {
      voice = document.createElement('div');
      voice._says = voice.ariaLive = how;
      voice.style.cssText = 'position:fixed;width:1px;height:1px;overflow:hidden;clip-path:inset(50%)';
      place.append(voice);
    }
    const line = voice.appendChild(document.createElement('p'));
    // Its place may have gone away meanwhile.
    setTimeout(() => line.isConnected && !line.closest('[inert]') ? line.textContent = words : sayText(words, urgent), 50);
    setTimeout(() => line.remove(), 5000);
  });
  return true;
};
