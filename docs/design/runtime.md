# Running programs

What the interpreter, native programs, terminal programs and web programs all do in the same way. [language.md](language.md) says what programs mean; this says how a
runtime carries it out, precisely enough that two of them can be compared step by step. The interpreter follows this text literally. Generated code may skip steps that can't be observed.

## 1 Instances

A program at run time is a tree of **instances**. Each has a component from the IR, its parent, one value per member cell, its tasks, and a **scope**.

- A **block instance** is one appearance of an IR `Block`: it has a value for each cell with `Cell::block` equal to that block, and the nodes, component instances and nested block instances made by its views.
  A block belongs to the component it is written in, wherever it is shown: children passed to `Card { … }` read and update with the parent's cells. So an instance keeps, for each of its blocks, the list of its live block instances, and updating walks those lists.
- A **scope** is a chain of `provide`d contexts and services. An instance uses the scope of the place where it is created; a block passed to another component uses the scope of the place where it is *shown*, so `provide` inside a component reaches components among the children it was given. Code always uses the services of the instance it is written in. Services provided at one level (`with { a, b }`) see each other; an implementation of a service that uses the same service gets the one outside of it; a circle is the error `service.cycle`.
- A **service instance** is made when first needed: a default implementation once per program, in the outermost scope; a provided one once per `provide` instance, and removed with it. Its functions run in it. One of the whole program takes its place in the tree when it is complete: after the services that it uses, and before the windows. Its `watch`es behave like those of a component, and its `mount`s run with those of the components, before them, in the frame after it was made.

**Creating** an instance: (1) properties are set; (2) contexts and service cells are connected; (3) `state` cells get their first values in declaration order; (4) `async computed` cells are `loading`; (5) the root block is made: `let`s, then
views from first to last, each completely before the next; (6) `watch`es remember their current value. The calls of its `async computed` cells start in the step for them in the turn. `mount` and `appear` wait until after layout.

**Removing** an instance, or a block instance. If an `if`, `match`, `for` or slot removes it, the code of `exit` of the views in it runs once more first, in tree order, with the cells as they are now. Properties aren't set again for it, so they have their last values. Then everything in it is gone at once, as far as the program is concerned; the scene shows an `exit` transition from what it last painted.

**Ending** what was removed. This waits until the views are up to date. What was removed first ends first, and in it, contents last to first and before the thing itself: for each instance its tasks are cancelled, newest first, then `disappear` is sent for its nodes that handle it, then `defer`s of a finished `mount` run.

So **no code that can change a cell runs while views are updated**. A block shows what its condition says, from its first view to its last, and a proof such as `if left < 10 { Few(left: left) }` holds for all of it.
It also holds for the handlers of the block: in `if left < 10 { let few: Small = left; Button(on click => { left = 100; need(few) }) }`, `few` is still what the views were updated with last. The `let`s of a block that is gone keep their last values.

## 2 Cells

| Kind | Value |
|---|---|
| `Prop` | set by the parent when it updates |
| `State` | written by functions of the instance |
| `Computed` | computed when read and stale. A change is passed on only when the new value differs |
| `Let` | If a handler or lambda names it (`Component::kept`): set when its block instance is made, and when views are updated, before the views of the block. Functions read this value without looking whether it is out of date. Any other is only read by views, and is like `Computed` |
| `Async` | `loading`, then `failed` or `ready`. Runs again when a cell in `call.deps` has a different value than when the last run started, or on `reload()`. The old run is cancelled and the cell is `loading` again; `LastValue` keeps the last ready value |
| `Context` | what the nearest `provide` gave when its views were updated last. It is set like a `Prop` |
| `Service` | follows the service's cell |
| `Item`, `Bound`, `SlotParam` | set by whoever makes or updates the block instance |
| `SelfWidth`, `SelfHeight` | size last given to the root node. Before the first layout they are **unknown**: they read as the window's size, and views that depend on them wait (see below) |
| `Environment` | `window.width`, `window.height`, `dark`, `reduced_motion`, `can_hover`, `direction`; whether somebody looks at the window (`window.visible`, `window.active`), or at any window for a service; what the user speaks (`locale` without a `provide`); how often the fonts have changed (`fonts`, for `Font.measure`); `storage.problem` |

"Differs" is structural inequality for equatable types, except that NaN is the same as itself, 0.0 and -0.0 differ, and the order of maps and sets counts. Values that contain functions or views always differ.

