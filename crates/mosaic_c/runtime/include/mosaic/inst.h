// Instances of components, blocks of views, and how they are updated.
//
// A frame is what comes and goes as one: an instance of a component or service, an item of a `for`, or a view value that is shown. The branches
// of `if` and `match` are part of the frame around them. Each kind of frame is a struct that starts with one of the headers here, and
// has its cells, nodes and contents after it.
#ifndef MOSAIC_INST_H
#define MOSAIC_INST_H

#include "../mosaic.h"
#include "task.h"

typedef struct mos_frame mos_frame;
typedef struct mos_inst mos_inst;

// What the core calls. Everything but `size` may be null.
typedef struct mos_kind {
  const char *name; // for tools
  uint32_t size;    // of the whole struct
  // Runs the code that reads one of the changed cells. Bits are numbered by the component whose code it is.
  void (*update)(mos_frame *f, uint32_t dirty);
  // Computes the `exit` of every view in it once more and sets it, in the order of the tree. Runs before it is taken away while what is around it
  // stays. Null when there is no such code.
  void (*leave)(mos_frame *f);
  // Removes the contents, last to first, with mos_frame_remove(content, false). The nodes are gone already. No code of the program runs.
  void (*remove)(mos_frame *f);
  // Releases the cells. Runs when nothing refers to the frame any more, which can be long after it was removed.
  void (*drop)(mos_frame *f);
  // Where new nodes go. Each component, `if`, `match`, `for` and slot in a frame has a position. They rise in the order of the source, what is in a
  // branch of an `if` included. One whose nodes can change (all but components that are always one node) also has the next number, which stands for
  // what follows it, and comes before the positions of what is in it.
  // Gives the first node from `pos` on in the same list, for a `for` from item `index` on; 0 when only the end of their parent node follows,
  // and MOS_END at the end of the frame's own list. Null when nothing can change.
  mos_node (*at)(mos_frame *f, uint32_t pos, uint32_t index);
  // Only for frames whose outermost views aren't always one node, which would be `root`: calls `each` with the outermost nodes in order. Such
  // a frame also needs `at`, where position 0 is the start of its own list.
  void (*nodes)(mos_frame *f, void (*each)(mos_node node));
  void (*mounted)(mos_frame *f);    // after its first layout: starts every `mount`
  // `on disappear` of its nodes, last to first. Runs after the pass that removed it, when its tasks were cancelled. Not before the first layout.
  void (*disappear)(mos_frame *f);
  void (*undress)(mos_frame *f); // tells the use of a component, right after its root was removed, that this is gone
  // Only for instances.
  bool (*watch)(mos_inst *i);  // calls mos_due and starts, for each `watch` whose value differs; true when one started
  bool (*fetch)(mos_inst *i);  // the same with mos_due_load for each `async computed` whose inputs differ or that has to reload
  bool (*spread)(mos_inst *i); // tells the followers of its sources which cells changed: gives what mos_source_changed gives
  void (*tell)(mos_inst *i, uint32_t cells); // these may have changed: mos_source_stale
  void (*resized)(mos_inst *i, mos_size size);
  void (*states)(mos_inst *i, uint32_t holds); // the pointer, a press or the focus came to its root or left it: what holds now, as in mos_state_changed
  // Only when others make its root view, like a function or a slot, so that nobody tells it what that is: asks for the states of a new one. `root` is the
  // first node, or 0. True when the states changed.
  bool (*seek)(mos_inst *i, mos_node root);
  mos_str (*title)(mos_inst *i); // `page(title: …)`; gives null as long as that needs a size which isn't known
  const void *(*provided)(mos_frame *f, uint32_t pos, uint32_t id); // what views at `pos` get for a service or context
  mos_visit *visit; // for frames that can be part of a circle: see there
  // Code of the program can ask for what is around its instance, also after that was removed: at the end of a task, or in a function that others keep.
  // Then what was removed keeps what it was in. All kinds of a program say the same.
  bool looks_around;
  // Only with that: the innermost service that the frame provides to views at `pos`, or null. It goes with these views, and later ones have another,
  // so for what was removed there it takes the place of `up`. It provides itself then, and has its own `up`.
  mos_frame *(*provider)(mos_frame *f, uint32_t pos);
} mos_kind;
#define MOS_END UINT32_MAX

