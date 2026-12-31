// The tree of frames: making and removing, turns, updating, lists of views, view values, and what services and contexts tell.
#include "mosaic/inst.h"

#include "mosaic/program.h"
#ifdef MOS_TESTS
#include "mosaic/test.h"
#endif

const mos_app *mos_program;
uint32_t mos_turn = 1;

static void free_captures(void *block, const void *how) {
  const mos_fn_kind *kind = how;
  kind->drop(block);
  mos_free(block, kind->size);
}
void mos_fn_free(mos_fn *fn) {
  const mos_fn_kind *kind = fn->kind;
  if (kind->drop) mos_free_deep(fn, kind, free_captures);
  else mos_free(fn, kind->size);
}

// Order ---------------------------------------------------------------------------------------------------------------

// What a frame is in. A service in a test belongs to a window, but stands before it like all others: see mos_test_own.
static const mos_frame *outer(const mos_frame *f) {
#ifdef MOS_TESTS
  if (f->pos >= MOS_TEST_ITSELF) return NULL;
#endif
  return f->up;
}

static uint32_t depth_of(const mos_frame *f) {
  uint32_t depth = 0;
  while ((f = outer(f))) depth++;
  return depth;
}

static uint32_t place_in(const mos_frame *f) {
#ifdef MOS_TESTS
  if (f->pos >= MOS_TEST_ITSELF) return 0;
#endif
  return f->pos;
}

// Below 0 when `a` comes before `b` in the tree: parents before what is in them, and the rest as written. Services come first.
static int order(const mos_frame *a, const mos_frame *b) {
  if (a == b) return 0;
  int deeper = 0;
  if (outer(a) != outer(b)) {
    uint32_t da = depth_of(a), db = depth_of(b);
    for (; da > db; da--) a = outer(a), deeper = 1;
    for (; db > da; db--) b = outer(b), deeper = -1;
    if (a == b) return deeper;
    while (outer(a) != outer(b)) a = outer(a), b = outer(b);
  }
  uint32_t pa = place_in(a), pb = place_in(b);
  if (pa != pb) return pa < pb ? -1 : 1;
  return a->index <= b->index ? -1 : 1; // when `a` is only a place: before what is there
}

static bool removed(const mos_frame *f);

// Frames in the order of the tree, each with an owner.
typedef struct {
  mos_frame **items;
  uint32_t count, room;
  uint32_t done; // so many at the start had their turn in this pass, and may be gone
  bool mixed;    // the others aren't in order
} row;

static void row_add(row *r, mos_frame *f) {
  if (r->count == r->room) {
    uint32_t room = r->room ? r->room * 2 : 16;
    size_t size = room * sizeof *r->items;
    r->items = r->items ? mos_realloc(r->items, r->room * sizeof *r->items, size) : mos_alloc(size);
    r->room = room;
  }
  if (r->count > r->done && !r->mixed) r->mixed = removed(r->items[r->count - 1]) || order(r->items[r->count - 1], f) > 0;
  mos_keep(f);
  r->items[r->count++] = f;
}

static void row_free(row *r) {
  if (r->items) mos_free(r->items, r->room * sizeof *r->items);
  *r = (row){NULL, 0, 0, 0, false};
}

static void row_sort(row *r) {
  if (!r->mixed) return;
  r->mixed = false;
  // What was removed has no place any more: the frames around it may be gone.
  uint32_t kept = r->done, from = kept;
  for (uint32_t i = from; i < r->count; i++) {
    if (removed(r->items[i])) mos_frame_drop(r->items[i]);
    else r->items[kept++] = r->items[i];
  }
  r->count = kept;
  uint32_t n = kept - from;
  if (n < 2) return;
  size_t size = n * sizeof *r->items;
  mos_frame **a = r->items + from, **b = mos_alloc(size), **room = b;
  for (uint32_t width = 1; width < n; width *= 2) {
    for (uint32_t start = 0; start < n; start += 2 * width) {
      uint32_t middle = start + width < n ? start + width : n, end = middle + width < n ? middle + width : n;
      uint32_t i = start, j = middle, k = start;
      while (i < middle && j < end) b[k++] = order(a[i], a[j]) <= 0 ? a[i++] : a[j++];
      while (i < middle) b[k++] = a[i++];
      while (j < end) b[k++] = a[j++];
    }
    mos_frame **swap = a;
    a = b, b = swap;
  }
  if (a == room) memcpy(r->items + from, a, size);
  mos_free(room, size);
}

// Making and removing -------------------------------------------------------------------------------------------------

static row queue, later, unseen; // to update in this pass and in the next, and frames that wait for their first layout
static row rootless;             // instances whose root went away while the pointer, a press or the focus was in it
static row seeking;              // instances with a `seek`
static row titled;               // instances that say a title for their window
static bool title_due;           // something has changed since the windows got their titles
static mos_frame place;          // not a frame, but where the pass is: at view `pos`, or item `index` of it, of the frame `up`. Null between passes
static struct {
  mos_inst *inst;
  void *slot; // a pointer to its type
} * globals;
static uint32_t global_count, global_room;