**Waiting for a size.** While the size of an instance is unknown, an `if`, `match`, `for`, slot or component use whose code depends on it, directly or through `computed` and `let` cells, makes nothing. So do `provide`, `async computed` and `watch`. If the root view itself waits, an empty box stands in for it, with the size and limits that all possible roots share (they must be written alike, otherwise `layout.cyclic`).
As soon as the first layout has given the size, they are made, once and with the right size, and layout runs again before anything is painted. Only the first value of a `state` keeps the window's size. So `if self.width >= 800px { Wide() } else { Narrow() }` never makes the wrong one. A watch on such a value remembers it then.

**Inputs of `async computed`** are found when compiling: cells that the call's arguments and functions name, and values of services that functions outside of components name, without cells that the call can write, and without what other services' functions read. A computed value is an input itself, compared by its value. If the call can write something that it is made from, the cells that it names count in its place. Functions and views never count as changed there. `reload()` only asks for a new run, which starts in the step below, so the run itself may ask too.

## 3 Turns

A **turn** has one cause: an event sent by the scene, a timer, a finished operation, or the start of the program. Everything runs on one thread.

```
turn(cause):
  run cause                                  # until it returns or waits
  repeat, at most 100 times ("turn.endless" stops the program):
    end what was removed, in the order in which it was
    while the ready queue is not empty: resume its first task
    start every watch whose value differs from the one it remembers      # instances in tree order, then declaration order; it remembers first, then cancels its old run;
    start every async computed that is new, or whose inputs differ        # the previous run is cancelled first
    if nothing was started: update views (section 4)
    if nothing was started and nothing changed since: stop, or start the first one that was put off
```

**Putting off.** `watch items[3]` with two items left: the views may be about to remove what asks for it, or another watch may mend it. So a watch whose value would stop the program isn't due yet, and neither is an `async computed` with an input or argument that would. The next round looks at both again. When nothing else is left to do in the turn, the first one starts all the same, watches before `async computed`. A watch stops the program then, and an `async computed` does if its arguments or its function need the value. An input that has no value counts as another one than any value. The first value of a watch isn't put off.

A handler for one scene event is one turn. Turns never nest: what the scene, a timer or the platform reports during a turn is a later turn. Closing a window is a turn of its own. When the program ends, each window that is left gets one, from the last to the first, and then all services of the program together get one, in which they are removed from the last to the first, and each ends before the next is removed.

Several turns may pass before a **frame**:

```
frame(now):
  move animations to now
  repeat, at most 100 times ("turn.endless"):
    layout
    set SelfWidth/SelfHeight of instances whose root got another size     # each instance at most once per frame, not counting the first time
    if there were none: run the `mount`s and `appear` handlers of new instances, in tree order
    if there were none either: stop
    finish the turn as above
  paint what changed
```

An instance or node that is removed before its `mount` or `appear` ran gets neither, and no `disappear`.

**Tasks.** Calling an async function runs it at once, up to its first wait. `await f()` continues without waiting when `f` finished during the call. `await (f(), g())` starts `f`, then `g`, and continues when both are done. When a task finishes, whoever
awaits it goes to the end of the ready queue. A call that is not awaited, and `spawn`, start a task that belongs to the instance whose function it runs: of a service, for a function of a service, and of the caller, for a function outside of any instance. The call of an `async computed` counts as awaited by the instance that has it.

**Cancelling** a waiting task: the innermost awaited call first: its pending timer or operation is dropped, its `defer`s run (last first), and so on outward. Nothing else in it runs again. A task that starts when its owner is already removed runs to its first wait and is then cancelled, with all calls that it awaits. Cancelling never touches a running task, because it only happens while a watch or async cell restarts, on
`reload()`, and while views are removed.

**The clock** stands still during a turn: `clock.now()` gives the time at which its cause happened. `clock.frame()` gives the time from its turn to the next frame, never below 0, and the turn after it has the time of that frame. A frame of another window at the same time as the last one isn't the next one. **Timers** fire in order of due time, then of creation, each in its own turn. A `TestClock` has its own time: `advance(t)` goes from one due time to the next, with a frame after each. `skip(t)` sets the time first and then does what is due, as after a computer has slept.

**Stopping.** `panic`, overflow, and the other causes listed in the language definition stop the whole program: development builds show the message, source line and turn; tests fail. Every stop has a code (`int.overflow`, `list.index`, …; appendix E of the specification), which is the same on every target.

## 4 Updating views

After state changed, the program brings the screen up to date by re-running exactly the code whose `deps` contain a changed cell.

