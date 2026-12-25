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
  bool mixed; // not in order
} row;

static void row_add(row *r, mos_frame *f) {
  if (r->count == r->room) {
    uint32_t room = r->room ? r->room * 2 : 16;
    size_t size = room * sizeof *r->items;
    r->items = r->items ? mos_realloc(r->items, r->room * sizeof *r->items, size) : mos_alloc(size);
    r->room = room;
  }
  if (r->count && !r->mixed) r->mixed = removed(r->items[r->count - 1]) || order(r->items[r->count - 1], f) > 0;
  mos_keep(f);
  r->items[r->count++] = f;
}

static void row_free(row *r) {
  if (r->items) mos_free(r->items, r->room * sizeof *r->items);
  *r = (row){NULL, 0, 0, false};
}

static void row_sort(row *r, uint32_t from) {
  if (!r->mixed) return;
  r->mixed = false;
  // What was removed has no place any more: the frames around it may be gone.
  uint32_t kept = from;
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
static uint32_t queue_at;        // how many of `queue` this pass has updated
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
  return f;
}

void *mos_item_new(const mos_kind *kind, mos_frame *up, uint32_t pos, mos_node parent, void *self, uint32_t index) {
  mos_block *b = mos_frame_new(kind, MOS_FRAME_ITEM, up, pos, parent);
  b->self = self;
  b->frame.index = index;
  return b;
}