struct mos_frame {
  uint32_t owners; // the place where it is shown, closures, view values, and the queue
  uint16_t pos;    // its position in `up`
  uint8_t flags;
  uint8_t keeps;   // what it owns besides its cells
  const mos_kind *kind;
  // Where it is shown; null for the main component of a window and for services. See `provider` for what was removed.
  mos_frame *up;
  uint32_t index;  // among the items of its `for`
  uint32_t hash;   // of its key
  mos_node parent; // the node it is in
  mos_node root;   // its one outermost node, or 0
  uint32_t dirty;  // cells that changed since the last update
  uint32_t stale;  // computed cells that must be computed before they are read
};
enum {
  MOS_FRAME_QUEUED = 1,  // waits for an update; also set when it is removed, so that nothing is queued any more
  MOS_FRAME_REMOVED = 2,
  MOS_FRAME_INST = 4,
  MOS_FRAME_AGAIN = 8,   // look at its watches in the next round
  MOS_FRAME_ITEM = 16,   // of a `for`
  MOS_FRAME_EMPTY = 32,  // its cells were released, though it still has owners
  MOS_FRAME_UNSEEN = 64, // waits for its first layout; when it is removed before, it doesn't disappear
  MOS_FRAME_NEW = 128,   // its views are being made, one after the other: until they are all there, `root` is the node that comes behind them
};

enum {
  MOS_KEEPS_SELF = 1,  // an item that was removed while something still owns it: now it owns its `self` too
  MOS_KEEPS_UP = 2,    // the same for `up`, where the kind says `looks_around`
};

// An instance of a component or service.
struct mos_inst {
  mos_frame frame;
  mos_task *tasks; // newest first
};

// An item of a `for`, or a block shown through a view value.
typedef struct mos_block {
  mos_frame frame;
  void *self; // the frame around it in the source: an instance or another block
} mos_block;

// Making and removing -------------------------------------------------------------------------------------------------

// A frame with every cell and node 0. A frame made for an instance has MOS_FRAME_INST.
void *mos_frame_new(const mos_kind *kind, uint8_t flags, mos_frame *up, uint32_t pos, mos_node parent);
// A mos_block for item `index` of a `for` at `pos`.
void *mos_item_new(const mos_kind *kind, mos_frame *up, uint32_t pos, mos_node parent, void *self, uint32_t index);
// Before a frame is removed because of an `if`, a `match`, a `for` or a slot, and before anything else that goes with it: see `leave`. May be null.
MOS_INLINE void mos_frame_leave(mos_frame *f) {
  if (f && f->kind->leave) f->kind->leave(f);
}
// Takes it away with everything in it. `nodes` is false when a node around its nodes is removed too. Null does nothing.
void mos_frame_remove(mos_frame *f, bool nodes);
void mos_frame_free(mos_frame *f); // it has no owner any more
MOS_INLINE void mos_frame_drop(mos_frame *f) {
  if (mos_left(f)) mos_frame_free(f);
}
// The node that follows the view at `pos` of a frame, to put new nodes before; 0 is the end.
mos_node mos_node_after(mos_frame *f, uint32_t pos);
mos_node mos_node_first(mos_frame *f); // or 0
// The innermost item of a `for` that a frame is in, for the library. False if there is none.
typedef struct mos_item {
  void *frame, *list; // the item, and the frame that has the `for`
  uint32_t pos, hash; // of the `for` in that one, and of the key
  uint32_t nodes;     // how many outermost nodes there are
  mos_node node;      // the last of them
} mos_item;
bool mos_item_around(void *frame, mos_item *item);
void mos_frame_nodes(mos_frame *f, void (*each)(mos_node node)); // calls `each` with every outermost node; `f` may be null
// For a node with `on appear`: calls `call(cx, NULL)` after its first layout. `pos` is the position of the node in the frame `at`; for a handler at the
// use of a component, `at` is its instance and `pos` is 0. A node in a branch can be gone before that, so it has a cell `wait` in `at`, null at first.
// One with only `on disappear` has it too, and a null `call`. All others have a null `wait`.
void mos_appear(mos_frame *at, uint32_t pos, bool (*call)(void *cx, const void *data), mos_frame *cx, mos_frame **wait);
// When such a node is removed: whether it had its first layout. Only then it gets `on disappear`.
bool mos_appeared(mos_frame **wait);
// Calls the handler for `disappear` of a node that was removed while `f` stays, or before it: `call(f, NULL)`, after the pass over the views.
void mos_ending(mos_frame *f, bool (*call)(void *cx, const void *data));
// Runs what waits like that, and ends the tasks of what was removed. mos_settle does it too.
bool mos_end_removed(void);
// A new instance has an `async computed`: `reload` is set for each, and they start in the next step of the turn.
void mos_loads_new(mos_inst *i);

