# Views in HTML and CSS

What the generator writes for each kind of view and each property. How boxes are found is decided by [css-mapping.md](../../../docs/design/css-mapping.md), whose classes (`m R C B …`) are used here by name. The rules for the browser's own elements are in [reset.css](reset.css).
Everything here was tried in Chromium: `tests/css.page.js`, `tests/layer.page.js` and `tests/motion.page.js`, and the four programs in `examples/`.

- [The sheet](#the-sheet)
- [Elements](#elements)
- [Kinds of views](#kinds-of-views)
- [Properties](#properties)
- [States](#states)
- [Tokens and themes](#tokens-and-themes)
- [Motion](#motion)
- [Where this differs from other documents](#where-this-differs-from-other-documents)

## The sheet

In this order, each part only if the program needs it:

1. `@layer{…}` with the parts of `reset.css` for elements that occur, and then the classes of css-mapping.md that occur. Inside a layer they lose against every class of a component, however long their selectors are, and their `!important` still wins, as it has to for `fill`. Leave the `@layer` out if no component class sets `width`, `height`, a limit, `flex` or `align-self` of an element for which the layout classes set it too.
2. Tokens: `:root{…}`, then the dark ones.
3. One class for each different `StyleDef`, after the generator has decided what wins by chapter 10 of the specification. A component comes before those that use it. After each class come its rules with conditions, weakest first.
4. `@keyframes` for `enter` that repeats.

A state in a selector makes it stronger than one class. When a class that comes later must win over such a rule, the state goes into `:where()`: `.d:where(:hover){…}`.

A value that the program computes is set on the element:

| The property is set by | Write |
|---|---|
| this value alone | `el.style.width = v + 'px'` |
| this value, and rules with conditions that must win over it | a custom property: `.a{width:var(--w)}` and `el.style.setProperty('--w', v + 'px')` |
| one of a few constants (`if busy { a } else { b }`) | a class for each: `el.classList.toggle('b', busy)`, or `el.className = …` if there are several |

Text always goes through `white-space: pre-wrap` and `overflow-wrap: break-word`, which are inherited from the body. White space between tags must be left out of the HTML: the script finds nodes by counting them.

## Elements

The first line that fits decides. The class is the same whatever the element is.

| View | Element |
|---|---|
| `TextInput` | `<input>`, or `<textarea rows=1>` with `multiline`, in a `<div class="m cut">` |
| `Image`, `Icon`, `draw` | `<img>`, `<svg>`, `<canvas>` |
| `Layer` | `<dialog>` with `modal`, otherwise `<div popover=manual>` |
| `href` that is constant and not empty, or can be so | `<a href>`; `<div role=link tabindex=0>` if there is another link in it |
| the role `.button`; or a handler for `click` and no role, or one of `.checkbox .switch .radio .tab .option .menu_item .combo_box .tree_item` | `<button>`, with `role` for all but the first two. Only if there is nothing in it that can have the focus or be clicked, and no `Layer` except one with `hover_only`; otherwise `<div tabindex=0 role=…>`, which the runtime clicks for Enter and Space |
| a handler for `click` and any other role | its element from below, with `tabindex=0` |
| `disabled` that isn't on one of the above, with something inside that can have the focus | `<fieldset disabled>`, with `role` |
| `role: .heading` | `<h1>` to `<h6>` by a constant `level` (2 if there is none), otherwise `<div role=heading aria-level>` |
| `role: .list` whose children all have the role `.list_item`, and those children | `<ul>` and `<li>`, otherwise `role=list` and `role=listitem` |
| `role: .main`, `.navigation`, `.aside`, `.article`, `.region`, `.search` | `<main>`, `<nav>`, `<aside>`, `<article>`, `<section>`, `<search>` |
| `Text`, inside `<button>`, `<h1>`–`<h6>` or a `<p>` | `<span>` |
| `Text` | `<p>` |
| `Span` | `<span>`, or `<a>`, or `<span role=button tabindex=0>` with a handler for `click`; just text if it has no argument besides `text` |
| everything else, inside `<button>` or a heading | `<span>` |
| everything else | `<div>` |

The other roles are attributes: `.text` nothing, `.image` `img`, `.text_field` `textbox` (nothing on `<input>`), `.search_field` `searchbox` (or `type=search`), `.radio_group` `radiogroup`, `.stepper` `spinbutton`, `.progress` `progressbar`, `.list_box` `listbox`, `.tree_item` `treeitem`,
`.table_row` `row`, `.column_header` `columnheader`, `.tab_list` `tablist`, `.tab_panel` `tabpanel`, `.menu_bar` `menubar`, `.menu_item` `menuitem`, `.alert_dialog` `alertdialog`, `.banner` `banner`, `.footer` `contentinfo`, and the rest by their name. `<header>` and `<footer>` aren't used: what they mean depends on where they are.

A role that needs a certain element around it (`row`, `option`, `tab`, …) keeps `role` even if that isn't there.

## Kinds of views

`gap` and `line_gap` are `gap: <line> <column>`. Defaults of `align` and `justify` are in the layout classes and need nothing.

| Kind | Classes | Properties of its own |
|---|---|---|
| `Row` | `m R` | `gap`; `align` → `align-items` by the upright word below, and `bl` for `.baseline`; `justify` → `justify-content` |
| `Column` | `m C` | `gap`; `align` → `align-items` by the sideways word; `justify`. `lazy` → `eachLazy` |
| `Box` | `m B box` | `align` → `align-items` and `justify-items`. `.box > .m` is needed only if a box in the program has more than one child, and without a `Grid` `.box` can be part of `.B`. Without children only `m` |
| `Grid` | `m B grid`, `cN` or `fit` | `columns` → `grid-template-columns`: `repeat(3,minmax(0,1fr))`, `repeat(auto-fill,minmax(min(200px,100%),1fr))`, or a list with `minmax(0,1fr)`, `80px`, `max-content`; `align`, `gap`, `line_gap`. With `fit` and a limit of the width the grid is an element in one with `limit` |
| `Flow` | `m R flow` | like `Row`, and `line_gap` |
| `Scroll` | in a `Column`, `Box`, `Layer` or another vertical `Scroll`: `m Sy`, and inside `m C`; otherwise `m scroll` around these two. `.horizontal`: `m scroll cut`, inside `Sx`, inside `m R`. `.both`: `m scroll cut`, `Sy Sb`, `m C` | See [Scroll](#scroll) |
| `Text` | `m` | below |
| `TextInput` | `m cut`, and inside `m` | Size, place, look and motion are on the outer element; `pad`, meaning, handlers and `id` on the inner one, with `width: calc(160px + <padding>)` |
| `Image` | `m pic`, `cover` | `source` → `src`; `label` → `alt`, empty for `.decorative`; `fit` → `object-fit: cover contain fill none` |
| `Icon` | `m pic icon` | `<svg viewBox="0 0 24 24"><path d></svg>` with `fill:none;stroke:currentColor;stroke-width:2;stroke-linecap:round;stroke-linejoin:round`, or `fill:currentColor` if `stroke` is 0. `size` of the data → `width`, or `--icon`. `aria-hidden=true` without a `label`, otherwise `role=img`. Give each different one a class |
| `Layer` | `m L C` | `align` → `align-items`; `anchor`, `gap`, `modal`, `dismiss` → `openLayer`; `scrim` → `--scrim`, which `::backdrop` inherits; `hover_only` → `hint`, and `pointer-events: none`. A percentage as `width` is one of `--aw`, as `height` of `--ah`, which the runtime sets. `max-width` is `min(100%, <max_width>)` |
| `draw` | `m` | `<canvas>` with `contain: size` → `drawing` |
| `layout` | `m` | `position: relative; display: grid`, its children `position: absolute; grid-area: 1/1`, which puts them relative to the content box → `arranging`, which also gives the element its least and natural width |
| `platform` | `m` | an element that the program's JavaScript fills |

| `Align` | Upright | Sideways |
|---|---|---|
| `.start .top_start` | `start` | `start` |
| `.top` | `start` | `center` |
| `.top_end` | `start` | `end` |
| `.center` | `center` | `center` |
| `.end .bottom_end` | `end` | `end` |
| `.bottom_start` | `end` | `start` |
| `.bottom` | `end` | `center` |
| `.stretch` | `stretch` | `stretch` |
| `.baseline` | `first baseline` | `start` |

`Justify`: nothing, `safe center`, `safe end`, `space-between`, `space-around`, `space-evenly`.

### Scroll

**The element that scrolls must be a plain block**: never a flex container or a grid. If it is one, Chromium lays out the whole content twice for every change of size in it, however small. A row that changes in a list of 100 then costs 0.35 ms instead of 0.06, in a list of 1,000 4 ms instead of 0.6. So the content is one element of its own:

```html
<div class="m Sy fl"><div class="m C" style="padding:12px;gap:8px;min-height:100%">…</div></div>
```

- Size, limits, border and look of the `Scroll` belong to the outer element; `pad`, `gap`, `align` and `justify` to the inner one. `min-height: 100%` is needed only if something in it fills the height.
- The padding isn't on the element that scrolls, so `sticky` needs no `--kt: -12px`. `tests/css.page.js` compares both forms.
- If the only child is a `Column` that is as wide as the `Scroll`, and the `Scroll` has no `pad`, `gap`, `align` or `justify`, the child is the inner element.
- `on scroll` → `onScroll(outer, f)`, `stick_to_end` → `stickToEnd(outer)`.

### Text

| Property | CSS |
|---|---|
| `overflow: .wrap` | nothing; with `max_lines: 3` `max-height: 3lh; overflow: clip`, and padding added to the height |
| `overflow: .ellipsis`, one line | `display:-webkit-box; -webkit-box-orient:vertical; -webkit-line-clamp:1; overflow:hidden; word-break:break-all; min-width:0`. Unlike `text-overflow` this is right for text with line breaks, and lets views around it become narrower than the text |
| `overflow: .ellipsis`, `max_lines: n` | the same with `n`, and `overflow-wrap: anywhere` instead of `word-break` |
| `overflow: .clip` | `white-space: pre; overflow: clip`, in an element with `cut`; `max_lines` as above |
| `underline`, `strikethrough` | `text-decoration: underline`, `line-through`, or both |
| `selectable: false` | `user-select: none`, only in something that can be clicked, dragged or pressed long (`<button>` has it). Elsewhere text stays selectable, as people expect of a page |
| text that can be empty | a class with `.e:empty::before{content:"\200b"}`, because a text without characters is one line high |

### TextInput

| Property | HTML and CSS |
|---|---|
| `value` | `setField(el, v)`, never `el.value =`. On the first screen the attribute `value` |
| `placeholder` | `placeholder`, and `aria-label` if there is no `label` |
| `secure` | `type=password` |
| `input` | `inputmode`: `email`, `url`, `tel`, `search`, `numeric`, `decimal`. Not `type`: with `email`, `url` and `number` the browser changes what was typed, and gives no access to the caret. `autocomplete`: `email`, `url`, `tel`, `current-password`, `new-password`, `one-time-code`, `name` |
| `read_only` | `readonly` |
| `max_length` | `el._limit = n`. Not `maxlength`, which counts otherwise |
| `caret_color`, `selection_color`, `placeholder_color` | `--caret`, `--picked`, `--hint` |
| `multiline` | `field-sizing: content` is in the reset; `growField(el)` where the browser hasn't got it |

## Properties

### Size and place

css-mapping.md says which classes go with the values. These are the values themselves.

| Property | CSS |
|---|---|
| `width`, `height` | `320px`; `50%`; weights `--fx`, `--fy`. `size` sets both |
| `min_width`, `max_width`, `min_height`, `max_height` | the same names |
| `fill` | `--fl`, needed only if it isn't 1 |
| `aspect` | `--ratio` |
| `align_self` | `--ax`, `--ay` |
| `offset_x`, `offset_y` | `translate: <x> <y>`. `<x>` is `calc(8px*var(--dir,1))` if the program can be mirrored, with `[dir=rtl]{--dir:-1}` |
| `z` | `z-index`. Children of `R C B` take it without `position`. The parent of a view with `z` gets `isolation: isolate`, so that it counts only among siblings |
| `column_span`, `row_span` | `sp` with `--span`; `grid-row: span 2` |
| `sticky` | `kt kb ks ke` |
| `pad…` | `padding`, with sides `padding-block` and `padding-inline`. Never `left` and `right` |

### Look

| Property | CSS |
|---|---|
| `background: .solid` | `background: #abc`. Colors are written as `#rrggbb` or `#rrggbbaa`, shorter where possible |
| `.linear` | `linear-gradient(<angle>, <color> <at>, …)`. Angles mean the same |
| `.radial` | `radial-gradient(<r> at <x> <y>, …)`. `<r>` is a part of the longer side. If the size of the box is constant, it is a length. If not, the gradient gets an element of its own: the view has `position: relative; isolation: isolate` and a first child `<i class=g>` with `.g{position:absolute;inset:0;z-index:-1;border-radius:inherit;overflow:clip;container-type:size}` and `.g::before{content:"";position:absolute;inset:0;background:radial-gradient(50cqmax at 50% 50%,…)}` |
| `.conic` | `conic-gradient(from <angle> at <x> <y>, …)` |
| `.layers` | several backgrounds, the first in front. A color that isn't the last is `linear-gradient(<color> 0 0)` |
| `.picture` | `url(…) center/cover` |
| `border` | `border: 1px solid #abc`; edges `border-top`, `border-bottom`, `border-inline-start`, `border-inline-end`. Styles `solid`, `dashed`, `dotted` |
| `radius` | `border-radius`; corners of a program that can be mirrored `border-start-start-radius` and so on |
| `shadow` | `box-shadow: [inset] <x> <y> <blur> <spread> <color>, …` |
| `opacity`, `blur` | `opacity`, `filter: blur()` |
| `backdrop_blur` | `backdrop-filter: blur()`, also with `-webkit-` |
| `clip` | `overflow: clip`. Not `hidden`, which can be scrolled by the browser |
| `cursor` | `.arrow` `default`, `.resize_horizontal` `ew-resize`, `.resize_vertical` `ns-resize`, `.hidden` `none`, others by their name with `-`. `.auto` is `auto` |
| `blend` | `mix-blend-mode`, with `plus-lighter` for `.plus` |
| `scale`, `rotate` | `scale`, `rotate: 45deg`: the properties of these names and not `transform`, which belongs to enter, exit and moving |
| `transform_origin` | two words: `top left` for `.top_start`, or `top right` under `[dir=rtl]` |

### Text defaults

| Property | CSS |
|---|---|
| `color` | `color` |
| `font` | `font: [italic] <weight> <size>/<line> <family>`, `letter-spacing` if `tracking` isn't 0 here or around, `font-variant-numeric: tabular-nums` for `tabular`, and `normal` if something around has it. `system` is `system-ui, sans-serif`, `system_mono` `ui-monospace, Menlo, Consolas, monospace`, `system_serif` `ui-serif, Georgia, serif`, `system_rounded` `ui-rounded, system-ui, sans-serif` |
| `text_align` | `text-align: start center end justify` |

### Meaning and focus

A program that never changes such an attribute writes it into the HTML. If it does, the DOM has a property for each: `el.ariaChecked = 'true'`.

| Property | HTML |
|---|---|
| `label: .text` | `aria-label`, unless it is the text inside. `alt` on `<img>` |
| `label: .decorative`, `hidden` | `aria-hidden=true` |
| `hint` | `aria-description` |
| `value_text`, `value_now`, `value_min`, `value_max` | `aria-valuetext`, `aria-valuenow`, `aria-valuemin`, `aria-valuemax`. `value_text` of something without a number (a `combobox`, a `button`, an `img`) is added to `aria-label` after a comma |
| `level` | the heading's element, or `aria-level` |
| `checked` | `aria-checked`: `true`, `false`, `mixed`; `aria-pressed` on a `button` |
| `selected` | `aria-selected`; `aria-current=page` on a link; `aria-current=true` where a role has neither |
| `expanded` | `aria-expanded`, and `aria-haspopup` with the role of a layer that is attached to it |
| `disabled` | `disabled` on `<button>`, `<input>`, `<textarea>`, `<fieldset>`; otherwise `aria-disabled=true` |
| `live` | `aria-live=polite`, `assertive`. A view that appears with it → `announce(el, urgent)` when it is made |
| `focusable` | `tabindex=0`, unless the element has it anyway |
| `tab_index` | `tabindex` |
| `autofocus` | `autofocus(el)`. Not the attribute, which works only once |
| `focus_group` | `el._group = 0`, `1` or `2` |
| `focus_ring` | `--ring`, which the reset's rule for `:focus-visible` uses |
| `id` | `id`, only if the program uses it (`focus.to`), or for tests |

## States

| Condition | Selector for the view with the class `d` |
|---|---|
| `hovered` | `@media(hover:hover){.d:hover{…}}`; with a handler for `drop` also `.d[data-over]` |
| `pressed` | `.d:active` |
| `focused` | `.d:focus-within`, or `.d:focus` if nothing inside can have the focus |
| `focus_visible` | `.d:focus-visible` |
| `disabled` | `.d:disabled` on elements that have it, otherwise `.d[aria-disabled=true]`. If something around it can be disabled: `.d:is(:disabled,[aria-disabled=true],:disabled *,[aria-disabled=true] *)` |
| `checked`, `selected` | `.d[aria-checked=true]`, `.d[aria-selected=true]`; or a class that the program sets, if the attribute is another one |
| `dark` | in values of tokens. Elsewhere `@media(prefers-color-scheme:dark)` and `[data-dark="1"] .d`, or a cell |
| `reduced_motion` | `@media(prefers-reduced-motion:reduce)` |
| `window.width < 600px` | `@media(width<600px)` |
| `self.width < 600px` | `@container(width<600px)`. The root view of the component gets `container-type: inline-size` and can't use the rule itself: then it is put into an element of its own with that property, or `self.width` is a cell |

`!c` is `:not()`, `&&` puts selectors together, `||` is a list. A condition with a cell in it is a class that the program sets, together with these selectors: `busy && !hovered` is `.b:not(:hover)`.

*A layer is not in the view that it is attached to*, but it is inside its element. If there is a `Layer` in a view, or can be through a slot, its rules are

- `.d:hover:not(:has(.L:hover))`, `.d:active:not(:has(.L:active))`, `.d:focus-within:not(:has(.L:focus-within))`,

and what it passes on to its layers is set back on the layer: `cursor`, `text-align`, `user-select`, and `font` and `color` if they come from its element (`<button>`) and not from a property.

*A press that something has claimed* counts for that view alone. If the program has `drag`, or a gesture that calls `claim`, the rules of `pressed` for views in and around it are `.d:active:not([data-held] *,:has([data-held]))`. The view with `drag` has the class `drag`.

Safari on phones uses `:active` only on pages that listen to `touchstart`, so a program with `pressed` has `<body ontouchstart>`. (Known from its documentation, not tried here.)

## Tokens and themes

- Tokens that the program uses are custom properties of `:root`, with short names. One that is a constant in all themes is written where it is used.
- Dark: `@media(prefers-color-scheme:dark){:root{…}}`. If the program calls `setDark`: `@media(prefers-color-scheme:dark){:root:not([data-dark="0"]){…}}` and `[data-dark="1"]{…}`, and an inline script that sets `data-dark` from storage before the first frame if the choice is kept.
- Several themes: `[data-theme=brand]{…}`, and `setTheme('brand')` on the root element.
- `theme:` on a view is the same attribute there. It also gets `color`, `font` and `--ring` again, because inherited values are those of the root's tokens.
- `:root{color-scheme:light dark}`, so that scroll bars and pictures of the browser fit.

## Motion

| Property | CSS |
|---|---|
| `animate`, a curve | `transition: all .12s cubic-bezier(.16,1,.3,1) [delay]`. With `all`, or with the properties that can change if something inside a rule must not move |
| `animate`, a spring | the same with `linear(0,.0465,…,1)`, whose points and duration are those of `easingOf(spring([k, d, m], 0))`. The generator calculates them. If it can be interrupted, `onTransition` listens to `transitionrun`, and `el._motion` is set |
| `animate`, moving among siblings | `el._motion = { _ease, _ms, _wait, _spring }` → `beforeMoves`, `playMoves` |
| `width`, `height` between `.auto` and a length | `interpolate-size: allow-keywords` on `:root`, where the browser has it |
| `enter`, `exit` once | `el._enter`, `el._exit` → `enter`, `leave`. With `with_parent` `data-leave` on the element. `_look` is what the view looks like then: `opacity` is multiplied with its own |
| `enter` that repeats | `animation: a 1s linear infinite`, with `alternate` for `.back_and_forth`, in `@media(prefers-reduced-motion:no-preference)` |
| `shared` | `shareView(el, name)` |

`@media(prefers-reduced-motion:reduce){*{transition-property:opacity!important}}` belongs into the sheet of every program with `animate`. The runtime looks at it for everything that it plays.

## Where this differs from other documents

- css-mapping.md makes the element that scrolls a flex container. That gives the same boxes but is slow, see [Scroll](#scroll).
- css-mapping.md cuts a line with `white-space: nowrap; text-overflow: ellipsis`, which shows the second line of a text behind the first one and makes one space of several. `line-clamp` doesn't. It also needs no second element around it; the least width is then one character instead of 0. Where 0 matters, put it into a `cut`.
- css-mapping.md has the padding of a `TextInput` on the outer element. Here it is on the `<input>`, so that a click on it puts the caret there. The size is the same.
- css-mapping.md puts a `<canvas>` into a `<div>`. One `<canvas>` with `contain: size` is enough where the parent stretches or sizes it; it has no natural size either.
- css-mapping.md wants scroll bars that take no space. The examples have the browser's own, which do on some systems. `scrollbar-width: none` without a thumb of its own would leave people with a mouse without one.
- `.box` can be part of `.B` in a program without a `Grid`.
- web.md puts every selector into `:where()`. It is needed only for states that a later class has to beat, and `@layer` does the same for the layout classes with 8 characters.
- web.md says that `pressed` is `:active` and `focused` is `:focus-within`. That isn't enough around layers and for claimed presses, see above.
- The specification shows a ring only after the focus was moved by a key. Browsers show it in text fields always. That is left as it is.
- The specification makes text selectable only with `selectable`. On a page it is selectable except in controls.
- With `prefers-reduced-motion`, a change of color jumps, as the specification wants it.
- `text-overflow` and `line-clamp` leave a space before "…" where the specification has none.
