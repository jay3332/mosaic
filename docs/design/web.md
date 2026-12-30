# Web output

What `mosaic build --target web` makes, and how. The goal is the page a careful person would write by hand: real HTML elements, plain CSS, and only the JavaScript that the program needs.
Meaning comes from [language.md](language.md), order of effects from [runtime.md](runtime.md), and layout from [css-mapping.md](css-mapping.md).

`dist` has a folder for each target, or `--out` says where it goes. A build puts a finished folder in place of the one before, so nobody sees half of one.
Files that no build has made stay, and a folder that has only such files is refused.

```
dist/web/index.html   the first screen as HTML, with the CSS it needs inside
dist/web/app.js       one ES module: components and the parts of the runtime they use
dist/web/app.css      the rest of the styles, when there is enough to be worth a file
dist/web/assets/…     fonts and pictures, named by content
```

## Components

A component is one function. Its cells are local variables, so reading one costs nothing and names can be shortened. What it returns is a small object, the *instance*, for whoever uses the component.

```js
const Stepper$t = template('<div class="m R a"><p class=m> </p><button class=m>More</button></div>');
const Stepper = (up, step, change) => {                  // the owner, the property `step`, the event `change`
  const o = child(up);
  let count = 0;                                         // cell 2; `step` is cell 1
  const n0 = o._n = Stepper$t(), t0 = n0.firstChild.firstChild;
  n0.lastChild._click = () => {
    count = add(count, step);
    mark(o, 2);
    emit(o, change, count);
  };
  o._p = v => changed(o, step !== (step = v) ? 1 : 0);   // new properties
  (o._u = d => { if (d & 2) t0.data = count })(-1);      // updates what depends on changed cells
  return o;
};
```

- `Code.deps` gives the bits. An instance has 31; with more cells, those that are read by the same views share one. Pieces of view code with the same dependencies share one test.
- Static structure is cloned from a `<template>`. Texts and attributes that change are found by walking from the root along the shortest path.
- `if`, `match`, `for` and slots are *places* where blocks appear: `spot(…)` makes a place, and `choose`, `each`, `eachKeyed` and `show` bring it up to date. A block is an instance like that of a component. A place stands before a marker node; one that is everything in its element needs none.
- `for` with keys handles equal starts and ends first, and moves the fewest nodes (longest increasing run) for the rest. A `for` whose items only had fields changed does no moves and no lookups.
- Handlers are properties of the element (`n0._click`). One listener per event type on the document finds them, except for events that don't get there or that few elements listen to (`scroll`, `wheel`, `drop`), which have listeners of their own.
- Work that must follow the order in runtime.md is done in *turns*: `mark` flags an instance and the path to it, and the end of a handler goes along the flags. Nothing waits for a microtask, so the screen is right when the handler returns.
- A component that is used once is written into its user when that makes the output smaller. One without state, effects and blocks needs no instance.

The [README of the runtime](../../crates/mosaic_js/runtime/README.md) has the exact form of all of this, and is what the generator follows. Property names that begin with `_` or `$` are shortened, the same way in the program and in the runtime.

## What a program doesn't need

A release build looks at the whole program and leaves out what can't happen in it. The first two are done for every target.