void *mos_frame_new(const mos_kind *kind, uint8_t flags, mos_frame *up, uint32_t pos, mos_node parent) {
  mos_frame *f = memset(mos_alloc(kind->size), 0, kind->size);
  f->owners = 1;
  f->flags = flags;
  f->kind = kind;
  f->up = up;
  f->pos = (uint16_t)pos;
  f->parent = parent;
  if (kind->mounted || kind->disappear) f->flags |= MOS_FRAME_UNSEEN, row_add(&unseen, f);
  if (kind->seek) row_add(&seeking, f);
  if (kind->title) row_add(&titled, f), title_due = true;
  return f;
}

void *mos_item_new(const mos_kind *kind, mos_frame *up, uint32_t pos, mos_node parent, void *self, uint32_t index) {
  mos_block *b = mos_frame_new(kind, MOS_FRAME_ITEM, up, pos, parent);
  b->self = self;
  b->frame.index = index;
  return b;
}

static void free_frame(void *block, const void *how) {
  const mos_kind *kind = how;
  mos_frame *f = block;
  if (kind->drop && !(f->flags & MOS_FRAME_EMPTY)) kind->drop(f);
  mos_frame *self = f->keeps & MOS_KEEPS_SELF ? ((mos_block *)f)->self : NULL, *up = f->keeps & MOS_KEEPS_UP ? f->up : NULL;
  mos_free(f, kind->size);
  if (self) mos_frame_drop(self);
  if (up) mos_frame_drop(up);
}
void mos_frame_free(mos_frame *f) {
  if (f->keeps || (f->kind->drop && !(f->flags & MOS_FRAME_EMPTY))) mos_free_deep(f, f->kind, free_frame);
  else mos_free(f, f->kind->size);
}

// `on appear` of a node: a frame at its place, that isn't in any other list.
typedef struct {
  mos_frame frame;
  bool (*call)(void *cx, const void *data);
  mos_frame *cx, **wait; // `wait` is in the frame `up`
} appearing;
static void send_appear(mos_frame *f) {
  appearing *a = (appearing *)f;
  if (a->wait) *a->wait = NULL;
  if (a->call) a->call(a->cx, NULL);
}
static void drop_appearing(mos_frame *f) { mos_frame_drop(f->up), mos_frame_drop(((appearing *)f)->cx); }
static const mos_kind appearing_kind = {.name = "appear", .size = sizeof(appearing), .mounted = send_appear, .drop = drop_appearing};
void mos_appear(mos_frame *at, uint32_t pos, bool (*call)(void *cx, const void *data), mos_frame *cx, mos_frame **wait) {
  appearing *a = mos_frame_new(&appearing_kind, 0, mos_frame_keep(at), pos, 0);
  a->call = call, a->cx = mos_frame_keep(cx), a->wait = wait;
  if (wait) *wait = &a->frame;
  mos_frame_drop(&a->frame); // the list has it now
}
bool mos_appeared(mos_frame **wait) {
  if (!*wait) return true;
  (*wait)->flags |= MOS_FRAME_REMOVED;
  *wait = NULL;
  return false;
}

static bool removed(const mos_frame *f) {
  if (f->kind != &appearing_kind) return f->flags & MOS_FRAME_REMOVED;
  return (f->flags | f->up->flags | ((const appearing *)f)->cx->flags) & MOS_FRAME_REMOVED;
}

// Newest first. A `defer` can start others, which end at their first wait. Those that rest are the `mount`s that ended: the last one first.
static void end_tasks(mos_inst *i, bool resting) {
  for (;;) {
    mos_task *t = i->tasks;
    while (t && !resting && t->flags & MOS_TASK_RESTING) t = t->next;
    if (!t) return;
    for (mos_task *other = t->next; resting && other; other = other->next)
      if ((int32_t)(other->order - t->order) > 0) t = other;
    mos_task_cancel(t);
  }
}

// What was removed, or the handler of a node in a branch, in the order in which the code runs. Nothing of it runs while views are updated.
typedef struct {
  mos_frame *frame;
  bool (*call)(void *cx, const void *data); // null for the frame itself
  bool rests;                               // for the `defer`s that its `mount`s have left
} ending;
static ending *endings;
static uint32_t ending_at, ending_count, ending_room; // the next one that runs, how many there are, and for how many there is room

static void add_ending(mos_frame *f, bool (*call)(void *cx, const void *data), bool rests) {
  if (ending_count == ending_room) {
    uint32_t room = ending_room ? ending_room * 2 : 8;
    endings = endings ? mos_realloc(endings, ending_room * sizeof *endings, room * sizeof *endings) : mos_alloc(room * sizeof *endings);
    ending_room = room;
  }
  endings[ending_count++] = (ending){mos_frame_keep(f), call, rests};
}
void mos_ending(mos_frame *f, bool (*call)(void *cx, const void *data)) { add_ending(f, call, false); }

bool mos_end_removed(void) {
  if (!ending_count) return false;
  // The code can remove more, and come back here: a service at the end of a test.
  while (ending_at < ending_count) {
    ending e = endings[ending_at++];
    if (e.call) {
      e.call(e.frame, NULL);
    } else {
      if (e.frame->flags & MOS_FRAME_INST) end_tasks((mos_inst *)e.frame, e.rests);
      if (!e.rests && e.frame->kind->disappear && !(e.frame->flags & MOS_FRAME_UNSEEN)) e.frame->kind->disappear(e.frame);
    }
    mos_frame_drop(e.frame);
  }
  ending_at = ending_count = 0;
  return true;
}

