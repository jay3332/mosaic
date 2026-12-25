---
name: mosaic-port
description: Turn existing interfaces and whole programs written in React, Vue, Svelte, SwiftUI, Jetpack Compose, Flutter, HTML/CSS, Tailwind or a terminal toolkit into Mosaic, or answer how something from those is done in Mosaic.
---

# Porting to Mosaic

Read the skill `mosaic` first. It has the most common ones, such as `useState`, `useEffect`, conditions and lists, and they aren't repeated here.

Port what it **does and looks like**, not its structure. Wrappers for layout, memoization, effects that sync state, and class names mostly disappear.

1. Take pictures of the original at 390 and 1280 px, in light and dark.
2. Make a `theme` from its colors, spacings, sizes and fonts: usually `look` plus a few tokens.
3. Port from the smallest components up. After each: `mosaic check`, `mosaic tree`.
4. Replace home-made controls by the library's, and adjust them with templates.
5. Compare: `mosaic render` at the same sizes, next to the originals.
6. Port its tests as `test` blocks, or write some for what you noticed.

## Whole programs

`examples/ports/` has translated programs, and each README has a table of what became what. Read the one that is closest to yours.

- **Rules first.** What the program knows and does goes into a `struct` with `mutating` functions, in a file without views. A component keeps it in one `state` and passes clicks and keys on: `on key(k) => editor.press(k)`. Then nearly everything can be tested without a window, also with random keys. Chance comes from a seed in the struct. Every change of the struct works out again whatever reads a part of it: put a `computed` between it and a large list or a `draw`, and keep what changes with every key, such as the text of a prompt, in a state of its own. If an effect is needed in the middle, the function gives back an enum that says which.
- **Models that report their changes** (`ListModel`, `ObservableObject`, `StateFlow`, stores with subscriptions) become a `state` and a `computed`. There is nothing to notify.
- **Undo** is a list of the values themselves, `steps: List<Document>` and `at: int`. No commands and no reverses. Go through every command: do it, undo it, and look whether all is as before and "Undo" is gray again. One step too many or too few is found in no other way.
- **Drags** are worked out from where they began and not from the last movement: keep the document as it was at the press, and make each new one from it. Then rounding never adds up, and giving up only puts the old one back.
- **Long forms** stay one component with `state draft`. Its sections are functions, `func names() -> View { TextField(label: "Title", value: bind draft.title)  … }`, and not components, because `bind` doesn't go into a part of a property.
- **Dialogs and sheets**: one `state question: Question? = none` with `match`, not a `bool` for each.
- **Everything from outside** (time, chance, files, the network, sound, sensors) is a `service`. Where Mosaic has none, write one whose default does something harmless, and say so in the README.
- **What outlives a screen** begins in a function of a service that isn't `async`. A task ends with whoever called it.
- **Clocks**: count from a moment, `clock.now() - began`. `sleep(1s)` in a loop comes a little later each time; `next = next.plus(1s)` and `await clock.until(next)` don't. Several things that repeat need one loop in the `mount` of a service, with a map of what is due when. To stop one is `remove`.
- **Rules that need the time** take `now: Instant` and `offset: Duration` as arguments. Then a test needs no clock, and views can call them.
- **Work that takes seconds** stops the window. Put it into a struct that can stop after each step, `mutating func go_on(steps: int)`, and call that in a loop with `let _ = await clock.frame()`, inside of `watch is_working { while is_working { … } }`.
- **`await` on a line of its own**: `elapsed += await …` reads `elapsed` before it waits, and loses what changes meanwhile.
- **Sizes and counts that get smaller**: look for each place that keeps a position in them, such as a cursor. Reading outside of a list stops the program.
- **Large lists**: give a row its item and not the whole list, or every change makes all rows again.
- **Numbers**: `a / b` of two `int`s cuts, also inside `float(a / b)`. Write `float(a) / float(b)`.
- **Numbers from people and files** stop the program, and take with them what isn't saved: 0 behind a `/`, a sum that is too large, a `round()` that no `int` holds. Make them harmless where they come in: `max(n, 1)`, `clamp`, and `int.from(x)`, which gives an `int?` for a `float` and is `none` for a fraction, too. Write a test with files that are cut, with the largest numbers, and with some hundred whose bytes were changed by chance.
- **Angles**: `atan2`, `asin`, `acos` and `atan` give a `deg`, so `y.atan2(x)` is what `atan2(y, x) * 180 / PI` is elsewhere. For numbers of radians there are `angle.radians()` and `deg.radians(x)`. Don't write `deg(x)` for them, which takes the number for degrees.
- **Files**: `json.decode` fills in fields that have a default. If all have one, any object can be read as this struct, so check that the names are there. A field that the struct doesn't have is thrown away without a word, so opening and saving a file of another program loses it. Keep the text, or read such files with a type of your own for any JSON.
- **JSON from a server**: a field has the name that stands in the text. Don't follow the advice to rename `tagList` to `tag_list`, or nothing is read any more.
- **Texts**: walk over `text.chars()`. `slice` in a loop is slow.
- **What comes from people**: escape a name before it goes into an address or a path. A link follows only places in the program and addresses with `https:`, `http:`, `mailto:`, `tel:` or `sms:`, so an address from a stranger does no harm. Try a name of 80 letters in each title, row and button.
- **Names**: a state called `selected`, `hovered`, `pressed`, `focused`, `disabled` or `checked` changes what `when selected` means. A field can't begin with `on_`.
- **Compare with something that you didn't write**: the examples of a specification, files of expected output, or the original itself with random input. Your own tests only ask what you have thought of.
- **What the libraries of the original do by themselves**: keys, closing, dragging, snapping. No line of the original says it, and people miss it.
- **When a server goes away and its screens stay**, look for all that it held back from visitors. Nothing holds it back any more.

