---
name: mosaic-port
description: Turn existing interfaces written in React, Vue, Svelte, SwiftUI, Jetpack Compose, Flutter, HTML/CSS or Tailwind into Mosaic, or answer how something from those is done in Mosaic.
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
| `grid-template-columns: repeat(auto-fit, minmax(240px, 1fr))` | | `Grid(columns: .fit(min: 240px))` |
| `position: absolute; top; right` | `absolute top-2 right-2` | child of a `Box` with `align_self: .top_end`, `offset_x: -8px, offset_y: 8px` |
| `position: sticky; top: 0` | `sticky top-0` | `sticky: .top` |
| `position: fixed` | `fixed` | outside the `Scroll`, or a `Layer` |
| `overflow: auto` | `overflow-auto` | `Scroll` |
| `text-overflow: ellipsis …` | `truncate` | `overflow: .ellipsis` |
| `-webkit-line-clamp: 2` | `line-clamp-2` | `overflow: .ellipsis, max_lines: 2` |
| `:hover` | `hover:` | `when hovered { set … }` |
| `@media (min-width: 768px)` | `md:` | `when self.width >= 768px { set … }`, or `if self.width >= 768px { … }` |
| `@media (prefers-color-scheme: dark)` | `dark:` | the dark theme; `when dark` only for exceptions |
| `transition` | `transition` | `animate: motion.quick` |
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