- **Contexts.** If nothing provides a context with another value than the one that it is declared with, it is a constant, and what components would do for other values goes away. So a `Switch` brings a `ListRow` along only if there is a `RowGroup` somewhere in the program. Where a `provide` stands doesn't matter: behind an `if` or on another route it can be around any instance some day.
- **Tokens.** One that is the same in every theme that can be in force is a constant. These are the themes of the app and all that the program names, as for the [prover](proving.md#what-is-assumed). A theme that is only declared doesn't count, and `terminal_theme` counts only in a program for terminals.
- **Numbers.** What is left of a comparison of two numbers that are known is its answer.
- **Paints.** What writes gradients and pictures while a page runs is there only if a background that is computed can be one. A color is written as a color.

## Values

- Numbers are JavaScript numbers. `int` results are checked: `(t = a + b) === (t | 0) ? t : stop(…)`. The check disappears where ranges prove it can't fail: loop counters, indexes, additions of small constants after a comparison. `Math.imul` is used for multiplication only when the exact product is known to fit in 53 bits.
- `int64` is `BigInt`. Structs are object literals with a fixed order of fields. Enums without payloads are small integers, others are objects whose first field is the case.
- Optionals are `undefined` or the value, and are wrapped only for `T??`.
- **Lists, maps and sets are values without copying everything.** Each one remembers its only owner: the slot or the container that it is in. A change first asks for ownership (`rows = ownList(rows, 1); rows.push(x)`), which copies the list only if it belongs to nobody or to something else.
  Putting it in a second place that outlives the expression (another slot, a property, a capture, a struct) is `share(rows)`, which takes the owner away, so the next change copies first. Views, loops and calls that only read don't. A field of an item is changed by replacing the item's object.
- `==` on structured types is a generated function per type. Map keys that are not primitive are made into a text by one.
- Strings are JavaScript strings. Counting and slicing by character take the fast path when a string has no surrogates, which is found out once per operation and, in loops, kept.

## Async

`async func` becomes a generator, `await` a `yield*`, `defer` a `finally`, and cancelling is `generator.return()`, which runs them from the inside out exactly as runtime.md wants. A small driver runs tasks in order. `fetch`, timers and storage are small wrappers, each included only when used, and `fetch` is aborted when its
task is cancelled.

## Styles

[CSS.md](../../crates/mosaic_js/runtime/CSS.md) in the runtime lists the element, classes and properties for each kind of view. The outline:

- A `StyleDef` is one class. Equal ones are shared across the program. Values that the program computes are inline styles, or custom properties when a rule must be able to win over them. A choice between constants is a class that is switched on and off.
- **The order in the file is the cascade.** The reset of the browser's own elements and the rules of css-mapping.md come first, together in one `@layer{…}`: what is in a layer loses against everything outside of it, however strong its selectors are, except for `!important`. After that each class is one selector of the same strength, and those of a component come before those of the components that use it.
  A condition makes a selector stronger. Where a later class has to win over it, the condition goes into `:where()`: `.d:where(:hover)`.
- Tokens are custom properties on the root, only those used, computed at build time. Dark is a media query, plus an attribute that overrides it. When a program has one theme and no dark one, tokens are written in directly.
- Meaning picks the element: `<button>`, `<a href>`, `<h2>`, `<ul>`, `<nav>`, `<input>`, `<fieldset disabled>`, and `role` and `aria-*` for the rest. A `<ul>` has `role=list` too, because Safari takes one without bullets for no list. A few lines of reset make them look like nothing.
- An `<a href>` needs no script: a click, also with a modifier key or the middle button, and Enter are the browser's. The program has a say in links only if it has something else that hears clicks or keys. If nothing on the pages of an app is live, the browser also goes from one page to the next, and the app has no script. [`crates/mosaic_js/README.md`](../../crates/mosaic_js/README.md) says what counts as live.
- A browser follows any `href`, `javascript:` too. So generated pages only contain addresses that `mosaic_abi::Address` reads, and an address that isn't known while building is set with `setLink`, never as a plain attribute. On the server side it is the same rule: an address that leads nowhere is left out.
- Changes of size and look, and repeating motion, are CSS transitions and animations. Springs become `linear()` easings computed at build time; interrupted ones continue from the current speed.
- `enter`, `exit`, `shared` and moving among siblings use the Web Animations API. All of it is read and started once per frame, however many turns there were: from what the last frame showed to what the next one will.
  The code that moves among siblings is only there for views beside which something can come, go or change its place: an `if`, a `match`, a `for`, a slot or a value, in the same element, also through components and across their borders. A button that stands alone needs nothing but its transitions in CSS. Where the compiler can't tell, the code stays.
  What `exit` and `animate` cost grows with the list in which something changes, because places have to be known before the change: about 1 µs for each view in it, and one or two more layouts of the page in that frame. For 1,000 views that is 5 to 13 ms instead of 1.4, so long lists should be `lazy`.
- A `Layer` is an element with `popover=manual`, so it is above everything without `z-index`. A modal one is a `<dialog>`, but it isn't opened with `showModal`: that would also shut out what lies in front of it, such as a message. An empty popover behind it catches what the pointer does, and the runtime keeps the focus inside. Layers with a higher `z` are shown again after a new one, as browsers know no other order. Its position is computed as on every other target.

### States

| Condition | Rule for the class `d` |
|---|---|
| `hovered` | `.d:hover` in `@media(hover:hover)` |
| `pressed` | `.d:active` |
| `focused` | `.d:focus-within`, or `.d:focus` when nothing inside can have the focus |
| `focus_visible` | `.d:focus-visible` |
| `disabled` | `.d:disabled` for elements that have it, otherwise `.d[aria-disabled=true]`; and the same for what is around it, where that can be disabled |
| `self.width < 600px`, `window.width < 600px` | `@container(width<600px)`, `@media(width<600px)` |

Two cases need more, because an element's state in CSS includes everything that is written in it:

- **Layers.** A `Layer` is in the element of the view that it is attached to, but not in the view: a pointer over an open menu doesn't hover its button. If there is a layer in a view, or one can get there through a slot, the rules are `.d:hover:not(:has(.L:hover))`, `.d:active:not(:has(.L:active))` and `.d:focus-within:not(:has(.L:focus-within))`.
- **Claimed presses.** When a `drag` or a gesture has claimed a press, nothing around it is pressed any more. The runtime marks the view that has it with `data-held`, and in a program that can claim presses the rule of `pressed` is `.d:active:not([data-held] *,:has([data-held]))`.

**Forced colors.** With a contrast theme of Windows, browsers put the few colors of the system in place of those of a page, and leave out grounds and shadows. Texts, icons and borders stay. Where a program uses the roles `switch`, `progress`, `slider`, `radio` or `separator`, or something that can be `selected` or stay pressed, the style sheet has a few rules in `@media(forced-colors:active)` that show their state in colors of the system. Colors to choose from stay as they are.

### `<button>` and `<fieldset>`

- A view that is clicked is a `<button>` only if nothing in it can have the focus or be a `Layer`: HTML allows nothing interactive in a button, browsers give clicks and keys in it to the button, and assistive technology reads all of it as one label. The exception is a layer with `hover_only`, which takes no input. All others are `<div tabindex=0 role=button>`, and the runtime clicks them for Enter and Space.
- A view with `disabled` and controls inside is a `<fieldset disabled>`: the browser then disables all of them, also for the keyboard and for assistive technology. `aria-disabled` alone would leave them usable.

## The first screen

The build runs the finished script until it has made its first views, in a small machine for JavaScript that has nodes but no layout, and writes these nodes as HTML. In the browser the script adopts those nodes instead of making new ones: the nodes of the root by their place, those of blocks and components in the order in which the program makes them, for which the HTML marks them with the attribute `_`. If they don't fit, because something has changed the page, `runAdopted` makes everything new. Views of the first screen don't enter: `run` and `runAdopted` see to that, and a program with `enter`, `exit` or `animate` that starts with `turn(App, top)` calls `freshNodes().add(document)` before it. What depends on the visitor (storage, language, window size) has a likely value there, and the page ends with a small check: whoever it isn't right for gets an empty page, which the script fills. Where a program needs the time or the size of a text, only that place is left out, with everything that would move when it comes: it can't be seen until the script has filled it in. If nothing would be left to be seen, or if the program needs the exact size of the window, the page has no first screen. The page of a program in which nothing can ever happen has no script. `route`s without parameters each get their own HTML file, and `404.html` is for all other places. What `page(…)` says, the address of the page and the files for search engines are written by `src/site/` ([websites.md 23](websites.md#23-what-is-built-and-what-is-different)).

## Exact

`.exact`, and `Exact { … }`, use the runtime of native programs as WebAssembly, painting into a canvas, with an accessibility tree made of real but invisible elements, and a hidden text field for typing. See [native.md](native.md).

## Sizes

Compressed with brotli. The first four are the examples of the runtime, written by hand as the generator has to write them.

| Program | JavaScript | HTML with the CSS in it |
|---|---|---|
| Hello world, and pages of text, pictures and links | none | 0.5 kB |
| Counter | 550 bytes | 1.1 kB |
| A list of rows that are made, changed, swapped and removed | 2.4 kB | 0.9 kB |
| To-do list with storage | 10.5 kB | 2.4 kB |
| Every part of the runtime together | 23.9 kB | |
| … without canvas, foreign functions, tests, and the library functions for numbers, text, values, colors, styles and JSON | 15.9 kB | |

Output is written without spaces and with short names by the compiler itself. `--dev` writes readable code with source maps to `.mos` files. No npm package or other tool is needed to build.

Packages that an `extern js` names come from `node_modules`, as files of their own in `packages`, with their licenses. Scripts of the program itself are in `scripts`. They stay as they are; only the addresses that they import from become relative paths. Only what is really imported comes along, but nothing is taken out of a file. Packages for `require` are refused, and so is what needs Node.

`bench/web` compares creating, updating, swapping and removing rows, start time and memory with hand-written DOM code, Solid, Svelte and React.
