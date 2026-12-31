# Parts of a page: web components and React components

**A design of December 2026. [Step 1](#8-steps) is built, the others aren't.** The specification says in [Exporting](../../spec/src/chapters/18-interop.typ) that a component of Mosaic can be a web component and a React component. `mosaic build --lib --target web` makes elements for any page, and refuses what comes with later steps, for which a program shows [a small page in a frame](../guide/into-react.md) instead. This document says how the rest is to be built. It was worked out from the code, the specification and the sources at the end. Where step 1 has shown something else, it is corrected.

A *part* here is one instance of an exported component inside of a page that somebody else has made. The *page* is everything around it. A *bundle* is what one build makes: all exported components of one package, with one runtime.

- [In short](#in-short)
- [1 What a program around it writes](#1-what-a-program-around-it-writes)
- [2 What can cross](#2-what-can-cross)
- [3 Shadow DOM](#3-shadow-dom)
- [4 What the runtime has only once](#4-what-the-runtime-has-only-once)
- [5 Several of them, and how large](#5-several-of-them-and-how-large)
- [6 The life of an instance](#6-the-life-of-an-instance)
- [7 Services](#7-services)
- [8 Steps](#8-steps)
- [9 Questions](#9-questions)
- [10 Not known](#10-not-known)

## In short

- **Everything is a custom element with an open shadow root.** The React component is a file of about 30 lines around it, with types. Vue, Svelte and plain HTML use the element itself.
- **The parts of one bundle are one program**, as the specification says: one runtime, one order of turns, one set of services. Each instance has a root of its own, with its own listeners.
- **The generator hardly changes.** It makes components from outside for tests already (`props_outside`), and checks and copies foreign values already (`externs.rs`). What is new is an `Entry`, one module of the runtime, and other selectors for the page itself in the style sheet.
- **Normal pages stay the same byte for byte.** What a part needs is in lines of the runtime that end in `//?GUEST`, and in a list of words that the linker replaces only for parts.
- **The first step is useful alone:** components with values, events, buttons and fields, as an element in any page. Whatever isn't ready is refused by the build with its place in the source, and never half works.

## 1 What a program around it writes

The example is `Review` of the guide, in a package with the name `books`:

```mosaic
export component Review {
  property title: string
  property stars: int = 0
  event rate(stars: int)
  …
}
```

`mosaic build --lib --target web --out books` writes a folder that is a package for npm: `package.json`, `index.js` (runtime, components and styles), `index.d.ts`, `react.js`, `react.d.ts`, and `assets/` if there are any. `--develop` writes readable code and a source map, as for pages.

**Plain HTML.** `import "./books/index.js"` defines all elements of the bundle. Attributes give the first values, fields all others.

```html
<script type="module" src="/books/index.js"></script>
<books-review title="Emma" stars="4"></books-review>
<script type="module">
  const review = document.querySelector("books-review");
  review.addEventListener("rate", e => { review.stars = e.detail; });
</script>
```

**React**, from version 19 on:

```tsx
import { Review } from "books/react";

<Review title={book.title} stars={book.stars} onRate={stars => save(book.id, stars)} />
```

```ts
// react.d.ts
export interface ReviewProps extends PartProps { title: string; stars?: number; onRate?: (stars: number) => void }
export function Review(props: ReviewProps): ReactElement;
```

React 19 can use the element without this file: it sets fields that the element has, and `onplay-all` listens to the event `play-all` ([React: components](https://react.dev/reference/react-dom/components)). The file adds the names of React, types, one turn for several values, and arguments in place of `e.detail`.

**Vue** needs `isCustomElement` in its build, then `<books-review :title="…" :stars="…" @rate="…">`: it sets a field if the element has one ([Vue](https://vuejs.org/guide/extras/web-components.html)). **Svelte** writes `<books-review {title} {stars} onrate={…}>`. Neither gets a file of its own. `index.d.ts` extends `HTMLElementTagNameMap`, so `querySelector("books-review")` has the right type.

| Topic | Rule |
|---|---|
| Names | Those of the specification: `TrackRow` is `<track-row>`, `is_new` is the field `isNew` and the attribute `is-new`, `play_all` is the event `play-all` and `onPlayAll`. A name with one word gets that of the package: `<books-review>` |
| First values | Attributes, fields that were set before the script was there, and `props` of React. The instance is made when all properties without a default have a value. Until then the element is empty; with `--develop` the console says what is missing |
| `undefined`, `null` | `undefined` is "not given", so the default holds. A property without a default keeps its value while the part is shown, and a `bool` without one is `false`, because an attribute that isn't there says no. `null` is `none` for a property `T?`, and wrong for others. A default that the component works out itself, such as `books.count + 1`, reads as `undefined` |
| Children | A property `children: View` or `View?` is the default slot. The children stay nodes of the page: React goes on with them, and their events and styles are those of the page. A property `footer: View` is the slot `footer`, and in React a property that takes nodes |
| `ref` | Gives the element: its fields, its events, and `focus()`, which goes to the first view inside that takes it |
| `className`, `style`, `slot` | Belong to the element: they say where it is and how wide. They can't reach inside |
| Size | The element is as wide as its place and as high as its content. If the page gives it a height, the outermost view gets that. It is a grid with one cell, because in a block without a height, `100%` is the height of `<body>` if the page has no `<!doctype>`. If such a page says `display: block` itself, it gets that |
| Server rendering | `index.js` and `react.js` can be imported without a browser and do nothing there. The server writes the empty element with its children, and the script fills it. See [step 7](#8-steps) for more |

**What is refused** when the library is built, each with its place in the source:

| Code | Message |
|---|---|
| `export.type` | ``the property `draw` of `Chart` can't cross to JavaScript: it is a function`` |
| `export.name` | ``two exports are called `<track-row>` `` |
| `export.name` | ``the property `id` of `Review` can't have this name in a web component: every element has an `id`. `` with the hint to call it, for example, `review_id` |
| `program.unsupported` | ``parts of other pages can't have this yet: `Layer` ``, for what a later step brings, with a note that names what to take instead |
| `export.name` | ``the property `title` of `Review` has to be a `string` in a web component`` |
| usage | `` `books` exports no component that a page can use``, fonts of the package until step 4, and `--target web` together with `--max-script` until that counts bundles |

Names that are refused are those of `Element`, `Node` and `EventTarget`, and of `HTMLElement` except `title`. In `examples` and the controls of the library, 16 properties are called `id`, 6 `style`, 5 `part` and 1 `hidden`, but 42 `title`, so `title` has to work. Its field replaces the one of the browser. Written as an attribute, it also makes the tooltip of the browser, which the guide has to say. In React this can't happen, because the values are never attributes. An event `error` is refused too: [section 6](#6-the-life-of-an-instance) needs it.

## 2 What can cross

Values cross as for `extern js`: the table in [Values across the border](../../spec/src/chapters/18-interop.typ) holds, and [native.md](native.md) has the same rules for C. `take_foreign` and `give` in `crates/mosaic_js/src/code/externs.rs` generate the code for each type. `foreign_events` and `given_properties` do it for platform views in the other direction, so the new functions are their mirror.

| Mosaic | Attribute | Field, React, `detail` | Type in `.d.ts` |
|---|---|---|---|
| `string`, `char` | the text | string | `string` |
| `bool` | there and not `"false"` | boolean | `boolean` |
| `int` and smaller, `float`, `float32` | a number, read strictly: `""` and `"4px"` are wrong | number | `number` |
| `int64`, `uint64` | whole number | BigInt | `bigint` |
| `px`, `Duration`, `%` and other dimensions | the number alone | number: `16`, milliseconds, 0.5 for 50% | `number`, with the unit in its comment |
| enum without payloads | name of the case | the same | `"small" \| "large"` |
| `T where …` | as `T` | as `T`, and the condition is checked | that of `T` |
| `Color` | no | number, `0xRRGGBBAA` | `number` |
| `List`, tuple, `Set`, `Map` | no | array, array, `Set`, `Map` | `readonly T[]`, … |
| struct | no | object, with the names of the fields as they are in Mosaic | an `interface` |
| `Date`, `Time`, `Instant` | no | they are structs: `{ year, month, day }`, `{ ms }` | the same |
| `T?` | left out | `undefined` or `null` | `T \| null` |
| `View`, `View?` without parameters | no | children, a slot | `ReactNode` in React |
| functions, enums with payloads, handles, `View` with parameters | no | refused: `export.type` | |

- **A wrong value** throws a `TypeError` from the field, and the old value stays: ``<books-review>: `stars` can't be "4", it is an `int` ``. In React this comes from an effect, so the next error boundary shows it. The attribute with a wrong text is reported in the console. `admit` in `extern.js` must not be used here, because it stops the program.
- **Copies.** A list that is given is copied, and changing it later does nothing. Reading a field gives a fresh copy. Setting an equal value causes no turn: the setter `o._p(…)` that the generator writes for each component compares already.
- **Events** are `CustomEvent`s that don't bubble. `detail` is the value, `null`, or an object with the names, as specified. An exception in a listener of the page is reported by the browser and doesn't reach Mosaic, which a plain call of a function would do.
- **Events of the browser with the same name.** A `click` inside also arrives at the element, because it leaves shadow roots. So for an exported `event click`, the page would hear two. The root stops those events of the browser that have the name of an exported event. Without such an export, they go on as from any element.
- **A date as a text** would be nicer in HTML, and a color as `"#0a5f7a"`. Both would be rules that C and platform views don't have, so they aren't here.

## 3 Shadow DOM

**Recommendation: always an open shadow root, no choice.** The generated style sheet can't live beside another one:

| | Shadow root | In the page itself |
|---|---|---|
| Classes | Mosaic calls them `a`, `m`, `C`, which nobody outside sees | Every name needs a prefix, also in `CLASSES_OF_RUNTIME` and the runtime |
| Styles of the page | `button { … }` stays outside | It wins over the reset, which is in a `@layer` and loses against everything outside of it |
| `*`, `:focus-visible`, `::selection` | hold inside only | need `@scope` or a prefix, and get stronger by it |
| `id`, `aria-labelledby`, `for` | belong to one instance | two instances have the same ones |
| Children from outside | a slot | a place that React and Mosaic both change |
| Costs | what the rest of this section says, about 1 kB | more, and it breaks with each new page |

**The page itself in the style sheet.** `css/finish.rs` writes rules for `html`, `body` and `:root`, and `css/selector.rs` writes `body>` and `:root:not(…)`. In a part, an element `<m-body class="root C">` inside of the shadow root has the place of `<body>`. Nobody defines an element with this name, so it is like a `<div>`. A type selector stays a type selector, and `:root` becomes a class, which counts as much: no rule gets stronger or weaker.

| Rule today | In a part |
|---|---|
| `html { … }` | left out |
| `body { height: 100%; overflow: hidden; … }` | `m-body { all: initial; … }` without `overflow`, or the ring of a focused button at the edge would be cut off. `height: 100%` stays: it only counts if the page gives a height |
| `:root { --a: … }` | `.root { … }`. Not `:host`: rules of the page win over that one |
| `[data-dark="1"]`, `[dir=rtl]`, `[data-theme=…]` | the same, and the attributes are on `m-body` |
| `body>.a`, `:root:not([…]) .a` | `m-body>.a`, `.root:not([…]) .a` |
| Everything else, with `:has`, `@container`, `@keyframes`, `@layer` | the same: they work inside of a shadow root, and names of animations hold only there |

- **What comes in from outside.** Fonts, colors and `line-height` of the page are inherited into a shadow root. `all: initial` ends that, except for `direction` and custom properties. Those that Mosaic reads with a fallback (`PROPERTIES` in `css/names.rs`: `--ring`, `--n` and so on) get `initial` too, as far as the sheet uses them.
- **Slots.** Children of the page inherit from the slot, so they would get `white-space: pre-wrap` of Mosaic. The slot sets `white-space`, `text-align`, `overflow-wrap`, `cursor` and `user-select` back to what the browser has. Font and color stay those of Mosaic: a text on a dark card has to be light.
- **One sheet for all.** `new CSSStyleSheet()` is made once and put into `adoptedStyleSheets` of each root ([Chrome 73, Firefox 101, Safari 16.4](https://web.dev/articles/constructable-stylesheets)). The styles are a text in `index.js`.
- **Fonts.** `@font-face` in shadow roots is not reliable ([interop](https://wiki.csswg.org/spec/css-scoping)). The bundle adds its fonts with `document.fonts.add(new FontFace(…))`, under names that begin with that of the package.
- **Dark mode.** Dark text on a dark page is the worst that can happen here. A part doesn't ask the system, as a window does, but the page: `color-scheme` as it is computed for the element. `dark` is dark, `light dark` follows the system, everything else is light. A page can also say it with `<meta name="color-scheme">`. Then the computed value is `normal` in all engines, so the runtime reads the tag as well. The runtime sets `data-dark` on `m-body`, for which `sets_dark` in `css/theme.rs` writes the rules already. Attributes `theme="dark"` and `theme="light"` win, for pages that don't use `color-scheme`. The ground of a part is transparent, unlike that of a window.
- **More contrast, and forced colors.** These are up to the person and not to the page, so a part asks the system with `@media`, as a window does. The rules are in the sheet of the root, and `data-dark` still says which of the two dark or light ones count. The optimizer makes the themes for more contrast only for windows by itself; `mosaic build --lib --target web` asks for them with `contrast_themes` in `Usual`.
- **Focus.** `document.activeElement` is the element, and the view inside is `shadowRoot.activeElement`. `delegatesFocus` isn't used: a click on any text would give the focus to the first field. The class has its own `focus()`.
- **Labels.** A `<label for>` or `aria-labelledby` of the page can't reach a view inside. A field in Mosaic has a `label` of its own. [Reference targets](https://groups.google.com/a/chromium.org/g/blink-dev/c/eBx3sXIfJnw) are meant for this. Chromium intended to ship them in 2026, and I found no proof that any browser has.
- **Forms.** `FormData` and `form.submit()` don't see fields in a shadow root. A component with a property `value` and an event `change` becomes a field itself: `static formAssociated = true` and `setFormValue`, in [all browsers since March 2023](https://developer.mozilla.org/docs/Web/API/ElementInternals/setFormValue). It has a `name`, takes part in `reset` and is disabled by a `<fieldset>`. That is step 5.
- **Printing** gets simpler: the part is as high as its content, and no `overflow: hidden` cuts it off after the first sheet of paper.

## 4 What the runtime has only once

The state of the runtime is in objects of its modules: `top`, `now`, `focusing`, `layers`, `press`, `around`. A bundle keeps one of each. "Per instance" below means that it hangs on the root or on the scope of the instance.

| What | Where | In a part |
|---|---|---|
| The start | `run` in `tree.js`, `Gen::app` in `view/start.rs` | **Per instance**: a maker for each exported component. `top._root` isn't set |
| Listeners for events | `on` in `event.js`, `Gen::listeners` | **Per instance**, on the shadow root. The document doesn't hear enough: when the pointer or the focus moves inside of one root, the event ends there ([DOM](https://dom.spec.whatwg.org/#concept-event-dispatch)), and `e.target` is the element |
| The end of a press outside | `onPointerMove`, `onPointerUp`, `onPointerCancel` | **Shared**, on the document, only for events that went through no root of the bundle. Otherwise a button stays pressed |
| `e.target` after the event | `p._from.target` in `event.js` | **Changed**: the browser replaces it by the element or by `null` when the event is over, so the press keeps its own |
| Which view has the focus | `focusing` in `focus.js`; `document.activeElement` in 20 places | **Shared**, since a page has one focus. `activeHere()` goes into the roots of the bundle and gives `document.body` if none has it, which the code takes for "no focus" already |
| `focus.back`, and the focus after a layer | `focusBack`, `openLayer` | **Shared.** Both also go to the view of the page that had the focus, such as the button in React that opened a dialog. A layer that goes away leaves the focus alone if somebody has moved it to the page meanwhile |
| `focus.to(id)`, Tab in groups | `focusTo`, `prepareTab` | **Per instance**: looks in the root |
| Layers | `layers`, `orderLayers` | **Shared** list. `popover` is above everything from inside of a shadow root too, so `placeLayer` stays |
| Modal layers | `addWall` puts a wall into `document.body`, `keepInside` | The wall goes into the root. `focusin` is heard on the window as well: what is behind can't have the focus, and what the page shows above it can, such as a dialog of its own. The page doesn't scroll behind it: a sheet in `document.adoptedStyleSheets` says `overflow: hidden` for `<html>`, which goes together with other packages and with styles of the page |
| A click outside of a layer | `onPointed`, `onClickOutside` | **Shared**, on the window before all others, with `e.composedPath()[0]` in place of `e.target`. While a layer is modal, a press on something of the page is in front of it, and closes nothing |
| Escape | `defaultKey` | Heard on the window before all others while a layer is open, wherever the focus is: the layer in front gets it, and the page hears nothing. If something of the page or of another package is above the layer, it isn't for us |
| `hover_only` | `onHint` | **Shared.** A tooltip lies over the page, which has the events of the pointer there, so the window hears those too, as long as there is one. A focus that the page gives with `focus()` shows none |
| What happens in a layer | `chain` ends at the layer | Presses, the wheel and keys without Control stay in the root, also those on the wall. So a card of the page that can be clicked isn't clicked by a dialog that a part in it shows. A press beside a layer that isn't modal closes it and is one on the page all the same, as in a page of Mosaic |
| Live regions, `window.announce` | `announce` and `sayText` in `env.js`, in `document.body` | **Per instance**: both in the root of the view that it is about, or else where the focus is, or in an element that is seen. In the page, a modal `<dialog>` of the page would silence it. What an element has when it opens isn't said |
| Ruler | `makeRuler`, `layText` | **Shared**, in a root of its own: `<m-ruler>` beside `<body>`, while an element is shown. An element with a component can be hidden, as in a tab that isn't chosen, and then nothing in it has a size. Answers are kept, so wrong ones would stay |
| Size of the window, `reduced_motion`, `can_hover` | `around` in `env.js` | **Shared**, unchanged. `window` is the window around everything, by the specification |
| `dark`, `direction`, theme for code | `around`, `ownTheme`, `isDark` reads `<html>` | **Per instance**, through the scope, as `sightOf` does it for windows of tests |
| Language | `localeHere`, `startPage` sets `lang` and `dir` of `<html>` | The nearest `lang` around the element, or else that of the browser. `lang` and `dir` are set on `m-body` |
| Title, `page(…)` | `sayTitle`, `titles` | **Off.** The build notes it |
| Router, history, links | `router.js` | **Off**: a link is a link of the page. See [section 7](#7-services) |
| Scrolling | `scrollerOf`, `scrollingElement`, `turned` | A lazy list looks through the edge of the root for what scrolls it. In a page, many a view has `overflow: auto` and never scrolls, so the list is very high for a moment, and the first view that scrolls then is the one. The page keeps its `overflow-anchor`, and `scroll-behavior: smooth` has no say when the list is put right. `turned` goes on through the edge as well, so a position in a view is right where the page scales the element |
| Shortcuts and keys | `onKeyDown`, `onScrollKey` | **Per instance**, only while the focus is inside. A key that types into a field doesn't leave the root: shortcuts of pages look at `e.target`, and would run while somebody writes. The keys of a `command`, and what is pasted, are heard there too, and only the commands of the instance with the focus are asked |
| `selectionchange` of a field | `onSelect` | **Shared**: heard on each root, and on the document, which older browsers tell instead |
| Full screen | `fillScreen`, `window.full_screen` | **Refused**: it would be the page around that fills the screen |
| `shared` | `shareView` in `motion.js` | **Per instance**: two instances have the same names and would fly into each other |
| Kept values | `localStorage`, private files, `BroadcastChannel('files')` | **Shared**, with the `id` of the app in front of each key, or `app.` and the name of the package without an `app`. `files` has a folder with this name, and is still refused |
| Canvases | `document.querySelectorAll('canvas')` | All roots of the bundle |
| `pixel` over what is behind | `effect.js` walks over the document | **Refused.** It would have to paint a page that it doesn't know |
| A stop | `now._busy`, `atStop` | **Shared**: see [section 6](#6-the-life-of-an-instance) |

**How this is written without a cost for pages.** The parts of the runtime have bits of a `u128` in `runtime.rs`, and `GUEST` is one of them. Lines that only a part needs end in `//?GUEST` and are in a new module `part.js` or beside the others. For words in the middle of lines, `with_parts` gets a short table, and applies it only with `GUEST`:

| In the sources | In a part |
|---|---|
| `document.activeElement` | `activeHere()` |
| `document.querySelectorAll(` | `everywhere(` |
| `document.addEventListener(type, ` | `hear(type, `, which listens on each root |
| `e.relatedTarget` | `goesTo(e)`: nothing, if the pointer or the focus leaves the root |
| `p._from.target` | `p._target` |
| `document.dir ===`, `_dark: [4, isDark()]` | what the bundle knows about its language and the page |
| `document.elementFromPoint(` | `atPoint(`: nothing, if it isn't in a root |
| `document.addEventListener('pointer`, `new MutationObserver(ask).observe(document, ` | `hear('pointer`, `watchRoots(ask, `, for a mouse under which views move |
| `document.body.append(wall)` | `appendWall(el, wall)`, into the root. A new layer isn't there yet, so `openLayer` does it again |
| `document.body.append(box)` for the ruler | `appendRuler(box)`, into `<m-ruler>` |
| `focusables([el])[0] === el` | also a view of the page, for `focus.back` |
| `document.documentElement` for the size of the window | `seenBox()`: without a `<!doctype>`, `<body>` has it |

`names.js` and `build.mjs` need the same table for the tests of the runtime, as they have the same list of parts today.

## 5 Several of them, and how large

Measured with `mosaic build` of today for small programs, the script and the page with its styles. "Packed" is gzip. The programs have a small component around these views, which a part wouldn't have.

| Program | Script | Packed | Page with styles | Packed |
|---|---:|---:|---:|---:|
| A button that counts | 3.3 kB | 1.7 kB | 2.2 kB | 1.1 kB |
| `Review` | 11.2 kB | 5.0 kB | 7.4 kB | 1.8 kB |
| A field and a `Dialog` | 25.2 kB | 10.8 kB | 7.7 kB | 2.8 kB |
| The button and `Review` | 12.0 kB | 5.4 kB | 8.3 kB | 2.1 kB |
| All three | 31.6 kB | 13.1 kB | 13.5 kB | 3.5 kB |

- **What a part adds**: the class for the elements, checks, and listeners for each root. A draft of 56 long lines, written for this document and never run, adds 1.3 kB packed to `Review`. With steps 2 to 4, I expect about 2 kB. `react.js` is about 0.5 kB, and one line more for each component.
- **So** I expected about 8 kB packed for `Review` alone with its styles, and about 18 kB for a bundle of all three. With step 1, `Review` is 5.7 kB packed, and 11.9 kB before. For comparison, Vue names [about 16 kB](https://vuejs.org/guide/extras/web-components.html) for its runtime alone.
- **Several exports in one bundle** share the runtime: the three programs are 17.6 kB apart and 13.1 kB together. A bundle has every component in it, because `index.js` defines all. Whoever wants less exports less.
- **Two bundles** are two programs, each with its runtime. They share nothing, so versions can't get in each other's way. A layer of one doesn't know those of the other: whichever opened last is in front, and a click in one counts as outside of the other.
- **Two versions of the same package** want the same name for an element, and the browser throws at the second. The bundle looks first, keeps the one that is there, and warns with both versions in the console. [Registries for a root](https://developer.chrome.com/blog/scoped-registries) solve this in Chrome 146 and Safari 26, but not in Firefox yet. Until then, `[lib.web] prefix = "shop"` in `mosaic.toml` gives other names.
- **Many instances** cost one shadow root, two elements and 5 to 20 listeners each. One component with the whole list is better than a thousand with one line each, and the guide says so. It isn't measured.

## 6 The life of an instance

```text
created ─ all values there and connected ─▶ shown ─ disconnected, and not back in a microtask ─▶ removed
              ▲                                                                                     │
              └───────────────────────── connected again: a new instance ◀──────────────────────────┘
```

- **Put in.** `connectedCallback` takes over fields that were set before the class was there, and makes the instance in one turn, if nothing is missing. So it is there before the browser paints.
- **Changed.** A setter checks at once. The new values are given together in a microtask, as one cause: `o._p(…)`. If a turn is running, because the page answers an event, they are given right after it.
- **Moved.** Browsers call `disconnectedCallback` and then `connectedCallback`. The end waits for a microtask and looks whether the element is connected again, as Vue does. So state and tasks survive when React changes the order of a list. The focus and what is scrolled are lost, as in every element that moves, and the browser closes open layers, so the runtime shows them again (`showMoved`). An empty `connectedMoveCallback` keeps everything for `moveBefore`, which [Chrome 133 and Firefox 144](https://caniuse.com/wf-move-before) have, and Safari not.
- **Taken out.** `kill(o)` in a turn, without exit transitions: tasks are cancelled, `disappear` runs, timers and `fetch` end, layers close, and the last listener of the document goes with the last instance. The values stay in the element. Put in again, it is a new instance with these values and a fresh `state`. The specification says that already; only the microtask has to be added to it.
- **Strict mode** of React runs each effect [once more with its cleanup](https://react.dev/reference/react/StrictMode), but doesn't take the element out of the page. So Mosaic sees nothing of it, if `react.js` keeps two rules: its effects only set values and listeners, and never make or end an instance.
- **`<Activity>` and `Suspense`** hide with `display: none`. The element stays, and so do its tasks, as [React says](https://react.dev/reference/react/Activity) of all DOM. A component that shouldn't go on gets a property for that.
- **A stop** (`panic`, a wrong index) ends the whole bundle: `now._busy` stays set, and all of its parts keep the last picture, without the layers, which nobody could close. The page goes on. Each element of the bundle gets an event `error` with code and message, so that a page can put something else there. `on stop` of the `app` works as today.

**Text that is typed.** `onInput` in `field.js` undoes what the program hasn't taken when the handler returns. If the value goes through React, it comes back later: React gives updates from events with unknown names [the usual priority](https://github.com/facebook/react/blob/main/packages/react-dom-bindings/src/events/ReactDOMEventListener.js), not that of typing. The field would show the old text for a moment, and could lose a key. So for events that come from typing, `react.js` calls the handler in [`flushSync`](https://react.dev/reference/react-dom/flushSync). The new value is there in the same turn then, before anything is undone. That belongs to step 5. Until then, the guide says to keep the text in a `state`, and to tell the page.

## 7 Services

The services of a bundle are made once, when the first part needs them, and belong to `top`, as today.

| Service | In a part |
|---|---|
| `clock`, `random`, `clipboard`, `share`, `notifications`, `system`, `log`, `toasts` | work as in a page |
| `http` | works. An address that begins with `/` is one of the page. Routes of the `app` that are files aren't there |
| `storage` | works, with the name of the package before each key |
| `files` | refused in step 1. It needs the same name in front of each path |
| `player`, `sounds`, `microphone`, `camera`, `speech` | work. They belong to the program, which goes on without an element, so they rest while no element is in the page that uses them: a player is paused, the rest ends. The keys for media are given back too |
| `focus`, `window` | work. `window.close()` does nothing |
| `router` | not without one from outside: ``export.service`: `Shelf` uses `router`, and a part has no address of its own`` |

**From inside**, the `app` of a library can give services: `app Books { provide http = ShopHttp() }`, where `ShopHttp` calls a file with `extern js "./shop.js"`. That needs nothing new.

**From outside**, `index.js` has a function `provide`, for `http`, `storage` and `router`. It has to be called before the first part appears, and throws after that:

```js
import { provide } from "books";

provide({
  http: request => shopFetch(request),              // gives what `fetch` gives
  storage: { get, set, remove },
  router: { path: () => location.pathname, go: (path, how) => navigate(path, how), listen },
});
```

`router` turns `push`, `replace` and `back` into calls of `go`, and `listen` tells of new places. A link then goes through `go`, so that the router of React doesn't load the page anew. Without `provide`, a link with an `href` is an ordinary link. Services of the program itself can't be given from outside: a property or an event does the same, and is typed.

## 8 Steps

Lines are estimates from the size of similar code, with tests apart.

| Step | What somebody has then | Code | Tests |
|---|---|---:|---:|
| 1, built | An element with values and events in any page, also in React 19, Vue and Svelte | 1,250 lines Rust, 225 JavaScript | 900 |
| 2 | `books/react` with types, children and slots | 450 Rust, 60 JavaScript | 300 |
| 3, built | Dialogs, menus, tooltips, `focus.back`, messages, `Font.measure`, lazy lists | 100 Rust, 150 JavaScript | 400 |
| 4 | Dark and light, themes, direction and language of each part; pictures and fonts | 350 Rust, 120 JavaScript | 300 |
| 5 | Fields in forms of the page, and text that belongs to React | 100 Rust, 90 JavaScript | 200 |
| 6 | `provide` for `http`, `storage` and `router` | 250 Rust, 80 JavaScript | 200 |
| 7 | The first screen in the HTML of a page that is built beforehand | 300 Rust, 40 JavaScript | 150 |

**Step 1, the element.**

- `src/parts.rs`: `Parts::of` takes the program after `mono` and the paths of the exported components. It finds all names, says what can't cross, and writes `index.d.ts`. `Entry::Parts(Parts)` makes `index.js` without a page.
- `code/view/guest.rs`: `Gen::elements` writes `startParts({ … })` and for each component a `define(tag, make, usual, properties, events)`. `taker` and `give` of `externs.rs` make the code for the values, `props_outside` that for the defaults.
- **No proof trusts a property.** `MonoOptions::roots` marks the components as exported, which `opt` and `proofs` take for "any value of its type". In the generator, `Entry::open` names them: their properties can change at any time (`Facts`), and a default that reads others is always computed (`follow_defaults`), because a page can give a property and take it back.
- `runtime/src/part.js`, `GUEST`, the table of words, and `Options::is_part` in `css/mod.rs` for `m-body` and `.root`.
- `mosaic_tools`: `build/web_library.rs` beside `library.rs`, called by `as_library` for `web`.
- Dark follows `color-scheme` of `<html>`, once for the bundle. Everything of steps 3 to 6 is refused: `LATER` in `guest.rs` has a line for each thing, with the functions of the runtime that programs only ask for because of it. Its test reads the runtime and asks about each function that touches the page and isn't known yet.
- *Tests:* `runtime/tests/part.page.js` for the life of an element, presses, the focus and keys, dark, a stop, and a thousand parts that come and go. `tests/parts.rs` for a whole package from the program to the browser: every type in and out, a hostile page (`* { all: unset }`, `button { color: red }`, `--n: 7`) in which it has to look the same as in a plain one, an index that comes from a property, and each refusal with its place.

**Step 2, React.** `react.js` and both `.d.ts` files are texts from one list of properties and events. `<slot>` is a new form of the view `children` of an outermost component in `code/view/plan`. If the program shows `children` in a `for`, the build refuses it, because a slot shows its nodes only once. Exported functions become typed exports of `index.js` through `Entry::Functions`, nearly for free. *Tests:* `embedded.py react` builds the guide with Vite today; it gets the same component as a part, in strict mode, with children that change, a list in a new order and `tsc --noEmit` over a file with right and wrong uses. The guide then begins with the part and keeps the frame as the second way.

**Step 3, what leaves the root.** The rows about layers, focus, live regions, ruler and scrolling in section 4. *Tests:* I had planned to run `layer.page.js` and `ruler.page.js` a second time inside of a root. But they ask `document` for everything, and what differs in a part is the page around it, which they don't have. So `part.page.js` has tests of its own for that, and `tests/parts/layers.mos` is a package with the dialogs, menus and tooltips of the library, in a page that cuts off, that has styles for everything, that has no `<!doctype>`, and that shows dialogs of its own.

**Step 4, surroundings.** `dark`, `direction` and the theme in the scope of the instance, `theme=` on the element. Addresses of pictures are `new URL("assets/…", import.meta.url)` with the text written out: bundlers only [take files along that they find so](https://vite.dev/guide/assets). In the sheet they are put in when it is made, because Chrome doesn't know `baseURL` for such sheets. *Tests:* pictures of the same component in a page that is light, dark, from right to left and both at once, compared with the page of today.

**Step 5, forms.** `ElementInternals`, `flushSync`, `reset`, `disabled` from a `<fieldset>`. *Tests:* `FormData` of a form with parts in it, and typing in the middle of a text that React keeps, also with an input method through the protocol of Chromium.

**Step 6, services.** `provide`, and the refusal of `router` without it. *Tests:* a program with a router of React around two parts.

**Step 7, the first screen.** `first/` runs the script while building and could write `<template shadowrootmode="open">` for given values. It helps pages that are built beforehand. It doesn't help a server that knows the values only when it is asked: this would need a second generator that writes texts. React doesn't write or take over such templates by itself. I would build it only when somebody asks.

**Normal pages.** Nothing changes, and this can be tested: with each step, all programs in `examples` and all goldens are built before and after, and every file has to be the same byte for byte. Where a line can't be written so, it isn't written.

**Work on the same files.** `local/view-names` changes how `let`s are made in `code/view/component.rs`, `values.rs` and `mod.rs`. Parts only call `component_maker` and `props_outside` there, so both can go on at once. `local/carry` changes `onDrop` in `event.js`, `state.js`, `hands.js`, `css/finish.rs` and `css/selector.rs`, in other lines than parts. But carrying views in JavaScript is still to come, with a picture that follows the pointer, scrolling at edges and the view under a point: all of it goes across the whole page. It should be written with `document.elementFromPoint` and `document.body.append`, exactly as in the table of section 4, and then it works in parts too. Step 1 is best begun after both have been taken in.

**In the specification**, chapter 18 gets: the microtask before an instance is removed, `View` properties as slots, the names that are refused, `theme`, the event `error`, `provide`, and `export.service`.

## 9 Questions

1. **Is a shadow root the only way?** Some want to change single views from outside with their own CSS. *Recommendation: yes, only this.* Properties and themes are what a component offers, and everything else would be a promise about names inside.
2. **May a page change colors of a part?** Tokens could be set as `--books-accent`. *Recommendation: not now.* The theme of the library counts, and `theme` chooses light or dark. It can be added without breaking anything.
3. **Does a part follow the page or the system for dark mode?** *Recommendation: the page*, by `color-scheme`. It differs from windows, but light text on a white page is worse.
4. **Which React?** *Recommendation: 19 and newer.* It has been there since December 2024. Version 18 can use the element with a `ref`.
5. **Does the frame stay in the guide?** *Recommendation: yes, as the second way*, for programs that need a router or `pixel`, and for complete separation.

## 10 Not known

**Tried before step 1**, with a page by hand in Chromium 161, Firefox 162 and WebKit 27.2. All three do the same, and what this document says holds:

- Without a captured pointer, a press that begins in a part and ends outside gives the root no `pointerup`, only the document hears it. With one, the root hears everything until the end.
- When the pointer or the focus goes from one view to another in the same root, `relatedTarget` is that view. When it leaves, it is the element of the page.
- `popover` in a root is above a page that clips, moves and contains the element, and a wall under it takes the presses of the whole page.
- A `Content-Security-Policy` of `style-src 'self'` leaves the sheet of a root alone.
- A part in an element with a height gets it, and one without is as high as its content.
- The tag `<meta name="color-scheme">` doesn't show in the computed value of `<html>`. This document didn't know that.

**Still not known:**

- Whether screen readers say what appears in a live region inside of a shadow root. I found no test of it, neither for nor against.
- With `require-trusted-types-for`, `innerHTML` in `template` needs a policy of its own.
- How long a page needs for a thousand instances, and how much memory.
- How a part does in Svelte if its script comes after Svelte has made the element. Svelte sets fields that the element has, and otherwise [attributes](https://github.com/sveltejs/svelte/blob/main/packages/svelte/src/internal/client/dom/elements/attributes.js), which can't hold lists.

**Sources**, read in December 2026: [React 19](https://react.dev/blog/2024/12/05/react-19) (custom elements, `ref`), [React 19.3](https://react.dev/blog/2026/09/09/react-19-3), the newest one, [React components](https://react.dev/reference/react-dom/components), [StrictMode](https://react.dev/reference/react/StrictMode), [Activity](https://react.dev/reference/react/Activity), [flushSync](https://react.dev/reference/react-dom/flushSync), [Vue and web components](https://vuejs.org/guide/extras/web-components.html), [Svelte: custom elements](https://svelte.dev/docs/svelte/custom-elements), [HTML: custom elements](https://html.spec.whatwg.org/multipage/custom-elements.html), [DOM: dispatching events](https://dom.spec.whatwg.org/#concept-event-dispatch), [names in CSS and shadow roots](https://developer.chrome.com/docs/css-ui/css-names), [declarative shadow DOM](https://web.dev/articles/declarative-shadow-dom), [`baseURL` of sheets](https://groups.google.com/a/chromium.org/g/blink-dev/c/LQfrYpDWkfs).
