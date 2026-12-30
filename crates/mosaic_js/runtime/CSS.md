# Views in HTML and CSS

What the generator writes for each view besides its layout. [css-mapping.md](../../../docs/design/css-mapping.md) says how views get their sizes and places: which classes and values they have, how many elements, and the style sheet for that. This document doesn't repeat it. The rules for the browser's own elements are in [reset.css](reset.css).
Everything here was tried in Chromium: `tests/css.page.js`, `tests/layer.page.js`, `tests/motion.page.js` and `tests/examples.node.mjs`, which also checks that the four programs in `examples/` have the rules of css-mapping.md word by word, and lay out as with all of them.

- [The sheet](#the-sheet)
- [Elements](#elements)
- [What a kind has of its own](#what-a-kind-has-of-its-own)
- [Classes that change](#classes-that-change)
- [Properties](#properties)
- [States](#states)
- [Tokens and themes](#tokens-and-themes)
- [Motion](#motion)
- [Where this differs from other documents](#where-this-differs-from-other-documents)

## The sheet

The module `css` of the crate `mosaic_js` writes it, and says which classes, attributes and values each view needs. Its documentation says how to use it. The examples are written by hand and have the same.

In this order, each part only if the program needs it:

1. `@layer{…}` with the parts of `reset.css` for elements that occur, and then the rules of css-mapping.md that apply to something in the program.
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

`white-space` and `overflow-wrap` of css-mapping.md are inherited from the body. White space between tags must be left out of the HTML: the script finds nodes by counting them.

The names of a component's classes must be others than those of the sheet: `m`, `s`, `h`, `w`, `p`, `R`, `C`, `B`, `X`, `Y`, `Z` and `L` are the ones with one letter.

## Elements

The first line that fits decides. The classes of css-mapping.md are the same whatever the element is: `reset.css` makes a `<button>`, `<ul>` or `<fieldset>` a box like any other.

| View | Element |
|---|---|
| `TextInput`, `Image`, `Icon`, `draw`, `platform`, `layout` | Those of css-mapping.md |
| `Layer` | `<dialog>` with `modal`, otherwise `<div popover=manual>`. The runtime makes a popover of the `<dialog>` too |
| `href` that is constant and not empty, or can be so | `<a href>`, with `role` where the program computes it or says another one, and with `tabindex=0` where it can be a button instead; `<div role=link tabindex=0>` if there is something in it that can have the focus |
| the role `.button`; or a handler for `click` and no role, or one of `.checkbox .switch .radio .tab .option .menu_item .combo_box .tree_item` | `<button>`, with `role` for all but the first two. Only if there is nothing in it that can have the focus or be clicked, and no `Layer` except one with `hover_only`; otherwise `<div tabindex=0 role=…>`, which the runtime clicks for Enter and Space |
| a handler for `click` and any other role | its element from below, with `tabindex=0` |
| `disabled` that isn't on one of the above, with something inside that can have the focus | `<fieldset disabled>`, with `role` |
| `role: .heading` | `<h1>` to `<h6>` by a constant `level` (2 if there is none), otherwise `<div role=heading aria-level>`. A component that hands a property on as the level has a copy for each level that a call writes down |
| `role: .list` whose children all have the role `.list_item`, and those children | `<ul>` and `<li>`, otherwise `role=list` and `role=listitem` |
| `role: .main`, `.navigation`, `.aside`, `.article`, `.region`, `.search` | `<main>`, `<nav>`, `<aside>`, `<article>`, `<section>`, `<search>`. In an app without `.main`, the outermost view gets it, or what stands beside its `.banner` and `.footer` |
| `Text`, inside `<button>`, `<h1>`–`<h6>` or a `<p>` | `<span>` |
| `Text` | `<p>` |
| `Span` | `<span>`, or `<a>`, or `<span role=button tabindex=0>` with a handler for `click`; just text if it has no argument besides `text` |
| everything else, inside `<button>` or a heading | `<span>` |
| everything else | `<div>` |

`.table` is `grid` where a `focus_group` lets the arrow keys go through it, and otherwise `table`. The other roles are attributes: `.text` nothing, `.image` `img`, `.text_field` `textbox` (nothing on `<input>`), `.search_field` `searchbox` (or `type=search`), `.radio_group` `radiogroup`, `.stepper` `spinbutton`, `.progress` `progressbar`, `.list_box` `listbox`, `.tree_item` `treeitem`,
`.table_row` `row`, `.column_header` `columnheader`, `.tab_list` `tablist`, `.tab_panel` `tabpanel`, `.menu_bar` `menubar`, `.menu_item` `menuitem`, or `menuitemcheckbox` while `checked` isn't `.unset`, `.alert_dialog` `alertdialog`, `.banner` `banner`, `.footer` `contentinfo`, and the rest by their name. `<header>` and `<footer>` aren't used: what they mean depends on where they are.

A role that needs a certain element around it (`row`, `option`, `tab`, …) keeps `role` even if that isn't there.

A `Text` that can be empty also has the class `e`, because an empty one is still a line high: `.e:empty::before { content: "\200b" }`.

A `Text` can do without an element of its own if it is the only child of a `Box`, has no arguments besides `text`, and no selector needs it: `<button class="m B box">Save</button>`. The text is then an item of the grid that is placed as an element with the class `m` would be. In a list this saves an element for each item.

## What a kind has of its own

| Kind | |
|---|---|
| `Image` | `source` → `src`; `label` → `alt`, empty for `.decorative`; `fit` → `object-fit: cover contain fill none`. Without it a picture covers, and browsers don't begin with that, so the sheet has `img{object-fit:cover}`. In a program with `image.pixels`, `n0 = showPicture(n0, source, label)` instead, because pixels are shown on a `<canvas>`, which takes the place of the `<img>` with its class and style. If the image is two elements, all of these are on the `<img>`, with corners as the view has them inside of its border |
| `Icon` | `<path d>` in something of the class `icon` with `fill:none;stroke:currentColor;stroke-width:2;stroke-linecap:round;stroke-linejoin:round`, which an `<svg>` in the view inherits, or `fill:currentColor` if `stroke` is 0. `aria-hidden=true` without a `label`, otherwise `role=img`. One without a size has `--icon`, `width` and `height` of `1lh`, a line of the font around it. `mirror` → [css-mapping.md](../../../docs/design/css-mapping.md#text-and-its-directions) |
| `Column` with `lazy` | `eachLazy` |
| `Scroll` | `on change` → `onScroll(n, f)`, `stick_to_end` → `stickToEnd(n)`, `position` → `placeScroll(n)([goal, x, y, name, align])`, where `n` is *what scrolls*, the element with `Sy` or `Sx`, and not the view if that is another one. Without `overflow-anchor`: when something above changes its height, browsers scroll so that what is on the screen stays, as the specification says. `eachLazy` sets `none`, because it does that itself |
| `Layer` | `<div popover=manual>` → `openLayer`, or `<dialog>` with `modal` → `openModal`; `anchor`, `gap`, `dismiss` are its arguments. The runtime sets `--aw` and `--ah` where css-mapping.md wants them. `scrim` → `--scrim`, which `::backdrop` inherits. `hover_only` → `hint`, and `pointer-events: none` |
| `draw` | `drawing(canvas, …)`. The picture is as large as the content box |
| `layout` | `arranging`, which also writes `grid-template-columns` |
| `platform` | the program's JavaScript fills the element |
| `Scene3D` | `<div class=scene>` with a `<canvas>` for the picture, which covers it inside of its border |
| Things in space | `<div class=thing>` with `display: contents`. One with a role, a name or a place for Tab is a box that no pointer meets, and the runtime puts it around the picture of the thing. So screen readers and the focus have a place |
| `Pin` | `<div class=pinned>`, a layer in the scene with its content box as the limit, moved with `transform` to where its place is seen. Hidden ones are clipped away and stay in the tree |
| What is behind all things | `<div class=back>`, for "Turn" of a scene with hands |

**Text**

| Property | CSS |
|---|---|
| `underline`, `strikethrough` | `text-decoration: underline`, `line-through`, or both |
| `selectable: false` | `user-select: none`, only in something that can be clicked, dragged or pressed long (`<button>` has it). Elsewhere text stays selectable, as people expect of a page |

**TextInput.** Size, `pad`, border, place, look, font and motion are on the view; meaning, handlers and `id` on the `<input>` or `<textarea>`.

| Property | HTML and CSS |
|---|---|
| `value` | `setField(el, v)`, never `el.value =`. On the first screen the attribute `value` |
| `placeholder` | `placeholder`, and `aria-label` if there is no `label` |
| `secure` | `type=password` |
| `input` | `inputmode`: `email`, `url`, `tel`, `search`, `numeric`, `decimal`. Not `type`: with `email`, `url` and `number` the browser changes what was typed, and gives no access to the caret. `autocomplete`: `email`, `url`, `tel`, `current-password`, `new-password`, `one-time-code`, `name` |
| `read_only` | `readonly` |
| `max_length` | `el._limit = n`. Not `maxlength`, which counts otherwise |
| `caret_color`, `selection_color`, `placeholder_color` | `--caret`, `--picked`, `--hint`, on the view |
| `multiline` | `growField(el)`, which does something only where the browser hasn't got `field-sizing` |

## Classes that change

css-mapping.md says when the children of a container change its classes (*When things change*). The runtime has no function for that:

- Where all blocks of a `for` have the same facts, as they do if there is no `if` or slot on the way to what fills or scrolls, the class goes with the list: `n0.classList.toggle('fx', r0._in.length > 0)` after the block's place was updated.
- Otherwise the component counts them in a cell, and gets a handler from its children as for an event.
- It isn't needed where the class makes no difference. `fx` on a view in a `Column` that stretches, or in one that scrolls, does nothing if no container further out asks for it, and that is where nearly all lists are.

## Properties

`z` counts only among siblings, so the parent of a view with `z` gets `isolation: isolate`. Children of `R`, `C` and `B` take `z-index` without `position`.

### Look

| Property | CSS |
|---|---|
| `background: .solid` | `background: #abc`. Colors are written as `#rrggbb` or `#rrggbbaa`, shorter where possible |
| `.linear` | `linear-gradient(<angle>, <color> <at>, …)`. Angles mean the same |
| `.radial` | `<r>` is a part of the longer side. If the center is equally far from the sides in both directions, as it is in the middle, `radial-gradient(circle farthest-side at <x> <y>, …)`, with the stops moved: `<r>` is 100% times `<r>` divided by how far the center is from the farthest side. Otherwise `radial-gradient(<r> at <x> <y>, …)`: if the size of the box is constant, `<r>` is a length. If not, the gradient gets an element of its own (an `Image` or `Icon` can't have one: there `farthest-side` is a guess): the view has `position: relative; isolation: isolate` and a first child `<i class=g>` with `.g{position:absolute;inset:0;z-index:-1;border-radius:inherit;overflow:clip;container-type:size}` and `.g::before{content:"";position:absolute;inset:0;background:radial-gradient(50cqmax at 50% 50%,…)}`. With a border, `--edge-x` and `--edge-y` on the view say how far that one reaches under it |
| `.conic` | `conic-gradient(from <angle> at <x> <y>, …)` |
| `.layers` | several backgrounds, the first in front. A color that isn't the last is `linear-gradient(<color> 0 0)` |
| `.picture` | `url(…) center/cover`, with `pictureAddress(…)` in a program with `image.pixels` |
| `border` | `border: 1px solid #abc`; edges `border-block-width: <top> <bottom>`, `border-inline-width: <start> <end>`, and the same for `-color` and `-style`. Styles `solid`, `dashed`, `dotted` |
| `radius` | `border-radius`; corners of a program that can be mirrored `border-start-start-radius` and so on |
| `shadow` | `box-shadow: [inset] <x> <y> <blur> <spread> <color>, …` |
| `opacity`, `blur` | `opacity`, `filter: blur()` |
| `backdrop_blur` | `backdrop-filter: blur()`, also with `-webkit-` |
| `clip` | `overflow: clip`. Not `hidden`, which can be scrolled by the browser |
| `cursor` | `.arrow` `default`, `.resize_horizontal` `ew-resize`, `.resize_vertical` `ns-resize`, `.resize_diagonal_up` `nesw-resize`, `.resize_diagonal_down` `nwse-resize`, `.hidden` `none`, others by their name with `-`. `.auto` says nothing, so that the one of the view around counts. Where a value that is computed has to say so, it is `var(--no)`, a custom property that nobody sets |
| `blend` | `mix-blend-mode`, with `plus-lighter` for `.plus` |
| `scale`, `rotate` | `scale`, `rotate: 45deg`: the properties of these names and not `transform`, which belongs to enter, exit and moving |
| `transform_origin` | `0 0` for `.top_start`. On a page that can be mirrored `calc(50% - 50%*var(--dir,1)) 0` |

### Text defaults

| Property | CSS |
|---|---|
| `color` | `color` |
| `font` | `font: [italic] <weight> <size>/<line> <family>`, `letter-spacing` if `tracking` isn't 0 here or around, `font-variant-numeric: tabular-nums` for `tabular`, and `normal` if something around has it. If some font in the program has no `ligatures`, each says `font-variant-ligatures: none` or `normal`, as `font` sets it back. `system` is `system-ui, sans-serif`, `system_mono` `ui-monospace, Menlo, Consolas, monospace`, `system_serif` `ui-serif, Georgia, serif`, `system_rounded` `ui-rounded, system-ui, sans-serif` |
| `text_align` | `text-align: left center right justify`. On a page that can be mirrored `var(--start,left)` and `var(--end,right)`, and in every program `text-align-last` where something is justified |
| `text_direction` | `direction` and `unicode-bidi: normal` on the element in the view |
| `wrap` | `text-wrap: balance`, or `white-space: pre` for `.off` |
| `raise` | `position: relative; bottom` |

The direction of a text isn't that of the page: css-mapping.md says [how both are kept](../../../docs/design/css-mapping.md#text-and-its-directions).

### Meaning and focus

A program that never changes such an attribute writes it into the HTML. If it does, the DOM has a property for each: `el.ariaChecked = 'true'`.

| Property | HTML |
|---|---|
| `label: .text` | `aria-label`, unless it is the text inside. `alt` on `<img>`. ARIA forbids a name for an element without a meaning, so one that has no role gets `group`, and a `Text` `img`, because its name stands for its words; a `Text` with `live` or with something in it that can have the focus is a `group` too |
| `label: .decorative`, `hidden` | `aria-hidden=true` |
| `hint` | `aria-description` |
| `value_now`, `value_min`, `value_max` | `aria-valuenow`, `aria-valuemin`, `aria-valuemax`, none of them when the first is 0 and the others are equal: nothing was given then. `setRange(el, now, min, max)` if one of them can change |
| `value_text` | `aria-valuetext`. For an `img`, a `group` and a `columnheader` it is `aria-description`, and for a `combobox` `data-value`, which only tests read: ARIA has no such value for them |
| `level` | the heading's element, or `aria-level` |
| `checked` | `aria-checked`: `true`, `false`, `mixed`; `aria-pressed` on a `button`. An `option` or a `treeitem` does it with `setChosen(el, is)`, which also gives the list around it `aria-multiselectable` while an entry says that it isn't chosen, or two are. What an entry says with a constant only counts once another one changes |
| `selected` | `aria-selected`; `aria-current=page` on a link; `aria-current=true` where a role has neither |
| `expanded` | `aria-expanded`, and `aria-haspopup="menu"` for a `menu_item` |
| `disabled` | `disabled` on `<button>`, `<input>`, `<textarea>`, `<fieldset>`; otherwise `aria-disabled=true` |
| `live` | `aria-live=polite`, `assertive`. A view that appears with it → `announce(el, urgent)` when it is made |
| `focusable` | `tabindex=0`, unless the element has it anyway. Where it is computed and `false`, there is no `tabindex`, and so no way to give the view the focus; a control gets `tabindex=-1`, which only leaves it out for Tab. In Chromium an element that scrolls is a stop for Tab too, if nothing in it can have the focus. In a `Scroll` of several elements that is another one than the view, which then isn't `focused`. Leave it so: keys scroll only there, and with `tabindex=-1` a click would give it the focus instead of the view |
| `tab_index` | `tabindex` |
| `autofocus` | `autofocus(el)`. Not the attribute, which works only once |
| `focus_group` | `el._group = 0`, `1` or `2` |
| `focus_ring` | `--ring`, which the rule for `:focus-visible` in `reset.css` uses, for the view and what is inside. One that can't be seen counts for the view alone: `outline-color: #0000` |
| `id` | `id`, only if the program uses it (`focus.to`), or for tests |

## States

| Condition | Selector for the view with the class `d` |
|---|---|
| `hovered` | `@media(hover:hover){.d:hover{…}}` |
| `targeted` | `.d[data-targeted]`, which the runtime sets while something is over a view that takes it |
| `carried` | `.d[data-carried]`, on the view with `carry` |
| `pressed` | `.d:active` |
| `focused` | `.d:focus-within`, or `.d:focus` if nothing inside can have the focus |
| `focus_visible` | `.d:focus-visible` |
| `disabled` | `.d:disabled` on elements that have it, otherwise `.d[aria-disabled=true]`. If something around it can be disabled: `.d:is(:disabled,[aria-disabled=true],:disabled *,[aria-disabled=true] *)` |
| `checked`, `selected` | `.d[aria-checked=true]`, `.d[aria-selected=true]`; or a class that the program sets, if the attribute is another one |
| `dark` | in values of tokens. Elsewhere `@media(prefers-color-scheme:dark)` and `[data-dark="1"] .d`, or a cell |
| `reduced_motion` | `@media(prefers-reduced-motion:reduce)` |
| `can_hover` | `@media(hover:hover)` |
| `window.width < 600px` | `@media(width<600px)` |
| `self.width < 600px` | `@container(width<600px)`, where css-mapping.md allows it. The view with `container-type` can't use the rule itself: then it is put into an element of its own with that property, or `self.width` is a cell. In something with `container-type` a browser can't find styles without the layout, so whatever reads a style or gives something the focus also lays out the page. For the to-do list that is one more layout each time a field gets the focus or is removed |

`!c` is `:not()`, `&&` puts selectors together, `||` is a list. A condition with a cell in it is a class that the program sets, together with these selectors: `busy && !hovered` is `.b:not(:hover)`.

*A layer is not in the view that it is attached to*, but it is inside its element. If there is a `Layer` in a view, or can be through a slot, its rules are

- `.d:hover:not(:has(.L:hover))`, `.d:active:not(:has(.L:active))`, `.d:focus-within:not(:has(.L:focus-within))`,

and what it passes on to its layers is set back on the layer: `cursor`, `text-align`, `user-select`, and `font` and `color` if they come from its element (`<button>`) and not from a property.

*Conditions of a view that change the classes of the one around it* are asked for with `:has()`, as in `.p:has(>.d:hover)`. `:has()` can't be in itself. So what must not be inside of `.d` is said again from the outside: `.p:has(>.d:hover):not(:has(>.d:hover .L:hover))`. And "there is no `.d` that isn't like this" becomes two selectors: there is no `.d`, or there is one that is like this.

Two views in `.p` may never be there together: two branches of an `if`, or what two calls put into the same slot. Then no rule for one of them looks for the other one, and none for `.p` looks for both. What `.p` says of a view that is there once at most is said by the view itself.

*A press that something has claimed* counts for that view alone. If the program has `drag`, `carry` or `grip`, or a gesture that calls `claim`, the rules of `pressed` for views in and around it are `.d:active:not([data-held] *,:has([data-held]))`. The view with `drag` has the class `drag`. What is carried has `lifted`, by the part "carried views" of `reset.css`.

Safari on phones uses `:active` only on pages that listen to `touchstart`, so a program with `pressed` has `<body ontouchstart>`. (Known from its documentation, not tried here.)

## Tokens and themes

- Tokens that the program uses are custom properties of `:root`, with short names. One that is a constant in all themes is written where it is used.
- Dark: `@media(prefers-color-scheme:dark){:root{…}}`. If the program calls `setDark`: `@media(prefers-color-scheme:dark){:root:not([data-dark="0"]){…}}` and `[data-dark="1"]{…}`, and an inline script that sets `data-dark` from storage before the first frame if the choice is kept.
- `:root{color-scheme:light dark}`, so that scroll bars and pictures of the browser fit. With `data-dark` it is `light` or `dark` in the rules above.
- `--ring` is the theme's color for the focus.

**`theme:` on a view** is the attribute `data-theme` with a name for each theme that is used this way: `setTheme(el, theme)`, or in the HTML if it is constant. Without a theme (`none`) there is no attribute, and nothing changes. The part gets the rule

```css
[data-theme=night]{--a:#0f1216;--b:#eceff3;…;color:var(--b);font:…;--ring:var(--j);color-scheme:dark}
```

- It has all tokens that the program uses as custom properties, also those that are the same in the theme around: that can be another one with every use.
- A part has exactly this theme, so nothing in its rule depends on the device, `data-dark` or `prefers-color-scheme`. These rules come after those of `:root`.
- `color`, `font` and `--ring` start again with the theme's, because inherited values were calculated from the tokens further out. Properties of the view itself win, as its classes come later in the sheet.
- All arguments of the view use the theme that it has, and only the expression after `theme:` the one around. So the attribute is on the view itself, and `var(--a)` in its own class is the token of its theme.
- A token in a value that comes from outside of the part, from a property or a `computed` of the component, is that of the theme there, and `var(--a)` inside would be the wrong one. Such a value is set by the program, from `themeOf(o)._v` for the component's own owner.
- `dark` in a condition, in a program that has `theme:` anywhere, isn't the device's: the selectors are `[data-theme=night] .d` and so on for each dark theme, which don't work for a light part in a dark one. So it is a cell there: `t = follow(o, themeOf(o), 1, 4)`, and `t._v._dark`. Tokens that code reads, as in `draw`, come from the same object (README.md, section 15).

## Motion

| Property | CSS |
|---|---|
| `animate`, a curve | `transition: all .12s cubic-bezier(.16,1,.3,1) [delay]`. With `all`, or with the properties that can change if something inside a rule must not move |
| `animate`, a spring | the same with `linear(0,.0465,…,1)`, whose points and duration are those of `easingOf(spring([k, d, m], 0))`. The generator calculates them. If it can be interrupted, `onTransition` listens to `transitionrun`, and `el._motion` is set |
| `animate`, moving among siblings | `el._motion = { _ease, _ms, _wait, _spring }`. The runtime does the rest |
| `width`, `height` between `.auto` and a length | `interpolate-size: allow-keywords` on `:root`, where the browser has it |
| `enter`, `exit` once | `el._enter`, `el._exit`. `_look` is what the view looks like then: `opacity` is multiplied with its own. If that isn't the same in all states, the view has it as `--fade`, and the look has `opacity: 'calc(var(--fade)*.4)'`. So has every view whose transition is computed, for `transitionOf`. `transform` comes before the view's own `scale` and `rotate`, so its distance is written the other way round by these. What leaves without collapsing gets the class `leaves` and is placed in its parent. So the element around blocks with `exit` or `animate` has the class `rel`; without it the runtime sets `position: relative` |
| `enter` with `with_parent`, or one that repeats | `animation: a .12s cubic-bezier(…) [delay] backwards` with `@keyframes a{0%{opacity:0;transform:…}}`; repeating `a 1s linear infinite`, with `alternate` for `.back_and_forth`. In `@media(prefers-reduced-motion:no-preference)`; under `reduce` one that has only the opacity, if it changes and doesn't repeat |
| `enter` with `with_parent` and `collapse` | the same with `height: 0` (or `width`, in a `Row`), `padding`, `border-width` and `overflow: clip` in the keyframes, in `@supports(interpolate-size:allow-keywords)` |
| `exit` with `with_parent` | `el._exit`, and the attribute `data-leave`. If the program computes `with_parent`, the attribute is always there, and `_exit` says each time if the view goes alone |
| `exit` that depends on something | `el._goes = () => { el._exit = … }`. The generated code calls it at the start and when something in it has changed, and the runtime once more when the view leaves. Properties of a component that leaves are those of its last update then, as in the interpreter: its call doesn't run again |
| `shared` | `gone(b, shareView(el, name, motion))` |

`@media(prefers-reduced-motion:reduce){*{transition-property:opacity!important}}` belongs into the sheet of every program with `animate`. The runtime looks at it for everything that it plays.

## Where this differs from other documents

- css-mapping.md wants scroll bars that take no space. The examples have the browser's own, which do on some systems. `scrollbar-width: none` without a thumb of its own would leave people with a mouse without one.
- The specification shows a ring only after the focus was moved by a key. Browsers show it in text fields always. That is left as it is.
- The specification makes text selectable only with `selectable`. On a page it is selectable except in controls.
- With `prefers-reduced-motion`, a change of color jumps, as the specification wants it.
- `text-overflow` and `line-clamp` leave a space before "…" where the specification has none.
