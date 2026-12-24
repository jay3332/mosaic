# mosaic_scene

The retained tree behind every Mosaic interface that isn't a web page. A host (the interpreter, or a compiled program through C) creates nodes, sets values and listens to events. The scene does the rest: styles, layout, text, painting, input, motion, accessibility.

What it has to do is written in `docs/design/runtime.md` (sections 3 to 7) and, more exactly, in chapters 9 to 14 of the specification. This file says how the code does it.

## Modules

| Module | What it does |
| --- | --- |
| `scene.rs` | `Scene` and its methods for programs; the lists of work; attaching and detaching |
| `node.rs` | `Node`, its flags, the slab with generations, `Children`, `Own` (what few nodes have), `Content` (what some kinds have) |
| `host.rs`, `event.rs`, `value.rs`, `style.rs`, `str.rs` | Public types: `Host`, `ArrangeCx`, `Frame`; input and events; values; style definitions |
| `sheet.rs` | Style layers combined into a `Stack`, shared by all nodes with the same layers |
| `theme.rs` | Tokens of the window and of parts of it |
| `look.rs`, `restyle.rs` | Computed values, and computing only those that changed |
| `frame.rs` | `Scene::frame`: the order of everything, and calls to the host |
| `tree.rs`, `text.rs`, `picture.rs`, `canvas.rs` | What `mosaic_layout` sees; paragraphs; images and icons; `draw` |
| `scroll.rs`, `lazy.rs`, `layer.rs` | Offsets and sticky views; items made on demand; what lies above the window |
| `geometry.rs`, `place.rs` | Where nodes are on the screen, now and when last painted; rounding to device pixels |
| `present.rs`, `damage.rs` | What has to be painted again, and which pixels can be moved instead |
| `paint.rs`, `fill.rs`, `glyphs.rs`, `emoji.rs` | Painting |
| `input.rs`, `edit/`, `motion.rs`, `access.rs`, `dump.rs` | Parts with their own state, see [below](#parts) |

## From a change to pixels

Nothing is computed when a program changes something. The change is noted, and `frame` does what is noted.

| Noted with | List | Done by |
| --- | --- | --- |
| `dirty(ix, bits)` | `restyle` | `update_styles`: conditions of rules, then the groups of values in `bits` |
| `stale_text(ix)` | `stale_texts` | `update_paragraphs` |
| `mark_layout(ix, style)` | `relayout` | `update_layout`, through `mosaic_layout::Layout` |
| `mark_paint(ix, why)` | `repaint` | `present` |
| `mark_redraw(ix)` | `redraw` | `draw_canvases` |
| `component_resized(ix)` | `resized` | `tell_sizes` |
| `raise(ix, event, data)` | `raised` | `deliver` |

A flag of the node says whether it is in a list, so a list never has a node twice. A node that was taken out of the tree loses the flags and stays in the lists until `sweep`, at the start of the next frame. That is why every user of a list checks the flag, and why a slot is only used again after `sweep`.

`frame(now, host)`:

1. `sweep`. Deliver events that are waiting. `motion::advance`. `Host::settle` if a timer is due.
2. Repeat, at most 100 times:
   1. `arrange`: styles, paragraphs, layout, heights of lazy items, scrolls, `Host::items`, sticky views, layers, until nothing is noted anymore. Layout calls `Host::arrange`.
   2. Sizes that the program doesn't know yet: `Host::resized` for all, the `resize` events in tree order, `Host::settle`. If there were any, start again. After its first size, a node is told one other in a frame.
   3. `Host::mounted`. If it changed something, start again.
   4. `input::after_layout`, since other things may be under the pointer now, and `scroll` events. If they changed something, start again.
3. `motion::after_layout`, and `arrange` once more for what it changed.
4. `draw_canvases` calls `Host::draw`.
5. `present` compares with the last picture and gives back moves and damage.

`input` changes state at once and calls the program for each event. Everything else waits for the next frame.

## Rules that everything relies on

- **No recursion.** Trees can be 10,000 deep. Walks have a stack of their own; `Scene::work` is memory for that.
- **`remember(ix)` comes first.** Call it before changing the look, the transition, the offset of a scroll or the place of a layer of a node. It keeps how the node was painted last (`Old`), and `present` needs that to find what to paint again. Then change it, and call `mark_paint` with the reason: `REPAINT` if only what the node paints itself differs, `MOVED` if everything inside is affected.
- **Boxes come from layout alone.** `Node::rect` is relative to the parent, in px, without scrolling, sticking or transforms. `geometry()` adds those. `Node::shown` is the box in the last picture.
- **Whole pixels are found in one place**, `place.rs`: the edges of boxes are added up in px and rounded last, so neighbors always meet. Scrolled content moves by whole pixels, so moved pixels are the same as painted ones. (Edges of turned and scaled views may differ by 1 of 255, since they aren't on whole pixels.)
- **Painting a part gives the same pixels as painting everything.** Only blurred backdrops need what is around them, which `include_backdrops` adds to the damage. Each damage rectangle has to be painted with one call of `paint`.
- **`Node::over`** says how far a node and what is inside it paint beyond its box. It may be too large, never too small: painting skips what is outside the damage by it.
- **Shared values are never written.** Looks, layout styles and inherited values are `Rc`s that many nodes have. A node gets its own only if a slot, a transition or a font asks for it.
- **Values depend on what is around a node**, so nothing is computed before it is in the tree, and everything again after it moved to another parent. Parents come first in `restyle`.
- **Layers** are painted in the order in which they came into the tree, above the window. `z` only counts among siblings. Layers aren't part of their parent's layout.
- **Hosts may do anything** in the methods that give them the scene, except calling `frame` or `input`. After calling one, look nodes up again by `NodeId`; an index may be gone.
- An `f32` from outside may be NaN or infinite. It is cleaned up where it comes in.

A node is 176 bytes (a test makes sure). Before adding a field to `Node`, look whether `Own` or `Content` will do.

## Parts

These modules contain only what the rest needs to work. Each has comments saying what is missing. Their functions are called from the right places already, so filling them in should not need changes elsewhere.

### `input.rs`

| Called | From | Purpose |
| --- | --- | --- |
| `Scene::input` | host | All input. Ends with `deliver` |
| `detached(ix)` | `scene.rs`, for each node with state that leaves the tree | Forget it. Its id still works |
| `after_layout()` | `frame`, step 2.4, up to 3 times | Hover and gestures may have to change without input |
| `next()` | end of `frame` | When something happens without input: long presses, tooltips |
| `layer_is_open(ix)` | `layer.rs`, while layers are placed | Whether a `hover_only` layer is shown. Others are, if what they are in is. Set `layers_stale` when the answer may have changed |
| `over_scroll(ix, out)` | `present.rs`, before pixels of a scroll are moved | Areas that `paint_over` paints and that must not move along |
| `paint_over(walk, node, edges)` | `paint.rs`, after the content of a scroll | Scroll bars |

Use `hit` for the node at a point, `set_state` for `hovered`, `pressed`, `focused` and `focus_visible`, `raise` for events that need no answer, and `Host::event` directly when `true` matters (`key`). `set_offset` scrolls and says whether anything moved, `set_pull` shows a scroll beyond its end. `Scene::asks` is for the platform: cursors, links, the keyboard.

### `edit/`

Fields that are typed into, and selecting in a `Text` with `selectable`. `mod.rs` has everything that others call.

| Module | What it does |
| --- | --- |
| `field.rs` | `InputNode`, the `Content` of a `TextInput`. What is typed into has an `Editor` too: selection, scrolling, history |
| `change.rs` | Changing the text together with the program, and input methods |
| `history.rs` | Undo and redo |
| `keys.rs`, `commands.rs`, `moves.rs` | What keys stand for on each `System`, doing it, and where the caret goes |
| `pointer.rs` | Pressing and dragging, also beyond an edge |
| `texts.rs` | Selecting from one `Text` to another |
| `caret.rs`, `handles.rs`, `paint.rs` | The caret and its blinking, what fingers hold, and everything that is painted |

| Called | From | Purpose |
| --- | --- | --- |
| `press`, `drag`, `release`, `deselect`, `grab`, `is_text`, `scroll_by` | `input` | Pointers |
| `key`, `insert`, `compose`, `select`, `select_all`, `replace`, `focused` | `input` | Keys, input methods, assistive technology, the focus |
| `update(ix)`, `update_paragraph(ix)` | `restyle.rs`, `text.rs` | Values of a `TextInput` changed; its text or font did, before layout |
| `advance(now)`, `after_layout()`, `finish()`, `next()` | `frame` | Blinking and scrolling while a pointer is beyond an edge; bringing the caret into view; what changes just before painting, and `Ask::TextInput`; when the next frame is needed |
| `paint`, `paint_selected`, `paint_handles`, `over_scrolls` | `paint.rs`, `present.rs` | A field, what is behind selected text, and handles, which lie above everything and don't move when something scrolls |
| `detached(ix)` | `scene.rs` | Forget it |

Positions are in characters (`char`) of the value. Where the text on the screen is another one, as with `secure`, `InputNode::to_shown` and `to_text` translate. `prepare(ix)` brings text and lines up to date between two frames; call it before asking a paragraph where something is.

A change goes like this: the new text is made, the program gets it in a turn of its own (`ask`), and then the field shows whatever `value` is (`show`), with the caret as far from the end as it would have been. If the program answers later, `InputNode::set_value` does the same with what was refused. A value that has nothing to do with typing moves the caret with the text around it, and ends undo.

After changing the text call `stale_text`, for the caret or the selection alone `selection_changed`. The blinking caret is painted by itself.

### `motion.rs`

| Called | From | Purpose |
| --- | --- | --- |
| `advance(now)` | start of `frame` | Move everything to its place at `now` |
| `next()` | end of `frame` | When the next frame is needed |
| `shown(ix, prop, target)` | `restyle.rs`, for each animatable value of a node that has `animate`, or for which `is_moving` | The value to use now. Call `dirty` for the node to be asked again |
| `leave(ix)` | `Scene::remove` | True to keep a node on the screen for its `exit`. End with `remove_now` |
| `is_out_of_layout(ix)` | `frame.rs`, when children of a node with `LIST_CHANGED` are listed for layout | Whether a leaving node takes up room |
| `after_layout()` | `frame`, step 3 | Look at nodes in `repaint`. Those with `FRESH` are new: `enter`. For others compare `Node::shown` with `Node::rect`: siblings that changed places, `shared` |
| `detached(ix)` | `scene.rs` | Forget it |
| `fling(ix, velocity)`, `glide(ix, to)`, `aim(ix)`, `hold(ix)` | `input` | Scrolling that goes on after a finger is lifted, or that is gradual |

`set_extra` puts opacity, offset, scale, rotation and room on top of the style of a node, without computing styles. `room` is for `collapse`. It is a fixed size now, so the gap next to the node stays until it is gone.

### `access.rs`, `dump.rs`

`changed(ix)` and `removed(ix)` are called for everything that assistive technology may care about: meaning, text, state, box, children. They cost nothing until `take_access_changes` was called once. `Scene::dump` is for people and tests; it isn't called by anything here.

## More than `runtime.md` says

- `paint` takes an area in device pixels, and `Frame` has `moves` too: copy these pixels first, then paint each rectangle of `damage`.
- `root()` is always there, a column as large as the window. Its style gives the window's `color`, `font`, `text_align` and `focus_ring`. `set_backdrop` is the color behind everything.
- `define_theme` and `use_theme` are for the argument `theme`, `set_theme` for the window.
- `Host::arrange` gets the limits as a `Size` with `UNLIMITED` for no limit, and passes itself on to `ArrangeCx`.
- `Host::image_wanted` and `set_image` bring pictures; `take_asks` gives what only the platform can do.
- `set_system` says whose key bindings and habits text editing has. `Input::Select` is for input methods that move the caret, and `TextInputState` has the text around it for them. `selection` and `select` are for everyone else.
- `set_items`, `splice_items` and `items` are for lazy containers. `splice_items` says where items came and went, so that what is visible stays in place.

## Tests and measurements

```sh
cargo test -p mosaic_scene
MOSAIC_PICTURES=/tmp/pictures cargo test -p mosaic_scene pictures     # writes whole windows as PNG
MOSAIC_THOROUGH=30 cargo test -p mosaic_scene edits_end               # 30 times as many random edits
MOSAIC_SEED=17 cargo test -p mosaic_scene one_seed                    # one of them again, with a log and pictures
cargo run --release -p mosaic_scene --example bench [words] [times]
```

`tests/random.rs` makes random trees, changes them in random ways, and after every frame compares boxes and pixels with those of a new scene with the same tree. `World::check` in `tests/mod.rs` does the pixels part for any test: it applies moves and damage to the last picture, and compares with painting everything. Use it after each step of a new test, and add new properties to the random one.
