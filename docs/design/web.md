# Web output

What `mosaic build --target web` makes, and how. The goal is the page a careful person would write by hand: real HTML elements, plain CSS, and only the JavaScript that the program needs.
Meaning comes from [language.md](language.md), order of effects from [runtime.md](runtime.md), and layout from [css-mapping.md](css-mapping.md).

```
dist/index.html   the first screen as HTML, with the CSS it needs inside
dist/app.js       one ES module: components and the parts of the runtime they use
dist/app.css      the rest of the styles, when there is enough to be worth a file
dist/assets/…     fonts and pictures, named by content
```

## Components

A component is one function. Its cells are local variables, so reading one costs nothing and names can be shortened. What it returns is a small instance object for the parent.

```js
const t1 = T('<div class=a><p class=b> </p><button class=c>More</button></div>');
function Counter(parent, step, onChange) {
  const i = I(parent);
  let count = 0;
  const root = i.n = t1(), text = root.firstChild.firstChild, more = root.lastChild;
  text.data = count;
  more.$click = () => { count = add(count, step); mark(i, 2); onChange?.(count) };
  i.u = d => { if (d & 2) text.data = count };          // update what depends on changed cells
  i.p = v => { if (step !== v) { step = v; i.d |= 1 } };   // new properties from the parent
  return i;
}
```

- `Code.deps` gives the bits. More than 31 cells use a second word. Pieces of view code with the same dependencies share one test.
- Static structure is cloned from a `<template>`. Texts and attributes that change are found by walking from the root along the shortest path.
- `if`, `match`, `for` and slots are blocks: functions like components, placed before a marker node. A block that is the only child of its element needs no marker.
- `for` with keys keeps a list of blocks, handles equal starts and ends first, and moves the fewest nodes (longest increasing run) for the rest. A `for` whose items only had fields changed does no moves and no lookups.
- Handlers are kept on the element (`el.$click`), and one listener per event type on the document finds them, except for events that don't bubble or are needed at once (`pointer_move` while drawing, `scroll`).
- Work that must follow the order in runtime.md goes through a queue of about 40 lines: `mark` puts an instance in it, and the end of a handler empties it. Nothing waits for a microtask, so the screen is right when the handler returns.
- A component used once is inlined into its user when that makes the output smaller.

## Values

- Numbers are JavaScript numbers. `int` results are checked: `(t = a + b) === (t | 0) ? t : stop(…)`. The check disappears where ranges prove it can't fail: loop counters, indexes, additions of small constants after a comparison. `Math.imul` is used for multiplication only when the exact product is known to fit in 53 bits.
- `int64` is `BigInt`. Structs are objects made by a constructor-shaped literal with a fixed order of fields. Enums without payloads are small integers, others are objects whose first field is the case.
- Optionals are `undefined` or the value, and are wrapped only for `T??`.
- **Lists, maps and sets are values without copying everything.** Each `var` or `state` that holds one has a compile-time or run-time answer to "am I the only owner?". Changing in place is allowed only for the only owner; reading the slot into something that outlives the expression (another slot, a property, a capture, a struct) ends
  ownership, and the next change copies first. Views, loops and calls that only read don't end it. A field of an item is changed by replacing the item's object.
- `==` on structured types is a generated function per type. Map keys that are not primitive use a generated string or nested-map key.
- Strings are JavaScript strings. Counting and slicing by character take the fast path when a string has no surrogates, which is found out once per operation and, in loops, kept.

## Async

`async func` becomes a generator, `await` a `yield*`, `defer` a `finally`, and cancelling is `generator.return()`, which runs them from the inside out exactly as runtime.md wants. A driver of about 30 lines runs tasks in order. `fetch`, timers and storage are small wrappers, each included only when used, and `fetch` is aborted when its
task is cancelled.

## Styles

- A `StyleDef` is one class. Equal ones are shared across the program. Values set by the program are inline styles, or custom properties when a rule must be able to win over them.
- Order in the file is the cascade: styles of a component come before those of the components that use it, and `:where()` keeps every selector equally strong. `hovered` is `:hover` inside `@media (hover: hover)`, `pressed` is `:active`, `focused` is `:focus-within`, `focus_visible` is `:focus-visible`, `self.width` is a container query, `window.width` a media query.
- Tokens are custom properties on the root, only those used, computed at build time. Dark is a media query, plus an attribute that overrides it. When a program has one theme and no dark one, tokens are written in directly.
- Meaning picks the element: `<button>`, `<a href>`, `<h2>`, `<ul>`, `<nav>`, `<input>`, `<label>`, `<dialog>`-like layers with `role` and `aria-*` for the rest. A few lines of reset make them look like nothing.
- Transitions and repeating motion are CSS. Springs become `linear()` easings computed at build time; interrupted ones continue from the current speed with the Web Animations API.
- Layers use the `popover` attribute, or `showModal` for modal ones, so they are above everything without `z-index`. Their position is computed as on every other target.

## The first screen

The build runs the program with the interpreter until it is first idle, and writes the resulting tree as HTML with the same classes. In the browser the script adopts those nodes instead of making new ones. What depends on the visitor (time, storage, window size, network) is decided in the browser: such blocks are left out of the HTML or corrected before the first
frame. `route`s without parameters each get their own HTML file.

## Exact

`.exact`, and `Exact { … }`, use the runtime of native programs as WebAssembly, painting into a canvas, with an accessibility tree made of real but invisible elements, and a hidden text field for typing. See [native.md](native.md).

## Sizes

| Program | JavaScript and CSS, compressed |
|---|---|
| Hello world | under 1 kB |
| Counter | under 2 kB |
| To-do list from `examples/` | under 12 kB |
| Every runtime part together | under 14 kB |

Output is written without spaces and with short names by the compiler itself. `--dev` writes readable code with source maps to `.mos` files. No npm package or other tool is needed to build.

`bench/web` compares creating, updating, swapping and removing rows, start time and memory with hand-written DOM code, Solid, Svelte and React.