// Something still owns what was removed, so its code can run, and look for what is around it.
static void keep_up(mos_frame *f) {
  if (!f->kind->looks_around || !outer(f) || f->keeps & MOS_KEEPS_UP) return;
  mos_frame *service = f->up->kind->provider ? f->up->kind->provider(f->up, f->pos) : NULL;
  if (service) f->up = service;
  f->keeps |= MOS_KEEPS_UP, mos_frame_keep(f->up);
}

void mos_frame_remove(mos_frame *f, bool nodes) {
  if (!f) return;
  f->flags |= MOS_FRAME_QUEUED | MOS_FRAME_REMOVED;
  if (nodes) mos_frame_nodes(f, mos_node_remove);
  if (f->kind->remove) f->kind->remove(f);
  bool seen = !(f->flags & MOS_FRAME_UNSEEN), tasks = f->flags & MOS_FRAME_INST && ((mos_inst *)f)->tasks;
  if (tasks || (seen && f->kind->disappear)) add_ending(f, NULL, false);
  if (seen && f->kind->undress) f->kind->undress(f);
  if (tasks) add_ending(f, NULL, true);
  if (f->owners > 1) {
    // Until now it was enough that the frame around it was there.
    mos_frame *self = f->flags & MOS_FRAME_ITEM && !(f->flags & MOS_FRAME_INST) && !(f->keeps & MOS_KEEPS_SELF) ? ((mos_block *)f)->self : NULL;
    if (self) f->keeps |= MOS_KEEPS_SELF, mos_frame_keep(self);
    keep_up(f);
    if (f->kind->visit) mos_circle_maybe(f);
  }
  mos_frame_drop(f);
}

void mos_global_add(mos_inst *service, void *slot) {
  if (global_count == global_room) {
    uint32_t room = global_room ? global_room * 2 : 8;
    globals = globals ? mos_realloc(globals, global_room * sizeof *globals, room * sizeof *globals) : mos_alloc(room * sizeof *globals);
    global_room = room;
  }
  service->frame.index = global_count;
  globals[global_count].inst = service, globals[global_count++].slot = slot;
  // It can be there already, from when it had no place yet.
  queue.mixed = queue.count > 0, later.mixed = later.count > 0;
}

#if defined(MOS_TESTS)
void mos_global_end(mos_inst *service) {
  global_count--;
  for (uint32_t i = service->frame.index; i < global_count; i++) (globals[i] = globals[i + 1]).inst->frame.index = i;
  mos_frame_remove(&service->frame, false);
  mos_end_removed();
}
#endif

mos_node mos_node_after(mos_frame *f, uint32_t pos) {
  uint32_t index = 0;
  for (pos++; f; f = f->up) {
    if (!f->kind->at) return 0;
    mos_node n = f->kind->at(f, pos, index);
    if (n != MOS_END) return n;
    if (f->flags & MOS_FRAME_NEW) return f->root;
    if (f->flags & MOS_FRAME_ITEM) pos = f->pos, index = f->index + 1;
    else pos = f->pos + 1u, index = 0;
  }
  return 0;
}

mos_node mos_node_first(mos_frame *f) {
  if (!f) return 0;
  if (!f->kind->nodes) return f->root;
  mos_node n = f->kind->at(f, 0, 0);
  return n == MOS_END ? 0 : n;
}

void mos_frame_nodes(mos_frame *f, void (*each)(mos_node node)) {
  if (!f) return;
  if (f->kind->nodes) f->kind->nodes(f, each);
  else if (f->root) each(f->root);
}

static mos_item *counted;
static void count_node(mos_node n) { counted->nodes++, counted->node = n; }

bool mos_item_around(void *frame, mos_item *item) {
  mos_frame *f = frame;
  while (f && !(f->flags & MOS_FRAME_ITEM)) f = f->up;
  if (!f) return false;
  *item = (mos_item){f, f->up, f->pos, f->hash, 0, 0};
  counted = item;
  mos_frame_nodes(f, count_node);
  return true;
}

// Turns ---------------------------------------------------------------------------------------------------------------

void mos_queue(mos_frame *f) {
  f->flags |= MOS_FRAME_QUEUED;
  title_due = true;
  // What comes before the place where a pass is had its turn.
  row_add(!place.up || order(&place, f) < 0 ? &queue : &later, f);
}

void mos_loads_new(mos_inst *i) {
  // In a pass it can have its turn before the next step.
  if (place.up) i->frame.flags |= MOS_FRAME_AGAIN;
  if (!(i->frame.flags & MOS_FRAME_QUEUED)) mos_queue(&i->frame);
}

static void say_titles(void);

static void spread(void) {
  // A change can go on through services that use others, in any order.
  for (bool again = true; again;) {
    again = false;
    for (uint32_t i = 0; i < queue.count; i++) {
      mos_frame *f = queue.items[i];
      if (f->kind->spread && !(f->flags & MOS_FRAME_REMOVED)) again |= f->kind->spread((mos_inst *)f);
    }
  }
}

