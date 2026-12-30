# The runtime for the web

The JavaScript that generated programs are made of, and how generated code uses it. The order of effects comes from [runtime.md](../../../docs/design/runtime.md), HTML and CSS are in [CSS.md](CSS.md), and `examples/` has four programs written by hand as the generator should write them.

```
names.js      modules, parts of the program, which property names may be shortened
src/*.js      ES modules, without anything that runs when they are loaded
reset.css     rules for the browser's own elements
build.mjs     builds examples: does what the generator will do, with the bundler that bench/web has
examples/     hello, counter, rows, todo: .mos, app.js, app.css, index.html, parts.json (parts that are used), bench.json (selectors for bench/web)
tests/        node tests/run.mjs [part of a file name] [part of a test name]
dom/          a small DOM for test blocks in Node: see the README of the crate
```

Eight modules have no section below, only comments: `part.js` makes components into elements for other pages, only with the part `GUEST`, `files.js` has parts of files, folders, and what the person gives to the page, `again.js` hands the state of a page to the one that takes its place after a change, only in `mosaic run`, `locale.js` writes numbers, dates, units and lists in the language of somebody, `style.js` writes values of styles that the program computes, `extern.js` calls foreign functions, `test.js` has what the code of tests needs, `outside.js` what services do in tests, where nothing is outside.

`node build.mjs` writes the examples into `bench/web/apps/mosaic`. `cd bench/web; node run.mjs --no-build --out <folder> --variants mosaic,vanilla` checks and measures them.

