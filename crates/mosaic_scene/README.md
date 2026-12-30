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
| `ruler.rs` | `Scene::ruler`: how large a text is, for a program that asks before it shows one |
| `space/` | [Scenes in space](#scenes-in-space): their things, their pictures and what a program knows about them |
| `scroll.rs`, `lazy.rs`, `layer.rs` | Offsets and sticky views; items made on demand; what lies above the window |
| `geometry.rs`, `place.rs` | Where nodes are on the screen, now and when last painted; rounding to device pixels |
| `present.rs`, `damage.rs` | What has to be painted again, and which pixels can be moved instead |
| `paint.rs`, `fill.rs`, `glyphs.rs`, `emoji.rs` | Painting |
| `sort.rs` | The only way in which programs sort, because the standard library's costs 5 KB for each type and key |
| `cells/` | [Terminals](#terminals): lengths in whole cells, and painting without pixels; `painter.rs` has what a terminal gets |
| `input/`, `edit/`, `motion/`, `access/`, `dump/` | Parts with their own state, see [below](#parts) |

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
   2. Sizes that the program doesn't know yet: `Host::resized` for all, the `resize` events in tree order, `Host::settle`. If there were any, start again. After its first size, a node is told one other in a frame: `again` says that it was, and a host that knows more about who uses which side of the size decides itself what waits for the next frame.
   3. What scenes in space know about themselves goes to the program. If something of it is new, start again.
   4. `Host::mounted`. If it changed something, start again.
   5. `input::after_layout`, since other things may be under the pointer now and new layers take the focus, and `scroll` events. If they changed something, start again. Looking under the pointer stops after 3 times: a view that moves away when it is hovered would never come to an end. `input::keep_states` makes the states agree with what was told last.
3. `motion::after_layout`, and `arrange` once more for what it changed.
4. `draw_canvases` calls `Host::draw`, and gets the pictures of scenes in space. `input::update_bars` decides how scroll bars look.
5. `present` compares with the last picture and gives back moves and damage.

`input` changes state at once and calls the program for each event. Everything else waits for the next frame.

## Rules that everything relies on

- **No recursion.** Trees can be 10,000 deep. Walks have a stack of their own; `Scene::work` is memory for that.
- **`remember(ix)` comes first.** Call it before changing the look, the transition, the offset of a scroll or the place of a layer of a node. It keeps how the node was painted last (`Old`), and `present` needs that to find what to paint again. Then change it, and call `mark_paint` with the reason: `REPAINT` if only what the node paints itself differs, `MOVED` if everything inside is affected.
- **Boxes come from layout alone.** `Node::rect` is relative to the parent, in px, without scrolling, sticking or transforms. `geometry()` adds those. `Node::shown` is the box in the last picture. A child that a `layout` didn't place has the box `NOWHERE` and isn't shown; `Node::was_placed` says how that was in the last picture.
- **Whole pixels are found in one place**, `place.rs`: the edges of boxes are added up in px and rounded last, so neighbors always meet. Scrolled content moves by whole pixels, so moved pixels are the same as painted ones. (Edges of turned and scaled views may differ by 1 of 255, since they aren't on whole pixels, and blurs of 6 pixels or more by 3, since the painter calculates them with larger pixels.)
- **Painting a part gives the same pixels as painting everything.** Only blurred backdrops need what is around them, which `include_backdrops` adds to the damage. Each damage rectangle has to be painted with one call of `paint`.
- **`Node::over`** says how far a node and what is inside it paint beyond its box. It may be too large, never too small: painting skips what is outside the damage by it. So a box that only touches an edge has to be skipped by itself, or a turned edge would show something of it.
- **Shared values are never written.** Looks, layout styles and inherited values are `Rc`s that many nodes have. A node gets its own only if a slot, a transition or a font asks for it.
- **Values depend on what is around a node**, so nothing is computed before it is in the tree, and everything again after it moved to another parent. Parents come first in `restyle`.
- **Layers** are painted above the window, in the order of their `z`, and with the same one in the order in which they were made. `Scene::order_layers` keeps `layers` in this order. The `z` of all other views only counts among siblings. Layers aren't part of their parent's layout.
- **Hosts may do anything** in the methods that give them the scene, except calling `frame` or `input`. After calling one, look nodes up again by `NodeId`; an index may be gone.
- An `f32` from outside may be NaN or infinite. It is cleaned up where it comes in.

A node is 176 bytes (a test makes sure). Before adding a field to `Node`, look whether `Own` or `Content` will do.

## Parts

### `input/`

What pointers and keys do, by the rules in chapter 13 of the specification. `mod.rs` lists the modules.

| Called | From | Purpose |
| --- | --- | --- |
| `Scene::input` | host | All input. True if something was done with it: only a key that nobody used types something |
| `Scene::focus`, `focused`, `claim` | host | `focus.to`, and `claim()` of gestures |
| `detached(ix)` | `scene.rs`, for each node with state that leaves the tree | Its state goes, but presses and the focus wait to see whether it comes back in the same turn |
| `after_layout()` | `frame`, step 2.5, up to 3 times | Hover, the focus and `pressed` may have to change without input, and long presses are due |
| `next()` | end of `frame` | When something happens without input: long presses, hints, bars that fade |
| `wants_focus(ix)` | `restyle.rs`, for a new view with `autofocus` | `after_layout` gives it the focus if nobody else asked for it, or the first view inside that can have it |
| `room_in(ix)`, `out_of_layout()` | `frame`, `update_staying` | The box that a list has at the place of what is carried, and the item that it is laid out without |
| `places_moved()`, `land()` | `frame`, after layouts, and at the end | The places have to be found again; what was let go moves to its box |
| `held_children(ix)` | `lazy.rs` | Items that stay though they are out of sight, since the focus, a press, a gesture or the start of a drag is in them |
| `layer_is_open(ix)` | `layer.rs`, while layers are placed | Whether a `hover_only` layer is shown. `layers_stale` is set when the answer changes |
| `update_bars()` | `frame`, before `present` | How bars look now, and what has to be painted for that |
| `over_scroll(ix, out)` | `present.rs`, before pixels of a scroll are moved | Areas that `paint_over` paints and that must not move along |
| `paint_over(walk, node, edges)`, `bars_in_cells` | `paint.rs`, `cells`, after the content of a scroll | Scroll bars |

**Nothing that is remembered can be trusted.** Everything is known by its `NodeId`, never by an index, and each step between two calls of the program looks again: `there(id)` for whether it is still in the window, `is_path_off` for whether something around it was disabled. A list of presses doesn't change while an event of a press is offered, apart from who has claimed it.

**A press** (`press.rs`) has the chain of views that was hit when it began, and how many of them have heard of that. Later events go to those that are still there, wherever they are now. `Claim` says who has it: a gesture, a drag, a scroll, a text field, or nobody in the tree (`Taken`: the system, or a bar). Events that tell of a claim are raised, so they come after the turn in which it was claimed. `Scene::claim` tells the claiming view too, once, for its other gestures and its own handlers. The program leaves out the gesture that has claimed the press.

**`pressed`, `hovered` and `focused`** are found again from the presses, the pointer and the focus whenever something may be different. `set_state` does nothing if the state is the same. Hover stays as it is while a press is claimed.

**Carrying** (`carry.rs`): `press.rs` says which view is picked up and where the pointer is, and `update_carry` does the rest after every input and layout. The item has a `Lift` then, stays in the tree of the program, and is painted, hit and laid out apart from it (`Node::is_apart`). Where it can go is found with `Scene::at_rest_with`, in a layout without any of that. The *room* is a node that is in no list of the program, only in what `Children::staying` gives to layout. The program is asked with `Host::drop_items`, `may_drop` and `dropped`, and told with `EventData::Carried`.

**The focus** (`focus.rs`) is a chain too. `known` has the layers that were there when it was last looked, and `entered` what had the focus before it went into which layer. When the view with the focus goes away, `Place` keeps where in the tree it was, so that Tab goes on from there. With a finger, the focus moves when it is lifted or held, not when it touches, since the keyboard of a phone would come up whenever someone scrolls a form.

**A bar of menus** (`menu_bar.rs`) is the first view with `role: .menu_bar` that keys can reach. F10 leads to its first title and back, Alt with a letter presses the title that begins with it, and both only do so if nothing in the program has used the key. `Input::HeldKey` says when Alt alone went down and up, which does what F10 does. Apple's systems and pages have none of this.

**A key that is held** (`keys.rs`) is remembered for each view with a handler for `key_up` that has used it, as the key was then. After every input and every layout `check_keys` lets go of those whose view keys no longer get to. Where nobody tells when a key goes up, whoever sends input sends `KeyUp` right after `Key`.

**Scrolling** (`wheel.rs`) offers a movement to the innermost scroll that can still move that way, and what it leaves over to the next around it. A finger pulls a scroll beyond its end; `motion::fling` takes it from there. Bars are drawn over the content, 4 px thick in the color of the text, or 8 px while the pointer is at that edge.

`hit` finds the view at a point, without a list of boxes: it takes the layers from the front to the back, goes through each in the order in which it is painted, and leaves out what `Node::over` says is elsewhere and what is `inert`, with the layers in it.

`tests/input/random.rs` compares hits with the pixels, plays random input to handlers that change the tree, and checks that what each view hears makes sense: no `pointer_up` without `pointer_down`, no drag without an end, `hover` and `focus` in turn. `tests/input/carrying.rs` carries items in random lists, and compares every place with one that it finds in a window of its own.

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
| `press`, `drag`, `release`, `deselect`, `grab`, `is_text`, `can_scroll`, `scroll_by` | `input` | Pointers and wheels |
| `key`, `insert`, `compose`, `select`, `select_all`, `replace`, `focused` | `input` | Keys, input methods, assistive technology, the focus |
| `update(ix)`, `update_paragraph(ix)` | `restyle.rs`, `text.rs` | Values of a `TextInput` changed; its text or font did, before layout |
| `advance(now)`, `after_layout()`, `finish()`, `next()` | `frame` | Blinking and scrolling while a pointer is beyond an edge; bringing the caret into view; what changes just before painting, and `Ask::TextInput`; when the next frame is needed |
| `paint`, `paint_selected`, `paint_handles`, `over_scrolls` | `paint.rs`, `present.rs` | A field, what is behind selected text, and handles, which lie above everything and don't move when something scrolls |
| `detached(ix)` | `scene.rs` | Forget it |

Positions are in characters (`char`) of the value. Where the text on the screen is another one, as with `secure`, `InputNode::to_shown` and `to_text` translate. `prepare(ix)` brings text and lines up to date between two frames; call it before asking a paragraph where something is.

A change goes like this: the new text is made, the program gets it in a turn of its own (`ask`), and then the field shows whatever `value` is (`show`), with the caret as far from the end as it would have been. If the program answers later, `InputNode::set_value` does the same with what was refused. A value that has nothing to do with typing moves the caret with the text around it, and ends undo.

After changing the text call `stale_text`, for the caret or the selection alone `selection_changed`. The blinking caret is painted by itself.

### `motion/`

`animate`, `enter` and `exit`, `shared`, repeats, and scrolling that goes on by itself.

| Module | What it does |
| --- | --- |
| `curve.rs` | How far a Bézier curve or a spring is at a time, and how long it takes |
| `flight.rs` | One motion of some numbers, from its delay until it rests |
| `mix.rs` | Values between two others |
| `values.rs` | Changes of a view's own values |
| `comings.rs` | `enter` and `exit`, what repeats, layers that open and close, `Scene::continue_from` |
| `places.rs` | Views that change places among their siblings, and `shared` |
| `scrolls.rs` | Flinging, bouncing, and scrolling to a place |

| Called | From | Purpose |
| --- | --- | --- |
| `advance(now)` | start of `frame` | Move everything to its place at `now`, and remove what has left |
| `next()` | end of `frame` | When the next frame is needed |
| `shown(ix, prop, target)` | `restyle.rs`, for each animatable value of a node that has `animate`, or for which `is_moving` | The value to use now |
| `goes(ix, yes)` | `restyle.rs` | It has `enter`, `exit` or `shared`, or doesn't anymore |
| `leave(ix)` | `Scene::remove` | True to keep a node on the screen for its `exit` |
| `start_exits()`, `start_enters()`, `measured()` | `arrange`, before styles, before layout and after it | Transitions start once it is known what is around them, and before anything is painted. `measured` is for changes to a size that only layout knows |
| `note_reorder(ix, by)` | `scene.rs`, `lazy.rs` | Children came, went or changed places, and how far scrolling made up for that |
| `is_out_of_layout(ix)` | `frame.rs`, when children of a node with `LIST_CHANGED` are listed for layout | Whether a leaving node takes up room |
| `layer_stays_open(ix, wanted)` | `layer.rs` | A `hover_only` layer closes after its `exit` |
| `after_layout()` | `frame`, step 3 | Views that changed places, and `shared` ones, start from where others or they themselves were |
| `detached(ix)` | `scene.rs`, for a node that `has_motion` | Forget it |
| `fling(ix, velocity)`, `glide(ix, to)`, `push(ix, by)`, `hold(ix)`, `aim(ix)` | `input` | Scrolling that goes on after a finger is lifted, that is gradual, or that comes from a touchpad |

What moves about a node is in `Moving`, in its `Own`, and only while it moves. `MotionState::active` lists these nodes. Every position comes from the time since the start, never from the last frame, so frames that come late or not at all change nothing. When a motion starts, it is known when it ends: a curve after its duration, a spring when less than a thousandth of the way is left for good. After that, `next` asks for nothing.

Only a moving value of a view goes through its styles again, and only the group that it belongs to: one that is painted and nothing else causes no layout. Everything else is an `Extra` on top of the style, set with `set_extra`: opacity, offset, scale, rotation, `stretch` for `shared`, and `room` for `collapse`. `room` is the part of its own size and of one gap that a node takes up. Its content is laid out as if it had all of it (`Node::full_rect`), and cut.

A node that is leaving has the flag `LEAVING`, as has everything inside it. `Nodes::find` doesn't find it, so it is gone for the program, for input and for accessibility. `Nodes::find_any` does. `Scene::there(id)` says whether something can happen to a node: it is alive, in the tree and not leaving. A leaving node goes at once when what it is in goes out of the tree or moves to another parent, since nothing would remove it there. The program isn't asked to arrange or draw it again. It isn't a part of what a layer around it does when that opens or closes.

`chromium.txt` has values of `cubic-bezier` as Chromium computes them. `chromium.js` makes it.

### `access/`

What assistive technology sees: chapter 19 of the specification.

| Module | What it does |
| --- | --- |
| `walk.rs` | Which views are items, their order and boxes, and what is behind a modal layer |
| `meaning.rs` | What a view says about itself: role, words, states, what can be done to it |
| `around.rs` | What others say about it: the label of a field next to it, positions, live regions, the chosen option of a list that a text field is used with |
| `text.rs` | Letters, words, caret and selection of fields |
| `kit.rs` | Updates for AccessKit, and what it asks for as `Input`. Only with the feature `accesskit` |

`access_tree` makes the tree from scratch. `access_update` gives what is different since the last call, for hosts that speak to a system. The first call starts to note changes, which costs nothing before. `changed(ix)` is called when the meaning, the text, the state, the box or the children of a node changed, `moved()` when only places, the focus or the window did. An update goes through all shown views, but looks closer only at those with changes: about 2 ms for a window with 10,000 nodes. A new property that matters here has to be in `Group::Meaning`, or needs a call of `changed` where it is computed. `tests/access/random.rs` finds what was forgotten.

A program that uses AccessKit calls `accesskit_tree` when its adapter asks for the whole tree, `accesskit_update` after each frame, and gives `scene.input` what `accesskit_input` makes of a request.

### `dump/`

For people, tests and tools. `Scene::dump` and `dump_with` are the scene as text. `Scene::problems` finds mistakes in it, in 20 to 40 ms for a window of 1200x800 px.

| Module | What it does |
| --- | --- |
| `mod.rs` | The text |
| `problems.rs` | `Problem`, what to say about each kind, and which ones have the same reason and are told once |
| `sight.rs` | Views that can be seen, in the order they are painted, and what they cover |
| `boxes.rs` | Outside, overlapping, cut and empty |
| `controls.rs` | Small, without a name, only for pointers, focus rings |
| `contrast.rs` | Contrast, measured on pixels |

For contrast the window is painted without letters and icons, and with boxes in place of them in their colors. With `Walk::instead`, `paint.rs` does that. Where the two are clearly different something is written, and they say in which colors. Where they aren't, it is painted once more with the same boxes in another color, and what differs then is written. So gradients, pictures, opacity and what is in front of a text all count.

A check that is wrong once isn't used again, so each has to be sure. When it can't be, it says nothing: views in motion, decoration that sticks out, the next page of several, disabled controls. `tests/interfaces.rs` has whole windows that are made well, in light and dark. Add what a new check is about to them, and to `tests/problems.rs` a window in which just that is broken.

## Scenes in space

A `SceneView` is a view like others for layout, for input and for everything around it. The things in it, a `Group` or a `Mesh`,
are nodes too, so a program makes, changes and removes them as it does with views. But no layout knows them, nobody can point at
them yet, and whoever asks for their box finds them hidden.

They are kept by a `mosaic_abi::Space`, which also paints. `mosaic_space` is one, and this crate doesn't know it: whoever runs a
program that shows scenes says how to make one with `Scene::use_space`. The rest of this crate goes through `Scene::in_space`
with a `Step`, which does nothing before that.

What does it is `space/things.rs`, which is there only with the feature `space`. Native programs and terminals leave that out.
Then `space/nothing.rs` stands in its place, with types that nobody can have a value of, and the compiler leaves out whatever is
about one. So a program without a scene has neither the code nor the memory.

A scene gets a new picture in the frame in which its size, its values, or something in it changed. The picture stays with the
node, so what else moves in the window doesn't paint the scene again.

## Terminals

A scene whose fonts are `FontDb::cells` is one for a terminal, and everything else follows from that. `mosaic_tui` is what uses it.

- **Layout** gets styles whose lengths are whole cells already (`fitted` in `cells/`), so boxes line up without knowing of cells. `Grid` in `place.rs`
  rounds to cells where it rounds to device pixels otherwise. What is in the middle between two cells goes into the first. `Frame::damage` and `Frame::moves` stay in px.
- **Painting** goes through `Scene::paint_cells` in place of `paint`. It walks the same nodes in the same order and tells a `CellPainter` what they
  mean: a box with a border, letters, an icon with its name, a scroll bar. Which characters show that is up to the painter. What a painter gets for a
  part of the window is the same as for all of it, apart from its clip. What has an opacity of its own or a `blend` comes between `open` and `close`.
- **Editing** has no caret or handles of its own there (`edit/cells.rs`): `Ask::TextInput` says where the terminal puts its cursor.

A program that is only for terminals leaves out the features `shaping`, `fonts` and `picture-emoji`, which is most of the size of text, and `space`. It wants `bidi`.

## More than `runtime.md` says

- `paint` takes an area in device pixels, and `Frame` has `moves` too: copy these pixels first, then paint each rectangle of `damage`.
- `root()` is always there, a column as large as the window. Its style gives the window's `color`, `font`, `text_align` and `focus_ring`. `set_backdrop` is the color behind everything.
- `define_theme` and `use_theme` are for the argument `theme`, `set_theme` for the window.
- `watch_size(node, width, height)` is for each instance that asks for its size, and says which directions it uses. Several can watch the same node. `Host::resized` names the watcher by its number at the node, and hears only of the directions that it uses. The event `resize` hears of both.
- `Host::arrange` gets the limits as a `Size` with `UNLIMITED` for no limit, and passes itself on to `ArrangeCx`.
- `Host::image_wanted` and `set_image` bring pictures; `take_asks` gives what only the platform can do.
- `set_system` says whose key bindings and habits text editing has. `Input::Select` is for input methods that move the caret, and `TextInputState` has the text around it for them. `selection` and `select` are for everyone else.
- `set_items`, `splice_items`, `name_items`, `items` and `held` are for lazy containers. `splice_items` says where items came and went, so that what is visible stays in place. `Host::items` gets the ranges of all items that have to exist: those near the visible part, and each that is held by the focus or a press, however far away. The children are always in the order of the list. When a host has made or removed some, `name_items` says which item each child is.
- `take_places` gives the addresses that begin with `/` of links that were followed. The host gives them to `router.push`, each in a turn, after everything that it tells the scene. The rest of `Ask::Open` is for the system.

## Tests and measurements

```sh
cargo test -p mosaic_scene
MOSAIC_PICTURES=/tmp/pictures cargo test -p mosaic_scene pictures     # writes whole windows as PNG
MOSAIC_THOROUGH=30 cargo test -p mosaic_scene edits_end               # 30 times as many random edits
MOSAIC_SEED=17 cargo test -p mosaic_scene one_seed                    # one of them again, with a log and pictures
MOSAIC_THOROUGH=30 cargo test -p mosaic_scene input::random           # more windows, input and handlers
MOSAIC_SEED=17 cargo test -p mosaic_scene input::random::one_seed     # one of them again; MOSAIC_LOG=1 has the tree, too
MOSAIC_THOROUGH=250 cargo test -p mosaic_scene anything_at            # 10,000 programs that do anything at any time
MOSAIC_SEED=17 MOSAIC_DUMP=1 cargo test -p mosaic_scene anything_at   # one of them, with the tree after every step
cargo run --release -p mosaic_scene --example bench [words] [times]
```

`tests/random.rs` makes random trees, changes them in random ways, and after every frame compares boxes and pixels with those of a new scene with the same tree. `World::check` in `tests/mod.rs` does the pixels part for any test: it applies moves and damage to the last picture, and compares with painting everything. Use it after each step of a new test, and add new properties to the random one.

`tests/torture` is everything at once, and the test to run for a long time after a change to anything that parts have in common: a program that adds, changes, moves and removes views, also in the middle of input, layout and `settle`, with values that make no sense, pointers, keys, times that go backwards, other scales and themes, in windows and in terminals. After each frame it checks that the damage was enough and what must hold between the parts (`facts.rs`), and once nothing moves, that boxes, pixels and the accessibility tree are those of a scene made from scratch. A failing case is made smaller by leaving out steps, and printed. `MOSAIC_FROM` is the first seed, `MOSAIC_FAILURES` how many to collect, and `MOSAIC_TERMINAL=1` has only terminals. `tests/seams.rs` has a small test for each kind of bug that it found.