static bool start(bool fetch) {
  bool started = false;
  row_sort(&queue);
  for (uint32_t i = 0; i < queue.count; i++) {
    mos_frame *f = queue.items[i];
    bool (*start_changed)(mos_inst *) = fetch ? f->kind->fetch : f->kind->watch;
    if (!start_changed || f->flags & MOS_FRAME_REMOVED || !start_changed((mos_inst *)f)) continue;
    started = true;
    // It may have changed more, which counts from here on.
    spread();
    if (!queue.mixed) continue;
    row_sort(&queue);
    for (i = 0; queue.items[i] != f;) i++;
  }
  return started;
}

void mos_props_changed(mos_inst *i, uint32_t cells, uint32_t computed) {
  mos_frame *f = &i->frame;
  f->dirty |= cells;
  f->stale |= computed;
  if (f->kind->tell) f->kind->tell(i, cells | computed);
  if (f->kind->watch || f->kind->fetch) {
    f->flags |= MOS_FRAME_AGAIN;
    if (!(f->flags & MOS_FRAME_QUEUED)) mos_queue(f);
  }
}

void mos_prop_str(mos_inst *i, mos_str *slot, mos_str given, uint32_t cell, uint32_t computed) {
  if (mos_str_eq(given, *slot)) {
    mos_str_drop(given);
    return;
  }
  mos_str_set(slot, given);
  mos_props_changed(i, cell, computed);
}

void mos_frame_update(mos_frame *f) {
  if (!f->dirty || f->flags & MOS_FRAME_REMOVED) return;
  mos_frame outer = place;
  place.up = f, place.pos = 0, place.index = 0;
  if (f->kind->spread) f->kind->spread((mos_inst *)f);
  uint32_t dirty = f->dirty;
  f->dirty = 0;
  if (f->kind->update) f->kind->update(f, dirty);
  place = outer;
}

static bool is_around_place(const mos_frame *f) {
  const mos_frame *up = place.up;
  while (up && up != f) up = up->up;
  return up;
}

// Updates what is waiting, in the order of the tree, as far as the place where the pass is, or everything.
static void walk(bool all) {
  for (;;) {
    row_sort(&queue);
    if (queue.done == queue.count) return;
    mos_frame *f = queue.items[queue.done];
    if (!removed(f) && !all && order(&place, f) < 0) return;
    queue.done++;
    if (!removed(f) && !all && is_around_place(f)) {
      // It has changed while it was made, and its views aren't all there yet.
      row_add(&later, f);
    } else if (!removed(f)) {
      f->flags &= (uint8_t)~MOS_FRAME_QUEUED;
      mos_frame_update(f);
      if (f->flags & MOS_FRAME_AGAIN && !(f->flags & MOS_FRAME_QUEUED)) {
        f->flags |= MOS_FRAME_QUEUED;
        row_add(&later, f);
      }
      f->flags &= (uint8_t)~MOS_FRAME_AGAIN;
    }
    mos_frame_drop(f);
  }
}

void mos_walk_item(mos_frame *f, uint32_t pos, uint32_t index) {
  if (!place.up) return;
  place.up = f, place.pos = (uint16_t)pos, place.index = index;
  if (queue.done < queue.count) walk(false);
}
void mos_walk(mos_frame *f, uint32_t pos) { mos_walk_item(f, pos, 0); }

static void update_views(void) {
  walk(true);
  queue.count = queue.done = 0, queue.mixed = false;
  row all = queue;
  queue = later, later = all;
}

enum { MOST_ROUNDS = 100 };
static uint32_t rounds; // of the turn that runs, from 1; 0 between turns

// What the program began last by itself in this turn. If it never comes to an end, that is most likely why.
static const char *begun;
static mos_at begun_at;
static bool handled; // in the turn that `mos_settle` will end

static MOS_NORETURN MOS_COLD void endless(void) {
  mos_stop_text("turn.endless", begun ? begun : "what the program does in this turn leads to more of the same, without an end", begun ? begun_at : 0);
}
static void begins(const char *what, mos_at at) {
  begun = what, begun_at = at;
  if (MOS_UNLIKELY(rounds > MOST_ROUNDS)) endless();
}
void mos_due(mos_at at) { begins("this `watch` starts again and again, because what it changes leads back to what it watches", at); }
void mos_due_load(mos_at at) { begins("this `async computed` starts again and again, because what it leads to changes what it uses", at); }
void mos_handles(void) {
  begun = "this runs again and again, because what it changes leads to the same event", begun_at = 0;
  handled = true;
}
const char *mos_begun(void) { return begun; }

bool mos_has_value(mos_inst *i, mos_look_up *code, void *into) {
  volatile bool has = false;
  MOS_ATTEMPT_BEGIN
  code(i, into);
  has = true;
  MOS_ATTEMPT_END
  return has;
}

// What this round has put off, the first one first.
typedef struct {
  mos_inst *inst;
  mos_look_up *start;
} late;
static late *lates;
static uint32_t late_count, late_room;

void mos_put_off(mos_inst *i, mos_look_up *start) {
  if (late_count == late_room) {
    uint32_t room = late_room ? late_room * 2 : 8;
    lates = lates ? mos_realloc(lates, late_room * sizeof *lates, room * sizeof *lates) : mos_alloc(room * sizeof *lates);
    late_room = room;
  }
  mos_frame_keep(&i->frame);
  lates[late_count++] = (late){i, start};
}