// The root of an instance is gone, in which something held that it asks for with mos_node_watch_state. If it has no other one after the next layout,
// `states` hears that nothing holds.
void mos_root_gone(mos_frame *f);

// Handlers and functions can run after their component was removed, when the numbers of its nodes belong to others. `focus.to(id)` in a component:
MOS_INLINE mos_node mos_window_in(const mos_inst *i) { return i->frame.flags & MOS_FRAME_REMOVED ? 0 : i->frame.root; } // for `window.close()`
// A service has no window of its own. So where one stands between a function of `window` and the code that calls it, that code says first who it
// is, or null.
void mos_called_by(const mos_inst *user);
// The window of the instance that calls such a function: a node in it, or 0 for the first one.
mos_node mos_window_asked(const mos_inst *i);
// The instance whose code uses this one, or null.
MOS_INLINE const mos_inst *mos_user_of(const mos_inst *i) {
  const mos_frame *f = i->frame.flags & MOS_FRAME_REMOVED ? NULL : i->frame.up;
  while (f && !(f->flags & MOS_FRAME_INST)) f = (const mos_frame *)((const mos_block *)f)->self;
  return (const mos_inst *)f;
}
// For a gesture, the instance that attaches it, which has the views. The gesture itself when that is gone.
MOS_INLINE const mos_inst *mos_user(const mos_inst *gesture) {
  const mos_inst *user = mos_user_of(gesture);
  return user ? user : gesture;
}
// Looks in the instance, and then in those around it, one after the other.
MOS_INLINE void mos_focus_in(const mos_inst *i, mos_str id) {
  if (i->frame.flags & MOS_FRAME_REMOVED) return;
  mos_focus_to(i->frame.root, i, id);
  while ((i = mos_user_of(i)) && !(i->frame.flags & MOS_FRAME_REMOVED)) mos_focus_or(i->frame.root, i);
}
// `claim()` in a gesture, which is an instance with its node as `parent`.
MOS_INLINE void mos_claim(const mos_inst *gesture) {
  if (!(gesture->frame.flags & MOS_FRAME_REMOVED)) mos_node_claim(gesture->frame.parent, gesture);
}
MOS_INLINE bool mos_has_press(const mos_inst *gesture) {
  return !(gesture->frame.flags & MOS_FRAME_REMOVED) && mos_node_has_press(gesture->frame.parent, gesture);
}

// Changing cells ------------------------------------------------------------------------------------------------------

void mos_queue(mos_frame *f);
// After writing cells: `cells` are their bits, and `computed` those of every computed cell that depends on them.
MOS_INLINE void mos_changed(mos_inst *i, uint32_t cells, uint32_t computed) {
  if (!(i->frame.flags & MOS_FRAME_QUEUED)) mos_queue(&i->frame);
  i->frame.dirty |= cells; // what only watches read has no bit
  i->frame.stale |= computed;
  if (i->frame.kind->tell) i->frame.kind->tell(i, cells | computed);
}

// In `update`: an `if`, `match`, `for`, slot or component at `pos` is going to make, remove or update something. What changed by itself and comes
// before it in the tree is updated first. Everything that can be observed happens in the order of the tree in this way.
void mos_walk(mos_frame *f, uint32_t pos);
void mos_walk_item(mos_frame *f, uint32_t pos, uint32_t index); // the same for an item of a list

// Before a `watch` or `async computed` starts, `at` its place: stops the program when the turn has had its 100 rounds.
void mos_due(mos_at at);
void mos_due_load(mos_at at); // the same for an `async computed`, which says something else if it never ends

// Code of a `watch` or `async computed` that could stop the program: it works a value out and stores it at `into`, if that isn't null.
typedef void mos_look_up(mos_inst *i, void *into);
// Whether it has a value now. If not, the program goes on, and what the code has made until then is never freed. In WebAssembly it stops all the same.
bool mos_has_value(mos_inst *i, mos_look_up *code, void *into);
// What is due needs a value that it doesn't have now. The views may be about to remove its instance, or a `watch` may change what is wrong. So it is
// looked at again in the next round, and `start` is called when nothing else is left to do in the turn. For a `watch` that is the code that stops.
void mos_put_off(mos_inst *i, mos_look_up *start);