1. [Putting a program together](#1-putting-a-program-together)
2. [Components](#2-components)
3. [Nodes](#3-nodes)
4. [Blocks](#4-blocks)
5. [Values](#5-values)
6. [Ownership](#6-ownership)
7. [Tasks, `watch`, `async computed`](#7-tasks-watch-async-computed)
8. [Contexts, services, surroundings, sizes](#8-contexts-services-surroundings-sizes)
9. [Events](#9-events)
10. [Focus, keys, text fields](#10-focus-keys-text-fields)
11. [Layers](#11-layers)
12. [Motion](#12-motion)
13. [Scroll, `lazy`, `layout`, `draw`](#13-scroll-lazy-layout-draw)
14. [Links and the router](#14-links-and-the-router)
15. [Platform services](#15-platform-services)
16. [The first screen](#16-the-first-screen)
17. [What it costs](#17-what-it-costs)

## 1. Putting a program together

*Statements.* Each `export`, and each `const` or `function` that only its own module uses, is one statement that needs only the names in it. Take those that generated code uses, and what they use in turn. All names are different, so everything goes into one scope. The order of the modules in `names.js` works.

*Fields.* A line that ends in `//?$name` makes a field of an event, and one that ends in `//?$_name` a fact about the window. The code generator removes it if the program never names that field.

*Parts.* A line that ends in `//?PART` belongs to the program only if it uses that part. Remove the others before looking for used names. `names.js` says when a part is used. Some parts follow from others: `SETTLE` from `WATCH`, `ASYNC` and `OFF`; `LOOP` and `ENDS` from those, `TASKS` and `disappear`; `PRESS` from `DRAG`, `CLAIM`, `HOLD` and `LOST`; `AFTER` from `MOUNT`, `FIRST`, `LAYER` and `FOCUS`; `FIRST` from `LAYER` and `SIZE`; `EXIT` from `DEEP`; `STAGE` from `DEEP` and `PLACES`; `LAYER` from `STACK` and `MODAL`; `STACK` from `LAYER` with `GUEST`; `STACK` from `DISMISS`; `DISMISS` from `MODAL`; `FRESH` from `AGAIN`; `ENTER` from `STAGE`; `SHOW` from `ENTER`, `SHARED` and `LAYER`; `MOUNT` and `TASKS` from `PARK`; `UNDO` from `LAYER`, `SHARED`, `STATE` and views of a platform; `SCOPE` from `THEME`; `WATCH` from `ROUTER` with `followHistory`; `LINK` from `ROUTER` and `OPENS`.

*Words.* With `GUEST`, components live in shadow roots, about which a document knows little. Some words in the middle of lines are others then, such as `document.activeElement`: `names.js` and `runtime.rs` have the table, `part.js` what they become. So write `document.activeElement` and `document.addEventListener(type, …)` as everywhere else. What looks at the whole page has to be known to the test in `src/code/view/guest.rs`.
Any other line is always valid, whichever parts are left out.

*Constants.* `ALL` is the sum of `VIEWS` (1), `WATCHES` (2, with `WATCH`) and `ASYNCS` (4, with `ASYNC`). Write in constants that are used once or are short.

*Names.* Properties that begin with `_` (the runtime's) or `$` (fields of structs, members of services) get short names, the most used first, and the same ones in the runtime and in generated code: one letter, then two. Everything else belongs to the browser. No short name may be one of `reserved`, because `_click` and others are put on elements, lists, sets and maps, and these have `id`, `at`, `cx` and more of their own. `_x` and `$x` are never names of variables. Letters in the order in which variables get them make the result about 1% smaller.

*Start.* Generated code ends with listeners for what the program uses, then one of these three:

```js
on('click', onClick);
turn(App, top);                                    // App finds its nodes in the page
run(App, document.body);                           // or it makes them
runAdopted(App, document.body);                    // or finds them in the order in which it makes them, see 16
```

Before the first one, a program with the part `ENTER` (it has `enter`, `exit` or `animate`) has `freshNodes().add(document)`: what is there from the start, or is added before the first frame, doesn't enter. It also makes the observer that starts all motion before those of lists, which have to come after it. `run` and `runAdopted` do this themselves. Nothing else needs it: not `shared`, and not layers without transitions.

| Used by the program | Listeners |
|---|---|
| `click`, and with the part `LINK` also `href` | `on('click', onClick)`, and `keydown` `onRepeat` if the program has no `onKeyDown` |
| `double_click` | `on('dblclick', onDoubleClick)` |
| `context_menu`, `long_press` | `on('contextmenu', onContextMenu)`, and those of the next line |
| `pointer_…`, `drag`, gestures | `on('pointerdown', onPointerDown)`, `pointermove` `onPointerMove`, `pointerup` `onPointerUp`, `pointercancel` `onPointerCancel` |
| `carry`, `grip` | those of `click`, `key`, `context_menu` and `pointer_…`, `on('mousedown', onMouseDown)`, `on('dragstart', onDragStart)` |
| `hover` | `pointerover` `onPointerOver`, `pointerout` `onPointerOut` |
| `focus`, `blur` | `focusin` `onFocusIn`, `focusout` `onFocusOut` |
| `key`, `submit`, `focus_group`, layers, `increment`, a `click` on something that isn't a `<button>` | `keydown` `onKeyDown` |
| `command`, `commands` | `keydown` `onCommandKey`, `mousedown` `onCommandPress`, after those of `key` and `focus.to` |
| `key_up` | `keyup` `onKeyUp`, `focusin` and `focusout` `onKeysMoved`, after those of `focus`, and `addEventListener('blur', onWindowLeft)` |
| `paste` | `paste` `onPaste` |
| `focus_group` | `focusin` `onGroupFocus`, after that of `focus` |
| `focus.to`, `focus.clear` | `mousedown` `onMouseDown`, `pointerdown` `onPointerDown` |
| `TextInput` | `input` `onInput`, `compositionend` `onComposed`, and with a `selection` `selectionchange` `onSelect` |
| layers at `.caret` | `mousedown` `onCommandPress`, once also with commands |
| fields, and something in a list that has `selected` | `focusin` `sayChosen` |
| layers with `dismiss` or `.pointer` | `document.addEventListener('pointerdown', onPointed, true)`, `document.addEventListener('click', onClickOutside, true)` |
| layers | `addEventListener('resize', placeLayers)` |
| `hover_only` | `onHint` for `pointerover pointerout pointerdown focusin focusout` |
| `animate` with a spring | `transitionrun` `onTransition` |

Several listeners for one type run in the order in which they were added.

Those for `pointerover` also begin `noteMouse`: after each frame in which something has changed, `lookUnder` asks what is under a mouse that stays where it is, and sends `pointerout` and `pointerover` if it is something else. Chrome does so only after scrolling. `:hover` in style sheets can't be told, and follows with the next movement.

## 2. Components

A component is a function that gets its owner and its properties, and gives an *instance*. Cells are local variables.

```js
const Stepper = (up, step, change) => {            // property step, event change
  const o = child(up);
  let count = 0;                                   // cell 2; step is cell 1
  const n0 = o._n = Stepper$t(), t0 = n0.firstChild.firstChild;
  n0.lastChild._click = () => {
    count = add(count, step);
    mark(o, 2);
    emit(o, change, count);
  };
  o._p = v => changed(o, step !== (step = v) ? 1 : 0);
  (o._u = d => { if (d & 2) t0.data = count })(-1);
  return o;
};
```

- Each cell has a bit, 31 at most. If there are more, let cells share bits that are read by the same things.
- `mark(o, bits)`: cells were assigned. Not to be called when the value stayed the same, if that is cheap to know. In constructors and `_u` nothing is marked.
- `o._u(d, v)`: brings the views up to date for the changed cells `d`. The first call, by the component itself, has -1: all bits are set, and blocks know that they are new. Write the updates in the order of the source. `d & bits` groups pieces with equal dependencies.
- `o._p(…)`: sets the properties, only from the user's `_u`, where the component stands among the updates. It compares each with the old one, by the type's `same`, and calls `changed(o, bits)`, which updates the instance right away. Events aren't compared: they are set once, and close over the user's variables. If an event is an expression that changes, set the variable without a bit.
- `o._n` is the first node and `o._e` the last one, if that is another. A component whose first node can change begins with a comment: `<!---->`.
- Shorter forms where they are possible: a component that is used once is written into its user, with its cells as cells of the user. One without state, effects and blocks needs no instance: it returns `{ _n, _p }`.
- `emit(o, f, …)` sends an event of the component, and does nothing if the instance is removed or nobody listens. In handlers of nodes `f?.(…)` is enough, because removed nodes get no events.

*Computed.* One that only views read is a variable that `_u` sets before its users, under the bits it depends on. One that is cheap is a function. Otherwise `const total = memo(o, bits, () => …)`, and `total()` gives the value. A computed that a computed reads adds its bits to the reader's.

*`let` in a block.* A variable that `_u` sets before its users, under the bits it depends on. If its code could stop the program, and no view is certain to read it whenever the block is made or updated, it is a function: `const share = () => div(10, sub(n, 3))`, or `const person = whenAsked(() => item(people, i))` with `if (d & 3) person(true)` in `_u`, which forgets the value. So the program goes on if nobody asks.

*Lifetime.* In this order in the constructor: cells and `follow`s, `load`s, `startLoads(o)`, which notes them for the next round, `watchSize`, `mount`s, views, `watch`es.

```js
mount(o, () => …);                                 // `mount { … }` without `await` and `defer`
mount(o, () => start(o, function* () {             // with them
  try { …; yield parked } finally { stop() }       // `defer stop()`: `parked` keeps it until the instance is removed
}()));
mount(b, () => …, n1);                             // `appear` of the view n1; o instead of b outside of a block
mount(b, () => gone(b, () => …), n1);              // `disappear`: only a view that has appeared can
```

`kill(o)` removes an instance, inside first. Blocks do it, never generated code. What the program does then runs when the views are up to date (`endRemoved`), in the same order, and in each instance: tasks, the latest first, then `gone`s, the last first, then parked `defer`s. `undo(o, f)` is for what has to be taken back at once, and `f` runs no code of the program.

*Order.* Parts of views that are marked update from the outside in, in the order of the tree. With the part `ORDER`, a component that is out of date is updated just before something that comes after it in the source is made, updated or removed. Only effects can tell the difference, so programs that have none in views leave it out. With it, `_u` has to

- call `upTo(x, d)` before it computes anything for a place, a component or a `provide`, because what comes before may still change cells: `if (d & 6) upTo(r, d), choose(r, busy ? 0 : 1, d)`,
- compute conditions, items and properties only if one of their own cells is in `d`, and otherwise use the last value: `choose(r, d & 2 ? v0 = busy ? 0 : 1 : v0, d)`.

`tests/order.page.js` compiles random programs in this way, and compares them with the specification's model.

## 3. Nodes

```js
const Stepper$t = template('<div class="m R a"><p class=m> </p><button class=m>More</button></div>');
const Two$t = template('<p>a</p><p>b</p>', true);  // several nodes: gives a fragment
```

- Write no spaces between tags. A text that changes has a space as its text, so that there is a text node.
- Find nodes with `firstChild`, `lastChild`, `nextSibling`, `previousSibling` from the nearest one that has a name, before anything is inserted.
- `t.data = value` for text; a number or string needs no conversion. A `float` or dimension in a text is `'' + v`, with its unit; a `bool` needs one.
- Attributes with a DOM property: `n.disabled = v`, `n.ariaLabel = v`, `n.id = v`; others `setAttribute`. A `bool` starts as `false` in the template and has a copy: `if (v0 !== (v0 = count === 0)) n1.disabled = v0`. The same for strings whose computation is cheaper than the DOM.
- `const at = put(parent, instance, at)`: puts a component before the node `at` of the template (`null`: at the end), and gives the node to go on from. `undefined` instead of `null` works too.
- A block or component with several nodes: `const f = X$t(), n0 = b._n = f.firstChild, …; b._e = f.lastChild`.

## 4. Blocks

A *place* is where blocks appear. A *block* is an owner like an instance, made by a function `make(b, v, i)` that sets `b._n`, `b._e` if there are several nodes, and `b._u = (d, v, i) => …`. A maker that has something to do in `_u` runs it at its end with -1.

```js
const r0 = spot(o, n3, undefined, [makeA, makeB]);          // before the node n3
const r1 = spot(o, undefined, n4, makeItem, 2);             // everything in n4: no marker needed, and clearing is faster
```

`spot(up, at, parent, make, uses, key)`: `up` is the owner, or 0 if nothing in the blocks marks, waits, follows, or has something to do when it is removed. Several places in one element: each has its marker, the node of the template that follows, or `<!---->`.

| Source | In `_u` |
|---|---|
| `if c { A } else { B }` | `choose(r, c ? 0 : 1, d)`. Without `else`, any number that has no maker |
| `if let x = f() { … }`, `match` | `choose(r, which, d, value)`; the maker gets the value, and `b._u(d, value)` the new one |
| `for x in items { … }` | `each(r, items, d)` |
| `for x in items key x.id { … }` | `eachKeyed(r, items, d)`, with `x => x.$id` as `key`, or a text for keys of other types |
| `children`, a slot | `show(r, view, d)` |

They are called whenever something in the condition, the items, or the contents of the blocks has changed; what doesn't need an update costs a comparison. In the constructor `d` is -1.

- `uses` of a loop are the bits of the cells that its contents depend on besides the item, and not those of the list. Only if the items may be changed in place (section 6), add the bit of the list. If the loop uses the position, use -1.
- If no bit of the list is in `d`, `eachBlock(r, d)` is enough.
- In a block, compare fields to find out what to do: `if (row.$label !== v.$label) t0.data = v.$label; row = v`. An item that may be changed in place is the same object before and after, so compare with what was shown: `if (v0 !== (v0 = v.$label)) t0.data = v0`.
- What a block's handlers read has to be a variable that `_u` sets.
- Places inside of a block see the names that it binds as cells with a bit of their own, which its `_u` adds to `d` when the value is new: `b._u = (d, v) => { if (row !== v) row = v, d |= 256; if (d & 257) choose(r0, …, d) }`.

*Views as values.* `View` arguments are made by the user of the component and shown by the component:

```js
const children = view((b, v) => { b._n = … });              // owned by the user: closes over its cells
const c = Panel(o, children);                               // Panel: show(spot(c, undefined, n1), children, -1)
o._u = d => { if (d & 2) refresh(children, d); c._p(open) };   // the contents depend on cell 2 of the user
```

`refresh` marks the blocks that are shown. They are updated where they stand, if they are still there. Slots with parameters: `show(r, viewWith(v, args), d)`; `args` is new only when a parameter has changed. `none` is `undefined`.

## 5. Values

| Mosaic | JavaScript |
|---|---|
| `int` and smaller | number, never -0. `add sub mul div rem neg shl shr`; the check can go where ranges show that it can't fail. Smaller types: `fit(a + b, 0, 255)`, `wrapSigned` |
| `int64`, `uint64`, `ByteSize` | BigInt. `int64(a + b)`, `uint64(a * b)`, `div64 rem64 shl64 shr64`, `toInt` |
| `float`, `px`, `deg`, `Ratio`, … | number. `round floor ceil truncate` to `int`, `intFrom`, `fixed`, `percent`, `float32Text`, `parseFloat64` |
| `Duration`, `Instant` | number of ms |
| `bool`, `string` | the same. `count slice indexOf split replace trim compareText …`. `==` is `===`, `<` is `compareText(a, b) < 0`, or `<` if one side is a constant without characters above U+FFFF |
| `char` | the number of the character |
| `T?` | `undefined` or the value; for `T??` `{ _v }` around the inner one |
| `struct` | object with fields `$name`, always created with the same fields in the same order |
| `enum` without payloads | number of the case |
| other enums | `{ _tag, _0, _1, … }`. `Result` has the cases 0 `ok` and 1 `err`; `Load` 0 `loading`, 1 `failed`, 2 `ready` |
| tuple | array |
| `Bytes`, which is `List<uint8>` | `Uint8Array`, see [Bytes](#bytes) |
| other `List`, `Map`, `Set` | `Array`, `Map`, `Set`. Keys that aren't primitive: `getBy setBy removeBy keysBy valuesBy insertBy setFrom` with a function that makes a text of a key, the same for equal ones. |
| `Color` | number `0xrrggbbaa`; `hex mix covered contrast oklch …` |
| functions, events | functions |

`==` and `watch` use a function for each type: `===`, `sameNumber`, `(a, b) => sameList(a, b, sameItem)`, `(a, b) => a === b || a.$id === b.$id && …`. `===` comes first, as it is mostly enough.

`stop(code, message)` ends the program with an exception that nothing catches; after it no turn runs. `atStop(f)` is for `on stop` of the app: `f({ $code, $message, $place })` runs once, as soon as the page hears of the exception, and `$place` is empty. `at(list, i)` checks an index, `item(list, i)` reads.

*JSON.* Per type a function that writes and one that reads `(v, path)`, as in `examples/todo/app.js`: `writeTodo`, `readTodo`, and `decode(text, readTodo)`, which gives a `Result`. `tests/value.node.mjs` has them for every kind of type.

| Mosaic | Writes | Reads |
|---|---|---|
| `bool` | `'' + v` | `expect(v, path, false)` |
| `int` and smaller; 64 bits | `'' + v` | `readInt(v, path, 0, 255)`; `readInt64(v, path, 0n, 255n)` |
| `float`, dimensions | `writeNumber`, `writeFloat32` | `readNumber`, with `Math.fround` for `float32` |
| `string`, `char`, `Color` | `writeText(v)`, of `String.fromCodePoint(v)`, of `hex(v)` | `readString`, `readChar`, `parseColor(readString(v, path)) ?? bad(path, '…')` |
| `T?` | `v === undefined ? 'null' : …` | `readOptional(read)` |
| tuple; `List`, `Set` | `'[' + … + ']'`; `writeList(v, write)` | `readPart(v, path, 0, read)`; `readList(v, path, read)` |
| `Map` | `writeMap(v, write, nameOfKey)` | `readMap(v, path, read, readKey)`; keys that are text need neither |
| struct | text, or `writeFields('"a":' + …, v.$b !== undefined && '"b":' + …)` if fields can be `none` | `readFields(v, path, [['a', readA], ['b', readB, () => other]])`, a list of values. `other` is the default, or `() => undefined` for an optional |
| struct with a `Rest` | the same, with `writeRest(v.$rest.$values, ['a', 'b'])` as the last one | `readFieldsAndRest(v, path, [['a', readA], …])`: the values of the fields without the `Rest`, and then its map |
| enum | the name, or `'{"name":' + … + '}'` | `readCase(v, path, names)`; `readVariant(v, path, names, [, readSecond])` with a function for each case that has parts |

A refinement type reads its base and then checks: `bad(path, message)` gives up. `encode` with `pretty` is `pretty(text)`. For a type that can contain itself it is `limited(text)`, which stops the program at more than 1,000 levels.

### Bytes

A `Uint8Array` takes a tenth of the memory of an array, is copied ten times faster, and goes to a worker, a file or `fetch` as it is. It can't grow, so `src/bytes.js` has two ways to make one longer. The generator chooses (`code/bytes.rs`):

```js
let out = noBytes, n = 0;                          // var out: Bytes = [], if a loop pushes to it and nothing else changes it in place
out = room(out, n), out[n++] = b;                  // out.push(b)
return cut(out, n);                                // return out. `out.count` is `n`, `out[i]` is `itemBefore(out, n, i)`

data = pushByte(data, 1, b);                       // data.push(b) everywhere else: cells, fields, parameters
data = insertByte(data, 1, b, i);                  // data.insert(b, at: i)
data = dropByte(ownList(data, 1), i);              // data.remove(at: i)
```

- In the first way the variable is the whole buffer, and `n` says how much of it counts. What `cut` gave stays as it is, because nothing before the end is written again. So such a variable must not be changed by index.
- In the second way the list is a view into a longer buffer, and each change of its length makes a new view, which takes the place of the old one. This takes about 50 ns, and an array about 10.
- A view may be shorter than its buffer. Whoever gives one to somebody who looks at `buffer`, or who may keep it, copies it first: foreign functions get `slice()`.
- **Lists of other numbers are arrays.** Reading them isn't faster as `Int32Array` or `Float64Array`, and making short ones takes several times longer: 20 numbers are copied in 31 ns as an array, and in about 280 as a typed one. Most lists of programs are short.

## 6. Ownership

Lists, maps, sets and structs are values: after `let b = a`, a change of `a` can't be seen in `b`. Copying at each assignment would be slow, copying at each change too. So a collection knows who may change it in place.

**The rule.** Each collection has an owner in `_own`: `1` stands for the slot (variable or cell) that it is in, and in a collection or struct the owner is the container itself. A collection may be changed in place if every step on the way to it, from the slot to it, has the owner that it should have. If not, that step is copied, the copy gets the right owner, and is put in its place. A new collection has no owner until its first change, which copies it.

*Before a change* generated code takes ownership along the path:

```js
rows = ownList(rows, 1);                           // rows.push(x)
rows.push(share(x));

v = ownList(v, 1);                                 // v[i].tags.push("a")
const t = v[i] = ownStruct(item(v, i), v), u = t.$tags = ownList(t.$tags, t);
u.push('a');

m = ownMap(m, 1);                                  // m[k].push(x), for a key that exists
const l = ownList(m.get(k), m);
m.set(k, l), l.push(share(x));
```

Evaluate what is on the right side and the indexes first, from left to right, then take ownership, then change. `ownList(x, w)` gives `x` itself if its owner is `w`, so after the first change of a turn, or ever, nothing is copied: 10,000 calls of `push` copy once.

*A second place.* When a value gets into a place besides the one it was read from, `share(x)` takes the owner away, so whoever changes it next copies. This is needed when a value that was read from a variable, a cell, a field or an item

- is assigned to another slot or put into a collection, a struct, a tuple, an enum or an optional,
- is captured by a function that lives longer than the statement: a lambda has the values from when it was made, except for members of the component, which it reads when it runs,
- is given to a property, a context, `emit`, or an argument that the called function stores,
- is remembered by a `watch` or an `async computed`,
- is looped over, or used by a call, while the code in the loop or call may change where it came from.

```js
b = share(a);                                      // var b = a
const before = share(l.$items()); l.$clear();      // let before = items; clear()
share(items).forEach((t, i) => { … items = ownList(items, 1); … });     // for t in items { items[i].done = true }
watch(o, () => share(items), save, sameItems);
```

`share` isn't needed

- when it is only read: views, loops and calls that can't change the source,
- for a new value: a literal, `filter`, `map`, `rows.concat(…)`,
- when a variable of the function itself isn't used afterwards and its value goes into **another slot** or is returned (`var made = []; …; return made`). Never for a parameter, the item of a loop, or a part of one: whoever called still has it,
- for something that was just removed from a collection and goes into a slot,
- for types without collections inside. Structs of ints and strings are never changed in place, see below, so they can be in many places.

It is needed for a value that goes **into a collection or struct**, even if its slot isn't used afterwards: as its owner is `1` or an old container, a later check could find that number by chance. `share` makes it nobody's.

*Out of a map and back.* `var list = m[k] ?? []`, `list.push(x)`, `m[k] = list` is a change of an entry in three steps. `mosaic_ir/src/entries.rs` finds those in which nobody can read `m` before the entry is written again. There the variable borrows the list, and gives it back:

```js
m = ownMap(m, 1);
list = lend(m.get(k), m) ?? [];                    // its owner was `m`, and is the slot now
list = ownList(list, 1), list.push(share(x));
m.set(k, keep(list, m));                           // and `m` again
```

*Many at once.* `slice`, `filter`, `concat`, `reversed`, `sorted` put the same items into a second list. If items are collections, or structs with collections that are changed in place, use `shareAll(items)` on them, unless the result replaces the only list that they were in: `rows = rows.filter(…)` needs nothing.

*Fields.* A struct is replaced when a field is assigned: `rows[i] = { $id: r.$id, $label: v }`. That costs one small object, and blocks see at once which items have changed. Only a type with a collection inside that is changed in place uses `ownStruct`, whose path would otherwise be copied each time. A loop over such items must look at all of them when the list has changed, as the objects stay the same: put the bit of the list into `uses`.

*Costs.* A list that a property of a child, a context or a `watch` also holds is copied once per turn in which it changes: for 10,000 items 5 µs, or 30 the first time. All other changes of one item cost the same for any length.

**What each step does**, for `state a = [[1], [2]]`:

| Program | JavaScript | Copied |
|---|---|---|
| `a[0].push(3)` | `a = ownList(a, 1); u = a[0] = ownList(a[0], a); u.push(3)` | `a` and `a[0]`: they are new |
| `a[0].push(4)` | the same | nothing |
| `b = a` | `b = share(a)` | nothing |
| `a[0].push(5)` | the same | `a`, because it has no owner. `a[0]`, because its owner is the old list, which is `b`'s now |
| `b[0].push(6)` | the same for `b` | `b`. Then `b[0]`: its owner is the old list, not the copy |
| `var x = a[1]`, `x.push(0)` | `x = share(a[1]); x = ownList(x, 1); x.push(0)` | `x` |
| `a[1] = b[0]` | `u = share(b[0]); a = ownList(a, 1); a[1] = u` | nothing |

`tests/ownership.node.mjs` makes random programs with nested lists, maps and structs, loops in loops that change what they go through, functions that change and return what they get, and captures, compiles them by these rules, and compares every value after every step with a model that copies everything. It also checks that changes of one item in a list of 10,000 copy nothing.

## 7. Tasks, `watch`, `async computed`

An `async func` is a generator function. `await f()` is `yield* f()`, or `yield* call(f())` if the program keeps tasks in variables and several can go on at once.

```js
const save = function* () {
  saving = true, mark(o, 1);
  try {
    const answer = yield* send(request);           // what `http.send(…)` waits for
    …
  } finally { saving = false, mark(o, 1) }         // defer
};
n0._click = () => start(o, save());                // async handlers and calls without await: a task of the instance
const t = start(o, save());                        // let t = spawn save()
yield* join(t);                                    // await t
yield* all([begin(o, f()), begin(o, g())]);        // await (f(), g())
yield* first(o, [() => load(1), () => load(2)]);   // await first(() => load(1), () => load(2)), from std.tasks
yield* mapAsync(o, items, x => load(x), 4);        // await items.map_async(load, at_once: 4)
yield* sleep(300); yield* frame();                 // clock.sleep, clock.frame
yield* work(() => sum(rows2));                     // await in_background(() => rows.sum())
```

- A task belongs to the instance `o`, whose removal cancels it, also when a handler or an `appear` in a block has started it. Cancelling runs `finally` from the inside out, at the `yield` where it waits.
- A function of a service is called as `start(service, …)`. If the program calls async function values without waiting, those of an instance are `owned(o, f)`, and the call is `startValue(o, f, …args)`: the task belongs to the instance of the function, or to `o` if it has none.
- A handler that doesn't wait is an ordinary function.
- `frame()` gives the time from the turn that called it to the next frame, never below 0. The turn after it has the time of that frame, also for `clock.now()`, and not the later one at which the browser runs it.
- `all` cancels its parts, the last one first, when whoever waits is cancelled. Tasks with names go on.
- `sleep` counts from the time at which the turn began, so timers of the same length that a turn starts end in the order in which they were started.
- `work` runs the function in a turn of its own, in place, after what else is due. It has everything that it reads: the compiler has made constants of it. [Workers](#workers) says which works run beside the page instead. In tests it is `testWork(clock, f)`, which asks the `TestClock` how long works take. `once(f)` works out a value at its first call.
- A new operation of the platform: `yield wait(done => { …; return () => { /* stop it */ } })` inside a `function*`. `done(value)` runs a turn. `settled(promise)` waits for a promise.
- What can be ready at once and must not run a turn: return without `yield`.

```js
const w0 = watch(o, () => query, () => start(o, search()), same);   // watch query { … }
const list = load(o, 4, true, () => query, () => find(query));      // async computed list = find(query)
startLoads(o);                                                      // right after the last `load`. They start when the views are up to date
```

- `watch(o, read, run, same)`: several values are an array, with a `same` for it. `run` gives the task if the block is async, which is cancelled when the value changes again, after the new value is remembered. `read` calls `share` for collections.
- `titled(o, read)`, for `page(title: …)`: `read` gives the title, or `unknown` as long as it needs a size. At the end of a turn in which a cell has changed, the page gets the title of the last instance in the order of the tree, or `titles._own` if none says one. The start of the program sets `titles._own`: a page that was written before has the title of its place.
- `load(o, bit, fallible, inputs, call, same, late, wraps)`: `list._v` is the `Load`, `list._last` the last ready value, `list._bit` its cell. `fallible` if the function gives a `Result`, and `wraps` if its value can be `none` itself. `reload(o, list)` is `list.reload()`.
- `late` is there if the call only computes: `then => after(250, then)`. Then a run that is outdated may go on for so long, and if it arrives, it sets `_last` before the next one begins.
- If something needs `self.width` or `self.height`, see section 8.

A `watch` whose value would stop the program is put off until nothing else is left to do in the turn, and so is an `async computed` with such an input or argument: the views may be about to remove them. That is the part `OFF`, for programs in which it can happen:

```js
watch(o, () => item(items, i), …);                                   // with `OFF`, it catches the stop of every `read` but the first
const a = load(o, 4, false, tried(own), () => look());               // an input that may have no value: `noValue` then
const b = load(o, 8, false, () => [i, tried(all)()], …,              // several, and one with a function that compares it
  (a, b) => a[0] === b[0] && orNone(sameList)(a[1], b[1]));
const c = withArgs(load(o, 16, false, () => i, () => measure(item(items, i))), () => [item(items, i)]);   // an argument that could stop the program
```

### Workers

```js
// app.js
let sum = yield* workApart(0, work, [rows]);       // await in_background(() => rows.sum()). `true` at the end if collections can be in collections
// work.js, a script of its own: functions that works reach, and what these need of the runtime
serveWorks([work]);
```

- `src/apart.js` is both sides. The generator says which works can leave (`code/apart.rs`): only data goes in and comes out, nothing of the page is reached, and there is something in it that can take a while. All others are `work(…)`. `app.js` has the functions too, because they run there if there can't be a worker.
- `work.js` is a classic script beside `app.js`, and is loaded when the first work begins. Its address ends with a number for what is in it. Both scripts have the same short names for properties, so a page must never work with the script of another version: the worker compares the number with its own and ends if it is another one.
- What goes in is made nobody's with `share`, as for all that keeps a value. Neither side changes it after that, so a copy can't be told from the original. `loosen` takes the owners out of values first, because the browser would copy them too.
- Lists with more than 1,000 items go in pieces of about 1 ms, also those in fields of structs and in tuples (`takeLong`), and the page does other things after 4 ms. A worker keeps these lists, and gets a number instead the next time. `crew._gone` tells it which ones it can forget.
- Pieces of lists of numbers are packed into an `Int32Array` or a `Float64Array`, which is handed over, and are arrays again on the other side. For floats the page needs a tenth of the time.
- `Bytes` go as one block: a copy is made and handed over, as somebody in the page may still have the original. The way back is the same.
- There are as many workers as processors but one, at least 2 and at most 8. They begin with the first work that finds none free, and end after 30 s without one.
- A worker that can't do something says `0`, whatever the reason. Then the work runs in the page, once more, and stops there with the right words at the right place. If a worker never begins (a policy, an old browser, no file), there are none from then on. Nobody is told.
- A cancelled work that runs may go on for a second, because another worker would need the lists again. Then its worker is ended.
- **Kernels with `impl gpu`** (`src/card.js`) go to the graphics card, with WebGPU, if the work runs in a worker and that is worth it. `over` is `if (mayCard(count)) result = onCard(kernel, args, count, one)`, or else the loop, and `app.js` only has the loop. `kernel` is a constant with the WGSL of `mosaic_shader`, and functions that write the words of an item and make a value of them.
- A work can't wait for the card in the middle, so it does what it does for pieces of loops: it is left, and runs once more when the card has made the list. `_made` has all lists so far, and it gets the very same ones, which nobody owns, so nothing is copied. A kernel in a lambda works in the same way.
- The first items run here, for 4 ms at most, to see how long one takes. The card gets the list if the others would take longer than it does with everything: 150 ms to open it, what the kernel took there the last time (0.1 µs for each item before that is known), and all that the work has done so far, which runs again. So a work with much between its kernels stays here.
- The card keeps the lists it has sent and got until the work ends, up to 256 MB. All lists of `_made` together have at most 30 million items; what comes after that stays here.
- An item that stops, no memory, a lost card, no WebGPU or one that is only software: the processor does it. After a card has done something, the loops of that work aren't cut into pieces any more, because other workers would need the same lists.

**Pieces.** Several workers do one long loop together if it only makes a list. The generator writes both ways:

```js
// work.js
if (mayCut(7, rows.length)) out = out.concat(inPieces(7, flags, 0, rows.length, [rows], piece));
else for (const row of rows) out.push(…);
```

- `inPieces` does the first items at once, for up to 4 ms. That says how long the others will take. If sending them would save time, it throws `cutting`, and the worker tells the page what the loop needs. The page makes up to four pieces for each worker (`splitWork`).
- When all pieces are there, the page joins them if the loop is the whole work. If not, the work runs once more, and `mayCut` and `inPieces` count the loops: those that are done give their list at once. So what stands before a loop runs again, and `inPieces` takes that time into account.
- A worker remembers how long an item of a loop took. One that takes less than 10 ms altogether isn't tried again.
- If a piece stops or can't run, all others are dropped, and the work runs in the page. So the first stop counts, and the lines before it come first.
- Of a list that the loop goes through, each worker gets only its parts, and `crew._cuts` keeps these, so that they are the same lists the next time. Whatever else the loop reads goes to each worker once.
- `app.js` has the loops only as they were (`uncut`). Lines with `//?CUT` are only there if a work of the program has such a loop.
- Only finished pages have pieces. In development `map` is a call with a function, and a function can't go to a worker.
- With `Workers::Cut`, tests cut every loop that can be cut, however short it is.

## 8. Contexts, services, surroundings, sizes

An owner that *follows* something has a bit of its own for it.

```js
const holder = provide(b, 'level', level);         // provide level = level { … }: b is the block with the contents
o._u = d => { if (d & 1) setContext(holder, level) };
const at = follow(o, o._scope.level || none, 1, 8);   // use level: `at._v`. `none` is { _v: <default> }
```

```js
const todos = up => { const o = child(up); let items = []; o.$items = () => items; o.$add = …; return o };
const l = follow(o, service(o, 'todos', todos), 1 | 2, 4);          // cells 1 and 2 of the service are bit 4 here
serve(b, { bank: up => TestBank(up) });            // provide bank = TestBank() { … }
serve(top, { bank: App$bank });                    // `app`, and `with` in tests, before the program is made
```

- A service is an instance without views. Its members are functions on it: `$name()` reads, others act. Those that nobody uses from outside stay local.
- One that is only called, not read, needs `service(…)` without `follow`.
- It is made when it is first asked for.

`follow(o, surroundings(), mask, bit)` follows `window.width` 1, `window.height` 2, `dark` 4, `reduced_motion` 8, `direction` 16, `can_hover` 32. The values are `around._width`, `_height`, `_dark`, `_less`, `_mirrored`, `_hovers`. Prefer CSS.

`const s = follow(o, sightOf(o), mask, bit)` follows `window.visible` 1 and `window.active` 2, which are `s._visible` and `s._active`. A service follows `lookOut()` instead: in tests there can be several windows, and it hears whether it is so for any of them. In a page both are the same, by `visibilitychange`, `focus` and `blur`. In a tab in the background nothing is visible, and what isn't visible isn't active. While an `<iframe>` in the page has the focus, the page doesn't have it.

*Sizes of texts.* `Font.measure` is `textSize(text, font, width, most)` of `ruler.js`, with `undefined` for no width and 0 for no limit. The page lays the text out in an element that nobody sees, so the size is that of the `Text` that will be there; a canvas shapes words one by one and gives others. The last 4096 answers are kept, and 8192 at most. A new one takes about 0.1 ms, because the page has to lay the element out. When fonts arrive, `follow(o, fontsHere(), 1, bit)` marks whoever has measured something: the fact `fonts`. There is no answer without a page, such as in node: the program stops with `text.unmeasured`.

*Directions.* `direction: d` on a view is `dir="rtl"` or `dir="ltr"` in its markup, or `setDirection(n1, d)` if `d` can change; `undefined` takes it away. What code reads as `direction` inside comes from a context, which the generator provides around the view. A program with such a view has the part `WAYS`: then `isMirrored(el)` asks the nearest `dir` around an element, in place of the page's, for keys, pointers, scrolling, layers and children of a `layout`.

*Themes.* `theme: Night` on a view is `setTheme(n1, Night)`, for its styles; the rules are in CSS.md. The value of a `Theme` is an object that the program has once for each, with the name of its rule and what code reads of it: `const Night = { _name: 'night', _dark: true, _accent: 0x5b8cffff }`. `none` is `undefined`. Only a program whose code reads values of the theme (`dark` as a cell, tokens in `draw`) needs the rest, and has the part `THEME`:

```js
startThemes(Day, Night);                           // before the program is made: those that follow the device
const t = follow(o, themeOf(o), 1, 4);             // bit 4 when the theme here changes: `t._v._dark`, `t._v._accent`
const p = child(o), set = provideTheme(p, chosen); // `theme: chosen` on a view: p is the owner of what is in it
o._u = d => { if (d & 1) upTo(p, d), set(chosen), setTheme(n1, chosen) };
```

In `_scope` the name `theme` belongs to this, so a context or service can't have it.

*Own size.* `self.width` and `self.height` are cells that are set after layout. Before the first one they read as the size of the window, and what needs them waits: blocks, `watch`, `async computed`.

```js
let known = 0, width = innerWidth;
watchSize(o, n0, w => { known = 1, width = w, mark(o, 1), remember(w0) }, 1);
choose(r0, known ? width > 500 ? 0 : 1 : 9, d);              // no block until it is known
if (known) each(r1, columns(), d);
const w0 = watch(o, () => known ? width : unknown, …);       // `remember` takes the first size as the value to compare with
load(o, 2, false, () => known ? columns() : unknown, …);     // starts when the size is known
```

The last argument of `watchSize` tells which sides the component uses: 1 is the width, 2 the height, 3 both, with `(w, h) => …`. A change of the other side alone is no new size: nothing runs, and there is no turn. So two components with the same root node each have a call of their own. If the root can be replaced, all of its roots share one function, `const told = w => { … }`: another root with the same size is nothing new.

If the root statement itself waits, an empty box (`<div class=m>` with the size properties of the root view) stands in its place and is measured: it is one more block of the place, and each branch calls `watchSize(b, b._n, …)` for its own root. The next root can be as large as the one before, and that is no new size either: `w => { if (!known || w !== width) { … } }`.
`resize` hears of both sides, after all cells have their values: `watchSize(o, n, (w, h) => …)`.

*`self.hovered`, `self.pressed`, `self.focused`.* `const is = statesOf(o, 4)` gives `is._hovered`, `is._pressed` and `is._focused`, which share the bit 4. They follow the pointer, presses and the focus on the document, before handlers hear of the same event, and look at the element of the root view of `o` each time. So another root needs nothing more. All instances for which something is different change in one turn. A style with `when self.hovered` switches a class, as with any other cell.

## 9. Events

A handler is a property of the node: `n0._click = (event, node) => …`. One listener on the document finds it. Each handler that runs is a turn.

| Event | Property | The argument, if it is used |
|---|---|---|
| `click`, `double_click`, `context_menu` | `_click`, `_double`, `_menu` | `e => { const p = pointer(e, n0); … }` |
| `long_press` | `_hold` | `pointer(e, n0)` |
| `pointer_down`, `_move`, `_up`, `_cancel` | `_down`, `_move`, `_up`, `_cancel` | `pointer(e, n0)` |
| `drag` | `_drag` | the `Drag` itself. The node has the class `drag` |
| `hover` | `_hover` | `true` or `false` |
| `focus`, `blur` | `_focus`, `_blur` | |
| `key` | `_key` | `keyData(e)`. `true` as the result: the key is used |
| `key_up` | `_release` | the `Key` itself, as it was when the view used it |
| `paste` | `_paste` | the `List<DropItem>` |
| `change`, `submit` | `_change`, `_submit` | the text |
| `increment`, `decrement` | `_more`, `_less` | |
| `wheel` | `onWheel(n0, w => …)` | the `Wheel` |
| `wheel` of a gesture | `onPhaseWheel(n0, w => …, () => phase === 1)` | the `Wheel`, in the phases that have a handler |
| `drop` of files and text | `onDrop(n0, items => …)` | the `List<DropItem>` |
| `drop` of what is carried | `takes(n0, 5, 7, (item, before) => …)` | see below |
| `change` of a `Scroll` | `onScroll(n0, p => …)` | the `ScrollPosition` |
| `pull` of a `Scroll` | `onPull(n0, p => …)` | the `Pull` |
| `resize`, `appear`, `disappear` | `watchSize`, `mount`, `gone` | |

If only a part of `Pointer` is used, take that part: `placeOf(e, n0)`, `e.shiftKey`.

A click by Enter or Space has 3 as its `$kind`, `.keyboard`: `onKeyDown` and `onRepeat` note where these keys go. Any other click without a pointer comes from assistive technology and has 4, `.assistive`. Some screen readers do what a mouse or a finger does, and nobody can tell those.

Several handlers for one event of a node, from a component, its users and gestures, are one function that calls them in order: the root view's own first. For `key` it ends with the first that gives `true`.

*Gestures.* The body of a gesture is written into the component, with its cells. It is an object of its own beside the node, whose handlers run before those of the view, in one turn with them:

```js
const g0 = { _el: n0, _down: e => …, _move: e => …, _up: e => …, _cancel: e => { …; if (!holding(g0)) phase = 0 } };
n0._gestures = [g0, g1];                           // in the order of the source
mayClaim(n0);                                      // if one of them calls `claim`: a finger then doesn't scroll from there on
```

`claim()` is `claim(g0)`. `holding(g0)` tells whether it still has a press that it has claimed, in which case `pointer_cancel` of another one doesn't lead back to the first phase. Its `key` and `hover` are part of the handlers of the node, before the node's own.

*Presses.* With a finger, a view without `long_press` that listens to `context_menu` gets that after half a second. After a drag, a long press or a claimed press there is no `click`. With the part `TURNED` positions are those in the view before it was turned or scaled.

*Disabled* views and what is in them get no events. Removed nodes don't either.

*Carrying.* Types are numbers, the same for the same type. A view with `carry` tells what it carries now:

```js
const carry = carries(n0, 5, 2, settle);           // Row(carry: task)
carry(task);                                       // and in _u whenever it is another one, undefined for none
takes(n1, 5, 7, (task, before) => …);              // on drop(task: Task, before: Row?). 0 in place of 7 without `before`
noteItems(r0, [[5, 5, true], [5, 7, false]]);      // a `for` whose items carry something
setGrip(n2, true, 0);                              // grip: true
```

- The third argument of `carries` and `setGrip` says that keys pick something up here: 1, or 2 if the view has the focus only for that, and then the function sets its `tabindex`. It is 0 for a view with a grip in it. `settle` is `motion.settle` of the theme.
- A handler with a condition gets one more argument, and `takes` and `onDrop` a last one that is `true`: with `true` it only answers whether it takes that, and otherwise it does it.
- `noteItems` comes right after `spot`, for each `for` whose block can carry what goes before or into a target of the program: the number of the type that is dropped, that of the items, and whether each item surely carries one. If it isn't sure, views that are handed over may.
- `carry.js` says how it works. A program has the part `CARRY` if it calls one of these.

## 10. Focus, keys, text fields

- `focus.to("id")`: `focusTo(o, 'id')`, or `focusOn(n1)` if the generator knows the node. `focus.back()`: `focusBack(o)`. `focus.clear()`: `clearFocus()`. `autofocus`: `autofocus(n1)` when the node is made. All act at the end of the turn. `focusTo` finds only nodes that belong to the instance, so a component that calls it sets `n1._by = o` on its nodes that have an `id`, and calls `rootOf(c1._n, o)` for the roots of components that it uses, if those can have one.
- `n0._group = 0`, `1`, `2`: `focus_group` with `.vertical`, `.horizontal`, `.both`.
- Handlers for `key` get keys from the view that has the focus outwards. Without a focus the layer in front gets them, of those that are modal or have a handler for `dismiss`, or else the root view of the program. A tooltip never does.
- Enter and Space click, but only Enter follows a link, as the browser does it with an `<a>`. Escape dismisses, arrows move in groups and call `_more` and `_less`, unless a handler has used the key.
- A key that nobody has used scrolls, in every program with a `Scroll`: `on('keydown', onScrollKey)`, after the other listeners, and `on('mousedown', onPressed)`. Browsers do it for what is around the focus, or around what was pressed last. `scrollFor` finds the rest: the first scroll inside of the view with the focus, in the layer in front or in the window, and pages that go sideways.
- With a `Scroll` that goes sideways also `on('keydown', stopSideways)` and `on('readystatechange', stopSideways)` (part `SIDEWAYS`): as long as there is more in it than can be seen and nothing in it takes the focus, it has `tabindex`, `role=group` and its name, or `role=rowgroup` and that of the table around it. If the view has a role and a name already, it gets neither. One with `focusable: false` has `tabindex=-1` in its HTML, and also gets `role=rowgroup` between a table and its rows, where ARIA lets nothing else have the focus. Chrome and Firefox make it a stop for Tab by themselves, but Safari doesn't. Not in tests of programs.
- Commands: `hearKeys(n0, k => …)` for `commands` and `command`, where the function takes a `Key`, does the command that has it, and answers whether there is one. It adds to those that the element has. `askKeys(n0, k => …)` is for a function that only answers, without doing anything: when the focus is in a text field that has a handler for `blur`, or is in something with one, that hears `blur` and `focus` before a command runs, and stores what was typed. With a `command`, `setKeys(n0, 'Mod+S')` tells its keys whenever they are others, `''` for a command without keys and `undefined` for none, and `setCommandOff(n0, true)` that it can't be done now: then the element is disabled too, but its command still keeps its keys from others. An element that is disabled for another reason isn't asked. `command.js` asks them for keys that nothing else has used, and says in which order.
- `TextInput`: `n1._change = v => …`, `n1._submit = () => …`, `n1._limit = max_length`. Its value is set by `setField(n1, value)` in `_u` **whenever** the cells that it depends on are marked, without comparing: that takes back what the program didn't accept. While an input method composes, the program gets each text once, and what it wants instead is shown when that is over. `growField(n1)` after that for `multiline`, where Enter begins a new line, and submits together with Ctrl or Command. With `enter_submits`, `enterkeyhint=send` in its markup or `n1.enterKeyHint` says that Enter alone submits (part `SENDS`).
- `selection` of a field: `setSelection(n1, start, end, caretFirst)` in `_u`, after `setField`, whenever the cells of either are marked, with `undefined` for `start` if there is none. `n1._select = range => …` hears of another one, before `_change` in the same turn (part `SELECTION`).
- With commands and fields, `HISTORY` asks the browser whether a field has something to undo. If it hasn't, the keys go on to the commands. What a script writes into a field ends its history, which `_set` remembers, since the browser doesn't say so.
- With `CHOSEN`, `sayChosen` sets `aria-controls` and `aria-activedescendant` of the field with the focus after each turn, for a list that its keys choose in.

## 11. Layers

A `Layer` is made where it is written, as the last child of the element of the view that it is in, usually in a block:

```js
const r0 = spot(o, undefined, n0, [b => {
  const n0 = b._n = Menu$t();                      // <div popover=manual class="m L C">
  openLayer(b, n0, { _anchor: 7, _gap: 4, _dismiss: () => { open = false, mark(o, 1) } });
}]);
```

- With `modal: true` the element is a `<dialog class="m L C">`, and the function is `openModal`, with the same arguments. If `modal` isn't a constant, there are two blocks.
- It isn't opened with `showModal`, because then nothing in front of it could be used, such as a message. `openModal` puts an empty element right behind it, over everything else, which catches what a pointer does, and keeps the focus in it and in the layers in front of it.
- With a `z`, `_z` is in that object too. If it changes, set it there and call `orderLayers()`.
- `_anchor` is the number of the case of `Anchor`. If something of it changes, set it in that object; layers are placed again before the next frame after each turn, when their size or that of the window changes, and before each frame while one is open that is attached to a view, so also while something scrolls or moves.
- For `.caret`, `_caret` is true and `_anchor` that of `.below` (part `CARET`). `caretBox` finds the line of the caret with a copy of the field that nobody sees, and keeps it until the text, the place or the look is another one.
- `_dismiss` can be left out without a handler. The program decides: a layer that it doesn't close stays, whatever the browser would do.
- A press on the parent counts as outside if the layer is modal, in the window, or at `.pointer`.
- `hover_only`: `const r = hint(o, n0, b => …)` instead of a place, and `choose(r, r._v, d)` to update it.
- Its enter and exit are like those of other views, also the scrim's. `data-flipped` is there while it is on the other side of its anchor.
- When it is removed while it has the focus, that goes back to where it was before, if that is still there.
- Handlers around it get nothing from inside.

## 12. Motion

```js
const quick = { _ease: 'cubic-bezier(.16,1,.3,1)', _ms: 120, _wait: 0 };
const settle = { _ease: 'linear(0,…,1)', _ms: 330, _wait: 0, _spring: [420, 38, 1] };
n0._enter = n0._exit = { _look: { opacity: 0, transform: 'translate(0,12px)' }, _motion: quick };
n0._motion = settle;                               // animate
```

- `_spring` and `_collapse` are only there if they are used. The other fields always are.
- Motion goes from what the last frame showed to what the next one will. All turns between two frames count as one change: places are read before the first of them, and everything is started once, after the layout of the next frame, by `playNow`. A turn that runs inside of a `ResizeObserver` is `turnInFrame(…)` instead of `turn(…)`, so that it is still in time.
- Constants are computed at build time: `spring` and `easingOf` give the points of `linear()`. For computed ones `motionOf(motion)`, `transitionOf(transition, usual)`.
- `_look` lists only what differs from the normal look, `opacity` times the view's own.
- `enter` runs when a view is put into something that was on the screen in the frame before; what is inside of a new view doesn't have one of its own. One that is made while its `exit` runs goes on from where that is.
- `with_parent`: an `exit` that also runs together with what is around it has `_exit` and the attribute `data-leave`. An `enter` like that is an animation in CSS, and so is one that repeats.
- While a view leaves, it keeps its place on the screen but takes no room, unless it collapses: it has the class `leaves`, whose rule is in the part `exit` of `reset.css`, outside of the layer. The element around blocks with `exit` or `animate` has the class `rel` for this. The runtime sets `position: relative` where it is missing.
- `animate` of size and look is `transition` in CSS. `_motion` is needed for moving among siblings, springs that are interrupted, and `shared`. A view only moves among siblings if a block (`if`, `match`, `for`, a slot or a value) in the same element can change: only then does it have `_motion` for this, and the program the part `PLACES`.
- `shared: name`: `undo(b, shareView(n0, name, settle))`, with the view's `animate`. If the name changes, call what `shareView` gave, and `shareView` again.

## 13. Scroll, `lazy`, `layout`, `draw`

- `stickToEnd(n0)` when it is made. `n0` is the element that scrolls, the one with `Sy` or `Sx`; the same for `onScroll`. Every change of the size of something directly in it counts.
- `onScroll(n0, f)` comes after both of these. It compares the place and the sizes with what it has told last, which is 0 at first: in a turn of its own right after the one that made the element, after each `scroll`, and when the element or something directly in it has another size.
- `position`: `const place = placeScroll(n0)` when it is made, and `place([goal, x, y, name, align])` in `_u`, with the parts of `ScrollPosition`. Only a new value does something, and not one that the element has told. It goes there in the first phase after the views are in the page, and again whenever something in it has grown, until it is there or a `scroll` comes that it didn't make.
- `inStep()` gives a function that gets each `n0` with the same `position: bind side`, if the program does nothing else with that state, all of these scroll only sideways, and it is a release build. Whichever is scrolled moves the others, and the program hears nothing of it.
- `Column(lazy: true)` with a `for`: `eachLazy(r, items, d)` instead of `eachKeyed` or `each`. The place is all of its element. Blocks are made less than one screen away, and removed with their state when they are more than two away, unless they have the focus or are held: by a press, a gesture, or as the place where a drag began. A scroll that brings or takes blocks plays no `enter` or `exit`; the program adding or removing an item does. The space for the others is a margin of the block behind them and the padding of the element, so neither can be set by the program while it runs. `b._v` is the pair of the item and its number here.
- `layout`: `const again = arranging(n0, fixed, (children, limits) => size)`. `fixed` is 1 if nothing around it asks how wide it wants to be (the width is given, or everything up to something with a given width stretches or fills), 2 if the height is given, 3 for both. Without 1, `arrange` runs once more with all the room there is. A child has `$measure(width)`, `$place(x, y, width, height)`, `$width`, `$height`, `$natural_width`. Call `again()` in `_u` when something that it reads has changed. Changes in the children are noticed. A child that isn't placed is hidden and keeps its last size, so that what scrolls in it stays where it is. The CSS is in CSS.md.
- `draw`: `const again = drawing(n0, (c, size) => { fillRect(c, …) })`, and `again()` the same way. Functions of the canvas have their names in `canvas.js`, with `c` first.
- `draw` with `pixel`: `const again = shading(n0, pixel, () => [[picture, …], [number, …]], shader)`, and `effect` in the place of `shading` if `pixel` has `behind`. `shader` is the fragment shader of `mosaic_shader` without what all of them begin with, and the numbers and pictures are those that it wants, in its order; `...halves(n)` gives two for an integer, a color or a case. `pixel` itself is for browsers without WebGL 2. A development build has a fifth argument, `[[place, message], …]` by the numbers with which the shader says that it has stopped.

**Scenes** (`scene.js`). A `Scene3D` and all things in it are elements, so blocks, handlers, the focus and names are those of all other views. What they look like is up to a WebAssembly module, `mosaic_stage`, which is loaded when the first scene comes into sight.

- `thing(n0, kind)` when it is made, for the scene, and for each thing and pin in it. A scene has a `<canvas>` as its first child.
- `say(n0, prop, numbers)` sets a property: a list of numbers, as in `mosaic_abi`, `null` for `none`, or `undefined` where nothing is said. What a `when`, a theme or a default says besides has a level as its fourth argument, and the highest one with a value counts. `asksAgain(n0, f)` for what depends on `hovered`, `pressed` and the like of the thing itself: a thing has no box, so no selector in the sheet helps.
- An event of a scene becomes one of the thing under the pointer before anybody hears of it. A handler gets `hitOf(e, n0)` or `dragIn(drag, n0)`, the `Hit` or `Drag3D` of the standard library.
- `n0._measure = f` hears of the room and of what is in the scene.
- The files `scene.js`, `scene.wasm` and `soft.wasm` are beside the script. The first one connects WebGL with the second. The third paints with the processor, for browsers without WebGL 2 and for tests.

## 14. Links and the router

- `<a href>` works by itself, and would run `javascript:…` too. So an address that is known when the program is built is only written if `mosaic_abi::Address::read` accepts it, and any other is set with `setLink(n0, href)`, never by itself: programs show addresses that strangers have written. For a link that may lead into the app: `n0._go = place => router.$push(place)`, set if the program uses the service `router`. The runtime calls it if `isInternal(href)`. A click with a modifier key stays with the browser. A link with controls in it is `<div role=link tabindex=0 href>` and not `<a>`, because HTML allows no control in a link; `onClick` follows it as the browser follows an `<a>`, which is the part `OPENS`.
- The browser follows an `<a>` without any script. `LINK` and `on('click', onClick)` are only for programs in which a script has a say in that: with `ROUTER`, `OPENS` or `PRESS`, with a view that can be `disabled`, or with listeners for `click`, `key` or layers. A link doesn't click what is around it, isn't followed after a drag, and so on.
- A program that lives below the root of its site begins with `site._path = '/shop'`. The places that the program sees, as in `router`, are without it. Addresses in the page have it: `setLink` adds it, and the generator writes it into the HTML.
- The service `router` is compiled from the standard library. At its end: `followHistory(o, () => history, visit)` with its function `visit`, which may refuse; the first value of `history` is `visited()`. An empty `history` stands for `/`. Only the router of the standard library follows the browser, and only in an app. One that the program has written itself hears of links.
- `route` blocks: `const [which, values] = route(['/', '/notes/:id', '/files/*rest'], place) || []`, then `choose(r, which ?? 9, d, values)`. The generator sorts the patterns as the specification says. Values that are the same text aren't new: compare them.

- What a browser opens with an installed page: `hearLaunches(['web+todo'], go, take)` before `run`, only for a program with an icon and with `schemes` or `file_types`. `go(o, place)` and `take(o, paths)` tell the service `arrivals`, or the router. `manifest.json` has browsers load `./#opened=…` for an address. A page that is there gets it from `launchQueue`, as it gets files. Every address goes through `placeOfAddress`, whose rule is `Address::of_program` in `mosaic_abi`. A program with this has its script on all of its pages.

## 15. Platform services

| Mosaic | Runtime |
|---|---|
| `http.exchange`, of which `http.send` is made | `yield* send(request)`: `$body` is bytes in both directions, `$most` says how many are wanted, and every status is an answer |
| `http.new_line`, `http.open`, `http.is_there`, `http.hear` and `http.hang_up`, of which `http.parts` is made | `newAnswer()`, `yield* openAnswer(id, request)` gives an answer without a body, `hasAnswer(id)`, `yield* hearAnswer(id, timeout)` the next bytes, or none at the end, `closeAnswer(id)` |
| `http.left`, for `http.upload` | `leftOf(id)`: how many bytes of the body have left. Whoever asks before `openAnswer` gets its request sent with `XMLHttpRequest`, because `fetch` doesn't say it |
| `storage` | `getKept setKept removeKept`; `yield* keptChanged(key)`. Reading always gives what was written last. The browser gets all changes at once a moment later, or before the page goes away. `storage.problem` is the cell `storageHere()`, read with `follow`: `undefined`, 0 for `.full` or 1 for `.refused` |
| `files` | `yield* readText readBytes removeFile fileEntry fileEntries`; `yield* writeFile(path, data, overwrite)`; `yield* appendFile(path, data)`; `yield* readPartOf(path, from, to, whole)`; `yield* alterFiles(change, from, to)`; `yield* fileDiffers(path, isKnown, size, time)`: pages tell each other what they have written through a `BroadcastChannel`; `yield* openFiles(types, many)` and `yield* pickPlace(name, isFolder)`, lists of `File`; `saveFile(name, data)`. What the person has chosen or dropped is in `chosenHere`, and has paths such as `chosen/3/cat.png` |
| `cli` | `noWords() notInLine() writeLine(text) noEnd()`, `yield* noInput()`: a page has no command line |
| `clipboard` | `yield* readClipboard()`, `yield* writeClipboard(text)`, which gives whether it worked. `yield* readPicture()` and `yield* writePicture(data)` do the same with a PNG file |
| `clock` | `turnTime()`, `sleep`, `frame`, `utcOffset(ms)`. The service behind the last one calls `followClocks(travelled)` at its end, which also tells of a new day. `zoneOffset(zone, ms)` is for the clocks of another place, in `std.facts` |
| `random.float`; `TestRandom(seed)` | `randomFloat()`; `const next = randomFrom(seed)`, whose calls give the numbers |
| `doorway`, of which `arrivals.listen` is made | `noDoor()`: 0, because a page can't listen |
| `random.fresh`, of which `random.secret` is made | `randomSecret(bytes)`: a text |
| notifications, sharing | `yield* askToNotify()`, `yield* showNotice(title, body)`, `yield* planNotice(title, body, at, id)`, and with a place `yield* noticeTo(title, body, to, go)`, `yield* askNotice(title, body, to, id, go)` and `planNotice(…, id, to, go)`: `go(o, place)` tells the program the place that somebody wants to see, `withdrawNotice(id)`, `yield* shareWith(text, title, url)`, a case of `ShareResult` |
| `window` | `openUrl closeWindow`, `sayText(words, urgent)` for `announce`, `yield* fillScreen(on)` for `set_full_screen`, `yield* keepAwake()`, `yield* stayOpen()`: while a task waits there, `beforeunload` has the browser ask |
| `location` | `yield* mayLocate()` asks the person: 0 is yes, 1 refused, 2 unsupported. `yield* locateDevice(isExact, since)` is the library's `Found`. All calls share one watch of the browser, which ends with the last one, and while the page can't be seen |
| `haptics.tap` | `tapDevice(tap)`, with the number of the case |
| `speech.utter` | `yield* readAloud(text, language)`, with a case of `Spoken`. A task that is cancelled stops the voice |
| `theme` | `setDark(true, false or undefined)`; the argument `theme` of a view is in section 8 |
| `print`, `log`, `system` | `print language`, and `platform` as a constant |
| `image.bytes` | `imageFrom(bytes)`, an address that begins with `data:` |
| `image.decode`, `Pixels.png` | `yield* decodePicture(file, maxSide, maxPixels)`, `yield* encodePicture(pixels, width)`: the library's `Converted`. The browser decodes the first, and the second is made here. Both go on in pieces, with room for frames in between |
| `image.pixels`, `image.values` | `pixelsOf(bytes, width)`, `valuesOf(numbers, width)`: an object, which as a text is an address of its own. Only in a program that uses these, pictures are compared with `samePicture`, are keys by `keyOfPicture`, and `showPicture(n0, picture, label)` sets the source and label of an `Image` in the same frame |
| `image.at`, `image.value`, `layer.at` | `pictureAt pictureValue layerAt`, only inside of `pixel` |
| `live` on something that appears | `announce(node, assertive)` |
| `value_now`, `value_min`, `value_max` | `setRange(n1, now, min, max)`, when one of them isn't a constant |
| `checked` of an entry of a list or a tree | `setChosen(n1, is)`, with `'true'`, `'false'`, `'mixed'` or `null`. It also says of the list that several can be chosen |

## 16. The first screen

The HTML has the nodes that the program would make. It finds them in one of two ways, and can use both.

*By place*, for a root component that is there once: `document.body.firstElementChild`, and from there as in a template. Nothing is needed in the HTML.

*By order*, for blocks and components: in `withAdopted(make, into)` each call of a template gives the next node that has the attribute `_`, or a comment that begins with `_`. So the HTML has `_` on the first node of each template. `_=5` is the number of the template: how many the program has made before it. This is not always the order in the page, because a slot is made before what is around it. Without a number, the order in the page counts. A template with several nodes has `_=5+2`, how many nodes further the last one is; a comment is `<!--_5+2-->`.

- All nodes of `into` that are marked have to be used. If they don't fit, because something has changed the page or the HTML is that of another version, `runAdopted` makes everything new. It looks at the kind of each marked node, and not at the rest: nodes that something adds in between are not noticed. In an empty body it is the same as `run`.
- Between the nodes of a template there can be blocks of the first screen. So `firstChild` and `nextSibling` are right only before the first place in a parent. After it, `nodeAt(parent, i)` gives the node that has the number `i` in the template, and passes over what has a mark.
- An empty text is written as a space, because otherwise there is no text node. The first update makes it empty.
- Nodes that the program makes with `createElement` aren't in the HTML: it makes and inserts them again.
- The marker of a place has to be in the HTML after its blocks. The place finds it there.
- After a place or a component go on from what follows it: `r0._at.nextSibling`, and the result of `put`.
- What isn't the same for all visitors has two ways. The page can have a condition: a small script at its end that empties the body if, for example, something is stored. Or that part is made in `withoutAdopted(() => …)`: its nodes are inserted.
- Text that isn't the same has to be set: updates run with -1 as usual. If it is known that a text or attribute is the same as in the HTML, leave the first write out.
- `examples/todo` has both: the page by place, three options of a loop by order, and the list, which depends on `storage`, without.

The generator uses only the second way, and `src/first/` of the crate makes the HTML: it runs the script itself, before it is made small.

## 17. What it costs

Compressed with brotli, in bytes; what each module adds to a program that uses all others:

| Part | Bytes |
|---|---|
| instances and turns | 160, besides what `counter` has |
| blocks | 530 |
| tasks | 380 |
| `watch`, `async computed` | 80 |
| contexts, services, themes | 760 |
| events, gestures, drag | 1,870 |
| focus and keys | 710 |
| text fields | 330 |
| layers | 640 |
| scroll, sizes, lazy lists | 1,230 |
| motion, with springs and `shared` | 2,060 |
| values of styles that the program computes | 480 |
| links and router | 350 |
| `layout` | 580 |
| canvas | 1,240 |
| `draw` with `pixel` | 1,600 more than the canvas, with a small shader |
| effects | 3,900 more than that |
| platform services | 1,340 |
| numbers | 870 |
| colors | 1,590 |
| JSON, with integers of all sizes | 1,300 |
| text | 330 |
| ownership, maps with other keys, comparing | 550 |
| calls of foreign functions | 660 |
| tests | 380 |

What several modules use counts for none of them. Everything together is 23.9 kB, without shaders and effects. Without the canvas, foreign functions, tests, and the functions of numbers, colors, styles, JSON, text and values it is 15.9 kB.
`hello` has no JavaScript, `counter` 550 bytes of it with the program itself, `rows` 2,360, `todo` 10,470.

- The fastest update is one that finds nothing to do. `each` and `eachKeyed` compare every item by identity, which for 1,000 rows takes 2 µs, but 50 the first time, before the browser has compiled it.
- Clearing a place that is everything in its element is one operation, unless something in it has an exit.
- `eachKeyed` with one item moved, added or removed makes a `Map` of the changed range only. A swap of the second and the last but one makes one for everything in between.
- `memo` costs more than it saves for anything that isn't a loop.
- What an element that scrolls contains is one element, and the one that scrolls is no flex container (CSS.md). This saved more time than everything else.
- `exit` and `animate` cost something in every frame in which a list changes, for each view directly in it, and not only for those that go or move: the runtime has to know where they were. Before the first change since the last frame it reads all places once, 1 µs each, while the layout is still valid. Size and style are read only for views that are less than a screen away from what is visible, and only these are animated. The next frame lays out the page twice with `exit` and three times with `animate`, instead of once. Later changes before that frame add nothing.
  For a list in which one view is added or removed, in ms of processor time on the machine that `bench/web` ran on, with script and layout until the frame can be painted:

  | Views | neither | `exit` | `animate` |
  |---|---|---|---|
  | 100 | 0.6 | 1.5 | 2.9 |
  | 1,000 | 1.4 | 4.7 | 8 to 13 |
  | 10,000 | 15 | 47 | 100 |

  So both are fine for hundreds of views. Longer lists should be `lazy`, which leaves some dozens of them. `enter` costs only for what is new, and a list that doesn't change costs nothing.
- An icon is an `<svg>` with a `<path>`, which costs the browser more than a character of a font does. In `rows`, that is the whole difference to the hand-written page when 1,000 rows are made (6 of 40 ms), and most of it when one is selected.
- An element with `container-type` makes `focus()` and removing the element that has the focus wait for layout.

## 18. Not in the generator yet

Remove a line when it is done.

- The shorter forms of components in section 2: one that is used once is written into its user, and one without state, effects and blocks has no instance.
- Tokens inside of values that come from outside of a part with another theme have to be set by the program.
- There is no helper for classes of a parent that follow from children that change (`fx`, `fy`, `s`): see *Classes that change* in [`CSS.md`](CSS.md).
- A `Text` that is the only child of a `Box` needs no element of its own.
- A program that starts with `turn(App, top)` instead of `run` and has `enter`, `exit` or `animate` calls `freshNodes().add(document)` first. With `EXIT` it needs the part `exit` of `reset.css`, and blocks with `exit` or `animate` the class `rel` on the element around them.