static bool has_late(void) {
  for (uint32_t i = 0; i < late_count; i++)
    if (!removed(&lates[i].inst->frame)) return true;
  return false;
}

// At the start of a round: all that was put off and is still there has its turn again. If nothing else is left to do, the first one starts now.
static void look_again(bool is_rest) {
  late first = {NULL, NULL};
  for (uint32_t i = 0; i < late_count; i++) {
    mos_frame *f = &lates[i].inst->frame;
    if (!removed(f)) {
      if (!(f->flags & MOS_FRAME_QUEUED)) mos_queue(f);
      if (is_rest && !first.inst) {
        first = lates[i]; // with its owner
        continue;
      }
    }
    mos_frame_drop(f);
  }
  late_count = 0;
  if (!first.inst) return;
  first.start(first.inst, NULL);
  mos_frame_drop(&first.inst->frame);
}

static bool views_wait(void) {
  for (uint32_t i = 0; i < queue.count; i++)
    if (!removed(queue.items[i]) && queue.items[i]->dirty && queue.items[i]->kind->update) return true;
  return false;
}

void mos_settle(void) {
  if (rounds) { // the turn that runs handles it
#if defined(MOS_COUNT_BLOCKS)
    mos_stop_text("runtime.turn", "an event came while a turn was running", 0);
#endif
    return;
  }
  if (!handled && (ending_count || mos_tasks_ready() || queue.count || later.count)) begun = NULL;
  handled = false;
  // What a `watch` has changed last may be what somebody waits for, though nothing shows it.
  for (rounds = 1; ending_count || mos_tasks_ready() || queue.count || later.count || mos_let_go() || has_late(); rounds++) {
    // The round after the last one only looks whether something is left to do.
    bool over = rounds > MOST_ROUNDS, is_rest = !(ending_count || mos_tasks_ready() || queue.count || later.count);
    if (over && (ending_count || mos_tasks_ready() || is_rest)) endless();
    look_again(is_rest);
    mos_end_removed();
    mos_tasks_run();
    spread();
    bool watched = start(false), fetched = start(true);
    if (over && (watched || fetched || views_wait())) endless();
    if (!watched && !fetched) update_views();
  }
  look_again(false); // all of it is gone
  say_titles();
  rounds = 0;
  mos_circles_free(false);
  mos_turn++;
}

#if defined(MOS_TESTS)
bool mos_test_is_settled(void) { return !(ending_count || mos_tasks_ready() || queue.count || later.count || mos_test_may_go()); }
#endif

void mos_root_gone(mos_frame *f) {
  if (!removed(f)) row_add(&rootless, f);
}
// Who has another root view, or none any more.
static bool tell_roots(void) {
  bool any = false;
  uint32_t left = 0;
  for (uint32_t i = 0; i < seeking.count; i++) {
    mos_frame *f = seeking.items[i];
    if (removed(f)) {
      mos_frame_drop(f);
      continue;
    }
    seeking.items[left++] = f;
    any |= f->kind->seek((mos_inst *)f, mos_node_first(f));
  }
  seeking.count = left;
  row now = rootless;
  rootless = (row){NULL, 0, 0, 0, false};
  for (uint32_t i = 0; i < now.count; i++) {
    mos_frame *f = now.items[i];
    if (!removed(f) && !f->root) f->kind->states((mos_inst *)f, 0), any = true;
    mos_frame_drop(f);
  }
  row_free(&now);
  if (any) mos_settle();
  return any;
}

static bool run_unseen(void) {
  if (!unseen.count) return false;
  row now = unseen;
  unseen = (row){NULL, 0, 0, 0, false};
  // Frames got their place in the tree after they were noted.
  now.mixed = true;
  row_sort(&now);
  bool ran = false;
  for (uint32_t i = 0; i < now.count; i++) {
    mos_frame *f = now.items[i];
    f->flags &= (uint8_t)~MOS_FRAME_UNSEEN;
    if (!removed(f) && f->kind->mounted) f->kind->mounted(f), ran = true;
    mos_frame_drop(f);
  }
  row_free(&now);
  if (ran) mos_settle();
  return ran;
}
bool mos_mounted(void) {
  bool ran = run_unseen();
  return tell_roots() || ran;
}

void mos_resized(void *cx, mos_size size) {
  mos_inst *i = cx;
  i->frame.kind->resized(i, size);
}
void mos_state_changed(void *cx, uint32_t holds) {
  mos_inst *i = cx;
  i->frame.kind->states(i, holds);
}

// Windows -------------------------------------------------------------------------------------------------------------

typedef struct window {
  mos_frame *main;
  mos_around *around;
  mos_str title; // that components have given it, or its own if none does any more. Null if none ever did
  mos_str own;   // null is that of the app
  struct window *next;
} window;
static window *windows;
static bool titles_said; // by components, the last time
static uint32_t window_order;

// While the main component of a window is made, it has no window yet.
static window *opening;
static const mos_kind empty_window = {.name = "nothing", .size = sizeof(mos_frame)};
static mos_around nowhere = {.owners = MOS_STATIC, .theme = MOS_NO_THEME, .now.storage_problem = MOS_NO_CASE}; // for services that are there without a window
// For services that ask for facts of all windows. While none is open, they stay as they were.
#define EVERYWHERE {.visible = true, .active = true, .storage_problem = MOS_NO_CASE}
static mos_around everywhere = {.owners = MOS_STATIC, .theme = MOS_NO_THEME, .now = EVERYWHERE};