// The same as mos_changed for properties, set by the parent while it updates. After all of them, mos_frame_update brings the child up to date at once.
void mos_props_changed(mos_inst *i, uint32_t cells, uint32_t computed);
void mos_frame_update(mos_frame *f);
// Sets a property that is a string, if it differs.
void mos_prop_str(mos_inst *i, mos_str *slot, mos_str given, uint32_t cell, uint32_t computed);

// Lists of views ------------------------------------------------------------------------------------------------------

// `for`
typedef struct mos_each {
  mos_frame **items;
  uint32_t count, room;
  bool is_part;  // of a mos_lazy: `index` of an item says which one it is
  bool repeated; // some keys are equal
} mos_each;
// `cx` is a struct of the caller with the new items and whatever is needed to make them.
typedef struct mos_each_kind {
  uint32_t (*hash)(void *cx, uint32_t i);              // of the key of new item i. Null without `key`: then position is the key
  bool (*same)(void *cx, uint32_t i, mos_frame *item); // new item i has the key of this one
  mos_frame *(*make)(void *cx, uint32_t i, mos_node before);
  void (*set)(void *cx, uint32_t i, mos_frame *item);  // sets the cells of a kept item and updates it; after `make` of all new ones
  mos_at at;                                           // for builds with MOS_DEVELOP, which report equal keys
} mos_each_kind;
void mos_each_update(mos_each *each, const mos_each_kind *kind, void *cx, uint32_t count, mos_frame *up, uint32_t pos);
void mos_each_leave(const mos_each *each); // mos_frame_leave for each item
void mos_each_remove(mos_each *each, bool nodes);
mos_node mos_each_at(const mos_each *each, uint32_t index); // the first node from this item on, or 0
void mos_each_nodes(const mos_each *each, void (*visit)(mos_node));
// For cells of the frames around that the items read, when the items themselves are the same: updates each.
void mos_each_changed(mos_each *each, uint32_t dirty, mos_frame *up, uint32_t pos);
#define MOS_EACH_ITEM(T, item, each) \
  for (mos_frame **item##_at = (each)->items, **item##_end = item##_at + (each)->count; item##_at < item##_end; item##_at++) \
    for (T *item = (T *)(void *)*item##_at; item; item = NULL)

// A `for` directly in a Column with `lazy`: only the items that the library asks for exist.
typedef struct mos_lazy {
  mos_each each;
  uint32_t count;   // all items
  uint32_t *hashes; // of their keys; null without keys
} mos_lazy;
// The items may be others: updates those that exist, and tells the library through mos_node_splice.
void mos_lazy_update(mos_lazy *lazy, const mos_each_kind *kind, void *cx, uint32_t count, mos_frame *up, uint32_t pos, mos_node node);
// The library asks for these items, and no others, through the function given to mos_node_lazy.
void mos_lazy_ask(mos_lazy *lazy, const mos_each_kind *kind, void *cx, const mos_range *ranges, uint32_t range_count, mos_frame *up, uint32_t pos);
void mos_lazy_remove(mos_lazy *lazy, bool nodes);

// View values ---------------------------------------------------------------------------------------------------------

// `View` is a kind and a counted block: the frame that a block belongs to, or a block of memory with that frame and arguments, or the
// properties of a component, or a string. `View?` has a null kind for `none`.
typedef struct mos_view_kind mos_view_kind;
typedef struct mos_view {
  const mos_view_kind *kind;
  void *of;
} mos_view;
struct mos_view_kind {
  void (*free)(void *of); // it has no owner any more
  mos_frame *(*show)(void *of, mos_frame *up, uint32_t pos, mos_node parent, mos_node before);
  // `shown` was made by the same kind. True when it now shows `of`, because it is the same block of the same frame; false when it must be replaced.
  bool (*change)(mos_frame *shown, void *of);
  mos_visit *visit; // what `of` refers to: mos_frame_visit when it is a frame, or null when it can't be part of a circle
};
MOS_INLINE mos_view mos_view_keep(mos_view v) {
  if (v.of) mos_keep(v.of);
  return v;
}
void mos_view_end(mos_view v); // `of` has no owner any more
MOS_INLINE void mos_view_drop(mos_view v) {
  if (v.of && mos_left(v.of)) mos_view_end(v);
}
MOS_INLINE void mos_view_set(mos_view *slot, mos_view value) {
  mos_view old = *slot;
  *slot = value;
  mos_view_drop(old);
}
extern const mos_view_kind mos_no_view; // an empty one; `of` is null
extern const mos_view_kind mos_text_view; // `of` is a mos_str
#define MOS_NO_VIEW ((mos_view){&mos_no_view, NULL})
MOS_INLINE mos_view mos_view_text(mos_str given) { return (mos_view){&mos_text_view, given}; }

// A place where a view value is shown.
typedef struct mos_slot {
  const mos_view_kind *kind;
  mos_frame *shown; // null when the view is empty
} mos_slot;
void mos_slot_show(mos_slot *slot, mos_view view, mos_frame *up, uint32_t pos, mos_node parent, mos_node before);
void mos_slot_change(mos_slot *slot, mos_view view, mos_frame *up, uint32_t pos, mos_node parent);
MOS_INLINE void mos_slot_remove(mos_slot *slot, bool nodes) {
  mos_frame_remove(slot->shown, nodes);
  slot->shown = NULL, slot->kind = NULL;
}

// A block written between the braces of a component, or in a function that gives a View. Its frame starts with a mos_shown, and the frame where it is
// written has one mos_shows for all of them, to update what is shown.
//
//   static const mos_view_kind App_55_view = {mos_view_free, App_55_show, mos_view_same, mos_frame_visit};
//   … (mos_view){&App_55_view, mos_frame_keep(f)} …
//
// With captured values `of` is a counted block of its own that starts with `uint32_t owners; mos_frame *self;`, and the three functions are generated.
typedef struct mos_shown {
  mos_block block;
  mos_view view;
  struct mos_shown *next, **from;
  struct mos_shows *in;
} mos_shown;
typedef struct mos_shows {
  mos_shown *first, **last;
} mos_shows;
MOS_INLINE void *mos_frame_keep(mos_frame *f) {
  mos_keep(f);
  return f;
}
void mos_view_free(void *frame);
bool mos_view_same(mos_frame *shown, void *frame);
// In `show`, with the arguments that it got: a frame that keeps `view`. `self` is the frame where the block is written.
void *mos_shown_new(const mos_kind *kind, mos_view view, void *self, mos_shows *in, mos_frame *up, uint32_t pos, mos_node parent);
void mos_shown_unlink(mos_shown *shown); // at the start of `remove`
MOS_INLINE void mos_shown_drop(mos_shown *shown) { mos_view_drop(shown->view); } // at the end of `drop`
void mos_shows_changed(mos_shows *all, uint32_t dirty); // at the start of `update`: each is updated when the pass comes to its place

// Routes --------------------------------------------------------------------------------------------------------------

// Whether a path fits the route of an app, as `/notes/:id` or `/files/*rest`. If so, its parameters are written to `found` in their order, owned.
bool mos_route_fits(mos_str route, mos_str path, mos_str *found);
mos_view mos_route_none(mos_str path); // no route fits: says so, and shows nothing

// Circles -------------------------------------------------------------------------------------------------------------

// Values can't refer to each other in a circle, but a function or view keeps the frames that it uses, and a cell of such a frame, or of a service that
// it consumes, can hold that function: `state undo = () => {}` … `undo = () => count += 1`. Counting alone would never free these. So removed frames
// that still have owners are looked at from time to time, and freed when only circles own them.
//
// This needs a `visit` for the kinds that can be part of a circle, which most programs don't have. Draw an arrow from each kind of frame to every
// service that it consumes, every frame that provides a context to it, and every type of its cells, from types to the types in them, and from each type
// of functions, and from View, to every frame in which a function or view of that type is written: what is on a circle of arrows needs one. Where kinds
// say `looks_around`, there is also an arrow from each kind of frame to every other, because what was removed keeps what it was in. A `visit`
// calls mos_see for each counted block that its block owns and that needs a `visit` itself. A missing one only means that a circle isn't found.
void mos_see(mos_visitor *v, const void *block, mos_visit *contents); // `block` may be null
void mos_frame_visit(const void *frame, mos_visitor *v);              // `contents` for a frame
MOS_INLINE void mos_see_view(mos_visitor *v, mos_view view) {
  if (view.kind) mos_see(v, view.of, view.kind->visit);
}
// For functions, whose captures are of any type.
MOS_INLINE void mos_see_fn(mos_visitor *v, const mos_fn *fn) {
  if (fn && fn->kind) mos_see(v, fn, fn->kind->visit);
}
void mos_circle_maybe(mos_frame *removed); // these two are for the core
void mos_circles_free(bool all);

// Services and contexts -----------------------------------------------------------------------------------------------

// Something that instances elsewhere read: the cells of a service, or the value of a context. Followers are told when it changes.
typedef struct mos_source {
  struct mos_link *links;
  uint32_t told; // cells whose followers know that their computed cells are stale
} mos_source;
typedef struct mos_follow {
  uint32_t dirty; // bit of the follower's cell
  uint32_t stale; // computed cells of the follower that depend on it
} mos_follow;
typedef struct mos_link {
  mos_source *to;
  struct mos_link *next, **from;
  mos_inst *who;
  const mos_follow *map; // for each cell of the source
} mos_link;
void mos_follow_start(mos_link *link, mos_source *to, mos_inst *who, const mos_follow *map);
void mos_follow_end(mos_link *link); // in `drop`, before releasing what has the source: computed cells follow also after the frame was removed
void mos_source_stale(mos_source *source, uint32_t cells);
bool mos_source_changed(mos_source *source, uint32_t cells); // true when a follower didn't know
// Before computing a cell that depends on a source: from then on, changes of the source are told again.
MOS_INLINE void mos_look(mos_link *link) { link->to->told = 0; }

// What is provided for a service or context to views at `pos` of `up`, or null when nothing is.
const void *mos_provided(mos_frame *up, uint32_t pos, uint32_t id);
// A service of the whole program, made when first needed. Called when it is complete, at the end of the function that makes it: then it takes its place
// in the tree, after the services that it uses and before the windows. `slot` is the address of the global of the program that points to it, which is
// null again after mos_end. It can be null.
void mos_global_add(mos_inst *service, void *slot);
#if defined(MOS_TESTS)
void mos_global_end(mos_inst *service); // before all others, when a test closes a window. It has no slot
#endif
// Facts about the window that a frame is in: window.width and so on. The cells of `source` are numbered MOS_AROUND_….
// A view with a theme of its own has other ones for all that is in it, where only the theme is different.
typedef struct mos_around {
  uint32_t owners; // the window or the view, and every frame that reads them
  mos_surroundings now;
  mos_source source;
  uint32_t theme;                                // the one of the view, or MOS_NO_THEME for the one around it
  struct mos_around *outer, *first, *next, **at; // what a view has them from; those that have them from here, and its own place among them
} mos_around;
// What a frame that is made at `pos` of `up` has around it, owned. It keeps the last values when the window is closed.
// A frame that has a view with a theme gives them for MOS_AROUND_ID in `provided`.
mos_around *mos_around_of(mos_frame *up, uint32_t pos);
// For a service that asks whether a window is visible or active: there both are so if they are for any window. The other facts are those of one of them.
mos_around *mos_around_everywhere(void);
// The same for an instance, only to look at it now. Null gives what is around code that has no window.
const mos_around *mos_around_at(const mos_frame *f);
enum { MOS_AROUND_ID = -1 };
// Opens a window that shows a view, as mos_window_open opens one of the program.
mos_frame *mos_window_show(mos_view view, mos_node root, const mos_surroundings *around);
// A view with a theme, or without one if it is MOS_NO_THEME, at `pos` of `up`. `a` is null before the first call, and later ones change the theme.
void mos_around_enter(mos_around **a, mos_frame *up, uint32_t pos, uint32_t theme);
void mos_around_free(mos_around *a);
MOS_INLINE void mos_around_drop(mos_around *a) {
  if (mos_left(a)) mos_around_free(a);
}
// The view with a theme is gone. `a` can be null.
MOS_INLINE void mos_around_leave(mos_around **a, mos_link *link) {
  if (!*a) return;
  if (link->to) mos_follow_end(link), link->to = NULL;
  mos_around_drop(*a), *a = NULL;
}
enum {
  MOS_AROUND_WIDTH, MOS_AROUND_HEIGHT, MOS_AROUND_DARK, MOS_AROUND_REDUCED_MOTION, MOS_AROUND_DIRECTION, MOS_AROUND_THEME, MOS_AROUND_CAN_HOVER,
  MOS_AROUND_FONTS, MOS_AROUND_STORAGE_PROBLEM, MOS_AROUND_VISIBLE, MOS_AROUND_ACTIVE, MOS_AROUND_TYPING, MOS_AROUND_FULL_SCREEN
};

#endif