- Updating goes through the tree depth first, in the order of the source: a child instance updates as soon as its properties are set, before what follows it in its parent. Each instance updates at most once per pass, and runs only code that was out of date when its update began. Setting a property to a value that doesn't differ stops there.
- `if`, `match`: when the chosen branch or arm stays the same, its bound cells are set and its contents update. Otherwise the old block instance is removed and then a new one is made in its place.
- `for`: items are matched to existing block instances by key (the key and how many equal keys came before it), or by position without a key. Unmatched old ones are removed, new ones are made, and nodes are moved with the fewest moves that is easy to find. Kept ones update.
- `Slot`: a view value is a block and the instance it belongs to, with arguments; or a component use; or text. When block and owner stay the same, the arguments are set. Otherwise it is replaced.
- Cells and computed values of a removed instance keep working for functions that still hold them, but nothing reacts to them any more, and events that it sends do nothing.
- Two backends may differ in how often they evaluate pure code, never in what they show or in the order of effects.

## 5 Styles

Every node has a **style**: attributes that are constant, that come from the theme, or that the program computes, and `when` rules. Styles are static data; only computed values are per node.

```rust
pub struct StyleDef { pub base: Vec<(PropId, StyleValue)>, pub rules: Vec<(Cond, Vec<(PropId, StyleValue)>)> }
pub enum StyleValue { Const(Value), Token(u32), Slot(u8) }
pub enum Cond { Interaction(Interaction), Dark, ReducedMotion, CanHover, SelfWidth(f32, f32), WindowWidth(f32, f32), Slot(u8), Not(Box<Cond>), All(Vec<Cond>), Any(Vec<Cond>) }
```

- A node has one or more **layers**: first the style of the node itself, then, for the root node of a component, the attributes and rules from each call site outward. A later layer wins over all of an earlier one. Inside a layer, rules win over the base, and later rules over earlier ones.
- A **slot** is a value computed by the program, set with `set(node, layer, slot, value)`. A condition that needs program code is a slot holding a `bool`. In a slot, `Unset` stands for the default of the attribute, while `none` in the program lets the rule below count; so an optional token above the lowest base goes through a slot.
- **Tokens** are looked up in the current theme. Changing the theme restyles every node whose style uses one that changed.
- `mosaic_ir::style` turns an IR `Node` into this form, so every backend splits attributes in the same way. On the web a style is a CSS class, a token is a custom property, and a slot is an inline value or custom property.

## 6 The scene

`mosaic_scene` keeps the nodes, and does everything that needs no program code: style, layout, text, painting, transitions, hover and press, focus, scrolling, text editing, selection, and the accessibility tree.

```rust
impl Scene {
    pub fn root(&self) -> NodeId;                                        // always there: a column as large as the window
    pub fn define_style(&mut self, def: StyleDef) -> StyleId;
    pub fn set_theme(&mut self, tokens: Vec<Value>, dark: bool);
    pub fn define_theme(&mut self, tokens: Vec<Value>, dark: bool) -> ThemeId;
    pub fn use_theme(&mut self, node: NodeId, theme: Option<ThemeId>);   // the argument `theme`, for a view and what is in it
    pub fn create(&mut self, kind: NodeKind, style: StyleId) -> NodeId;
    pub fn add_layer(&mut self, node: NodeId, style: StyleId) -> u8;
    pub fn set(&mut self, node: NodeId, layer: u8, slot: u8, value: Value);
    pub fn listen(&mut self, node: NodeId, event: EventId);
    pub fn insert(&mut self, parent: NodeId, child: NodeId, before: Option<NodeId>);
    pub fn remove(&mut self, node: NodeId);
    pub fn set_items(&mut self, node: NodeId, count: u32);               // lazy containers; `splice_items` says where items came and went
    pub fn name_items(&mut self, node: NodeId, numbers: impl IntoIterator<Item = u32>); // which items its children are
    pub fn input(&mut self, input: Input, host: &mut dyn Host);          // sends events to the program
    pub fn frame(&mut self, now: f64, host: &mut dyn Host) -> Frame;     // section 3; pixels to move, then areas to repaint, and when to call again
    pub fn paint(&mut self, painter: &mut dyn Painter, area: IRect);     // in pixels of the screen, one call for each area
    pub fn take_asks(&mut self) -> Vec<Ask>;                             // what only the platform can do: pointer shapes, links, the keyboard
    pub fn take_places(&mut self) -> Vec<Str>;                           // links that begin with `/`, for `router.push`, each in a turn of its own
}

pub trait Host {
    /// One turn. True when a `key` handler used the key.
    fn event(&mut self, scene: &mut Scene, node: NodeId, event: EventId, data: &EventData) -> bool;
    /// `arrange` of a `layout`.
    fn arrange(&mut self, cx: &mut ArrangeCx<'_>, node: NodeId, limits: Size) -> Size;
    /// `paint` of a `draw`.
    fn draw(&mut self, node: NodeId, canvas: &mut Canvas<'_>, size: Size);
    /// A component root has a new size. `watch_size(node, width, height)` asks for this, once for each instance that has the node as its root and
    /// with what that uses. `watcher` counts these calls from 0. A change of the other side alone is no new size.
    fn resized(&mut self, scene: &mut Scene, node: NodeId, watcher: usize, size: Size);
    /// A lazy container needs these items to exist, and no others. An item that has the focus, a press, a gesture or a drag is always among them.
    /// Those can be anywhere, so there are several ranges, in the order of the list. After that the host names its children with `name_items`.
    fn items(&mut self, scene: &mut Scene, node: NodeId, ranges: &[Range<u32>]);
    /// Finishes the current turn: watches, tasks and view updates.
    fn settle(&mut self, scene: &mut Scene, now: f64);
    /// `mount` and `appear` of what is new.
    fn mounted(&mut self, scene: &mut Scene, now: f64);
    /// When the next timer is due.
    fn wake_at(&self) -> Option<f64>;
    /// A picture is needed soon. Answer with `Scene::set_image`, now or later.
    fn image_wanted(&mut self, scene: &mut Scene, image: ImageRef);
    /// An SVG is shown larger than it is, and needs so many pixels. Answer with `Scene::set_image`, now or later.
    fn larger_image_wanted(&mut self, scene: &mut Scene, image: ImageRef, width: u32, height: u32);
}
```