static const mos_frame *main_of(const mos_frame *f) {
  while (f && f->up) f = f->up;
  return f;
}

// Of the components that say a title, the last one in the order of the tree counts. What it is in comes before a component.
static mos_str title_in(const mos_frame *main) {
  // Frames got their place in the tree after they were noted.
  titled.mixed = true;
  row_sort(&titled);
  for (uint32_t i = titled.count; i--;) {
    mos_frame *f = titled.items[i];
    mos_str title = main_of(f) == main ? f->kind->title((mos_inst *)f) : NULL;
    if (title) return title;
  }
  return NULL;
}

// At the end of a turn.
static void say_titles(void) {
  if (!title_due) return;
  title_due = false;
  if (!titled.count && !titles_said) return;
  titles_said = false;
  for (window *w = windows; w; w = w->next) {
    mos_str title = title_in(w->main);
    if (title) titles_said = true;
    else if (!w->title) continue;
    else title = w->own ? mos_str_keep(w->own) : mos_str_utf8(mos_program->title, strlen(mos_program->title));
    if (w->title && mos_str_eq(title, w->title)) {
      mos_str_drop(title);
      continue;
    }
    mos_str_set_some(&w->title, title);
    mos_window_set_title(w->main->parent, title);
  }
}

#if defined(MOS_TESTS)
mos_str mos_title_in(const mos_frame *main) {
  mos_str title = title_in(main);
  return title ? title : MOS_EMPTY;
}
#endif

// Whoever has called a function of a service that the library has written, until that function asks.
static const mos_inst *caller;
void mos_called_by(const mos_inst *user) { caller = user; }
mos_node mos_window_asked(const mos_inst *i) {
  if (caller) i = caller;
  caller = NULL;
  return mos_window_in(i);
}

static mos_around *around_of(const mos_frame *f) {
  f = main_of(f);
  for (window *w = windows; w; w = w->next)
    if (w->main == f) return w->around;
  return opening ? opening->around : windows ? windows->around : &nowhere;
}
mos_around *mos_around_of(mos_frame *up, uint32_t pos) {
  const void *own = mos_provided(up, pos, (uint32_t)MOS_AROUND_ID);
  mos_around *a = own ? (mos_around *)(uintptr_t)own : around_of(up);
  mos_keep(a);
  return a;
}
mos_around *mos_around_everywhere(void) { return &everywhere; } // never counted
const mos_around *mos_around_at(const mos_frame *f) {
  const void *own = f ? mos_provided(f->up, f->pos, (uint32_t)MOS_AROUND_ID) : NULL;
  return own ? own : around_of(f);
}
void mos_around_free(mos_around *a) {
  if (a->outer) {
    if ((*a->at = a->next)) a->next->at = a->at;
    mos_around_drop(a->outer);
  }
  mos_free(a, sizeof *a);
}

// What a theme makes of the one around it.
static uint16_t laid_on(uint32_t around, uint32_t theme) {
  for (const mos_laid *l = mos_program->laid, *end = l + mos_program->laid_count; l < end; l++)
    if (l->around == around && l->theme == theme) return l->gives;
  return (uint16_t)theme;
}

static void around_changed(mos_around *a, mos_surroundings new) {
  if (a->theme != MOS_NO_THEME) {
    // Text has the size there that it has in the window, and the same contrast.
    uint32_t count = mos_program->size_themes, size = count ? new.theme / count * count : 0;
    uint16_t theme = laid_on(new.theme - size, a->theme);
    new.theme = (uint16_t)(theme + size), new.dark = mos_program->themes[theme].dark;
  }
  mos_surroundings old = a->now;
  a->now = new;
  uint32_t cells = 0;
  if (old.window_width != new.window_width) cells |= 1 << MOS_AROUND_WIDTH;
  if (old.window_height != new.window_height) cells |= 1 << MOS_AROUND_HEIGHT;
  if (old.dark != new.dark) cells |= 1 << MOS_AROUND_DARK;
  if (old.reduced_motion != new.reduced_motion) cells |= 1 << MOS_AROUND_REDUCED_MOTION;
  if (old.right_to_left != new.right_to_left) cells |= 1 << MOS_AROUND_DIRECTION;
  if (old.theme != new.theme) cells |= 1 << MOS_AROUND_THEME;
  if (old.can_hover != new.can_hover) cells |= 1 << MOS_AROUND_CAN_HOVER;
  if (old.fonts != new.fonts) cells |= 1 << MOS_AROUND_FONTS;
  if (old.storage_problem != new.storage_problem) cells |= 1 << MOS_AROUND_STORAGE_PROBLEM;
  if (old.visible != new.visible) cells |= 1 << MOS_AROUND_VISIBLE;
  if (old.active != new.active) cells |= 1 << MOS_AROUND_ACTIVE;
  if (old.typing != new.typing) cells |= 1 << MOS_AROUND_TYPING;
  if (old.full_screen != new.full_screen) cells |= 1 << MOS_AROUND_FULL_SCREEN;
  mos_source_stale(&a->source, cells);
  mos_source_changed(&a->source, cells);
  for (mos_around *inner = a->first; inner; inner = inner->next) around_changed(inner, new);
}