Go through the original once more at the end, file by file: each behavior is in the port, or in the README's list of what is different, with the reason.

## React

| React | Mosaic |
|---|---|
| `function Card({title, children})` | `component Card`, with `property title: string` and `property children: View` |
| `useMemo` | `computed` |
| `useCallback`, `memo` | nothing |
| `useEffect(() => { …; return () => … }, [])` | `mount { …  defer … }` |
| `useRef` for a DOM node | `id:` with `focus.to("…")`, or not needed |
| `useRef` for a value | `state` |
| `useContext`, a store | `context`, or a `service` |
| `useReducer` | functions, and an `enum` for the step |
| `onChange={e => setX(e.target.value)}` | `value: bind x` |
| render props | `property row: (T) -> View` |
| `<path d="…">` | `Path.parse("…")` in a `draw`; an `IconData` for an icon |
| `putImageData` | `image.pixels(bytes, width: …)`, in an `Image` or a `draw` |
| portals, z-index | `Layer`, `Dialog`, `Popover` |
| `Suspense`, error boundaries | `match` on what an `async computed` gives |
| react-router | `route` in `app`, `Router()`, `router.push` |

## CSS and Tailwind

| CSS | Tailwind | Mosaic |
|---|---|---|
| `display: flex` | `flex` | `Row` |
| `flex-direction: column` | `flex-col` | `Column` |
| `flex: 1` | `flex-1` | `fill: true` |
| `margin-left: auto` | `ml-auto` | `Spacer()` before it |
| `margin: 0 auto; max-width` | `mx-auto max-w-2xl` | `max_width: 672px, align_self: .center, width: 100%` |
| `padding: 16px 24px` | `px-6 py-4` | `pad_x: space.xl, pad_y: space.lg` |
| `margin-top` between children | `space-y-4`, `mt-4` | `gap` of the container; an extra container where one gap differs |
| `grid-template-columns: repeat(auto-fill, minmax(240px, 1fr))` | | `Grid(columns: .fit(min: 240px))` |
| `grid-template-columns: repeat(auto-fit, minmax(240px, 1fr))` | | `Grid(columns: .fill(min: 240px))` |
| `grid-template-rows: auto 1fr auto` | `grid-rows-[auto_1fr_auto]` | `Grid(columns: 1, rows: [.hug, 1fr, .hug])` |
| `grid-column: 1 / -1` | `col-span-full` | `column_span: .all` |
| `align-items: center` in a grid | `items-center` | `align: .center` |
| `place-items: center` | `place-items-center` | `Box(align: .center)` in the cell |
| `height: 100%`, `100vh` | `h-full`, `h-screen` | `height: .fill`. With `100%`, a page gets as high as its content and never scrolls |
| `position: absolute; top; right` | `absolute top-2 right-2` | child of a `Box` with `align_self: .top_end`, `offset_x: -8px, offset_y: 8px` |
| `position: sticky; top: 0` | `sticky top-0` | `sticky: .top` |
| `position: fixed` | `fixed` | outside the `Scroll`, or a `Layer` |
| `overflow: auto` | `overflow-auto` | `Scroll` |
| `overflow: hidden` on a flex item | `overflow-hidden` | `clip: true, min_height: 0px` |
| `text-overflow: ellipsis …` | `truncate` | `overflow: .ellipsis` |
| `-webkit-line-clamp: 2` | `line-clamp-2` | `overflow: .ellipsis, max_lines: 2` |
| `:hover` | `hover:` | `when hovered { set … }` |
| `@media (min-width: 768px)` | `md:` | `when self.width >= 768px { set … }`, or `if self.width >= 768px { … }` |
| `@media (prefers-color-scheme: dark)` | `dark:` | the dark theme; `when dark` only for exceptions |
| `transition` | `transition` | `animate: motion.quick` |
| `transition: transform 400ms, opacity 200ms` | | two views, one in the other, each with its `animate` |
| `transition-timing-function: ease` | `ease` | `raw ease(400ms)`; for `cubic-bezier(…)`, `raw curve(400ms, 0.2, 0.0, 0.0, 1.0)` |
| `fill-rule: evenodd` in an icon | | `IconData("name", path: "…", stroke: 0.0, fill_rule: .evenodd)`, or the icon loses its holes |
| `rounded-lg shadow-md border` | | `radius: radius.lg, shadow: shadow.md, border: color.line` |
| `text-gray-500` | | `color: color.text_muted` |
| `inline-block` width by content | `w-fit` | `width: .hug` |

