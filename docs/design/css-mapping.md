# Layout in CSS

The web target leaves layout to the browser. This document says which CSS gives the same boxes as [section 10 of language.md](language.md#10-layout-model), which `mosaic_layout` computes on every other target.
It is meant to be followed literally: [`tests/css`](../../tests/css/README.md) reads the style sheet below out of this file, gives random trees the classes described here, and compares every box in a browser with the engine.
Boxes are the same in Chromium, Firefox and Safari except where [the end of this document](#where-a-browser-differs) says so.

Contents: [Parts](#parts) · [Stylesheet](#stylesheet) · [Classes of a view](#classes-of-a-view) · [Containers](#containers) · [Other views](#other-views) · [Text and its directions](#text-and-its-directions) · [What a view says about its content](#what-a-view-says-about-its-content) ·
[When things change](#when-things-change) · [Properties and their CSS](#properties-and-their-css) · [Why](#why) · [Where a browser differs](#where-a-browser-differs)

## Parts

The CSS of a view has two parts.

- **Classes** say what kind of size and place a view has. Their rules are in one fixed style sheet, because what a size means in CSS depends on the kind of the parent: `.R > .fx` is a filling child of a row, `.C > .fx` one of a column.
- **Values** are the numbers: `width: 320px`, `gap: 8px`, `--fx: 2`. They are inline styles, or rules made by the compiler.

Values must win over the style sheet, except over its `!important` rules. So the style sheet is in a cascade layer (`@layer{…}`), and everything else outside of it: rules in a layer lose against others however strong their selectors are, and their `!important` still wins. The reset of the browser's own elements goes into the same layer, before the style sheet.

The `<body>` has the class `C` and is as large as the window, so the outermost view is laid out like the only child of a `Column` of that size.

The class of a container must be on the parent element of its children's elements. Nothing may stand between them, except where this document says so. Comments and empty text nodes are fine.

Most views are one element. A few are two or three: text that is cut or has a `text_direction`, `TextInput`, `Scroll`, a `Grid` with `.fit` or `.fill` and limits, and [some pictures and canvases](#pictures-of-two-elements). Then *the view* is the outermost one. It has the classes and values of the tables below, and everything that its parent looks at.

## Stylesheet

```css
/* Every view. */
.m { box-sizing: border-box; margin: 0; padding: 0; border: 0 solid; flex: none; }

/* Containers: rows, columns, and boxes and grids, whose children have cells. */
.R { display: flex; align-items: center; }
.C { display: flex; flex-direction: column; align-items: stretch; }
.B { display: grid; align-items: normal; justify-items: stretch; }
.flow { flex-wrap: wrap; align-content: flex-start; }
.box { grid-template: minmax(0, 1fr) / 100%; }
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

/* Views of two elements: a grid with `.fit` or `.fill` columns and limits, and what is cut. */
.limit { display: grid; grid-template: 100% / 100%; }
.limit:has(> .B:empty) { contain: layout; }
.cl { display: grid; grid-template: minmax(0, 1fr) / minmax(0, 1fr); }
.cut { display: grid; grid-template-columns: minmax(0, 1fr); grid-auto-rows: max-content; }

/* What is inside of `.cut`: text, and fields, which cover its padding. */
.ell { display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 1; overflow: hidden; word-break: break-all; unicode-bidi: plaintext; }
.clip { white-space: pre; overflow: clip; unicode-bidi: plaintext; }
.cut > input, .cut > textarea { display: block; box-sizing: content-box; width: 160px; min-width: 100%; max-width: 100%; min-height: 100%; max-height: 100%; margin: 0; padding: inherit; border: 0; }
.cut > textarea { field-sizing: content; }
.area { grid-auto-rows: minmax(0, 1fr); }

/* Scrolls: what scrolls, S…, is a plain block around the container of the children, X Y Z. `.scroll` is an element around both. */
.Sy { overflow: hidden auto; }
.Sx { overflow: auto hidden; }
.Sb { overflow: auto; }
.Sy > .Y.fy { min-height: 100%; }
.Sx > .X { width: max-content; min-width: 100%; height: 100%; }
.Sb > .Z { width: max-content; min-width: 100%; }
.X { align-items: stretch; }
.scroll { display: flex; }
.scroll.cut { display: grid; grid-template-rows: 100%; }
.scroll > * { flex: 1 1 auto; }

/* `align_self`. In a grid, `ac` is only about the height. */
.R > .as { align-self: var(--ay); }
.C > .as { align-self: var(--ax); }
.B > .as { align-self: var(--ay); justify-self: var(--ax); }
.box > .am { align-self: center; }
.grid > .ac { justify-self: stretch; }
.grid > .ac.wr { justify-self: start; }
.grid > img.ratio.ac:not(.w, .hx, .fx) { width: auto; }

/* Widths. */
.R > .m { flex: 0 1 auto; }
.R > .w { flex-shrink: 0; }
.rel > .w { flex-grow: 1; }
.fx { --fx: 1; }
.fy { --fy: 1; }
.R > .fx { flex: var(--fx) 1 0%; }
.C > .fx, .B > .fx { width: 100%; }
.C > .hx, .B > .hx { width: fit-content; }

img.ratio { width: fit-content; }

.R > .Sy:not(.w), .R > .Sy.fl { min-width: min-content; }

/* Heights. A picture's follows from its width, in Safari only with `auto`. That would be stretched in a row with `str`. */
.hy { height: fit-content; }
.pic.hy { height: auto; }
.R.str > .pic.hy:not(.as), .X > .pic.hy:not(.as) { align-self: start; }
.C > .fy { flex: var(--fy) 1 0%; }
.R > .fy { align-self: stretch; }
.B > .fy { height: 100%; }
.R > .st, .B > .st:not(.fl) { align-self: stretch; }

/* `aspect`. */
.ratio { aspect-ratio: var(--ratio); min-height: 0; }
.C > .ratio { min-width: 0; }
.C > .ratio.fl, .B > .ratio.fl { aspect-ratio: auto; min-height: auto; }

/* `fill`. */
.R > .fl { flex: var(--fl) 1 0%; width: auto !important; }
.C > .fl { flex: var(--fl) 1 0%; height: auto !important; }
.Sy > .Y > .fy, .Sy > .Y > .fl { flex-basis: 0px; }
.B > .fl { width: 100% !important; height: 100% !important; }

/* In a box, views that fill have no say in how large it is where others don't fill: --nx to --xy are their limits. */
.ox > .m { --nx: 0px; --xx: 100%; }
.oy > .m { --ny: 0px; --xy: 100%; }
.ox > :is(.fx, .fl):not(.cover) { width: var(--nx) !important; min-width: min(100%, var(--xx)) !important; max-width: none !important; }
.oy > :is(.fy, .fl):not(img) { height: var(--ny) !important; min-height: min(100%, var(--xy)) !important; max-height: none !important; }

/* A word that is longer than its place breaks. */
.R > .tx, .C > .tx:not(.w), .B > .tx { max-width: 100%; }

/* What cuts or scrolls something shrinks, and what holds such a view. A field with several lines keeps one. */
.C > .s:not(.h, .ratio), .C > .s.fl { flex-shrink: 1; min-height: var(--line, 0px); }
.Y > .s:not(.h, .ratio), .Y > .s.fl { flex-shrink: 0; min-height: auto; }

/* Content of scrolls is never narrower than it wants to be along the axis. */
.X > .m { flex-shrink: 0; }
.X > .tx { max-width: none; }
.X > .fx, .X > .fl { min-width: max-content; }
.Z > .m:not(.w, .L) { min-width: max-content; }

/* Pictures. */
.pic { min-width: 0; max-width: 100%; }
.pic.w { max-width: none; }
.R > .pic.fl, .B > .pic.fl { max-width: 100%; }
.X > .pic.m, .Z > .pic.m { max-width: none; }
.cover, :is(.B, .C) > .pic.fl:not(.rel) { contain: size; }
.C > .pic.fl:not(.w, .icon), .C > .pic.fl.wr:not(.icon) { width: 100% !important; }
.icon { contain: size; contain-intrinsic-size: var(--icon); }

/* Icons of two elements. With `by` the height is `--by`, which follows from the width. */
.icon.rel { contain: layout; display: grid; grid-template: var(--icon) / minmax(var(--least, 0px), var(--icon)); min-height: 0; }
.icon.by { display: block; height: fit-content; }
.by::before { content: ""; display: grid; grid-template-columns: minmax(var(--least, 0px), var(--icon)); padding-block-start: var(--by); }

/* Canvases: the view itself, or `.over` in it. `.rel` is what elements that don't take part in layout are placed in. */
.rel { position: relative; }
canvas { display: block; }
canvas:not(.pic) { contain: size; }
.over { position: absolute; inset: 0; box-sizing: border-box; width: 100%; height: 100%; padding: inherit; }
.B:not(.al, .av) > canvas:not(.hy, .as) { align-self: stretch; }

/* The width of a picture with a height in px follows from that, in Safari only with `auto`. A cell has room for it only with `min-width: auto`. */
.wr { width: auto; }
.B > .wr { min-width: auto; }
.C:not(.al) > .wr:not(.as) { align-self: start; }
.B:not(.al) > .wr:not(.as) { justify-self: start; }

/* In a grid, Safari takes the height of all of it for 100%. */
.grid > :is(img, canvas):is(.fy, .fl) { height: auto !important; align-self: stretch !important; }

/* Firefox measures these wrong where they are stretched, as they are without `al` around them. */
.C:not(.al) > .ratio:not(.w, .hx, .as, .L), .B:not(.al) > .ratio:not(.w, .hx, .as, .L), .B:not(.al) > .pic:not(.w, .hx, .as) { width: 100%; }

/* Layers. --gx and --gy are what stays free at the edges of the window, --aw and --ah the size that percentages are of. */
.L { position: fixed; inset: 0 auto auto 0; overflow: visible; --gx: 0px; --gy: 0px; --aw: calc(100% - var(--gx)); --ah: calc(100% - var(--gy)); }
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
- px in `width` and `height` of an `Icon` are those of its drawing. **Add the frame first.** All tables here mean the sum.
- A view **goes by its width** when it is the root view of a component that uses `self.width`, also through calls. What it shows has no say in that width. An `Image` or `Icon` needs an element around it for that, which has the width and is the root then.
- *Content fills x*, *content fills y*, *content holds a scroll* and *can be cut short* are explained under [What a view says about its content](#what-a-view-says-about-its-content). The content of a vertical `Scroll` holds one: itself.

**Width.** The first line that applies:

| `width` | and | Classes | Values |
|---|---|---|---|
| own | height is px, `Image` without `aspect` | `w wr` | `width: max-content` with `min_width` in a `Box` or `Grid` |
| own | height is px, has a ratio, and it doesn't go by its width | `w wr` | `width: calc(H * ratio)`. `H` is the height after `max_height` and `min_height`, and at least the frame. The ratio is `aspect`. An `Icon` without `aspect` has `width: H - Y + X` |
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
| own | `Icon` with a width that is own or px, and no `fill` | `h` | `height: calc(W / aspect)`, or `W - X + Y` without `aspect`. `W` is the width after `max_width` and `min_width`, and at least the frame. `X` and `Y` are the frame across and down |
| own | `Icon`, not filled y | `hy by` | `--by: calc((100% + X) / aspect - Y)`, or `--by: 100%` without `aspect` |
| own | `Icon` | `hy` | |
| own | has a ratio | `hy ratio` | `--ratio:` `aspect` |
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
| It can be cut short, whatever the height is | `s` | `--line` for a `TextInput` with several lines, see [there](#other-views). Of its limits only a length counts for it |
| `Text` without `max_width`, unless its width is in px or `%`, or the height gives it. With `fill`, whatever its width is | `tx` | |
| `Box`, and a child [doesn't fill](#what-a-view-says-about-its-content) x | `ox` | |
| `Box`, and a child doesn't fill y | `oy` | |
| Fills x or has `fill`, in a `Box` with `ox` | | `--nx:` `min_width`, `--xx:` `max_width`, those that are set, without a `min_width` in `%` and a `max_width` of `.hug` |
| Fills y or has `fill`, in a `Box` with `oy` | | `--ny:` `min_height`, `--xy:` `max_height`, those that are set |
| `fill` | `fl` | `--fl:` the weight |
| `Image` or `Icon` | `pic` | |
| `Image` that covers | `cover` | |
| `Icon` | `icon` | `--icon:` its size, or more [with `by`](#pictures-of-two-elements) |
| `Image` without `aspect`, height is px and not more than the frame, and neither is `min_height` | | `min-height:` the frame |
| `min_width`, `max_width`, `min_height`, `max_height` | | The CSS properties of the same names. A percentage stays one, also `0%`, and `.hug` is [mostly the size itself](#limits-of-hug). In a `layout`, percentages are left out |
| `align_self` | `as`; `am` for `.start` and `.end`; `ab` for `.baseline`; `ac` for `.start`, `.center`, `.end` and `.baseline` | `--ax` and `--ay`: the words of the [alignment](#alignment), `--ay` as in a `Row`. With `.baseline` and a height in `%`, `--ay: start` |
| `column_span: n` above 1 | `sp` | `--span: n` |
| `column_span: .all`, unless the grid has one column | `sp` | `--col: 1 / -1` |
| `row_span: n` above 1 | | `grid-row: span n` |
| `sticky` | `kt` `kb` `ks` `ke` for top, bottom, start and end | |
| It goes by its width | | `contain: inline-size`, which `container-type: inline-size` brings along. A `Grid` also has `contain-intrinsic-inline-size: 0px`, or the lengths among its `columns` would still count. Not for a `<canvas>`: the style sheet gives it `contain: size` |
| It goes by its height and is in a `Column` or `Scroll` | | `flex-basis: 0px`, because the `0%` of the style sheet is the height of the content where nothing around has a height, and `min-height: 0px` without a `min_height` |
| Fills y, or has `fill`, in a vertical `Scroll`, with a `min_height` | | `flex-basis: auto; flex-shrink: 0`, because `min-height` takes the place of the height of the content, which would stick out. In a sideways `Scroll`, `flex-basis: auto` where it fills x and has a `min_width` |
| Padding | | `padding-block: top bottom; padding-inline: start end`. A [`Scroll`](#scroll) has it further inside |
| Borders | | `border-block-width: top bottom; border-inline-width: start end`. Colors and styles of single edges are logical too: `border-block-start-color`, `border-inline-end-style` and so on. Browsers divide a corner between two edges along the line from its outer to its inner corner |

`offset_x` and `offset_y` don't take part in layout: `translate: calc(x * var(--dir, 1)) y`, with `--dir: -1` in right-to-left content. `z` is `z-index`.

`theme: T` is no class but the attribute `data-theme`, on the element itself. The rule of each theme that is used so sets all tokens that the program has as variables, in its light or its dark form. A program that sets no theme for a part has none of these rules. A `Layer` is always inside the element of the view that it is written in, also while the browser shows it above everything else. So it has the theme of that part without doing anything, and so has its scrim.

### Limits of `.hug`

Firefox doesn't know `min-height: fit-content` and `max-height: fit-content` at all, and in Chromium the second does nothing for a grid. But "300px high, and at most as high as the content" is the same as "as high as the content, and at most 300px". So the two change places: the height becomes that of the content, and what the view asked for becomes the limit.

| Height | Limit | CSS |
|---|---|---|
| `300px` or `50%` | `max_height: .hug` | `height: fit-content; max-height: 300px` |
| `300px` or `50%` | `min_height: .hug` | `height: fit-content; min-height: 300px`, or `max_height` if that is less |
| Fills a cell or is stretched in it | either | the same with `100%`, and at the top where it would stand on a baseline |
| Fills a `Row` or is stretched in it | `max_height: .hug` | `height: fit-content; max-height: 100%`. In a `Flow` nothing limits it |
| Fills a `Column` | `max_height: .hug` | `height: fit-content`, without a weight |
| Fills a `Row` or `Column` | `min_height: .hug` | `min-height: fit-content`. Only the browser knows how much its share is |
| Its own | either | nothing, but with `min_height` it can't be cut short |
| Any | both | `height: fit-content` |

For an `Icon`, a `Canvas`, a `TextInput` with one line and an `Image` that covers, the height of the content is a length, so `.hug` is that length.

For widths `fit-content` works as a limit, with these exceptions:

- **In a `Row`**, a width in px or `%` changes places with `min_width: .hug` in the same way, with `flex-shrink: 0`, unless nothing asks the `Row` for its natural width. While the `Row` looks for its natural width, Chromium doesn't count `min-width: fit-content` of what is in it.
- **An `Image`** has 0 as its least width, but CSS takes that of the picture. So `.hug` is `max-width: 100%` and `width: fit-content`, and in a `Row` `flex-shrink: 0`.
- **What fills a `Box`** with `ox` and has `max_width: .hug` is `width: fit-content; max-width: 100%`.
- **A `Layer`** changes places like a height, because `fit-content` goes by the room beside it and not by the window. Only one that fills has `min-width: min-content`.

### Alignment

| `align`, `align_self` | Across, `--ax` | Across in a `Grid` | Down, `--ay` | Down in a `Box` |
|---|---|---|---|---|
| `.start` | `start` | `stretch` | `start` | `center` |
| `.center` | `center` | `stretch` | `center` | `center` |
| `.end` | `end` | `stretch` | `end` | `center` |
| `.stretch` | `stretch` | `stretch` | `normal` | `normal` |
| `.baseline` | `start` | `stretch` | `first baseline` | `start` |
| `.top_start` `.top` `.top_end` | `start` `center` `end` | the same | `start` | `start` |
| `.bottom_start` `.bottom` `.bottom_end` | `start` `center` `end` | the same | `end` | `end` |

`normal` stretches like `stretch`, but not pictures. For `align_self: .stretch`, an `Image` or `Icon` needs `--ay: start`, and `--ax: start` with `wr`. An `Image` with `aspect` whose width is `.auto` and height its own needs `width: auto`. A `<canvas>` needs `--ay: stretch`.

In a `Scroll`, `safe center` and `safe end` take the place of `center` and `end`, because nobody can scroll to what is before the start of the content.

### Containers

| Kind | Classes | Values, when set |
|---|---|---|
| `Row` | `R`; `bl` with `align: .baseline`, `str` with `.stretch` | `gap`, `align-items:` down, `justify-content` |
| `Flow` | `R flow`; `bl` and `str` as for a `Row` | `gap: 4px 8px` (`line_gap` or else `gap`, then `gap`), `align-items:` down, `justify-content` |
| `Column` | `C`; `al` when `align` is set to something that isn't `.stretch` | `gap`, `align-items:` across, `justify-content` |
| `Box` | `B box`; `al` as for a `Column` | `align-items:` down in a `Box`, `justify-items:` across |
| `Grid` | `B grid`, and `cN` for a count or list of N columns, or `fit` for `.fit` and `.fill`; `al` with a name that has `top` or `bottom` in it, `av` with `.start`, `.center`, `.end` and `.baseline`; `bl` with `.baseline` | `gap: 4px 8px` (`line_gap` or else `gap`, then `gap`), `align-items:` down, `justify-items:` across with `al`, `align-content: stretch` when `align` is `.stretch` or not set, `grid-template-columns`, `grid-template-rows` |
| `Scroll`, `Layer` | See [Scroll](#scroll) and [Layer](#layer) | |

`justify` is `justify-content`: nothing for `.start`, `safe center`, `safe end`, `space-between`, `space-around`, `space-evenly`.

`columns` is `grid-template-columns`:

| `columns` | CSS |
|---|---|
| `3` | `repeat(3, minmax(0, 1fr))` |
| `.fit(min: 240px)` | `repeat(auto-fill, minmax(min(240px, 100%), 1fr))` |
| `.fit(min: 240px, most: 3)`, with a `gap` of 8px | `repeat(auto-fill, minmax(max(min(240px, 100%), (100% + 8px) / 3.5 - 8px), 1fr))` |
| `.fill(…)` | the same as `.fit` with `auto-fit` in place of `auto-fill` |
| `[200px, .hug, 2fr]` | `200px max-content minmax(0, 2fr)` |

`rows` is `grid-template-rows`, with the entries of a list of columns: `[.hug, 1fr, .hug]` is `max-content minmax(0, 1fr) max-content`.

A `Grid` with `.fit` or `.fill` columns is two elements when `min_width` or `max_width` is set, or `aspect` together with `min_height` or `max_height`. The outer one is the view and has the class `limit` in place of `B grid fit`. The inner one has `B grid fit` and the values of this table, but not `m`.

When only the running program knows how many columns there are, it sets `--n` on the element of the `Grid` to that number, and the style sheet says `span min(…, var(--n))` for children that cover several. If such a `Grid` itself covers several columns of another one like it, it is two elements as well, and `--n` is on the inner one. Its own number would hide that of the grid around it.

### What cuts

`clip: true` is `overflow: clip`. It also lets the view get smaller than its content, in a way that doesn't show further out, so most of these views are two elements. The outer one is the view and has the class `cl`. In it is the container with its own classes and values from the table above, but without `m`:

```html
<div class="m s cl" style="padding: 8px"><div class="C" style="gap: 8px">…</div></div>
```

- A **`Box`** is one element with both: `m B box cl`.
- A **`Row`, `Column`, `Flow` or `Grid`** is one element without `cl` and with `min-width: 0` in these cases:
  - Its height is what something inside follows: a height in `%`, or in a `Column` several children that fill y or one with a weight below 1, through any number of `Row`s, `Flow`s and `Column`s. The outer element would hide from them that the height is given.
  - There is nothing in it.
  - Nothing around it asks for the least width of its content: its width is in px and no `fill` takes the place of that, or every container out to such a one, or to the window, stretches it. It can also be in a `Row` or `Flow` of which that is true.
- A **`Grid` with `.fit`** that would have `limit` has `cl` in its place.
- A **`Text`** has `cut`, as with `overflow`, and a `<span>` around the text.
- A **`Scroll`** consists of three elements and has `cut`.
- `Image`s and `Icon`s are always cut, and nothing changes for them.

### Other views

**Text** is a block element with the text inside: `white-space: pre-wrap; overflow-wrap: break-word`. An empty one is still one line high: `:empty::before { content: "\200b" }`. With `max_lines: 3` it also has `overflow: clip` and `max-height: 3lh`, plus its padding and border: `calc(3lh + 16px)`.

With `overflow: .ellipsis` or `.clip` it is two elements. The view also has the class `cut`, and in it is an element for the text:

| `overflow` | Class | Values |
|---|---|---|
| `.ellipsis`, one line | `ell` | |
| `.ellipsis`, `max_lines: 3` | `ell` | `-webkit-line-clamp: 3; word-break: normal` |
| `.ellipsis`, `max_lines: 0` | `ell` | `-webkit-line-clamp: none; word-break: normal` |
| `.ellipsis`, `wrap: .off`, `max_lines: 3` or 0 | `ell` | `text-overflow: ellipsis; word-break: normal`, and `-webkit-line-clamp: 3`, or `99999` for 0 |
| `.clip` | `clip` | `max-height: 3lh` with `max_lines: 3` |
| `.wrap`, with a `text_direction` | | `display: flow-root`. With `max_lines: 3` also `overflow: clip; max-height: 3lh` |

```html
<p class="m cut"><span class="ell">A long title</span></p>
```

One element is enough for `.ellipsis` where one character more or less doesn't matter: `<p class="m ell" style="min-width: 0">` can shrink to nothing as well, but the views around it count one character as its least width instead of 0.

**TextInput** is two elements. The view also has the classes `cut` and `area`. In it is the `<input>` or `<textarea rows=1>`, with the padding of the view as a negative margin:

```html
<div class="m cut area" style="padding-block: 8px; padding-inline: 12px"><input style="margin-block: -8px; margin-inline: -12px"></div>
```

The field inherits the padding and so covers all of the view, and a click anywhere in it places the caret. Without padding there is no margin. The border belongs to the view. An `<input>` keeps its line in the middle, whether the view is higher than it or lower, and that is where the baseline is. A `<textarea>` begins at the top, is as high as its text, and scrolls when the view is lower.
Where there is little room, a view that is `multiline` gets lower, down to one line: `--line: calc(1lh + 18px)` with the frame, and at most `max_height`.

**Image** is an `<img>`. It says how the picture fits into its box with `object-fit`, and which part stays or where it stands with `object-position`, out of its `align`. A picture that isn't there yet has the size 0, unless `width` and `height` attributes tell the browser what it will be.

**Icon** is an `<svg>` with a `viewBox` and no `width` or `height` attributes. It is as large as a line of the font around it, `--icon: 1lh`, unless its `width` or `height` says something else. Some are two elements, see below.

**Canvas** is a `<canvas>`. The style sheet has the rules that make it ask for no room, whatever its `width` and `height` attributes are. With `aspect` it is two elements, because browsers size replaced elements with a ratio by other rules: the view is a `<div>` that also has the class `rel`, and the `<canvas>` in it has the class `over`.

#### Pictures of two elements

Browsers size replaced elements by rules of their own, and Safari by others than Chromium and Firefox. Where that shows, the view is a `<div>` that also has the class `rel`, and what is drawn is in it and has the class `over`, as for a `Canvas` with `aspect`:

```html
<div class="m fx hy pic icon rel by" style="--icon: 1lh; --by: calc((100% + 8px) / 1 - 8px); padding: 4px"><svg class="over" viewBox="0 0 24 24">…</svg></div>
```

- An `Icon`, unless its height is in px, or is own while the width is own or px. With `fill` it always is. So the usual icons are one element.
- An `Image` that covers or is filled, and a `Canvas`, in a `Grid`: when the height is in `%` and not filled, or when it fills or is filled and `max_height` is set. If the `Grid` has `rows`, also when it fills or is filled and has padding above or below, such a border, or a `min_height`, because then it can be higher than its row.

An `Icon` with `by` has its natural width in `--icon`, without the frame, and limits of the height count for it. With `aspect` that is `H * aspect - X`, but at least 0, and `H` is `(size + X) / aspect` after `max_height` and `min_height`, and at least `Y`. Without, it is `H - Y`, and `H` is `size + Y` after the same.
An `Icon` of two elements that fills or is filled along a `Row`, `Flow` or horizontal `Scroll` and has a `max_width` also gets `--least: var(--icon)`.

**Platform** views are a `<div>` with the class `cut` around whatever the native component makes.

### Text and its directions

There are two directions: that of the page, and that of a text ([chapter 12](../../spec/src/chapters/12-text.typ)). The page has `dir="rtl"` on `<html>` or it doesn't, a view with a `direction` has a `dir` of its own, and that decides where children, padding and the lines of a text begin. A text runs as its first letter does, on every page: "+12%" and "Hello!" look the same everywhere.
HTML knows only one direction for both, so a few rules take them apart.

| Where | CSS | What it does |
|---|---|---|
| every element, in the reset | `unicode-bidi: plaintext` | Each line of the program's text finds its direction by itself |
| in a `Text` with `Span`s, all of these | `unicode-bidi: normal` | They are parts of one text. With `plaintext`, each would be a small paragraph for itself |
| `<body>` | `text-align: var(--start, left)` | Lines begin on the side of the page. The initial value `start` would mean that of each text |
| `text_align: .start`, `.end` | `text-align: var(--start, left)`, `var(--end, right)` | |
| `text_align: .justify` | `text-align: justify; text-align-last: var(--start, left)` | |
| `text_direction: .right_to_left` | `direction: rtl; unicode-bidi: normal` | It is on the element *in* the view: on the `<span>` in a `Text`, which needs one for that, and on the `<input>`. The padding of the view would change its sides with it |
| `Icon` with data that are `mirrored`, unless `mirror: false` | `--flip: var(--dir, 1)` | `path { scale: var(--flip, 1) 1; transform-origin: 50% }` turns it round |

Three custom properties say what a page that runs from the right has the other way round:

```css
[dir=rtl] { --dir: -1; --start: right; --end: left }
[dir=rtl] [dir=ltr] { --dir: 1; --start: left; --end: right }
```

In a program in which a view can have a `direction`, these say again on which side its lines begin, because `text-align` is inherited as the side that it was further out:

```css
[dir=ltr] { text-align: var(--al, left); text-align-last: var(--ll, auto) }
[dir=rtl] { text-align: var(--ar, right); text-align-last: var(--lr, auto) }
```

`--al` and `--ar` are what the nearest `text_align` is in both directions, and `--ll` and `--lr` the same for the last line. Without a `text_align` anywhere they are left out, and `--ll` and `--lr` without `.justify`. A token for `text_align` that is `.start` or `.end` in one theme and something else in another one keeps the side that it has around the part, because a custom property is worked out where the theme begins. So does one for `transform_origin`.

What isn't used is left out. A program that is never shown from right to left has none of it: `left` and `right`, and `padding-left` in place of `padding-inline-start`. It can be if it has a language that is written that way, or if a test or a view sets `direction`. In every other program `direction` is a constant, so what a component does only from right to left isn't there either.

The margins of an `<input>` with a `text_direction` are the only ones that need more thought: `margin-inline-start` is on the side where *its* lines begin, and the padding that it covers is on the sides of the *page*. If `pad_start` and `pad_end` are `S` and `E`, and `D` is 1 for a text from the left and -1 for one from the right:

```css
margin-inline: calc((S + E) * -.5 - (S - E) * .5 * D * var(--dir, 1)) calc((S + E) * -.5 + (S - E) * .5 * D * var(--dir, 1))
```

On a `<canvas>`, `direction` of the context is set for each text by its first letter, and `textAlign` is `left`, `center` or `right`.

Lines have these rules besides:

| Property | CSS |
|---|---|
| `wrap: .balance` | `text-wrap: balance` |
| `wrap: .off`, of a `Text` or a `Span` | `white-space: pre` |
| `background` of a `Span`, unless it has `wrap: .off` | `white-space-collapse: preserve-breaks`, or `preserve` if its text begins or ends with a space, or has several in a row or a tab; `box-decoration-break: clone`, without which Safari measures a text too narrow that is all in such a part |
| `background` of a `Span` with a `radius`, or that isn't one color | `box-decoration-break: clone` besides, so that each line has a whole background with all of its corners |
| `raise: 6px` of a `Span` | `position: relative; bottom: 6px`. `vertical-align` would make the line higher |
| `font` of a `Span` whose `line` is not higher than that of the text | `line-height: 0`, after `font` |
| `font` of a `Span` whose `line` is higher | nothing more |
| `font` of a `Span`, where it isn't known which is higher | `line-height: clamp(0px, (20px - 1lh) * 1e5, 20px)` for a line of 20px. In `line-height`, `1lh` is a line of the element around it, so this is 0 or 20px |

**Custom layouts** are a `<div>` with the class `rel`. Its children are `position: absolute; grid-area: 1 / 1`, which places them in its content box, and get `inset-inline`, `top`, `width` and `height` from the program's `arrange`, which runs in JavaScript.

- In CSS the content of the element is empty, so its widths are given to it: `display: grid; grid-template-columns: minmax(Lpx, Npx)`. `N`, the natural width, is what `arrange` returns with unlimited width, or the natural width of the widest child when that is unlimited too. `L` is the least width of the widest child, or 0 with `clip`.
- To find out how wide a child wants to be, it gets `width: max-content` for a moment. One with `w` has a width of its own, and nothing is written over that. `arrange` reads that from `flex-grow`, which does nothing in a grid. A width or height in `%`, or a weight, isn't written for a child here, because a custom layout gives no size that it could be a part of: `w` is always a length.
- A size of its own can change, and is then in the `style` of the element, where `arrange` writes too. So what `arrange` writes is `!important`, and everything else there is from the program.
- Children that aren't placed get `visibility: hidden` and no size.
- The height is what `arrange` returns with that width and unlimited height, or the natural height of the highest child when that is unlimited too. Then it runs once more with this height.
- A custom layout has no baseline, and its children say nothing about filling or scrolling.

### Scroll

A `Scroll` consists of three parts:

- **the view**, which has the size, the limits, the border and the look,
- **what scrolls**, which is a plain block: a flex container or grid that scrolls is laid out twice, see [Why](#why),
- **the content**, which has the padding and is the container of the children.

| `axis` | What scrolls | Content |
|---|---|---|
| `.vertical` | `Sy` | `m C Y` |
| `.horizontal` | `Sx` | `m R X` |
| `.both` | `Sy Sb` | `m C Y Z` |

The content also has `fy` when a child fills y, except in a horizontal `Scroll`. It has no other classes or values besides its padding.

**Three elements** are right everywhere. The view has the class `scroll`, and `cut` when the axis is `.horizontal` or `.both`:

```html
<div class="m scroll …"><div class="Sy"><div class="m C Y" style="padding-block: 8px; padding-inline: 12px">…</div></div></div>
```

**Two elements** are enough for most vertical ones: the view scrolls itself, and has the class `Sy` in place of `scroll`.

```html
<div class="m Sy …"><div class="m C Y" style="padding-block: 8px; padding-inline: 12px">…</div></div>
```

This gives the same boxes when all of the following is true:

- It has no `clip`.
- The parent is a `Column`, a `Layer` or the window; or a `Row` or `Flow`, and the `Scroll` has no `max_width`.
- `min_height` isn't set, or no child fills y.
- `sticky` isn't set, because `Sy` sets `--kt` and the like for what is in it.
- There is something in it. Otherwise its baseline is its upper edge and not the lower one, which only matters in something that is aligned by `.baseline`.

In both, a `Column` that is the only child can be the content itself: `<div class="m Sy …"><div class="m C Y …">`, with the classes and values that it has anyway and `Y`. The `Scroll` must have no padding, and the `Column` a width that is `.auto` or `.fill`, a height that is `.auto`, `.hug` or `.fill` with a weight of at least 1, and no `fill`, `aspect`, limits, `align_self`, `clip` or `sticky`. None of its children may be of a kind for which, directly in the scroll, the content would have to scroll itself (see below).

**The content scrolls itself** where the size of a child depends on the size of what scrolls, in a way that a block can't express. The view is as with three elements, and in it is one element with the classes `C Y Sy`, `R X Sx` or `C Y Z Sy Sb`, without `m` and `fy`. It is needed

- for a child with a height in `%` in a vertical `Scroll`, a width in `%` in a horizontal one, and either in one that scrolls both ways, unless it is filled along that axis;
- in the first and last case also for a height in `%` further inside, through any number of `Row`s, `Flow`s and `Column`s, up to one with a height of its own: in px or from `aspect`, and not filled;
- in the same cases for a `Column` in the scroll, directly or as far inside, in which several children fill y, or one with a weight below 1;
- in the same cases for a child that fills y and has a `min_height`, or is an `Icon`, or is a `Box` that has a child with a `min_height` or an `Icon`;
- in a horizontal `Scroll` for a child that fills x and has a `min_width`;
- with `.both`, also when there is more than one child, or one with `align_self` or `min_width`.

With `.both`, a child whose height follows from its width gets a container of its own, `<div class="C Z">`, because Safari finds the height before it makes the child as wide as its content. That is an `Image`, or a view with `aspect` that isn't an `Icon`, with an own height, a width that is own or `.fill`, and without `fill`, `min_width`, `align_self` and `sticky`.

Here views would stick to the padding instead of the edge. So the element gets the padding as negative numbers too: `--kt: -12px` for the top and `--kb` for the bottom unless the axis is `.horizontal`, `--ks` and `--ke` for start and end unless it is `.vertical`. Edges without padding are left out.

Which of the three it is never changes while the program runs. The compiler takes the last one if a child that needs it can be there.

Scroll bars must not take space. The system's are fine where they lie over the content. Elsewhere it is `scrollbar-width: none` and a thumb that the program draws over the content; with the browser's own bars the content is narrower than on other targets.

### Layer

A `Layer` is a container like `Column` with other sizes. Whatever it is written in, it is laid out in the window. Its element has the classes `m C L`, `al` as for a `Column`, and these in place of the ones above:

| Classes | When | Values |
|---|---|---|
| `w` | Width is px, or follows from the height as in the table for widths | `width` |
| `w` | Width is `50%` | `width: calc(var(--aw) * 0.5)` |
| `lx` | Width is `.fill`, or `.auto` when the content fills x and the anchor is the window | |
| `ly` | `fill`, or height is `.fill`, or `.auto` when the content fills y and the anchor is the window | |
| `ratio` | `aspect`, own height and no `fill` | `--ratio` |
| `h` | Height is px | `height` |
| `h` | Height is `50%` | `height: calc(var(--ah) * 0.5)` |

- What fills in a layer beside a view is as wide as the layer, and the layer as wide as its content asks. `.pointer` is beside a view too.
- `align` is `align-items:` across, as for a `Column`. Padding, borders and minimums are as for other views.
- `max_width: 480px` is `max-width: min(100% - var(--gx), 480px)`, and `max_height` the same with `--gy`. A limit in `%` is a part of `--aw` or `--ah`. For `.hug` see [there](#limits-of-hug).
- `gap` is not a CSS property here. For the anchors in the window it is the space that stays free at the edges, and the layer gets smaller with it. These two are values that the program sets, not the script that places the layer:

| `anchor` | `--gx` | `--gy` |
|---|---|---|
| `.window` | twice the gap | twice the gap |
| `.window_top`, `.window_bottom` | | the gap |
| `.window_start`, `.window_end` | the gap | |
| the four corners, such as `.window_top_end` | the gap | the gap |
| all others | | |

- `--aw` and `--ah` are what percentages in `width` and `height` are of. The style sheet sets them to the window without that space. For the anchors that refer to the parent, and only for those, the script sets them to the size of the parent in px before it measures the layer.
- The script also sets `left` and `top`, as `mosaic_layout::place_layer` finds them: beside the parent, on the other side when it doesn't fit and there is more room, and inside the window. They have no influence on the size.
- An element with `popover`, or a `<dialog>`, needs a rule that hides it while it is closed, as `.C` wins over the browser's: `[popover]:not(:popover-open, :modal) { display: none }`.

## What a view says about its content

An `.auto` size may act as `.fill`, and views that hold a `Scroll` or are cut may shrink. CSS has no way to ask for this, so the compiler works it out from four facts about each view. Children in a `Layer` don't count, and neither does the `Layer` itself.

**About the content** of a view. "A child does" means that the child has the fact of the same name in the next table:

| Kind | Content fills x | Content fills y | Content holds a scroll |
|---|---|---|---|
| `Row` `Column` `Layer` | a child does | a child does | a child does |
| `Box` | it has children, and all do | it has children, and all do | a child does |
| `Flow` | a child does | no | no |
| `Grid` | `columns` is a count, `.fit`, `.fill`, or a list with an `fr` | no | a child does, and `rows` has an `fr` |
| `Scroll(axis: .vertical)` | a child does | no | yes |
| `Scroll(axis: .horizontal)` | no | a child does | a child does |
| `Scroll(axis: .both)` | no | no | yes |
| anything else | no | no | no |

The content of a view that goes by its width fills x, whatever it is.

**About the view** itself, as its parent sees it. The main axis of the parent is x for `Row`, `Flow` and a horizontal `Scroll`, both for `Box` and `Grid`, and y for the others. *Filled x* and *filled y* mean that `fill` is set and applies to that axis.

| Fact | True when |
|---|---|
| Fills x | filled x, or width `.fill`, or width `.auto` and its content fills x — but not when it has a ratio and its height is px, unless it goes by its width |
| Fills y | filled y, or height `.fill`, or height `.auto` and its content fills y — but not when it has a ratio |
| Holds a scroll | its content holds one, and filled y or the height is neither px nor `%` nor own with a ratio |

An `Image` that covers, or is filled y, is different: it fills x only for a parent whose main axis is x, and fills y only for one whose main axis is y. In a `Box` it says nothing about an axis that it covers: it doesn't make the box fill, and `ox` or `oy` don't count it as one that doesn't fill. So a `Box` with nothing but such pictures takes no room.

**Can be cut short.** A view can be, if one of these holds:

- It has `clip` and isn't an `Image` or `Icon`.
- It is a `TextInput` with several lines.
- It goes by its height: it is the root view of a component that uses `self.height`.
- Its content holds a scroll.
- It is a `Column`, `Layer` or `Scroll`, and a child whose height is neither px nor `%` nor own with a ratio can be cut short.
- It is a `Row` or `Box`, and such a child can be, and gets its height from there: it fills y, holds a scroll, or has the height `.auto` and is stretched.

## When things change

- **Values** can change at any time without touching anything else.
- **Kinds of sizes**, as when `width` goes from `.auto` to `320px`, change the classes of that view, and the facts it tells its parent.
- **Children** that come and go may change facts. The script needs this only for a container with an `.auto` size (or a `Scroll`) whose children aren't all known at build time. Such a container counts its children for each fact. When a count leaves or reaches 0, it changes its own
  classes (for a `Scroll` also the `fy` of its content) and tells its parent, which stops as soon as nothing changes. For everything else the compiler writes the classes down.
- **A slot or a `for`** in a container whose size isn't `.auto` needs nothing, because the facts end there.
- **`when` with conditions that CSS checks itself** (`hovered`, `window.width`) can't change classes. The rule contains what the style sheet says for the classes that the view would have, for the kind of the parent, and resets what it says for the ones it wouldn't. If that would change what the parent is told, the condition is checked in JavaScript instead.
- **`self.hovered`**, `self.pressed` and `self.focused` ask about the outermost view of the component, so they are selectors in front of the class: `.c:hover .t { color: … }`, with `:active` and `:focus-within`, where `.c` is the class of that view in this component. `:hover` stands in `@media (hover: hover)`, as for `hovered`. That works for the look of views which the component writes itself, as long as no second instance of it can stand between `.c` and `.t`: a component that contains itself, also through a slot, needs `>` for each step, or the script. For values that decide which views there are, and in code, the script listens to `pointerenter`, `pointerleave`, `focusin` and `focusout` of the outermost element.
- **`animate`** is a `transition` that names the properties of the view itself that change anywhere in the program. `all` would also move what only a browser can move (`z-index`, `aspect-ratio`), what is inherited from a view that changes at once, and what the script writes: the place of a layer, and where a `layout` puts a child and whether it hides it. The own `width` and `height` of a child of a `layout` change at once, because the same two properties say how large the `layout` makes it.
- **Queries for `self.width`** need `container-type: inline-size`, which makes the natural and least width of the content 0. The layout does the same with every component that uses `self.width`, so queries give the same answer wherever it stands. A `ResizeObserver` is only for what CSS can't decide: which views there are, and code. Such a view needs `contain: inline-size` all the same, or its content would decide the width that it goes by.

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

In a `Column` everything else has `flex: none`, and what holds a scroll has `flex-shrink: 1; min-height: 0`. `Image`s and `Icon`s with a height of their own have `height: auto`.

## Why

Rules in the style sheet that look odd, and what goes wrong without them.

- **`flex: 2 1 0%`, not `flex: 2`.** Filling children start from nothing but their frame, and no `min-width: 0` is set: the automatic minimum of CSS is the least width of the content, which is exactly the floor in section 10. The percentage makes the basis act as `auto` in a column of no given height, so its content isn't crushed.
- **`flex-shrink: 0` for `w`.** Fixed sizes never shrink. A row shrinks all others in proportion to their natural width without the frame, down to their least width, which is what flex does.
- **Text that is cut has two elements.** With `overflow: hidden` on the item itself, the item could shrink to 0, but the row around it would still count the text in its least width, and so would everything further out. `minmax(0, 1fr)` in a grid around it has a least width of 0 and the natural width of the text.
- **`ell` is `line-clamp` even for one line.** `white-space: nowrap` with `text-overflow` makes one space of several and of line breaks, or with `pre` shows no "…" after the first line of a text that has two. `word-break: break-all` fills the line up to the "…" instead of stopping after the last whole word.
- **`TextInput` has two elements** for the same reason as text, and because browsers have rules of their own for the least width, the baseline and percentages of form controls. `min-width: 100%` wins over the `width: 160px` that gives the view its natural width.
- **The padding of a `TextInput` is on both elements.** On the view alone, a click on it wouldn't reach the field. On the field alone, the view could get smaller than its padding.
- **What scrolls is a plain block.** In Chromium a flex container of a given height lays out its children twice, once to find their height and once with it, and everything inside too. For what scrolls that is the whole content, after every change of a size in it. With a block around a column that hugs, only the row that changed is laid out again, and the others move. A change of the height of one row takes about 0.1 ms instead of 0.5 in a list of 100, and 0.6 to 1 ms instead of 6 to 7 in one of 1,000 (Chromium 159, processor time for the page of `tests/css/speed.js`). In Firefox and WebKitGTK no such difference could be measured.
  `min-height: 100%` on the content, for children that fill, costs one more pass of its direct children when the scroll itself changes its size, so it is there only with `fy`.
- **The view and what scrolls are two elements in most containers**, because the least size of something that scrolls is 0 in a grid, and in a flex container only for itself: in containers further out its content still counts. Two are enough in a column, where only the least width matters, and `.R > .Sy { min-width: min-content }` gives it back in a row.
- **`flex-basis: 0px` in a vertical scroll.** Children share the visible part and have at least their own height. With `0%` the browser takes the height of their content as the basis there, and the shares would be on top of that.
- **`Scroll` and definite sizes.** Something scrolls only if its height is limited. `flex-shrink: 1; min-height: 0` on all views from the scroll outwards (`s`) passes on the limit through columns, `align-self: stretch` (`st`) through rows, boxes and grids. It ends at a height in px, which is a limit itself.
- **`.box { grid-template: minmax(0, 1fr) / 100% }`** makes percentages and `.fill` in a `Box` mean the box. With `auto` tracks a child that is too large would make the cell larger than the box, and `.center` would center in that. `100%` as the height of the row is the same in Chromium, but not in Firefox when the box hugs.
- **`.cl` has a grid with `minmax(0, 1fr)` both ways** for the same reason as text that is cut: its least width is 0 for everything around it, and the natural width is that of the container in it.
- **`ox` and `oy`.** In a cell, `width: 100%` counts as the natural width of its content while the box looks for its own. With `width: 0; min-width: 100%` it counts as 0, because the percentage is 0 there, and is all of the box afterwards. So `min_width` becomes the width, and `max_width` a limit inside of `min-width`.
- **`tx`**: `overflow-wrap: break-word` breaks a word only if the box is narrower than it, but the least width of a flex item or a hugging box is that of the word. In a `Row` this is what is wanted as long as the word fits the row: `max-width` is stronger than that least width, which `min-width: auto` never lets go beyond it.
- **`minmax(0, 1fr)`**: a plain `1fr` can't be narrower than its content, so columns of the same weight would have different widths.
- **`.grid { grid-auto-rows: minmax(max-content, auto) }`**: rows hug. With `auto` alone, a row with a scroll or picture in it would get lower than its content when the grid has too little height.
- **`span min(var(--span), var(--in))`**: a span of more columns than there are would add columns.
- **`.limit`**: how many columns fit is found from `max-width` before the width is known, although the grid may end up narrower. With `contain: layout` the lower edge of the view is its baseline while the grid in it is empty, and not that of the grid.
- **`.fit` and spans**: a browser doesn't tell how many columns `auto-fill` or `auto-fit` made, so a view that spans more than one covers the whole line. The rule in section 10 is the same.
- **`(100% + 8px) / 3.5 - 8px`** is the width of a column when three and a half fit into the line. If none is narrower than that, at most three do. With 3 in place of 3.5, a division that is rounded could make them two.
- **`av`**: `normal` doesn't stretch a `<canvas>`, so where a `Grid` stretches, a rule does it. It must not in a `Grid` that says where its children stand.
- **`hx` and not `align-self: start`**: a hugging view is never stretched but still follows `align`.
- **`ratio` has `min-height: 0`**: CSS makes a box with `aspect-ratio` as high as its content anyway. Section 10 doesn't, so that the height follows from the width alone.
- **`calc(H * ratio)`** for a width that follows from the height: with `aspect-ratio` alone, padding, limits and flex each change which side wins.
- **A `Layer` has `width: max-content`.** With `auto` its width would depend on how far from the edge of the window it starts.
- **`cover` has `contain: size`**: a picture that fills its place must not make the place larger. Without it, the height of a row would follow from the picture that is meant to follow the row.
- **Icons of two elements.** Safari applies `aspect-ratio` to an `<svg>` without its padding and border, and takes 0 for a height in `%` or a filled one while the parent looks for its own. A `<div>` has neither problem, but would count its size as its least width, so the size is in the track of a grid, `minmax(0, 24px)`.
  With `by`, the height is a padding in `%`, because `aspect-ratio` would let `min_height` make the least width larger.
- **`.grid > img`** and `canvas`: where the rows of a grid hug, Safari takes the height of the whole grid for `100%`. Stretching gives the height of the cell, but `max_height` would then put the view at the start of it whatever `align` is, so that case has two elements.
- **`img.ratio` has `width: fit-content`**: with `auto` Safari takes the height of the picture itself, or that for `max_width`.
- **`!important`** after `fl`: `fill` wins over `width` and `height` along the main axis, which the child can't know. The other one, on `.box > .m`, wins over spans.
- **`--kt` and the like.** Where the content scrolls itself, a browser subtracts its padding, so without `--kt: -12px` a view would stick 12px below the edge. They are custom properties because a sticky view can be anywhere in the scroll, and each scroll sets all of them again so that nothing comes from one further out.
  `auto`, for the axis along which it doesn't scroll, keeps a view from being moved when it sticks out there.
- **`al`, `str` and `normal`** are there for pictures and views with `aspect`. Where these are stretched, Firefox takes the wrong side as given, so they get `width: 100%` instead, which only the parent's `align` allows. Safari needs `height: auto` for a picture's height to follow from its width, and that would be stretched in a row.
- **`.cut` has `grid-auto-rows: max-content`**, so that text in a view that is lower than a line keeps its height and its baseline. `area` replaces that with `minmax(0, 1fr)`: a field is as high as its view.

- **`line-height: 0` of a `Span`.** Each part of a line asks for its own height around its own baseline. Two fonts with a line of 20px have their baselines at different places in it, so together they would need 21 or 22px. Section 12 counts the line of a `Span` only if it is higher than that of the text.
- **`-webkit-line-clamp: 99999`.** Where lines aren't broken, `text-overflow` ends each of them with "…". In a `-webkit-box`, Chromium does that only for lines that `line-clamp` counts, and with `none` it counts none.
- **`text-align: var(--start, left)`, not `match-parent`.** That would say the same without a custom property, but Chromium knows it only as `-webkit-match-parent`.

All sides in the style sheet are logical, so the rest of a page from right to left needs nothing but `dir="rtl"`. Only layers go by `left` and `top`, because the script finds their place in the window.

## Where a browser differs

The comparison allows 0.6px, because browsers lay out in steps of 1/64 px and round borders to whole pixels. Apart from that:

- **Lines that exactly fit.** Where a width comes out of a division, as in a grid of three columns, text or a `Flow` that fits exactly may still wrap, or the other way around, because of 1/64 px. This happens in about 1 of 20,000 random trees, and `tests/css` reports them separately.
- **What sticks out.** A browser also scrolls to things that stick out of the views in a scroll. The engine doesn't count them. A program has them only where `mosaic check` reports that something overflows, or with `offset_x` and `offset_y`.
- **Scrolls without room.** A scroll that is smaller than its padding scrolls a few pixels less, and one with a width or height of 0 doesn't scroll. Nothing of it can be seen in either case. With `align: .baseline` around it, a scroll whose first line stands below its lower edge stands on that edge itself.
- **A long word and `max_width`.** Take a `Text` that isn't stretched, with a `max_width`, and a word in it that is longer than its place in a `Column` or cell, but shorter than `max_width`. The engine breaks the word. In a browser the text sticks out of its place, as does one that `aspect` and `min_height` make wider than its place, because `max-width: min(100%, 320px)` would count as no limit at all while something around the text looks for its natural width.
- **Limits that depend on each other.** The random trees leave these out:
  - *A ratio and `min_height` or `max_height` in `%`*, in an `Image` or a view with `aspect` whose width isn't in px. CSS takes such a limit through the ratio, so an `Image` with `max_height: 50%` gets less wide too and is still seen whole. The engine cuts it at the top and the bottom.
  - *A part of a height that goes by the content.* In a view with `min_height: .hug` or `max_height: .hug`, a child with a height or a limit in `%` has its own height, as if nothing had given one to the view. Several children that fill a `Column` share it by their content first.
  - *`max_width: .hug` or `max_height: .hug` of a view that fills a `Box`* with other views in it: the box makes room for its content, if that is larger than the others.
  - *A width in px or `%` and `min_width: .hug` in a `Row`* that goes by its content and then gets less room than that, because of a percentage or a `max_width` further out: the view is as wide as its content on one line, and the engine breaks its text.
  - *`min_width` or `min_height` above `100%` of what fills a `Box`* counts as `100%`.
  - *An `Image` with a height in px, a limit of its width, and `min_height: .hug` or `max_height: .hug`:* the second counts for the picture without the limit of its width.
- **Spaces at the end of a line** aren't in the background of a `Span`, unless its text begins or ends with a space, or has several in a row or a tab. Then a browser has to keep all of them, and paints the one at the end of the line too.
- **A stretched `Image` with `aspect` and `max_width`.** In a browser its least width is 0, because it gets `width: 100%`. In the engine it is the width of the picture, as for every other `Image` with `max_width`. This only matters where there is too little room for it.
- **An `Icon` across several rows or columns.** In a browser its size is a length that is given, and in the engine it is that of the content. Tracks that hug make room for what is given first. This only matters if something else is across some of the same tracks, and as many: they can then be a few pixels larger in the browser.
- **Pictures that can't be loaded** have the size 0 in the engine. A browser may show the `alt` text in place of one, which takes space.
- **Text** breaks into lines by the browser's own rules and font metrics, unless the program is built with `.exact`.
- **A line that ends in "…"** on a page of the other direction, as English on a page in Hebrew, begins on its own side in a browser: at the left of its box, a few px before the place where it would end at the right. The engine moves it to the right, as every other line that fits.
- **`wrap: .balance`** needs Safari 17.5 or newer. Older ones break the lines as without it.
- **Chinese and Japanese punctuation** that is half as wide (section 12.3) is `text-spacing-trim: normal`, which is the initial value, so nothing has to be written for it. Only Chromium has it, since version 123. Firefox (152) and Safari (26.3) don't know the property and set all signs in full, so a line of such text can be longer there and break earlier. Chromium differs from section 12.3 in this:
  - It does it only in fonts with the feature `halt`. Some fonts of macOS don't have that, such as Songti.
  - At the end of a line, only brackets and quotation marks get narrower, not commas, full stops, colons and semicolons, and none that a space follows.
  - Between a closing and an opening sign it is always the opening one that gets narrower, also where the closing one is in smaller text.
  - It can make the last sign of a `<span>` narrower so that it fits, and then go on with the same line.
  - `min-content` counts an opening sign in the middle of a text as half as wide although it is full when a line starts with it. At that width it sticks out.
- **Custom layouts** run after the browser's layout, so a program that makes one depend on its own size settles one step later. It is done before anything is painted.

**In numbers.** The random trees have about 40 views each and are six levels deep. In Chromium 159 all agree except 3 of 48,000 (from seed 100000 on), for the reasons above. The other browsers were compared before trees had `clip`, fields with several lines and the new sizes of icons: of 3,000 trees, at least one box differed in 21 in Firefox 162, in 82 in Safari 26.3 on macOS, and in 83 in Safari 26.5 on iOS. A newer WebKit (27.2, as Playwright has it) differed in 37. Such trees have far more unusual combinations than programs do. What differs, for example:

- *Firefox:* heights that follow from a limit, which are a `%` or the content of a horizontal `Scroll` in a view with `max_height` or in a `Flow`; the least width of columns that contain a view with `aspect`.
- *Safari:*
  - A `Row` with too little room, in which a view with an own width is wider by nature than its `max_width`: the browser shrinks it from the limit and not from the natural width, so the views beside it are a few pixels wider or narrower.
  - A height in `%` in a view with `aspect`: it is of the height with padding and border, and before `max_height`.
  - A view with a ratio and a width in `%`, in a `Column`, that is narrower than the padding of the `Column`: it is as high as if it had the width of that padding.
  - An `Image` with a height in px and `min_width`, in a `Box` or `Grid`: it is as wide as the picture itself. The same in a horizontal `Scroll` when it fills.
  - An `Image` with `max_height` and padding or a border: the ratio is applied without these.
  - On iOS, one scroll of one tree (seed 1570) ends 12px earlier than on macOS. Nobody knows why yet.
  - Where the content of a `Scroll` scrolls itself and has padding: a width of `100%` with `aspect` is that without the padding.

**Older versions.** The browsers of the last two years (since Chrome 131, Firefox 133, Safari 18.2) have everything that the style sheet uses except `field-sizing`, which came with Firefox 152 and Safari 26.2. Before, a script has to set the height of a `<textarea>` to that of its text: `scrollHeight` minus the padding, after setting it to `auto`.
In still older ones, the first to be missing are `popover` (Chrome 114, Firefox 125, Safari 17) and `safe` in alignments (Chrome 115, Safari 17.6): without it the browser ignores the whole value, and `.center` and `.end` of `justify`, and of `align_self` in a `Scroll`, do nothing.