// After something around a window has changed, or a window has come or gone.
static void look_everywhere(void) {
  const window *first = opening ? opening : windows;
  if (!first) return;
  mos_surroundings now = first->around->now;
  for (const window *w = windows; w; w = w->next) {
    const mos_surroundings *other = &w->around->now;
    // The one that has the keyboard says whether somebody types.
    now.typing = now.active == other->active ? now.typing || other->typing : now.active ? now.typing : other->typing;
    now.visible = now.visible || other->visible;
    now.active = now.active || other->active;
    now.full_screen = now.full_screen || other->full_screen;
  }
  around_changed(&everywhere, now);
}

void mos_around_enter(mos_around **at, mos_frame *up, uint32_t pos, uint32_t theme) {
  mos_around *a = *at;
  if (!a) {
    mos_around *outer = mos_around_of(up, pos);
    *at = a = mos_alloc(sizeof *a);
    *a = (mos_around){.owners = 1, .now = outer->now, .theme = MOS_NO_THEME, .outer = outer, .next = outer->first, .at = &outer->first};
    if (a->next) a->next->at = &a->next;
    outer->first = a;
  }
  if (a->theme == theme) return;
  a->theme = theme;
  around_changed(a, a->outer->now);
}

static window *begin_window(const mos_surroundings *around) {
  window *w = mos_alloc(sizeof *w);
  *w = (window){NULL, mos_alloc(sizeof(mos_around)), NULL, NULL, windows};
  *w->around = (mos_around){.owners = 1, .now = *around, .theme = MOS_NO_THEME};
  opening = w;
  look_everywhere();
  return w;
}
static mos_frame *end_window(window *w, mos_frame *main) {
  w->main = main;
  opening = NULL;
  w->main->pos = 1;
  w->main->index = window_order++;
  queue.mixed = queue.count > 0; // now that it has a place
  windows = w;
  return w->main;
}
mos_frame *mos_window_open(uint32_t number, mos_node root, const mos_surroundings *around) {
  window *w = begin_window(around);
  w->own = mos_program->windows[number].title;
  return end_window(w, mos_program->windows[number].open(root));
}
mos_frame *mos_window_show(mos_view view, mos_node root, const mos_surroundings *around) {
  window *w = begin_window(around);
  mos_frame *main = view.kind->show(view.of, NULL, 0, root, 0);
  return end_window(w, main ? main : mos_frame_new(&empty_window, 0, NULL, 0, root));
}

void mos_surroundings_set(mos_frame *main, const mos_surroundings *around) { around_changed(around_of(main), *around), look_everywhere(); }

void mos_window_closed(mos_frame *main) {
  window **at = &windows;
  while ((*at)->main != main) at = &(*at)->next;
  window *w = *at;
  mos_frame_remove(main, true);
  *at = w->next;
  look_everywhere();
  mos_str_drop_some(w->title);
  mos_around_drop(w->around);
  mos_free(w, sizeof *w);
  mos_settle();
}

void mos_end(void) {
  while (windows) mos_window_closed(windows->main);
  bool ends = global_count > 0;
  while (global_count) {
    mos_inst *i = globals[--global_count].inst;
    void *slot = globals[global_count].slot;
    // What it does last can still look for it, and for those before it.
    mos_frame_remove(&i->frame, false);
    mos_end_removed();
    if (slot) memset(slot, 0, sizeof i);
  }
  if (ends) mos_settle();
  if (globals) mos_free(globals, global_room * sizeof *globals);
  globals = NULL, global_room = 0;
  if (endings) mos_free(endings, ending_room * sizeof *endings);
  endings = NULL, ending_room = 0;
  if (lates) mos_free(lates, late_room * sizeof *lates);
  lates = NULL, late_room = 0;
  row *rows[] = {&queue, &later, &unseen, &rootless, &seeking, &titled};
  for (int i = 0; i < 6; i++) {
    for (uint32_t j = 0; j < rows[i]->count; j++) mos_frame_drop(rows[i]->items[j]);
    row_free(rows[i]);
  }
#if defined(MOS_TESTS)
  mos_test_end();
#endif
  mos_circles_free(true);
  mos_foreign_end();
  mos_turn = 1, window_order = 0;
  everywhere.now = (mos_surroundings)EVERYWHERE;
}

// View values ---------------------------------------------------------------------------------------------------------

static mos_frame *show_nothing(void *of, mos_frame *up, uint32_t pos, mos_node parent, mos_node before) {
  MOS_UNUSED(of), MOS_UNUSED(up), MOS_UNUSED(pos), MOS_UNUSED(parent), MOS_UNUSED(before);
  return NULL;
}
static bool still_nothing(mos_frame *shown, void *of) {
  MOS_UNUSED(shown), MOS_UNUSED(of);
  return true;
}
const mos_view_kind mos_no_view = {NULL, show_nothing, still_nothing, NULL};

