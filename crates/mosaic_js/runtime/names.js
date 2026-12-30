// What the generator, `build.mjs` and the tests need to know about the runtime's sources.

/** Every module. The names that they export are different from each other, so that all can be put into one scope. */
export const modules = [
  'stop', 'number', 'text', 'value', 'bytes', 'color', 'json', 'moment', 'tree', 'block', 'task', 'work', 'apart', 'card', 'watch', 'env', 'event', 'state', 'focus', 'layer', 'command', 'field', 'scroll', 'motion', 'carry', 'style', 'router', 'canvas', 'shader', 'effect', 'ruler', 'arrange', 'service', 'answers', 'files', 'socket', 'gamepad', 'location', 'launch', 'pixels', 'outside', 'test', 'hands', 'extern', 'part', 'locale', 'again',
];

/**
 * Property names that begin with these may be shortened, in the runtime and in generated code, the same way in both: `_` for the runtime's own, `$` for fields of
 * Mosaic structs, and for what generated code adds. All others belong to the browser. Some of the runtime's own are put on elements, lists, sets and maps, so a
 * short name must not be one of up to two letters and digits that these have. `tests/tree.page.js` asks the browser.
 */
export const shortened = /^[_$]/;
export const reserved = 'x y z r d x1 x2 y1 y2 cx cy dx dy rx ry fx fy fr k1 k2 k3 k4 id as at ch'.split(' ');

/** Parts of the program that a line ending in `//?NAME` belongs to. The line is left out when none of these is used. */
export const parts = {
  SCOPE: 'contexts, services, or cells about the surroundings (`provide`, `service`, `follow`)',
  THEME: 'code that reads values of the theme in force (`startThemes`)',
  WAYS: 'views with a `direction` of their own',
  DIRECTION: 'texts in several languages, one of which is written from right to left',
  TASKS: 'async functions (`start`), or ASYNC',
  UNTIL: '`until` (`untilHolds`)',
  WATCH: '`watch`, or `followHistory`',
  ASYNC: '`async computed`',
  SETTLE: 'WATCH or ASYNC',
  TIME: '`clock.now()`',
  LOOP: 'WATCH, ASYNC, TASKS or GONE',
  GONE: '`disappear` (`gone`)',
  UNDO: 'layers, views with `shared`, or anything else that calls `undo`',
  ENDS: 'TASKS or GONE',
  PARK: 'a `mount` with `defer`',
  MOUNT: '`mount` or `appear`',
  FIRST: 'layers, `self.width`, `self.height`, `resize`, lazy lists, `layout`',
  SIZE: '`self.width` or `self.height` in a `watch` or an `async computed`',
  ORDER: 'components that something can be noticed of when they are made or removed: with ASYNC, GONE, `defer`, or the first value of a `state` from a service',
  AFTER: 'MOUNT, FIRST, LAYER or FOCUS',
  MEMO: '`computed` cells that are remembered (`memo`)',
  SLOT: '`View` values (`view`)',
  KEYS: '`for` with keys',
  ENTER: '`enter`, EXIT or PLACES',
  EXIT: '`exit`',
  DEEP: '`exit` with `with_parent`',
  PLACES: '`animate` on children of something that blocks come and go in',
  STAGE: 'EXIT or PLACES',
  SHARED: '`shared`',
  SHOW: 'ENTER, SHARED or LAYER',
  LAYER: '`Layer`',
  FOCUS: '`focus`, `blur`, `autofocus`, `focus.to`',
  GROUP: '`focus_group`',
  FIELD: '`submit`',
  SELECTION: '`selection` of a field',
  SENDS: '`enter_submits`',
  CARET: '`Layer(anchor: .caret)`',
  SIDEWAYS: '`Scroll(axis: .horizontal)` (`stopSideways`)',
  HISTORY: 'commands in programs with fields, which leave them the keys of undo while there is something to undo',
  CHOSEN: 'fields in programs that say of something in a list that it is `selected`',
  LIMIT: '`max_length`',
  LONG: 'JSON that integers are read from (`readInt`, `readInt64`)',
  STEPS: '`increment`, `decrement`',
  DRAG: '`drag`',
  CLAIM: 'gestures',
  HOLD: '`long_press`, `context_menu`',
  TURNED: '`rotate`, `scale`, or a movement with `scale` or `rotate`, together with positions of `Pointer` or `Drag`',
  PRESS: 'DRAG, CLAIM, HOLD or LOST',
  LEADS: '`notifications.schedule` with a `to`',
  LOST: 'events of a pointer, in programs in which something can become `disabled` or `inert`',
  LINK: 'links, in programs where the script has a say in clicks: with ROUTER, OPENS, LAYER, PRESS, `click`, `key` or `disabled`. Browsers follow the others',
  OPENS: 'links with controls in them, which no browser follows by itself',
  ROUTER: 'links to places in the app',
  FILES: 'routes that are files, whose links the browser follows',
  ADOPT: 'a first screen that is in the HTML',
  HOME: '`render … with` services, and with that a place of their own',
  LOOKED: 'tests, which look at a window before the browser has painted it',
  RESTART: '`view.restart()` in tests',
  WINDOWS: '`render` in tests',
  KIND: 'what pressed, in the `Pointer` of a click',
  PROBLEM: '`storage.problem`',
  TYPING: '`focus.is_typing`',
  FULL: '`window.full_screen`',
  BACK: '`focus.back()`',
  TITLE: '`page` with a `title` (`titled`)',
  STATE: '`self.hovered`, `self.pressed`, `self.focused` (`statesOf`)',
  CUT: 'loops in works that several workers can do together (`mayCut`)',
  CARD: 'kernels with `impl gpu` in works (`mayCard`)',
  LATE: 'an `async computed` that only computes, and so may arrive when it is outdated',
  RELEASE: '`key_up`',
  CARRY: '`carry`, `grip`, or a `drop` of what is carried',
  OFF: '`watch` or `async computed` of which a value, an input or an argument could stop the program (`tried`)',
  DEV: 'development builds',
  AGAIN: 'pages of `mosaic run`, whose state goes on when the program was changed (`runAgain`)',
  TESTED: 'tests (`runTest`)',
  GUEST: 'components as elements for other pages (`define`)',
};

/** Words that are others with GUEST: a document knows little of what is in a shadow root. `src/part.js` has what they become. */
export const words = [
  ["document.activeElement", "activeHere()"],
  ["document.querySelectorAll(", "everywhere("],
  ["document.elementFromPoint(", "atPoint("],
  ["document.addEventListener(type, ", "hear(type, "],
  ["document.addEventListener('pointer", "hear('pointer"],
  ["new MutationObserver(ask).observe(document, ", "watchRoots(ask, "],
  ["e.relatedTarget", "goesTo(e)"],
  ["composed: true, clientX", "composed: false, clientX"],
  ["p._from.target", "p._target"],
  ["document.dir ===", "guests._way ==="],
  ["_dark: isDark()", "_dark: guests._dark"],
];
