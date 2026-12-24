# Layout in CSS

The web target leaves layout to the browser. This document says which CSS gives the same boxes as [section 10 of language.md](language.md#10-layout-model), which `mosaic_layout` computes on every other target.
It is meant to be followed literally: [`tests/css`](../../tests/css/README.md) reads the style sheet below out of this file, gives random trees the classes described here, and compares every box in a browser with the engine.

Contents: [Parts](#parts) · [Stylesheet](#stylesheet) · [Classes of a view](#classes-of-a-view) · [Containers](#containers) · [Other views](#other-views) · [What a view says about its content](#what-a-view-says-about-its-content) ·
[When things change](#when-things-change) · [Properties and their CSS](#properties-and-their-css) · [Why](#why) · [Where a browser differs](#where-a-browser-differs)

## Parts

The CSS of a view has two parts.

- **Classes** say what kind of size and place a view has. Their rules are in one fixed style sheet, because what a size means in CSS depends on the kind of the parent: `.R > .fx` is a filling child of a row, `.C > .fx` one of a column.
- **Values** are the numbers: `width: 320px`, `gap: 8px`, `--fx: 2`. They are inline styles, or rules made by the compiler.

Values must win over the style sheet, except over its `!important` rules. Inline styles do. When values are rules, put the style sheet into a cascade layer (`@layer layout { … }`) and the values outside of it.

The `<body>` has the class `C` and is as large as the window, so the outermost view is laid out like the only child of a `Column` of that size.

The class of a container must be on the parent element of its children's elements. Nothing may stand between them, except where this document says so. Comments and empty text nodes are fine.

## Stylesheet

```css
/* Every view. */
.m { box-sizing: border-box; margin: 0; padding: 0; border: 0 solid; flex: none; }

/* Containers: rows, columns, and boxes and grids, whose children have cells. */
.R { display: flex; align-items: center; }
.C { display: flex; flex-direction: column; align-items: stretch; }
.B { display: grid; align-items: stretch; justify-items: stretch; }
.flow { flex-wrap: wrap; align-content: flex-start; }
.box { grid-template: 100% / 100%; }
.box > .m { grid-area: 1 / 1 !important; }
.grid { grid-auto-rows: minmax(max-content, auto); align-content: start; }

/* A span covers at most all columns. --in is the number of columns; these rules exist for every number that is used. */
.B > .sp { grid-column: var(--col, span min(var(--span), var(--in))); }
.c1 > .m { --in: 1; }
.c2 > .m { --in: 2; }
.c3 > .m { --in: 3; }
.c4 > .m { --in: 4; }
.fit > .m { --col: 1 / -1; }
.grid:not(.fit) > .m { --col: initial; }

/* Views of two elements: a grid with `.fit` columns and limits, and what is cut. */
.limit { display: grid; grid-template: 100% / 100%; }
.cut { display: grid; grid-template-columns: minmax(0, 1fr); grid-auto-rows: max-content; }

/* Scrolls: what scrolls, S…, is a plain block around the container of the children, X Y Z. `.scroll` is an element around both. */
.Sy { overflow: hidden auto; }
.Sx { overflow: auto hidden; }
.Sb { overflow: auto; }
.Y { --base: 0px; }
.Sy > .Y.fy { min-height: 100%; }
.Sx > .X { width: max-content; min-width: 100%; height: 100%; }
.Sb > .Z { width: max-content; min-width: 100%; }
.X { align-items: stretch; }
.scroll { display: flex; }
.scroll.cut { display: grid; grid-template-rows: 100%; }
.scroll > * { flex: 1 1 auto; }

/* `align_self`. */
.R > .as { align-self: var(--ay); }
.C > .as { align-self: var(--ax); }
.B > .as { align-self: var(--ay); justify-self: var(--ax); }
.B > .am { align-self: center; }

/* Widths. */
.R > .m { flex: 0 1 auto; }
.R > .w { flex-shrink: 0; }
.fx { --fx: 1; }
.fy { --fy: 1; }
.R > .fx { flex: var(--fx) 1 0%; }
.C > .fx, .B > .fx { width: 100%; }
.C > .hx, .B > .hx { width: fit-content; }

.R > .Sy:not(.w), .R > .Sy.fl { min-width: min-content; }

/* Heights. */
.hy { height: fit-content; }
.C > .fy { flex: var(--fy) 1 var(--base, 0%); }
.R > .hy, .hy:not(.fl), .Sy.Y, .L { --base: 0%; }
.R > .fy { align-self: stretch; }
.B > .fy { height: 100%; }
.R > .st, .B > .st:not(.fl) { align-self: stretch; }

/* `aspect`. */
.ratio { aspect-ratio: var(--ratio); min-height: 0; }
.C > .ratio { min-width: 0; }
.C > .ratio.fl, .B > .ratio.fl { aspect-ratio: auto; min-height: auto; }

/* `fill`. */
.R > .fl { flex: var(--fl) 1 0%; width: auto !important; }
.C > .fl { flex: var(--fl) 1 var(--base, 0%); height: auto !important; }
.B > .fl { width: 100% !important; height: 100% !important; }

/* Scrolls, and what holds them, shrink. */
.C > .s:not(.h, .ratio), .C > .s.fl { flex-shrink: 1; min-height: 0; }
.Y > .s:not(.h, .ratio), .Y > .s.fl { flex-shrink: 0; min-height: auto; }

/* Content of scrolls is never narrower than it wants to be along the axis. */
.X > .m { flex-shrink: 0; }
.X > .fx, .X > .fl { min-width: max-content; }
.Z > .m:not(.w, .L) { min-width: max-content; }

/* Pictures. */
.pic { min-width: 0; max-width: 100%; }
.pic.w { max-width: none; }
.R > .pic.fl, .B > .pic.fl { max-width: 100%; }
.X > .pic.m, .Z > .pic.m { max-width: none; }
.cover, .C > .pic.fl, .B > .pic.fl { contain: size; }
.C > .pic.fl:not(.w, .icon), .C > .pic.fl.wr:not(.icon) { width: 100% !important; }
.icon { contain: size; contain-intrinsic-size: var(--icon); }

/* Layers. --gx and --gy are what stays free at the edges of the window, --aw and --ah the size that percentages are of. */
.L { position: fixed; inset-block-start: 0; inset-inline-start: 0; --gx: 0px; --gy: 0px; --aw: calc(100% - var(--gx)); --ah: calc(100% - var(--gy)); }
.L { width: max-content; max-width: calc(100% - var(--gx)); max-height: calc(100% - var(--gy)); }
.L.lx { width: 100%; }
.L.ly { height: 100% !important; }

/* `sticky`. Only the nearest scroll counts, and only if it scrolls along that axis. */
.Sy { --kt: 0px; --kb: 0px; --ks: auto; --ke: auto; }
.Sx { --kt: auto; --kb: auto; --ks: 0px; --ke: 0px; }
.Sb { --ks: 0px; --ke: 0px; }
.L { --kt: auto; --kb: auto; --ks: auto; --ke: auto; }
.kt, .kb, .ks, .ke { position: sticky; }
.kt { inset-block-start: var(--kt, auto); }
.kb { inset-block-end: var(--kb, auto); }
.ks { inset-inline-start: var(--ks, auto); }
.ke { inset-inline-end: var(--ke, auto); }

/* Baselines: a height that depends on the parent can't take part. */
.bl > .p:not(.as), .B.bl > .fy:not(.as), .B.bl > .fl:not(.as), .B > .ab.fy, .B > .ab.fl, .box > .ab { align-self: start; }
```

A program needs only the rules for classes it has. Where the kind of the parent is known, which is nearly everywhere, the compiler may also write what the rules come down to into the view's own rule: `flex: 1 1 0%` for `fx` in a `Row`.

## Classes of a view

Every view has `m`, one group of classes for each table below, and those of its [kind](#containers). `Layer`s have [their own](#layer).

Words used in the tables:

- A size is **own** when it is `.auto` or `.hug`. It is **set** when it isn't left at its default.
- A view **has a ratio** when `aspect` is set or it is an `Image` or `Icon`.
- An `Image` **covers** when its height is `.fill` or `%`.
- The **frame** is padding and border together, along one axis. For a `Scroll`, whose padding is inside of what scrolls, it is the border alone.
- *Content fills x*, *content fills y* and *content holds a scroll* are explained under [What a view says about its content](#what-a-view-says-about-its-content). The content of a vertical `Scroll` holds one: itself.

**Width.** The first line that applies:

| `width` | and | Classes | Values |
|---|---|---|---|
| own | height is px, `Image` without `aspect` | `w wr` | `width: max-content` |
| own | height is px, has a ratio | `w wr` | `width: calc(H * ratio)`. `H` is the height after `max_height` and `min_height`, and at least the frame. The ratio is `aspect`, or 1 for an `Icon` |
| own | `Icon` | `w` | `width:` its size plus the frame |
| own | `Image` that covers | `fx` | |
| `.auto` | content fills x | `fx` | |
| `.auto` | | | |
| `.hug` | | `hx` | |
| `320px` | | `w` | `width: 320px` |
| `50%` | | `w` | `width: 50%` |
| `.fill`, `2fr` | | `fx` | `--fx: 2` when it isn't 1 |

**Height.** The first line that applies:

| `height` | and | Classes | Values |
|---|---|---|---|
| own | `Image` without `aspect` | `hy` | |
| own | has a ratio | `hy ratio` | `--ratio:` `aspect`, or 1 for an `Icon` |
| `.auto` | content fills y | `fy` | |
| `.auto` | content holds a scroll, and neither `align_self` nor `max_height` is set | `st` | |
| `.auto` | | | |
| `.hug` | | `hy` | |
| `320px` | `Image` with `aspect` | `h ratio` | `height: 320px; --ratio:` `aspect` |
| `320px` | | `h` | `height: 320px` |
| `50%` | | `h p` | `height: 50%` |
| `.fill`, `2fr` | | `fy` | `--fy: 2` when it isn't 1 |

**Everything else.** All that apply:

| When | Classes | Values |
|---|---|---|
| Content holds a scroll, whatever the height is | `s` | |
| `fill` | `fl` | `--fl:` the weight |
| `Image` or `Icon` | `pic` | |
| `Image` that covers | `cover` | |
| `Icon` | `icon` | `--icon:` its size |
| `min_width`, `max_width`, `min_height`, `max_height` | | The CSS properties of the same names |
| `align_self` | `as`, `am` for `.start` and `.end`, `ab` for `.baseline` | `--ax` and `--ay`: the words of the [alignment](#alignment), `--ay` as in a `Row`. With `.baseline` and a height in `%`, `--ay: start` |
| `column_span: n` above 1 | `sp` | `--span: n` |
| `row_span: n` above 1 | | `grid-row: span n` |
| `sticky` | `kt` `kb` `ks` `ke` for top, bottom, start and end | |
| Padding | | `padding-block: top bottom; padding-inline: start end`. Not for a [`Scroll`](#scroll) |
| Borders | | `border-block-width: top bottom; border-inline-width: start end` |

`offset_x` and `offset_y` don't take part in layout: `translate: calc(x * var(--dir, 1)) y`, with `--dir: -1` in right-to-left content. `z` is `z-index`.

### Alignment

| `align`, `align_self` | Across, `--ax` | Down in a `Row` or `Flow`, `--ay` | Down in a `Box` or `Grid` |
|---|---|---|---|
| `.start` | `start` | `start` | `center` |
| `.center` | `center` | `center` | `center` |
| `.end` | `end` | `end` | `center` |
| `.stretch` | `stretch` | `stretch` | `stretch` |
| `.baseline` | `start` | `first baseline` | `first baseline` |
| `.top_start` `.top` `.top_end` | `start` `center` `end` | `start` | `start` |
| `.bottom_start` `.bottom` `.bottom_end` | `start` `center` `end` | `end` | `end` |

### Containers

| Kind | Classes | Values, when set |
|---|---|---|
| `Row` | `R`; `bl` with `align: .baseline` | `gap`, `align-items:` down, `justify-content` |
| `Flow` | `R flow`; `bl` with `align: .baseline` | `gap: 4px 8px` (`line_gap` or else `gap`, then `gap`), `align-items:` down, `justify-content` |
| `Column` | `C` | `gap`, `align-items:` across, `justify-content` |
| `Box` | `B box` | `align-items:` down (`start` for `.baseline`), `justify-items:` across |
| `Grid` | `B grid`, and `cN` for a count or list of N columns or `fit`; `bl` with `align: .baseline` | `gap: 4px 8px` (`line_gap` or else `gap`, then `gap`), `align-items:` down, `justify-items:` across, `align-content: stretch` when `align` is `.stretch` or not set, `grid-template-columns` |
| `Scroll`, `Layer` | See [Scroll](#scroll) and [Layer](#layer) | |

`justify` is `justify-content`: nothing for `.start`, `safe center`, `safe end`, `space-between`, `space-around`, `space-evenly`.

`columns` is `grid-template-columns`:

| `columns` | CSS |
|---|---|
| `3` | `repeat(3, minmax(0, 1fr))` |
| `.fit(min: 240px)` | `repeat(auto-fill, minmax(min(240px, 100%), 1fr))` |
| `[200px, .hug, 2fr]` | `200px max-content minmax(0, 2fr)` |

A `Grid` with `.fit` columns is two elements when `min_width` or `max_width` is set, or `aspect` together with `min_height` or `max_height`. The outer one is the view and has the class `limit` in place of `B grid fit`. The inner one has `B grid fit` and the values of this table, but not `m`.

### Other views

**Text** is a block element with the text inside: `white-space: pre-wrap; overflow-wrap: break-word`. An empty one is still one line high: `:empty::before { content: "\200b" }`.

With `overflow: .ellipsis` or `.clip` it is two elements. The outer one is the view and also has the class `cut`; the inner one has `overflow: hidden` and

- for one line, `white-space: nowrap`, and `text-overflow: ellipsis` for `.ellipsis`;
- for more, `display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: n` for `.ellipsis`, and `max-height: calc(n * 1lh)` for `.clip`.

**TextInput** is two elements. The outer one is the view and also has the class `cut`; the inner one is the `<input>` or `<textarea>` with `display: block; width: 160px; min-width: 100%; max-width: 100%`, no margin, border or padding, and `field-sizing: content` for a `<textarea>`.

**Image** is an `<img>`. It says how the picture fits into its box with `object-fit`. A picture that isn't there yet has the size 0, unless `width` and `height` attributes tell the browser what it will be.

**Icon** is an `<svg>` with a `viewBox` and no `width` or `height` attributes.

**Canvas** is a `<div>` with `position: relative`, and in it a `<canvas>` with `position: absolute; inset: 0; width: 100%; height: 100%`, so that its pixels don't count as content.

**Platform** views are a `<div>` with the class `cut` around whatever the native component makes.

**Custom layouts** are a `<div>` with `position: relative`. Its children are `position: absolute` and get `inset-inline-start`, `top`, `width` and `height` from the program's `arrange`, which runs in JavaScript.

- In CSS the content of the element is empty, so its widths are given to it: `display: grid; grid-template-columns: minmax(Lpx, Npx)`. `N`, the natural width, is what `arrange` returns with unlimited width, or the natural width of the widest child when that is unlimited too. `L` is the least width of the widest child.
- Children that aren't placed get `visibility: hidden` and no size.
- A custom layout has no baseline, and its children say nothing about filling or scrolling.

### Scroll

Two elements. The outer one is the view: it has the size, limits and border, and the class `scroll`, with `cut` when it scrolls horizontally or both ways. The inner one scrolls. It has the padding and is the container of the children, and it doesn't have `m`.

| `axis` | Inner element |
|---|---|
| `.vertical` | `C Sy` |
| `.horizontal` | `R Sx` |
| `.both` | `C Sy Sb` |

With padding, the inner element also gets the padding as negative numbers, because views stick to the edge and not to the padding: `--kt: -12px` for the top and `--kb` for the bottom unless the axis is `.horizontal`, `--ks` and `--ke` for start and end unless it is `.vertical`. Edges without padding are left out.

Scroll bars must not take space: `scrollbar-width: none`, with a thumb drawn over the content, or the overlay scroll bars of the system.

### Layer

A `Layer` is a container like `Column` with other sizes. Whatever it is written in, it is laid out in the window. Its element has the classes `m C L` and these in place of the ones above:

| Classes | When | Values |
|---|---|---|
| `w` | Width is px, or follows from the height as in the table for widths | `width` |
| `w` | Width is `50%` | `width: calc(var(--aw) * 0.5)` |
| `lx` | Width is `.fill`, or `.auto` when the content fills x | |
| `ly` | `fill`, or height is `.fill`, or `.auto` when the content fills y | |
| `ratio` | `aspect`, own height and no `fill` | `--ratio` |
| `h` | Height is px | `height` |
| `h` | Height is `50%` | `height: calc(var(--ah) * 0.5)` |

- `align` is `align-items:` across, as for a `Column`. Padding, borders and minimums are as for other views.
- `max_width: 480px` is `max-width: min(100% - var(--gx), 480px)`, and `max_height` the same with `--gy`.
- `gap` is not a CSS property here. For the anchors in the window it keeps the layer away from the edges: `--gx` and `--gy` are twice the gap for `.window`, and for the others the gap along each axis whose edge they name: `--gy` for `.window_top`, both for `.window_top_end`.
- For the anchors that refer to the parent, the script sets `--aw` and `--ah` to the size of the parent in px, because percentages are of that.
- The script also sets `inset-inline-start` and `inset-block-start`, as `mosaic_layout::place_layer` finds them: beside the parent, on the other side when it doesn't fit and there is more room, and inside the window. They have no influence on the size.

## What a view says about its content

An `.auto` size may act as `.fill`, and views that hold a `Scroll` may shrink. CSS has no way to ask for this, so the compiler works it out from three facts about each view. Children in a `Layer` don't count, and neither does the `Layer` itself.

**About the content** of a view. "A child does" means that the child has the fact of the same name in the next table:

| Kind | Content fills x | Content fills y | Content holds a scroll |
|---|---|---|---|
| `Row` `Column` `Box` `Layer` | a child does | a child does | a child does |
| `Flow` | a child does | no | no |
| `Grid` | `columns` is a count, `.fit`, or a list with an `fr` | no | no |
| `Scroll(axis: .vertical)` | a child does | no | yes |
| `Scroll(axis: .horizontal)` | no | a child does | a child does |
| `Scroll(axis: .both)` | no | no | yes |
| anything else | no | no | no |

**About the view** itself, as its parent sees it. The main axis of the parent is x for `Row`, `Flow` and a horizontal `Scroll`, both for `Box` and `Grid`, and y for the others. *Filled x* and *filled y* mean that `fill` is set and applies to that axis.

| Fact | True when |
|---|---|
| Fills x | filled x, or width `.fill`, or width `.auto` and its content fills x — but not when it has a ratio and its height is px |
| Fills y | filled y, or height `.fill`, or height `.auto` and its content fills y — but not when it has a ratio |
| Holds a scroll | its content holds one, and filled y or the height is neither px nor `%` nor own with a ratio |

An `Image` that covers, or is filled y, is different: it fills x only for a parent whose main axis is x, and fills y only for one whose main axis is y.

## When things change

- **Values** can change at any time without touching anything else.
- **Kinds of sizes**, as when `width` goes from `.auto` to `320px`, change the classes of that view, and the facts it tells its parent.
- **Children** that come and go may change facts. The script needs this only for a container with an `.auto` size (or a `Scroll`) whose children aren't all known at build time. Such a container counts its children for each fact. When a count leaves or reaches 0, it changes its own
  classes and tells its parent, which stops as soon as nothing changes. For everything else the compiler writes the classes down.
- **A slot or a `for`** in a container whose size isn't `.auto` needs nothing, because the facts end there.
- **`when` with conditions that CSS checks itself** (`hovered`, `window.width`) can't change classes. The rule contains what the style sheet says for the classes that the view would have, for the kind of the parent, and resets what it says for the ones it wouldn't. If that would change what the parent is told, the condition is checked in JavaScript instead.
- **Queries for `self.width`** need `container-type: inline-size`, which makes the natural and least width of the content 0. Use it only when nothing around the view asks for them: its width is px, or every container around it, up to one of a fixed width, stretches or fills. Otherwise use a `ResizeObserver`.

## Properties and their CSS

What the classes come down to. `—` means that nothing is written.

| In a | `.auto` | `.hug` | `320px` | `50%` | `2fr` | `fill: 2fr` |
|---|---|---|---|---|---|---|
| **Width** | | | | | | |
| `Row`, `Flow` | `flex: 0 1 auto` | the same | `flex: 0 0 auto; width: 320px` | `flex: 0 0 auto; width: 50%` | `flex: 2 1 0%` | `flex: 2 1 0%; width: auto` |
| `Column` | — | `width: fit-content` | `width: 320px` | `width: 50%` | `width: 100%` | ignored |
| `Box`, `Grid` | — | `width: fit-content` | `width: 320px` | `width: 50%` | `width: 100%` | `width: 100%; height: 100%` |
| **Height** | | | | | | |
| `Row`, `Flow` | — | `height: fit-content` | `height: 320px` | `height: 50%` | `align-self: stretch` | ignored |
| `Column` | — | `height: fit-content` | `height: 320px` | `height: 50%` | `flex: 2 1 0%` | `flex: 2 1 0%; height: auto` |
| `Box`, `Grid` | — | `height: fit-content` | `height: 320px` | `height: 50%` | `height: 100%` | see above |

In a `Column` everything else has `flex: none`, and what holds a scroll has `flex-shrink: 1; min-height: 0`.

## Why

Rules in the style sheet that look odd, and what goes wrong without them.

- **`flex: 2 1 0%`, not `flex: 2`.** Filling children start from nothing but their frame, and no `min-width: 0` is set: the automatic minimum of CSS is the least width of the content, which is exactly the floor in section 10. The percentage makes the basis act as `auto` in a column of no given height, so its content isn't crushed.
- **`flex-shrink: 0` for `w`.** Fixed sizes never shrink. A row shrinks all others in proportion to their natural width without the frame, down to their least width, which is what flex does.
- **Text that is cut has two elements.** With `overflow: hidden` on the item itself, the item could shrink to 0, but the row around it would still count the whole text as its least width, and so would everything further out. `minmax(0, 1fr)` in a grid around it has a least width of 0 and the natural width of the text.
- **`TextInput` has two elements** for the same reason, and because browsers have rules of their own for the least width, the baseline and percentages of form controls.
- **A `Scroll` has two elements.** A flex item that scrolls has a least size of 0, but in its ancestors its content still counts. Padding of the scrolling element is the other reason: it scrolls with the content, and must not limit how small the scroll can get.
- **`Scroll` and definite sizes.** Something scrolls only if its height is limited. `flex-shrink: 1; min-height: 0` on all views from the scroll outwards (`s`) passes on the limit through columns, `align-self: stretch` (`st`) through rows, boxes and grids. It ends at a height in px, which is a limit itself.
- **`.box { grid-template: 100% / 100% }`** makes percentages and `.fill` in a `Box` mean the box. With `auto` tracks a child that is too large would make the cell larger than the box, and `.center` would center in that.
- **`minmax(0, 1fr)`**: a plain `1fr` can't be narrower than its content, so columns of the same weight would have different widths.
- **`.grid { grid-auto-rows: minmax(max-content, auto) }`**: rows hug. With `auto` alone, a row with a scroll or picture in it would get lower than its content when the grid has too little height.
- **`span min(var(--span), var(--in))`**: a span of more columns than there are would add columns.
- **`.limit`**: how many columns fit is found from `max-width` before the width is known, although the grid may end up narrower.
- **`.fit` and spans**: a browser doesn't tell how many columns `auto-fill` made, so a view that spans more than one covers the whole line. The rule in section 10 is the same.
- **`hx` and not `align-self: start`**: a hugging view is never stretched but still follows `align`.
- **`ratio` has `min-height: 0`**: CSS makes a box with `aspect-ratio` as high as its content anyway. Section 10 doesn't, so that the height follows from the width alone.
- **`calc(H * ratio)`** for a width that follows from the height: with `aspect-ratio` alone, padding, limits and flex each change which side wins.
- **A `Layer` has `width: max-content`.** With `auto` its width would depend on how far from the edge of the window it starts.
- **`cover` has `contain: size`**: a picture that fills its place must not make the place larger. Without it, the height of a row would follow from the picture that is meant to follow the row.
- **`!important`** after `fl`: `fill` wins over `width` and `height` along the main axis, which the child can't know. The other one, on `.box > .m`, wins over spans.
- **`--kt` and the like.** A browser subtracts the padding of the scrolling element, so without `--kt: -12px` a view would stick 12px below the edge. They are custom properties because a sticky view can be anywhere in the scroll, and each scroll sets all of them again so that nothing comes from one further out.
  `auto`, for the axis along which it doesn't scroll, keeps a view from being moved when it sticks out there.
- **`.cut` has `grid-auto-rows: max-content`**, so that text in a view that is lower than a line keeps its height and its baseline.

Right-to-left needs nothing but `dir="rtl"`: all properties here are logical.

## Where a browser differs

The comparison allows 0.6px, because browsers lay out in steps of 1/64 px and round borders to whole pixels. Apart from that:

- **Lines that exactly fit.** Where a width comes out of a division, as in a grid of three columns, text or a `Flow` that fits exactly may still wrap, or the other way around, because of 1/64 px. This happens in about 1 of 20,000 random trees, and `tests/css` reports them separately.
- **What sticks out.** A browser also scrolls to things that stick out of the views in a scroll. The engine doesn't count them. A program has them only where `mosaic check` reports that something overflows, or with `offset_x` and `offset_y`.
- **Scrolls without room.** A scroll that is smaller than its padding scrolls a few pixels less, and one with a width or height of 0 doesn't scroll. Nothing of it can be seen in either case.
- **Pictures that can't be loaded** have the size 0 in the engine. A browser may show the `alt` text in place of one, which takes space.
- **Text** breaks into lines by the browser's own rules and font metrics, unless the program is built with `.exact`.
- **Custom layouts** run after the browser's layout, so a program that makes one depend on its own size settles one step later. It is done before anything is painted.