## SwiftUI, Compose, Flutter

| SwiftUI | Compose | Flutter | Mosaic |
|---|---|---|---|
| `HStack` | `Row` | `Row` | `Row` |
| `VStack` | `Column` | `Column` | `Column` (stretches by default) |
| `ZStack` | `Box` | `Stack` | `Box` |
| `.frame(maxWidth: .infinity)` | `Modifier.fillMaxWidth()` | `Expanded` | `width: .fill`, or `fill: true` along the parent |
| `.padding()` then `.background()` | order of modifiers | nested widgets | arguments; the background includes the padding |
| `@State`, `@Binding` | `remember { mutableStateOf() }` | `setState` | `state`, `property` with `event change` and `bind` |
| `@EnvironmentObject` | `CompositionLocal` | `Provider` | `service`, `context` |
| `.task(id:)` | `LaunchedEffect(key)` | `FutureBuilder` | `async computed`, or `watch` |
| `.onAppear` | `LaunchedEffect(Unit)` | `initState` | `mount` |
| `ForEach(xs, id:)` | `items(xs, key)` | `ListView.builder` | `for x in xs key x.id`; `Column(lazy: true)` in a `Scroll` |
| `.sheet`, `.alert` | `Dialog` | `showDialog` | `if open { Sheet(…) }`, `Dialog` |
| `withAnimation` | `animate*AsState` | `Animated*` | `animate:` on the view that changes |
| `.matchedGeometryEffect` | shared element | `Hero` | `shared: "name"` |
| `GeometryReader` | `BoxWithConstraints` | `LayoutBuilder` | `self.width` |
| `Layout` | `Layout` | `CustomMultiChildLayout` | `layout`, in `layout.md` of `mosaic` |
| `Canvas` | `Canvas` | `CustomPaint` | `draw`, in `style.md` of `mosaic` |
| `UIViewRepresentable` | `AndroidView` | platform views | `platform` |

There are no modifiers, so their order never matters. Where the original relies on it, as with padding outside a border, use two nested views.