static void free_cells(void *block, const void *how) {
  const mos_kind *kind = how;
  kind->drop(block);
  mos_free(block, kind->size);
}
void mos_frame_free(mos_frame *f) {
  mos_frame *self = f->keeps_self ? ((mos_block *)f)->self : NULL;
  if (f->kind->drop && !(f->flags & MOS_FRAME_EMPTY)) mos_free_deep(f, f->kind, free_cells);
  else mos_free(f, f->kind->size);
  if (self) mos_frame_drop(self);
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

void mos_frame_remove(mos_frame *f, bool nodes) {
  if (!f) return;
  f->flags |= MOS_FRAME_QUEUED | MOS_FRAME_REMOVED;
  if (nodes) mos_frame_nodes(f, mos_node_remove);
  if (f->kind->remove) f->kind->remove(f);
  if (f->flags & MOS_FRAME_INST) end_tasks((mos_inst *)f, false);
  if (f->kind->disappear && !(f->flags & MOS_FRAME_UNSEEN)) f->kind->disappear(f);
  if (f->flags & MOS_FRAME_INST) end_tasks((mos_inst *)f, true);
  if (f->owners > 1) {
    // Until now it was enough that the frame around it was there.
    mos_frame *self = f->flags & MOS_FRAME_ITEM && !f->keeps_self ? ((mos_block *)f)->self : NULL;
    if (self) f->keeps_self = true, mos_frame_keep(self);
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
}

#if defined(MOS_TESTS)
void mos_global_end(mos_inst *service) {
  global_count--;
  for (uint32_t i = service->frame.index; i < global_count; i++) (globals[i] = globals[i + 1]).inst->frame.index = i;
  mos_frame_remove(&service->frame, false);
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

// Turns ---------------------------------------------------------------------------------------------------------------

void mos_queue(mos_frame *f) {
  f->flags |= MOS_FRAME_QUEUED;
  // What comes before the place where a pass is had its turn.
  row_add(!place.up || order(&place, f) < 0 ? &queue : &later, f);
}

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
  row_sort(&queue, 0);
  for (uint32_t i = 0; i < queue.count; i++) {
    mos_frame *f = queue.items[i];
    bool (*start_changed)(mos_inst *) = fetch ? f->kind->fetch : f->kind->watch;
    if (!start_changed || f->flags & MOS_FRAME_REMOVED || !start_changed((mos_inst *)f)) continue;
    started = true;
    // It may have changed more, which counts from here on.
    spread();
    if (!queue.mixed) continue;
    row_sort(&queue, 0);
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

// Updates what is waiting, in the order of the tree, as far as the place where the pass is, or everything.
static void walk(bool all) {
  for (;;) {
    row_sort(&queue, queue_at);
    if (queue_at == queue.count) return;
    mos_frame *f = queue.items[queue_at];
    if (!removed(f) && !all && order(&place, f) < 0) return;
    queue_at++;
    if (!removed(f)) {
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

static void walk_to(mos_frame *f, uint32_t pos, uint32_t index) {
  if (!place.up) return;
  place.up = f, place.pos = (uint16_t)pos, place.index = index;
  if (queue_at < queue.count) walk(false);
}
void mos_walk(mos_frame *f, uint32_t pos) { walk_to(f, pos, 0); }

static void update_views(void) {
  walk(true);
  queue.count = 0, queue.mixed = false, queue_at = 0;
  row all = queue;
  queue = later, later = all;
}

enum { MOST_ROUNDS = 100 };
static uint32_t rounds; // of the turn that runs, from 1; 0 between turns
static MOS_NORETURN MOS_COLD void endless(mos_at at) { mos_stop_text("turn.endless", "what the program does in this turn leads to more of the same, without an end", at); }
void mos_due(mos_at at) {
  if (MOS_UNLIKELY(rounds > MOST_ROUNDS)) endless(at);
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
  for (rounds = 1; mos_tasks_ready() || queue.count || later.count; rounds++) {
    // The round after the last one only looks whether something is left to do.
    bool over = rounds > MOST_ROUNDS;
    if (over && mos_tasks_ready()) endless(0);
    mos_tasks_run();
    spread();
    bool watched = start(false), fetched = start(true);
    if (over && (watched || fetched || views_wait())) endless(0);
    if (!watched && !fetched) update_views();
  }
  rounds = 0;
  mos_circles_free(false);
  mos_turn++;
}

#if defined(MOS_TESTS)
bool mos_test_is_settled(void) { return !(mos_tasks_ready() || queue.count || later.count); }
#endif

bool mos_mounted(void) {
  if (!unseen.count) return false;
  row now = unseen;
  unseen = (row){NULL, 0, 0, false};
  // Frames got their place in the tree after they were noted.
  now.mixed = true;
  row_sort(&now, 0);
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

void mos_resized(void *cx, mos_size size) {
  mos_inst *i = cx;
  i->frame.kind->resized(i, size);
}

// Windows -------------------------------------------------------------------------------------------------------------

typedef struct window {
  mos_frame *main;
  mos_around *around;
  struct window *next;
} window;
static window *windows;
static uint32_t window_order;

// While the main component of a window is made, it has no window yet.
static window *opening;
static const mos_kind empty_window = {.name = "nothing", .size = sizeof(mos_frame)};
static mos_around nowhere = {.owners = MOS_STATIC, .theme = MOS_NO_THEME, .now.storage_problem = MOS_NO_CASE}; // for services that are there without a window

static mos_around *around_of(const mos_frame *f) {
  while (f && f->up) f = f->up;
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

static void around_changed(mos_around *a, mos_surroundings new) {
  if (a->theme != MOS_NO_THEME) new.theme = (uint8_t)a->theme, new.dark = mos_program->themes[a->theme].dark;
  mos_surroundings old = a->now;
  a->now = new;
  uint32_t cells = 0;
  if (old.window_width != new.window_width) cells |= 1 << MOS_AROUND_WIDTH;
  if (old.window_height != new.window_height) cells |= 1 << MOS_AROUND_HEIGHT;
  if (old.dark != new.dark) cells |= 1 << MOS_AROUND_DARK;
  if (old.reduced_motion != new.reduced_motion) cells |= 1 << MOS_AROUND_REDUCED_MOTION;
  if (old.right_to_left != new.right_to_left) cells |= 1 << MOS_AROUND_DIRECTION;
  if (old.theme != new.theme) cells |= 1 << MOS_AROUND_THEME;
  if (old.fonts != new.fonts) cells |= 1 << MOS_AROUND_FONTS;
  if (old.storage_problem != new.storage_problem) cells |= 1 << MOS_AROUND_STORAGE_PROBLEM;
  mos_source_stale(&a->source, cells);
  mos_source_changed(&a->source, cells);
  for (mos_around *inner = a->first; inner; inner = inner->next) around_changed(inner, new);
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
  *w = (window){NULL, mos_alloc(sizeof(mos_around)), windows};
  *w->around = (mos_around){.owners = 1, .now = *around, .theme = MOS_NO_THEME};
  return opening = w;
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
  return end_window(w, mos_program->windows[number].open(root));
}
mos_frame *mos_window_show(mos_view view, mos_node root, const mos_surroundings *around) {
  window *w = begin_window(around);
  mos_frame *main = view.kind->show(view.of, NULL, 0, root, 0);
  return end_window(w, main ? main : mos_frame_new(&empty_window, 0, NULL, 0, root));
}

void mos_surroundings_set(mos_frame *main, const mos_surroundings *around) { around_changed(around_of(main), *around); }

void mos_window_closed(mos_frame *main) {
  window **at = &windows;
  while ((*at)->main != main) at = &(*at)->next;
  window *w = *at;
  mos_frame_remove(main, true);
  *at = w->next;
  mos_around_drop(w->around);
  mos_free(w, sizeof *w);
  mos_settle();
}

void mos_end(void) {
  while (windows) mos_window_closed(windows->main);
  bool ends = global_count > 0;
  while (global_count) {
    mos_inst *i = globals[--global_count].inst;
    if (globals[global_count].slot) memset(globals[global_count].slot, 0, sizeof i);
    mos_frame_remove(&i->frame, false);
  }
  if (ends) mos_settle();
  if (globals) mos_free(globals, global_room * sizeof *globals);
  globals = NULL, global_room = 0;
  row *rows[] = {&queue, &later, &unseen};
  for (int i = 0; i < 3; i++) {
    for (uint32_t j = 0; j < rows[i]->count; j++) mos_frame_drop(rows[i]->items[j]);
    row_free(rows[i]);
  }
#if defined(MOS_TESTS)
  mos_test_end();
#endif
  mos_circles_free(true);
  mos_foreign_end();
  mos_turn = 1, window_order = 0;
}

// Lists of views ------------------------------------------------------------------------------------------------------

mos_node mos_each_at(const mos_each *each, uint32_t index) {
  for (index = index > each->from ? index - each->from : 0; index < each->count; index++) {
    mos_node n = mos_node_first(each->items[index]);
    if (n) return n;
  }
  return 0;
}

void mos_each_nodes(const mos_each *each, void (*visit)(mos_node)) {
  for (uint32_t i = 0; i < each->count; i++) mos_frame_nodes(each->items[i], visit);
}

void mos_each_remove(mos_each *each, bool nodes) {
  for (uint32_t i = each->count; i-- > 0;) mos_frame_remove(each->items[i], nodes);
  if (each->items) mos_free(each->items, each->room * sizeof *each->items);
  *each = (mos_each){NULL, 0, 0, 0, false};
}

static mos_node move_before;
static void move_node(mos_node n) { mos_node_move(n, move_before); }

static void move_item(mos_frame *f, mos_node before) {
  move_before = before;
  mos_frame_nodes(f, move_node);
}

// Marks the items that can stay where they are: a longest rising run of old positions. The others move.
static void mark_staying(const uint32_t *source, uint32_t n, bool *stays) {
  uint32_t *last = mos_alloc(n * 2 * sizeof *last), *before = last + n, length = 0; // item that ends the best run of each length
  uint32_t top = 0, end = UINT32_MAX;                                                // where the longest run ends, and its item
  for (uint32_t i = 0; i < n; i++) {
    uint32_t old = source[i];
    if (old == UINT32_MAX) continue;
    if (length == 0 || top < old) { // usual: nothing moved
      before[i] = end, last[length++] = i;
      top = old, end = i;
      continue;
    }
    uint32_t low = 0, high = length - 1;
    while (low < high) {
      uint32_t middle = (low + high) / 2;
      if (source[last[middle]] < old) low = middle + 1;
      else high = middle;
    }
    before[i] = low ? last[low - 1] : UINT32_MAX;
    last[low] = i;
    if (low == length - 1) top = old, end = i;
  }
  for (uint32_t i = end; i != UINT32_MAX; i = before[i]) stays[i] = true;
  mos_free(last, n * 2 * sizeof *last);
}

// Finds the old item for each new one from `start` up to `end`. When it is known that no key is there twice in the old items, most are found without a
// table: at the place after the last one that was found, or at the same place as before. Gives false when a key is there twice, and the items that were
// skipped at both ends, or found without the table, might not be the right ones.
typedef struct {
  const mos_each_kind *kind;
  void *cx;
  uint32_t from;
  mos_frame **old;
  uint32_t old_count, start, end, old_start, old_end;
  uint32_t *source, *hashes; // hashes only of those that weren't found without the table
  bool *taken, *repeated, once;
} matching;

// The last step for a few that weren't found: looks through all old items once.
enum { FEW = 4 };
static bool match_few(const matching *m, uint32_t left) {
  uint32_t which[FEW], hashes[FEW];
  if (left == 0) return true;
  for (uint32_t i = 0, k = 0; k < left; i++)
    if (m->source[i] == UINT32_MAX) which[k] = i, hashes[k++] = m->hashes[i] = m->kind->hash(m->cx, m->from + m->start + i);
  for (uint32_t j = 0; j < m->old_count; j++) {
    uint32_t hash = m->old[j]->hash;
    for (uint32_t k = 0; k < left; k++) {
      if (MOS_LIKELY(hashes[k] != hash) || !m->kind->same(m->cx, m->from + m->start + which[k], m->old[j])) continue;
      if (m->taken[j] || j < m->old_start || j >= m->old_end) return false;
      m->source[which[k]] = j, m->taken[j] = true;
    }
  }
  for (uint32_t k = 1; k < left; k++)
    for (uint32_t l = 0; l < k; l++)
      if (hashes[k] == hashes[l] && m->source[which[k]] == UINT32_MAX) *m->repeated = true;
  return true;
}

static bool match_keys(const matching *m) {
  uint32_t many = m->end - m->start, left = many;
  bool right = true;
  if (m->once) {
    bool (*same)(void *, uint32_t, mos_frame *) = m->kind->same, *taken = m->taken;
    uint32_t *source = m->source, next = m->old_start, old_end = m->old_end;
    void *cx = m->cx;
    left = 0;
    for (uint32_t i = 0; i < many; i++) {
      uint32_t index = m->from + m->start + i, j = next, there = m->old_start + i;
      bool found = j < old_end && !taken[j] && same(cx, index, m->old[j]);
      if (!found && j != there) j = there, found = j < old_end && !taken[j] && same(cx, index, m->old[j]);
      if (found) source[i] = j, taken[j] = true, next = j + 1;
      else source[i] = UINT32_MAX, left++;
    }
    if (left <= FEW) return match_few(m, left);
  }
  uint32_t count = m->old_count + left, mask = 15;
  while (mask < count + count / 2) mask = mask * 2 + 1;
  size_t size = ((size_t)mask + 1) * sizeof(uint32_t);
  uint32_t *table = memset(mos_alloc(size), 0, size);
  // Equal keys are found in the order of the list, because each search goes the same way.
  for (uint32_t j = 0; j < m->old_count; j++) {
    uint32_t at = m->old[j]->hash & mask;
    while (table[at]) at = (at + 1) & mask;
    table[at] = j + 1;
  }
  for (uint32_t i = 0; i < many && right; i++) {
    if (m->once && m->source[i] != UINT32_MAX) continue;
    uint32_t index = m->from + m->start + i, hash = m->kind->hash(m->cx, index), at = hash & mask, found = UINT32_MAX;
    m->hashes[i] = hash;
    for (; table[at]; at = (at + 1) & mask) {
      uint32_t j = table[at] - 1;
      if (j >= m->old_count) { // a new item without an old one
        if (m->hashes[j - m->old_count] == hash) *m->repeated = true;
        continue;
      }
      if (m->old[j]->hash != hash || !m->kind->same(m->cx, index, m->old[j])) continue;
      if (m->taken[j] || j < m->old_start || j >= m->old_end) {
        *m->repeated = true;
        if (m->once) right = false;
        continue;
      }
      found = j;
      break;
    }
    m->source[i] = found;
    if (found != UINT32_MAX) m->taken[found] = true;
    else table[at] = m->old_count + i + 1;
  }
  mos_free(table, size);
  return right;
}

static void make_room(mos_each *each, uint32_t count) {
  if (count <= each->room) return;
  uint32_t room = each->room + each->room / 2;
  if (room < count) room = count;
  size_t size = room * sizeof *each->items;
  each->items = each->items ? mos_realloc(each->items, each->room * sizeof *each->items, size) : mos_alloc(size);
  each->room = room;
}

static void set_item(const mos_each *each, const mos_each_kind *kind, void *cx, uint32_t i, mos_frame *up, uint32_t pos) {
  walk_to(up, pos, each->from + i);
  kind->set(cx, each->from + i, each->items[i]);
}

static void update_each(mos_each *each, const mos_each_kind *kind, void *cx, uint32_t count, mos_frame *up, uint32_t pos) {
  uint32_t old_count = each->count, least = old_count < count ? old_count : count, start = 0, same_end = 0, from = each->from;
  if (!kind->hash) start = least;
  while (start < least && kind->same(cx, from + start, each->items[start])) start++;
  if (!each->repeated)
    while (same_end < least - start && kind->same(cx, from + count - 1 - same_end, each->items[old_count - 1 - same_end])) same_end++;
  uint32_t end = count - same_end, old_end = old_count - same_end;

  if (start == end) {
    // Nothing is new: only takes some away.
    if (start < old_end) {
      for (uint32_t j = old_end; j-- > start;) mos_frame_remove(each->items[j], true);
      memmove(each->items + start, each->items + old_end, same_end * sizeof *each->items);
      each->count = count;
      for (uint32_t i = start; i < count; i++) each->items[i]->index = from + i;
      if (count == 0) {
        mos_free(each->items, each->room * sizeof *each->items);
        each->items = NULL, each->room = 0;
      } else if (count < each->room / 4 && each->room > 16) {
        each->items = mos_realloc(each->items, each->room * sizeof *each->items, count * 2 * sizeof *each->items);
        each->room = count * 2;
      }
    }
    for (uint32_t i = 0; i < count; i++) set_item(each, kind, cx, i, up, pos);
    return;
  }

  if (old_count == 0 || (!kind->hash && start == old_count)) {
    // Only adds at the end.
    make_room(each, count);
    memset(each->items + start, 0, (count - start) * sizeof *each->items);
    each->count = count;
    mos_node before = mos_node_after(up, pos);
    for (uint32_t i = start; i < count; i++) {
      mos_frame *f = kind->make(cx, from + i, before);
      f->index = from + i;
      if (kind->hash) f->hash = kind->hash(cx, from + i);
      each->items[i] = f;
    }
    for (uint32_t i = 0; i < start; i++) set_item(each, kind, cx, i, up, pos);
    each->repeated = kind->hash != NULL; // nobody has looked
    return;
  }

  // A key can be there twice when that isn't known, which is looked for here, because then other items belong together.
  if (each->repeated) start = 0, end = count, old_end = old_count;
  bool repeated = false;
  mos_frame **old = each->items;
  size_t taken_size = old_count;
  bool *taken = memset(mos_alloc(taken_size), 0, taken_size);
  uint32_t middle = end - start, *source = mos_alloc(middle * 2 * sizeof *source);
  matching m = {kind, cx, from, old, old_count, start, end, start, old_end, source, source + middle, taken, &repeated, !each->repeated};
  if (!match_keys(&m)) {
    mos_free(source, middle * 2 * sizeof *source);
    start = 0, end = count, old_end = old_count, middle = count, same_end = 0;
    source = mos_alloc(middle * 2 * sizeof *source);
    memset(taken, 0, taken_size);
    m = (matching){kind, cx, from, old, old_count, 0, count, 0, old_count, source, source + middle, taken, &repeated, false};
    match_keys(&m);
  }

  for (uint32_t j = old_end; j-- > start;)
    if (!taken[j]) mos_frame_remove(old[j], true), old[j] = NULL;
  mos_free(taken, taken_size);

  bool *stays = memset(mos_alloc(middle), 0, middle);
  mark_staying(source, middle, stays);
  // Items that aren't in their place yet are missing from the list, so that looking for the next node skips them.
  uint32_t old_room = each->room;
  *each = (mos_each){NULL, 0, 0, from, repeated};
  make_room(each, count);
  memset(each->items, 0, count * sizeof *each->items);
  each->count = count;
  for (uint32_t i = 0; i < start; i++) each->items[i] = old[i];
  for (uint32_t i = 0; i < middle; i++)
    if (stays[i]) (each->items[start + i] = old[source[i]])->index = from + start + i;
  for (uint32_t i = 0; i < same_end; i++) (each->items[end + i] = old[old_end + i])->index = from + end + i;

  for (uint32_t i = 0; i < middle;) {
    if (stays[i]) {
      i++;
      continue;
    }
    // Several in a row go before the same node.
    uint32_t stop = i + 1;
    while (stop < middle && !stays[stop]) stop++;
    mos_node before = mos_each_at(each, from + start + stop);
    if (!before) before = mos_node_after(up, pos);
    for (; i < stop; i++) {
      mos_frame *f;
      if (source[i] == UINT32_MAX) {
        f = kind->make(cx, from + start + i, before);
        f->hash = m.hashes[i];
      } else {
        f = old[source[i]];
        move_item(f, before);
      }
      f->index = from + start + i;
      each->items[start + i] = f;
    }
  }
  for (uint32_t i = 0; i < count; i++)
    if (i < start || i >= end || source[i - start] != UINT32_MAX) set_item(each, kind, cx, i, up, pos);
  mos_free(stays, middle);
  mos_free(source, middle * 2 * sizeof *source);
  mos_free(old, old_room * sizeof *old);
}

#if defined(MOS_DEVELOP)
static void say_repeated(mos_at at) {
  mos_warned("view.duplicate_key", "two items of a `for` have the same key", at ? mos_program->files[at >> 20] : NULL, at & 0xFFFFF);
}
static void find_repeated(const mos_each *each, const mos_each_kind *kind, void *cx) {
  uint32_t mask = 15;
  while (mask < each->count * 2) mask = mask * 2 + 1;
  size_t size = ((size_t)mask + 1) * sizeof(uint32_t);
  uint32_t *table = memset(mos_alloc(size), 0, size);
  for (uint32_t i = 0; i < each->count; i++) {
    uint32_t hash = each->items[i]->hash, at = hash & mask;
    for (; table[at]; at = (at + 1) & mask) {
      mos_frame *other = each->items[table[at] - 1];
      if (other->hash != hash || !kind->same(cx, each->from + i, other)) continue;
      say_repeated(kind->at);
      mos_free(table, size);
      return;
    }
    table[at] = i + 1;
  }
  mos_free(table, size);
}
#endif

void mos_each_update(mos_each *each, const mos_each_kind *kind, void *cx, uint32_t count, mos_frame *up, uint32_t pos) {
  update_each(each, kind, cx, count, up, pos);
#if defined(MOS_DEVELOP)
  if (kind->hash) find_repeated(each, kind, cx);
#endif
}

// Lazy containers -----------------------------------------------------------------------------------------------------

static void show_part(mos_lazy *lazy, const mos_each_kind *kind, void *cx, uint32_t from, uint32_t to, mos_frame *up, uint32_t pos) {
  mos_each *each = &lazy->each;
  if (to > lazy->count) to = lazy->count;
  if (from > to) from = to;
  if (from != each->from && !kind->hash) {
    // Without keys the items that exist are known by their numbers.
    uint32_t end = each->from + each->count, first = from > each->from ? from : each->from, last = to < end ? to : end;
    if (first > last) first = last = end;
    for (uint32_t i = end; i-- > last;) mos_frame_remove(each->items[i - each->from], true);
    for (uint32_t i = first; i-- > each->from;) mos_frame_remove(each->items[i - each->from], true);
    if (each->items) memmove(each->items, each->items + (first - each->from), (last - first) * sizeof *each->items);
    each->count = last - first;
    if (each->count && first > from) { // makes those before them
      uint32_t more = first - from, kept = each->count;
      make_room(each, kept + more);
      memmove(each->items + more, each->items, kept * sizeof *each->items);
      memset(each->items, 0, more * sizeof *each->items);
      each->count = kept + more, each->from = from;
      mos_node before = mos_each_at(each, first);
      if (!before) before = mos_node_after(up, pos);
      for (uint32_t i = 0; i < more; i++) (each->items[i] = kind->make(cx, from + i, before))->index = from + i;
    }
  }
  each->from = from;
  mos_each_update(each, kind, cx, to - from, up, pos);
}

void mos_lazy_ask(mos_lazy *lazy, const mos_each_kind *kind, void *cx, uint32_t from, uint32_t to, mos_frame *up, uint32_t pos) {
  show_part(lazy, kind, cx, from, to, up, pos);
}

void mos_lazy_update(mos_lazy *lazy, const mos_each_kind *kind, void *cx, uint32_t count, mos_frame *up, uint32_t pos, mos_node node) {
  uint32_t old_count = lazy->count, least = old_count < count ? old_count : count, start = 0, end = 0;
  uint32_t from = lazy->each.from, to = from + lazy->each.count;
  if (kind->hash) {
    // What was put in or taken out in one place, so that the library keeps its picture of the rest. Hashes are enough for that.
    uint32_t *hashes = count ? mos_alloc(count * sizeof *hashes) : NULL, *old = lazy->hashes;
    for (uint32_t i = 0; i < count; i++) hashes[i] = kind->hash(cx, i);
    while (start < least && old[start] == hashes[start]) start++;
    while (end < least - start && old[old_count - 1 - end] == hashes[count - 1 - end]) end++;
    if (old) mos_free(old, old_count * sizeof *old);
    lazy->hashes = hashes;
    uint32_t taken = old_count - start - end, put = count - start - end;
    if (taken || put) mos_node_splice(node, start, taken, put);
    // Those after it still exist, in other places.
    if (start + taken < to || start + taken <= from) {
      from = start + taken <= from ? from + put - taken : start + put < from ? start + put : from;
      to = to + put - taken;
    }
  } else if (count != old_count) {
    mos_node_splice(node, least, old_count - least, count - least);
  }
  lazy->count = count;
  show_part(lazy, kind, cx, from, to, up, pos);
  // One that has the focus is found by its number, and may have another place now.
  mos_node_exist(node, lazy->each.from, lazy->each.from + lazy->each.count);
}

void mos_lazy_remove(mos_lazy *lazy, bool nodes) {
  mos_each_remove(&lazy->each, nodes);
  if (lazy->hashes) mos_free(lazy->hashes, lazy->count * sizeof *lazy->hashes);
  lazy->hashes = NULL, lazy->count = 0;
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

void mos_each_changed(mos_each *each, uint32_t dirty, mos_frame *up, uint32_t pos) {
  for (uint32_t i = 0; i < each->count; i++) {
    walk_to(up, pos, each->from + i);
    each->items[i]->dirty |= dirty;
    mos_frame_update(each->items[i]);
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
    if (f->flags & MOS_FRAME_REMOVED || !(dirty & ~f->dirty)) continue;
    news = true;
    if (!(f->flags & MOS_FRAME_QUEUED)) mos_queue(f);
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