A host may change the scene in all of these that give it one, but must not call `frame` or `input` there. [The README of the scene](../../crates/mosaic_scene/README.md) says how a frame goes, and what the code relies on.

Events reach the program from the node outward to the root of the window or `Layer`. `click`, `double_click`, `long_press`, `context_menu`, `drag` and `drop` are given to the innermost node that listens. `wheel` goes from the inside out until a handler uses it or a `Scroll` moves. `pointer_*`, `focus`, `blur` and `key` go to every listening node from the inside out; `key` stops when `key_up` goes only to the node whose `key` handler used the key: the scene remembers it, and lets go early when keys no longer get there.
used. `hover` goes to each node entered or left. Input that nothing uses does what the platform would: a wheel scrolls, Tab moves the focus, Space and Enter press the focused control, Enter alone follows a link, arrows move in a focus group.

Chapters 12 (text) and 13 (input) of the specification (`spec/src/chapters/`) have the exact rules for hit testing, focus, gestures, dragging, layers and text fields, and chapter 9 for motion. They win over this summary.

**Who owns a press.** `pointer_down` goes to everyone. A press can be claimed once: by a gesture with `claim()` at any time (`scene.claim(node)`, for all presses that began on the node), by the innermost view with `drag`, or a `Scroll` that can move that way with a finger, after 3px with a mouse and 10px with a finger or pen. Everyone else that
got `pointer_down` then gets `pointer_cancel`, `drag` handlers get `.cancelled`, `pressed` ends, and there is no `click`. Moves go to the claiming node wherever the pointer is, and there only to the gesture that claimed: other gestures and the handlers of the node itself were cancelled too.
A claim during `pointer_down` ends its way outward: views that weren't reached yet get neither `pointer_down` nor `pointer_cancel`. A press that is cancelled resets only gestures that haven't claimed another one.

**Gestures** are instances that belong to the node they are attached to, made and removed with it. A node listens to what its gestures listen to in any phase. An event runs the gesture's handler in its current phase first, then the node's own handler, in one turn. `go` sets the phase and ends the handler. A `pointer_cancel` puts it back into its first phase afterwards.

**Themes.** `set_theme` gives the tokens of the theme in use, light or dark. A node with the property `theme` uses another table for itself and everything inside.

## 7 Services of the platform

What intrinsic service functions do is behind one trait, `Platform`, implemented by the shell for real programs and by tests. Operations that take time get an id, and the shell reports the result with `Host::finished(id, result)`, which is a turn.

## 8 Values

| Mosaic | Interpreter | JavaScript | C |
|---|---|---|---|
| `int` and smaller | `i64` with range checks | number | `int32_t`, … with overflow checks |
| `int64` `uint64` | `i128` with range checks | BigInt | `int64_t` `uint64_t` |
| `float`, dimensions, `Duration` | `f64` | number | `double` |
| `Color` | `u32` | number | `uint32_t` |
| `string` | shared string with its number of characters | string | pointer to a counted, shared buffer |
| `T?` | `Option` | the value or `undefined`; wrapped when `T` can be `none` itself | a flag and the value; a null pointer where possible |
| struct, tuple | shared slice | object | struct |
| enum | case and payload | number when no case has a payload, else object | tag and union |
| `List` `Map` `Set` | shared, copied when changed while shared | the same, with an ownership mark | shared, copied when changed while shared |
| function | function and captures | function | function pointer and shared captures |
| `View` | block, owner and arguments | function that makes and updates it | the same as the interpreter |
