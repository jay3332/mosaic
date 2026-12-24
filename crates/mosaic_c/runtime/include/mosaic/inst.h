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
  // Removes the contents, last to first, with mos_frame_remove(content, false). The nodes are gone already.
  void (*remove)(mos_frame *f);
  // Releases the cells. Runs when nothing refers to the frame any more, which can be long after it was removed.
  void (*drop)(mos_frame *f);
  // For frames whose outermost views aren't exactly one node or one component with one, which would be `root`. Views that can be empty or more than one node
  // have positions, in the order of the source; the outermost first view has position 0.
  // Gives the first node of the views at `pos` (from item `index` of a `for`) and after it in the same list; 0 when only the end of
  // their parent node follows, and MOS_END at the end of the frame's own list.
  mos_node (*at)(mos_frame *f, uint32_t pos, uint32_t index);
  void (*nodes)(mos_frame *f, void (*each)(mos_node node)); // calls `each` with the outermost nodes in order
  void (*mounted)(mos_frame *f);    // after its first layout: starts every `mount`, then sends `appear`
  void (*disappear)(mos_frame *f);  // sends `disappear`, after the tasks were cancelled
  // Only for instances.
  bool (*watch)(mos_inst *i); // starts each `watch` whose value differs; true when one started
  bool (*fetch)(mos_inst *i); // the same for `async computed`
  void (*spread)(mos_inst *i); // tells the followers of its sources which cells changed: mos_source_changed
  void (*tell)(mos_inst *i, uint32_t cells); // these may have changed: mos_source_stale
  void (*resized)(mos_inst *i, mos_size size);
  const void *(*provided)(mos_frame *f, uint32_t pos, uint32_t id); // what views at `pos` get for a service or context
} mos_kind;
#define MOS_END UINT32_MAX

struct mos_frame {
  uint32_t owners; // the place where it is shown, closures, view values, and the queue
  uint16_t pos;    // its position in `up`
  uint8_t flags;
  uint8_t unused;
  const mos_kind *kind;
  mos_frame *up;   // where it is shown; null for the main component of a window and for services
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
// Takes it away with everything in it. `nodes` is false when a node around its nodes is removed too. Null does nothing.
void mos_frame_remove(mos_frame *f, bool nodes);
void mos_frame_free(mos_frame *f); // it has no owner any more
MOS_INLINE void mos_frame_drop(mos_frame *f) {
  if (mos_left(f)) mos_frame_free(f);
}
// The node that follows position `pos` of a frame, to put new nodes before; 0 is the end.
mos_node mos_node_after(mos_frame *f, uint32_t pos);
mos_node mos_node_first(mos_frame *f); // or 0

// Changing cells ------------------------------------------------------------------------------------------------------

void mos_queue(mos_frame *f);
void mos_tell(mos_inst *i, uint32_t cells);
// After writing cells: `cells` are their bits, and `computed` those of every computed cell that depends on them.
MOS_INLINE void mos_changed(mos_inst *i, uint32_t cells, uint32_t computed) {
  if (!(i->frame.flags & MOS_FRAME_QUEUED)) mos_queue(&i->frame);
  i->frame.dirty |= cells;
  i->frame.stale |= computed;
  if (i->frame.kind->tell) i->frame.kind->tell(i, cells | computed);
}

// Lists of views ------------------------------------------------------------------------------------------------------

// `for`
typedef struct mos_each {
  mos_frame **items;
  uint32_t count, room;
  bool repeated; // some keys are equal
} mos_each;
// `cx` is a struct of the caller with the new items and whatever is needed to make them.
typedef struct mos_each_kind {
  uint32_t (*hash)(void *cx, uint32_t i);              // of the key of new item i. Null without `key`: then position is the key
  bool (*same)(void *cx, uint32_t i, mos_frame *item); // new item i has the key of this one
  mos_frame *(*make)(void *cx, uint32_t i, mos_node before);
  void (*set)(void *cx, uint32_t i, mos_frame *item);  // sets the cells of a kept item and updates it
} mos_each_kind;
void mos_each_update(mos_each *each, const mos_each_kind *kind, void *cx, uint32_t count, mos_frame *up, uint32_t pos);
void mos_each_remove(mos_each *each, bool nodes);
mos_node mos_each_at(const mos_each *each, uint32_t index); // the first node from this item on, or 0
void mos_each_nodes(const mos_each *each, void (*visit)(mos_node));
#define MOS_EACH_ITEM(T, item, each) \
  for (mos_frame **item##_at = (each)->items, **item##_end = item##_at + (each)->count; item##_at < item##_end; item##_at++) \
    for (T *item = (T *)(void *)*item##_at; item; item = NULL)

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
};
MOS_INLINE mos_view mos_view_keep(mos_view v) {
  if (v.of) mos_keep(v.of);
  return v;
}
MOS_INLINE void mos_view_drop(mos_view v) {
  if (v.of && mos_left(v.of)) v.kind->free(v.of);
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
  slot->shown = NULL;
}

// A block that is shown through a view value. The frame it belongs to has a mos_shows for each such block, to update what is shown of it.
typedef struct mos_shown {
  mos_block block;
  void *of; // the view value, counted
  struct mos_shown *next, **from;
  struct mos_shows *in;
} mos_shown;
typedef struct mos_shows {
  mos_shown *first, **last;
} mos_shows;
void mos_shown_link(mos_shown *shown, mos_shows *in);
void mos_shown_unlink(mos_shown *shown);           // in `remove`
void mos_shows_changed(mos_shows *all, uint32_t dirty); // each updates in its turn, after what it is shown in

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
void mos_follow_end(mos_link *link);
void mos_source_stale(mos_source *source, uint32_t cells);
void mos_source_changed(mos_source *source, uint32_t cells);
// Before computing a cell that depends on a source: from then on, changes of the source are told again.
MOS_INLINE void mos_look(mos_link *link) { link->to->told = 0; }

// What is provided for a service or context to views at `pos` of `up`, or null when nothing is.
const void *mos_provided(mos_frame *up, uint32_t pos, uint32_t id);
// A default implementation, made when first needed. `slot` is a global of the program, and null again after mos_end.
void mos_global_add(mos_inst *service, void **slot);
// Facts about the window that a frame is in: window.width and so on. The cells of `source` are numbered MOS_AROUND_….
typedef struct mos_around {
  mos_surroundings now;
  mos_source source;
} mos_around;
mos_around *mos_around_of(mos_frame *f);
enum { MOS_AROUND_WIDTH, MOS_AROUND_HEIGHT, MOS_AROUND_DARK, MOS_AROUND_REDUCED_MOTION, MOS_AROUND_DIRECTION, MOS_AROUND_THEME };

#endif