static const mos_kind text_frame = {.name = "Text", .size = sizeof(mos_frame)};
static mos_frame *show_text(void *of, mos_frame *up, uint32_t pos, mos_node parent, mos_node before) {
  static const mos_prop props[] = {{MOS_P_TEXT, MOS_SLOT, 0, 0, {.u32 = 0}}};
  static mos_style style = {props, NULL, 1, 0, 1, 0};
  mos_frame *f = mos_frame_new(&text_frame, 0, up, pos, parent);
  f->root = mos_node_new(parent, before, MOS_NODE_TEXT, &style);
  mos_set_str(f->root, MOS_AT_SLOT(0, 0), mos_str_keep(of));
  return f;
}
static bool change_text(mos_frame *shown, void *of) {
  mos_set_str(shown->root, MOS_AT_SLOT(0, 0), mos_str_keep(of));
  return true;
}
static void free_text(void *of) { mos_free(of, mos_str_size(((mos_str)of)->bytes)); }
const mos_view_kind mos_text_view = {free_text, show_text, change_text, NULL};

void mos_slot_show(mos_slot *slot, mos_view view, mos_frame *up, uint32_t pos, mos_node parent, mos_node before) {
  slot->kind = view.kind;
  slot->shown = view.kind ? view.kind->show(view.of, up, pos, parent, before) : NULL;
}

void mos_slot_change(mos_slot *slot, mos_view view, mos_frame *up, uint32_t pos, mos_node parent) {
  if (slot->kind == view.kind && (!view.kind || view.kind->change(slot->shown, view.of))) return;
  mos_view_keep(view); // what goes can change the cell that `view` comes from
  mos_frame_leave(slot->shown);
  mos_slot_remove(slot, true);
  mos_slot_show(slot, view, up, pos, parent, mos_node_after(up, pos));
  mos_view_drop(view);
}

static void free_view(void *of, const void *how) { ((const mos_view_kind *)how)->free(of); }
void mos_view_end(mos_view v) { mos_free_deep(v.of, v.kind, free_view); }
void mos_view_free(void *frame) { mos_frame_free(frame); }
bool mos_view_same(mos_frame *shown, void *frame) { return ((mos_shown *)shown)->view.of == frame; }

void *mos_shown_new(const mos_kind *kind, mos_view view, void *self, mos_shows *in, mos_frame *up, uint32_t pos, mos_node parent) {
  mos_shown *s = mos_frame_new(kind, 0, up, pos, parent);
  s->block.self = self;
  s->view = mos_view_keep(view);
  if (!in->first) in->last = &in->first;
  s->in = in;
  s->from = in->last;
  *in->last = s;
  in->last = &s->next;
  return s;
}

void mos_shown_unlink(mos_shown *s) {
  *s->from = s->next;
  if (s->next) s->next->from = s->from;
  else s->in->last = s->from;
}

void mos_shows_changed(mos_shows *all, uint32_t dirty) {
  for (mos_shown *s = all->first; s; s = s->next) {
    mos_frame *f = &s->block.frame;
    f->dirty |= dirty;
    if (!(f->flags & MOS_FRAME_QUEUED)) mos_queue(f);
  }
}

// Services and contexts -----------------------------------------------------------------------------------------------

void mos_follow_start(mos_link *link, mos_source *to, mos_inst *who, const mos_follow *map) {
  *link = (mos_link){to, to->links, &to->links, who, map};
  if (link->next) link->next->from = &link->next;
  to->links = link;
}

void mos_follow_end(mos_link *link) {
  *link->from = link->next;
  if (link->next) link->next->from = link->from;
}

static mos_follow follow(const mos_link *link, uint32_t cells) {
  mos_follow sum = {0, 0};
  for (uint32_t i = 0; cells; i++, cells >>= 1)
    if (cells & 1) sum.dirty |= link->map[i].dirty, sum.stale |= link->map[i].stale;
  return sum;
}

void mos_source_stale(mos_source *source, uint32_t cells) {
  cells &= ~source->told;
  if (!cells) return;
  source->told |= cells;
  for (mos_link *link = source->links; link; link = link->next) {
    mos_follow f = follow(link, cells);
    link->who->frame.stale |= f.stale;
    if (link->who->frame.kind->tell) link->who->frame.kind->tell(link->who, f.dirty | f.stale);
  }
}

bool mos_source_changed(mos_source *source, uint32_t cells) {
  bool news = false;
  if (!cells) return false;
  for (mos_link *link = source->links; link; link = link->next) {
    mos_frame *f = &link->who->frame;
    uint32_t dirty = follow(link, cells).dirty;
    if (f->flags & MOS_FRAME_REMOVED || !dirty) continue;
    // Views can change it: a theme, for example. The instance has its turn in this pass then, which doesn't look at its watches.
    if (place.up && (f->kind->watch || f->kind->fetch)) f->flags |= MOS_FRAME_AGAIN;
    // A computed cell that code reads early notes its bits in `dirty` too, but queues nothing.
    if (!(f->flags & MOS_FRAME_QUEUED)) mos_queue(f);
    else if (!(dirty & ~f->dirty)) continue;
    news = true;
    f->dirty |= dirty;
  }
  return news;
}

const void *mos_provided(mos_frame *up, uint32_t pos, uint32_t id) {
  for (; up; pos = up->pos, up = up->up)
    if (up->kind->provided) {
      const void *found = up->kind->provided(up, pos, id);
      if (found) return found;
    }
#if defined(MOS_TESTS)
  return mos_test_provided(id);
#else
  return NULL;
#endif
}
