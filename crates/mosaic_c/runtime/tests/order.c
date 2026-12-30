// Programs of spec/model/scenarios, translated by hand in the way that a compiler would do it. What they print must be what the specification
// says. `order 0` runs the first one, and so on; `order N` prints "end" when there are no more. What is only printed is a string of C here.
#include <stdarg.h>

#include "test.h"

static void say(const char *format, ...) {
  va_list args;
  va_start(args, format);
  vprintf(format, args);
  va_end(args);
  printf("\n");
}

static mos_style plain;
static mos_node box_new(mos_node parent, mos_node before) { return mos_node_new(parent, before, MOS_NODE_BOX, &plain); }

static mos_frame *main_frame; // of the program that runs

// What a click on the n-th button does.
static mos_node buttons[4];
static mos_handler handlers[4];
static uint32_t button_count;
static void button_new(mos_node parent, bool (*click)(void *cx, const void *data), void *cx) {
  mos_node n = box_new(parent, 0);
  handlers[button_count] = (mos_handler){MOS_ON_CLICK, click};
  mos_node_on(n, &handlers[button_count], 1, cx);
  buttons[button_count++] = n;
}
static void click(uint32_t button) { fake_send(buttons[button], MOS_ON_CLICK, NULL); }

// async func … {
//   print(starts)
//   defer print(ends)
//   await clock.sleep(ms)
//   print(done)
// }
typedef struct {
  mos_task task;
  const char *name, *ends, *done;
} nap;
static bool nap_run(mos_task *task) {
  nap *f = (nap *)task;
  if (task->state == 1) {
    if (f->done) say("%s%s", f->name, f->done);
    if (f->ends) say("%s%s", f->name, f->ends);
  }
  return true;
}
static void nap_cancel(mos_task *task) {
  nap *f = (nap *)task;
  if (f->ends) say("%s%s", f->name, f->ends);
}
static const mos_task_kind nap_kind = {sizeof(nap), 0, 0, nap_run, nap_cancel, NULL};
static mos_task *nap_new(const char *name, const char *starts, const char *ends, const char *done, double ms) {
  nap f = {.task = {.kind = &nap_kind, .order = ++mos_task_order}, .name = name, .ends = ends, .done = done};
  if (starts) say("%s%s", name, starts);
  mos_wait_start(&f.task, 1);
  mos_wait_for(&f.task, 0, 0, mos_sleep(ms));
  return mos_task_wait(&f.task);
}

// order_of_making_and_removing ----------------------------------------------------------------------------------------

typedef struct Part {
  mos_inst inst;
  const char *name;
  mos_view children;
  bool loads;
  mos_run loaded_run;
  mos_slot slot;
  mos_node text;
} Part;
typedef struct Part_mount { mos_task task; Part *self; } Part_mount;
static bool Part_mount_run(mos_task *task) {
  say("%s: mount", ((Part_mount *)task)->self->name);
  return mos_rest(task, 1);
}
static void Part_mount_cancel(mos_task *task) {
  Part *self = ((Part_mount *)task)->self;
  say("%s: second defer", self->name);
  say("%s: first defer", self->name);
}
static const mos_task_kind Part_mount_kind = {sizeof(Part_mount), 0, 0, Part_mount_run, Part_mount_cancel, NULL};
static void Part_mounted(mos_frame *f) {
  Part *self = (Part *)f;
  Part_mount one = {.task = {.kind = &Part_mount_kind}, .self = self};
  mos_task_own(&self->inst, mos_task_go(&one.task));
  mos_task_own(&self->inst, nap_new(self->name, ": task starts", ": task ends", NULL, 1000));
}
static bool Part_text_appear(void *cx, const void *data) {
  MOS_UNUSED(data);
  say("%s: appear", ((Part *)cx)->name);
  return true;
}
static void Part_remove(mos_frame *f) { mos_slot_remove(&((Part *)f)->slot, false); }
static void Part_disappear(mos_frame *f) {
  say("%s: disappear", ((Part *)f)->name);
  say("%s: column disappears", ((Part *)f)->name);
}
static bool Part_fetch(mos_inst *i) {
  Part *self = (Part *)i;
  if (!self->loads) return false;
  self->loads = false;
  mos_run_go(&self->loaded_run, i, nap_new(self->name, ": load starts", ": load ends", NULL, 1000), NULL);
  return true;
}
static void Part_drop(mos_frame *f) { mos_view_drop(((Part *)f)->children); }
static mos_node Part_at(mos_frame *f, uint32_t pos, uint32_t index) { return MOS_UNUSED(index), pos == 2 ? ((Part *)f)->text : MOS_END; }
static const mos_kind Part_kind = {.size = sizeof(Part), .mounted = Part_mounted, .remove = Part_remove, .disappear = Part_disappear, .fetch = Part_fetch, .drop = Part_drop, .at = Part_at};
static Part *Part_new(mos_frame *up, uint32_t pos, mos_node parent, mos_node before, const char *name, mos_view children) {
  Part *self = mos_frame_new(&Part_kind, MOS_FRAME_INST, up, pos, parent);
  mos_frame *f = &self->inst.frame;
  self->name = name, self->children = children;
  say("%s: state", name);
  self->loads = true, mos_loads_new(&self->inst);
  f->root = box_new(parent, before);
  mos_slot_show(&self->slot, self->children, f, 1, f->root, 0);
  self->text = box_new(f->root, 0);
  mos_appear(f, 3, Part_text_appear, f, NULL);
  return self;
}

typedef struct A_App {
  mos_inst inst;
  bool open;
  mos_shows shows;
  Part *outer;
} A_App;
typedef struct A_block {
  mos_shown shown;
  Part *a, *b;
  mos_node text;
} A_block;
static mos_node A_block_at(mos_frame *f, uint32_t pos, uint32_t index) { return MOS_UNUSED(f), MOS_UNUSED(index), MOS_UNUSED(pos), MOS_END; }
static void A_block_nodes(mos_frame *f, void (*each)(mos_node)) { MOS_UNUSED(f), MOS_UNUSED(each); }
static bool A_text_disappear(void *cx, const void *data) { return MOS_UNUSED(cx), MOS_UNUSED(data), say("text: disappear"), true; }
static void A_block_if_remove(A_block *b, bool nodes) {
  if (!b->text) return;
  if (nodes) mos_node_remove(b->text);
  b->text = 0;
  mos_frame_remove(&b->b->inst.frame, nodes), b->b = NULL;
  mos_ending(&b->shown.block.frame, A_text_disappear);
}
static void A_block_update(mos_frame *f, uint32_t dirty) {
  A_block *b = (A_block *)f;
  A_App *self = b->shown.block.self;
  MOS_UNUSED(dirty);
  mos_walk(f, 2);
  if (!self->open) A_block_if_remove(b, true);
  if (self->open && !b->text) {
    mos_node before = mos_node_after(f, 2);
    b->text = box_new(f->parent, before);
    b->b = Part_new(f, 4, f->parent, before, "b", MOS_NO_VIEW);
  }
}
static void A_block_remove(mos_frame *f) {
  A_block *b = (A_block *)f;
  mos_shown_unlink(&b->shown);
  A_block_if_remove(b, false);
  mos_frame_remove(&b->a->inst.frame, false);
}
static void A_block_drop(mos_frame *f) { mos_shown_drop((mos_shown *)f); }
static const mos_kind A_block_kind = {.size = sizeof(A_block), .update = A_block_update, .remove = A_block_remove, .drop = A_block_drop, .at = A_block_at, .nodes = A_block_nodes};
static mos_frame *A_block_make(void *of, mos_frame *up, uint32_t pos, mos_node parent, mos_node before);
static const mos_view_kind A_block_view = {mos_view_free, A_block_make, mos_view_same, mos_frame_visit};
static mos_frame *A_block_make(void *of, mos_frame *up, uint32_t pos, mos_node parent, mos_node before) {
  A_App *self = of;
  A_block *b = mos_shown_new(&A_block_kind, (mos_view){&A_block_view, of}, self, &self->shows, up, pos, parent);
  b->a = Part_new(&b->shown.block.frame, 1, parent, before, "a", MOS_NO_VIEW);
  A_block_update(&b->shown.block.frame, UINT32_MAX);
  return &b->shown.block.frame;
}
static mos_node A_App_at(mos_frame *f, uint32_t pos, uint32_t index) { return MOS_UNUSED(f), MOS_UNUSED(index), pos == 2 ? 0 : MOS_END; }
static void A_App_update(mos_frame *f, uint32_t dirty) {
  A_App *self = (A_App *)f;
  mos_shows_changed(&self->shows, dirty);
  mos_walk(f, 1);
  if (!self->open && self->outer) mos_frame_remove(&self->outer->inst.frame, true), self->outer = NULL;
  if (self->open && !self->outer) self->outer = Part_new(f, 3, f->root, mos_node_after(f, 1), "outer", (mos_view){&A_block_view, mos_frame_keep(f)});
}
static void A_App_remove(mos_frame *f) {
  if (((A_App *)f)->outer) mos_frame_remove(&((A_App *)f)->outer->inst.frame, false);
}
static bool A_close(void *cx, const void *data) {
  A_App *self = cx;
  MOS_UNUSED(data);
  self->open = false;
  mos_changed(&self->inst, 1, 0);
  return true;
}
static const mos_kind A_App_kind = {.size = sizeof(A_App), .update = A_App_update, .remove = A_App_remove, .at = A_App_at};
static mos_frame *A_open(mos_node parent) {
  A_App *self = mos_frame_new(&A_App_kind, MOS_FRAME_INST, NULL, 0, parent);
  mos_frame *f = &self->inst.frame;
  self->open = true;
  f->root = box_new(parent, 0);
  button_new(f->root, A_close, self);
  A_App_update(f, UINT32_MAX);
  return f;
}
static void A_test(void) {
  say("--");
  click(0);
}

// disappearing_changes_what_comes_later -------------------------------------------------------------------------------

typedef struct Noisy { mos_inst inst; } Noisy;
static const mos_kind Noisy_kind = {.size = sizeof(Noisy)};
static Noisy *Noisy_new(mos_frame *up, uint32_t pos, mos_node parent, mos_node before, const char *made) {
  Noisy *self = mos_frame_new(&Noisy_kind, MOS_FRAME_INST, up, pos, parent);
  say("%s", made);
  self->inst.frame.root = box_new(parent, before);
  return self;
}

typedef struct B_App {
  mos_inst inst;
  bool open;
  int32_t n;
  mos_node old;
  Noisy *first, *second;
} B_App;
enum { B_OPEN = 1, B_N = 2 };
static mos_node B_App_at(mos_frame *f, uint32_t pos, uint32_t index) {
  B_App *self = (B_App *)f;
  mos_node n;
  MOS_UNUSED(index);
  switch (pos) {
    case 2:
      if ((n = mos_node_first((mos_frame *)self->first))) return n;
      MOS_FALLTHROUGH;
    case 4:
      if ((n = mos_node_first((mos_frame *)self->second))) return n;
      MOS_FALLTHROUGH;
    case 7: return 0;
  }
  return MOS_END;
}
static bool B_old_disappear(void *cx, const void *data) {
  B_App *self = cx;
  MOS_UNUSED(data);
  self->n = 1, mos_changed(&self->inst, B_N, 0);
  return true;
}
static void B_App_update(mos_frame *f, uint32_t dirty) {
  B_App *self = (B_App *)f;
  if (dirty & B_OPEN) {
    mos_walk(f, 1);
    if (self->open && !self->old) self->old = box_new(f->root, mos_node_after(f, 1));
    if (!self->open && self->old) {
      mos_node_remove(self->old), self->old = 0;
      mos_ending(f, B_old_disappear);
    }
  }
  if (dirty & B_N) {
    mos_walk(f, 3);
    if (self->n > 0 && !self->first) self->first = Noisy_new(f, 5, f->root, mos_node_after(f, 3), "make first");
  }
  if (dirty & B_OPEN) {
    mos_walk(f, 6);
    if (!self->open && !self->second) self->second = Noisy_new(f, 8, f->root, mos_node_after(f, 6), "make second");
  }
}
static void B_App_remove(mos_frame *f) { mos_frame_remove((mos_frame *)((B_App *)f)->second, false), mos_frame_remove((mos_frame *)((B_App *)f)->first, false); }
static bool B_close(void *cx, const void *data) {
  B_App *self = cx;
  MOS_UNUSED(data);
  self->open = false;
  mos_changed(&self->inst, B_OPEN, 0);
  return true;
}
static const mos_kind B_App_kind = {.size = sizeof(B_App), .update = B_App_update, .remove = B_App_remove, .at = B_App_at};
static mos_frame *B_open(mos_node parent) {
  B_App *self = mos_frame_new(&B_App_kind, MOS_FRAME_INST, NULL, 0, parent);
  mos_frame *f = &self->inst.frame;
  self->open = true;
  f->root = box_new(parent, 0);
  button_new(f->root, B_close, self);
  B_App_update(f, UINT32_MAX);
  return f;
}
static void B_test(void) { click(0); }

// children_of_something_that_closes -----------------------------------------------------------------------------------

typedef struct Panel {
  mos_inst inst;
  bool open, shown;
  mos_view children;
  mos_slot slot;
} Panel;
static mos_node Panel_at(mos_frame *f, uint32_t pos, uint32_t index) { return MOS_UNUSED(f), MOS_UNUSED(index), pos == 2 || pos == 4 ? 0 : MOS_END; }
static void Panel_update(mos_frame *f, uint32_t dirty) {
  Panel *self = (Panel *)f;
  MOS_UNUSED(dirty);
  mos_walk(f, 1);
  if (self->open != self->shown) {
    self->shown = self->open;
    if (self->open) mos_slot_show(&self->slot, self->children, f, 3, f->root, mos_node_after(f, 3));
    else mos_slot_remove(&self->slot, true);
  }
}
static void Panel_remove(mos_frame *f) { mos_slot_remove(&((Panel *)f)->slot, false); }
static void Panel_drop(mos_frame *f) { mos_view_drop(((Panel *)f)->children); }
static const mos_kind Panel_kind = {.size = sizeof(Panel), .update = Panel_update, .remove = Panel_remove, .drop = Panel_drop, .at = Panel_at};

typedef struct C_App {
  mos_inst inst;
  bool open, more;
  mos_shows shows;
  Panel *panel;
} C_App;
enum { C_OPEN = 1, C_MORE = 2 };
typedef struct C_block {
  mos_shown shown;
  mos_node inside;
  Noisy *noisy;
} C_block;
static mos_node C_block_at(mos_frame *f, uint32_t pos, uint32_t index) { return MOS_UNUSED(index), pos == 0 ? ((C_block *)f)->inside : MOS_END; }
static void C_block_nodes(mos_frame *f, void (*each)(mos_node)) {
  each(((C_block *)f)->inside);
  if (((C_block *)f)->noisy) each(((C_block *)f)->noisy->inst.frame.root);
}
static void C_block_update(mos_frame *f, uint32_t dirty) {
  C_block *b = (C_block *)f;
  C_App *self = b->shown.block.self;
  if (!(dirty & C_MORE)) return;
  mos_walk(f, 1);
  if (self->more && !b->noisy) b->noisy = Noisy_new(f, 3, f->parent, mos_node_after(f, 1), "made");
}
static void C_block_remove(mos_frame *f) {
  mos_shown_unlink((mos_shown *)f);
  mos_frame_remove((mos_frame *)((C_block *)f)->noisy, false);
}
static const mos_kind C_block_kind = {.size = sizeof(C_block), .update = C_block_update, .remove = C_block_remove, .drop = A_block_drop, .at = C_block_at, .nodes = C_block_nodes};
static mos_frame *C_block_make(void *of, mos_frame *up, uint32_t pos, mos_node parent, mos_node before);
static const mos_view_kind C_block_view = {mos_view_free, C_block_make, mos_view_same, mos_frame_visit};
static mos_frame *C_block_make(void *of, mos_frame *up, uint32_t pos, mos_node parent, mos_node before) {
  C_App *self = of;
  C_block *b = mos_shown_new(&C_block_kind, (mos_view){&C_block_view, of}, self, &self->shows, up, pos, parent);
  b->inside = box_new(parent, before);
  C_block_update(&b->shown.block.frame, UINT32_MAX);
  return &b->shown.block.frame;
}
static void C_App_update(mos_frame *f, uint32_t dirty) {
  C_App *self = (C_App *)f;
  mos_shows_changed(&self->shows, dirty);
  if (dirty & C_OPEN) {
    mos_walk(f, 1);
    if (self->open != self->panel->open) self->panel->open = self->open, mos_props_changed(&self->panel->inst, 1, 0);
    mos_frame_update(&self->panel->inst.frame);
  }
}
static void C_App_remove(mos_frame *f) { mos_frame_remove(&((C_App *)f)->panel->inst.frame, false); }
static bool C_both(void *cx, const void *data) {
  C_App *self = cx;
  MOS_UNUSED(data);
  self->open = false, self->more = true;
  mos_changed(&self->inst, C_OPEN | C_MORE, 0);
  return true;
}
static bool C_reopen(void *cx, const void *data) {
  C_App *self = cx;
  MOS_UNUSED(data);
  self->open = true;
  mos_changed(&self->inst, C_OPEN, 0);
  return true;
}
static const mos_kind C_App_kind = {.size = sizeof(C_App), .update = C_App_update, .remove = C_App_remove};
static mos_frame *C_open(mos_node parent) {
  C_App *self = mos_frame_new(&C_App_kind, MOS_FRAME_INST, NULL, 0, parent);
  mos_frame *f = &self->inst.frame;
  self->open = true;
  f->root = box_new(parent, 0);
  button_new(f->root, C_both, self), button_new(f->root, C_reopen, self);
  Panel *panel = self->panel = mos_frame_new(&Panel_kind, MOS_FRAME_INST, f, 1, f->root);
  panel->open = true, panel->children = (mos_view){&C_block_view, mos_frame_keep(f)};
  panel->inst.frame.root = box_new(f->root, 0);
  Panel_update(&panel->inst.frame, UINT32_MAX);
  return f;
}
static void C_test(void) {
  click(0);
  say("--");
  click(1);
}

// items_of_a_list -----------------------------------------------------------------------------------------------------

typedef struct Item {
  mos_inst inst;
  char name;
  int32_t at, at_seen;
} Item;
static bool Item_watch(mos_inst *i) {
  Item *self = (Item *)i;
  if (self->at == self->at_seen) return false;
  self->at_seen = self->at;
  say("%c is at %d", self->name, (int)self->at);
  return true;
}
static void Item_disappear(mos_frame *f) { say("remove %c", ((Item *)f)->name); }
static const mos_kind Item_kind = {.size = sizeof(Item), .watch = Item_watch, .disappear = Item_disappear};

typedef struct D_App {
  mos_inst inst;
  const char *names;
  mos_each each;
} D_App;
typedef struct D_item {
  mos_block block;
  Item *item;
} D_item;
static uint32_t D_hash(void *cx, uint32_t i) { return mos_hash_u32((uint32_t)((D_App *)cx)->names[i]); }
static bool D_same(void *cx, uint32_t i, mos_frame *f) { return ((D_App *)cx)->names[i] == ((D_item *)f)->item->name; }
static void D_item_remove(mos_frame *f) { mos_frame_remove(&((D_item *)f)->item->inst.frame, false); }
static const mos_kind D_item_kind = {.size = sizeof(D_item), .remove = D_item_remove};
static mos_frame *D_make(void *cx, uint32_t i, mos_node before) {
  D_App *self = cx;
  D_item *b = mos_item_new(&D_item_kind, &self->inst.frame, 1, self->inst.frame.root, self, i);
  b->item = mos_frame_new(&Item_kind, MOS_FRAME_INST, &b->block.frame, 0, self->inst.frame.root);
  b->item->name = self->names[i], b->item->at = b->item->at_seen = (int32_t)i;
  say("make %c", b->item->name);
  b->block.frame.root = b->item->inst.frame.root = box_new(self->inst.frame.root, before);
  return &b->block.frame;
}
static void D_set(void *cx, uint32_t i, mos_frame *f) {
  Item *item = ((D_item *)f)->item;
  MOS_UNUSED(cx);
  if (item->at != (int32_t)i) item->at = (int32_t)i, mos_props_changed(&item->inst, 1, 0);
  mos_frame_update(&item->inst.frame);
}
static const mos_each_kind D_each = {D_hash, D_same, D_make, D_set, 0};
static mos_node D_App_at(mos_frame *f, uint32_t pos, uint32_t index) {
  if (pos == 1) return mos_each_at(&((D_App *)f)->each, index);
  return pos == 2 ? 0 : MOS_END;
}
static void D_App_update(mos_frame *f, uint32_t dirty) {
  D_App *self = (D_App *)f;
  MOS_UNUSED(dirty);
  mos_walk(f, 1);
  mos_each_update(&self->each, &D_each, self, 4, f, 1);
}
static void D_App_remove(mos_frame *f) { mos_each_remove(&((D_App *)f)->each, false); }
static bool D_change(void *cx, const void *data) {
  D_App *self = cx;
  MOS_UNUSED(data);
  self->names = "edbf";
  mos_changed(&self->inst, 1, 0);
  return true;
}
static const mos_kind D_App_kind = {.size = sizeof(D_App), .update = D_App_update, .remove = D_App_remove, .at = D_App_at};
static mos_frame *D_open(mos_node parent) {
  D_App *self = mos_frame_new(&D_App_kind, MOS_FRAME_INST, NULL, 0, parent);
  mos_frame *f = &self->inst.frame;
  self->names = "abcd";
  f->root = box_new(parent, 0);
  button_new(f->root, D_change, self);
  D_App_update(f, UINT32_MAX);
  return f;
}

// the_end_of_the_program ----------------------------------------------------------------------------------------------

typedef struct store { mos_inst inst; } store;
static const mos_kind store_kind = {.size = sizeof(store)};
static store *the_store;
static store *store_use(void) {
  if (!the_store) {
    the_store = mos_frame_new(&store_kind, MOS_FRAME_INST, NULL, 0, 0);
    mos_global_add(&the_store->inst, &the_store);
  }
  return the_store;
}

typedef struct E_App {
  mos_inst inst;
  store *store;
} E_App;
static bool E_mount_run(mos_task *task) { return mos_rest(task, 1); }
static void E_mount_cancel(mos_task *task) { MOS_UNUSED(task), say("window: defer of mount"); }
static const mos_task_kind E_mount_kind = {sizeof(mos_task), 0, 0, E_mount_run, E_mount_cancel, NULL};
static void E_mounted(mos_frame *f) {
  E_App *self = (E_App *)f;
  mos_task one = {.kind = &E_mount_kind};
  mos_task_own(&self->inst, mos_task_go(&one));
  mos_task_own(&self->store->inst, nap_new("", NULL, "service ends", NULL, 1000));
  mos_task_own(&self->inst, nap_new("", NULL, "window ends", NULL, 1000));
}
static void E_disappear(mos_frame *f) { MOS_UNUSED(f), say("window: disappear"); }
static void E_drop(mos_frame *f) { mos_frame_drop(&((E_App *)f)->store->inst.frame); }
static const mos_kind E_App_kind = {.size = sizeof(E_App), .mounted = E_mounted, .disappear = E_disappear, .drop = E_drop};
static mos_frame *E_open(mos_node parent) {
  E_App *self = mos_frame_new(&E_App_kind, MOS_FRAME_INST, NULL, 0, parent);
  self->store = mos_frame_keep(&store_use()->inst.frame);
  self->inst.frame.root = box_new(parent, 0);
  return &self->inst.frame;
}

// cancel_from_the_inside_out ------------------------------------------------------------------------------------------

typedef struct F_App {
  mos_inst inst;
  int32_t length, length_seen; // of `query`
  mos_run watch_1;
} F_App;
typedef struct F_search { mos_task task; } F_search;
static bool F_search_run(mos_task *task) {
  switch (task->state) {
    case 0:
      mos_wait_start(task, 1);
      mos_wait_for(task, 0, 0, nap_new("left", " waits", " ends", " is done", 1000));
      mos_wait_for(task, 1, 0, nap_new("right", " waits", " ends", " is done", 1000));
      if (task->waiting) return false;
      MOS_FALLTHROUGH;
    case 1:
      say("second defer");
      say("first defer");
  }
  return true;
}
static void F_search_cancel(mos_task *task) { MOS_UNUSED(task), say("second defer"), say("first defer"); }
static const mos_task_kind F_search_kind = {sizeof(F_search), 0, 0, F_search_run, F_search_cancel, NULL};
static bool F_watch(mos_inst *i) {
  F_App *self = (F_App *)i;
  if (self->length == self->length_seen) return false;
  self->length_seen = self->length;
  mos_run_stop(&self->watch_1);
  say("search %.*s", (int)self->length, "rrrr");
  F_search f = {.task = {.kind = &F_search_kind}};
  mos_run_go(&self->watch_1, i, mos_task_go(&f.task), NULL);
  return true;
}
static bool F_type(void *cx, const void *data) {
  F_App *self = cx;
  MOS_UNUSED(data);
  self->length++;
  mos_changed(&self->inst, 1, 0);
  return true;
}
static const mos_kind F_App_kind = {.size = sizeof(F_App), .watch = F_watch};
static mos_frame *F_open(mos_node parent) {
  F_App *self = mos_frame_new(&F_App_kind, MOS_FRAME_INST, NULL, 0, parent);
  self->inst.frame.root = box_new(parent, 0);
  button_new(self->inst.frame.root, F_type, self);
  return &self->inst.frame;
}
static void F_test(void) {
  click(0);
  fake_wait(500);
  click(0);
  fake_wait(1000);
}

// tasks_of_the_removed ------------------------------------------------------------------------------------------------

typedef struct G_App {
  mos_inst inst;
  bool open;
  E_App *editor;
} G_App;
typedef struct G_both { mos_task task; } G_both;
static bool G_both_run(mos_task *task) {
  if (task->state == 0) {
    mos_wait_start(task, 1);
    mos_wait_for(task, 0, 0, nap_new("one", " starts", " ends", " is saved", 100));
    mos_wait_for(task, 1, 0, nap_new("two", " starts", " ends", " is saved", 100));
    if (task->waiting) return false;
  }
  say("both end");
  return true;
}
static void G_both_cancel(mos_task *task) { MOS_UNUSED(task), say("both end"); }
static const mos_task_kind G_both_kind = {sizeof(G_both), 0, 0, G_both_run, G_both_cancel, NULL};
static void G_Editor_disappear(mos_frame *f) {
  E_App *self = (E_App *)f;
  say("noted");
  mos_task_own(&self->inst, nap_new("the draft", " starts", " ends", " is saved", 100));
  G_both both = {.task = {.kind = &G_both_kind}};
  mos_task_own(&self->inst, mos_task_go(&both.task));
  mos_task_own(&self->store->inst, nap_new("the copy", " starts", " ends", " is saved", 100));
}
static const mos_kind G_Editor_kind = {.size = sizeof(E_App), .disappear = G_Editor_disappear, .drop = E_drop};
static void G_App_update(mos_frame *f, uint32_t dirty) {
  G_App *self = (G_App *)f;
  MOS_UNUSED(dirty);
  mos_walk(f, 1);
  if (!self->open && self->editor) mos_frame_remove(&self->editor->inst.frame, true), self->editor = NULL;
}
static bool G_close(void *cx, const void *data) {
  G_App *self = cx;
  MOS_UNUSED(data);
  self->open = false;
  mos_changed(&self->inst, 1, 0);
  return true;
}
static void G_App_remove(mos_frame *f) { mos_frame_remove((mos_frame *)((G_App *)f)->editor, false); }
static const mos_kind G_App_kind = {.size = sizeof(G_App), .update = G_App_update, .remove = G_App_remove};
static mos_frame *G_open(mos_node parent) {
  G_App *self = mos_frame_new(&G_App_kind, MOS_FRAME_INST, NULL, 0, parent);
  mos_frame *f = &self->inst.frame;
  self->open = true;
  f->root = box_new(parent, 0);
  button_new(f->root, G_close, self);
  self->editor = mos_frame_new(&G_Editor_kind, MOS_FRAME_INST, f, 3, f->root);
  self->editor->store = mos_frame_keep(&store_use()->inst.frame);
  self->editor->inst.frame.root = box_new(f->root, 0);
  return f;
}
static void G_test(void) {
  click(0);
  fake_wait(100);
}

// two_awaits_in_one_turn ----------------------------------------------------------------------------------------------

static const mos_type plain_i32 = {sizeof(int32_t), NULL, NULL};
typedef struct H_load { mos_task task; int32_t result; } H_load;
static bool H_load_run(mos_task *task) {
  switch (task->state) {
    case 0:
      mos_wait_start(task, 1);
      mos_wait_for(task, 0, 0, mos_sleep(100));
      if (task->waiting) return false;
      MOS_FALLTHROUGH;
    case 1:
      say("loaded");
      ((H_load *)task)->result = 7;
  }
  return true;
}
static const mos_task_kind H_load_kind = {sizeof(H_load), offsetof(H_load, result), sizeof(int32_t), H_load_run, NULL, NULL};

typedef struct H_wait { mos_task task; int32_t result; mos_handle t; const char *name; int32_t value; } H_wait;
static bool H_wait_run(mos_task *task) {
  H_wait *f = (H_wait *)task;
  switch (task->state) {
    case 0:
      mos_wait_start(task, 1);
      mos_wait_for(task, 0, offsetof(H_wait, value), mos_handle_wait(f->t, &f->value));
      if (task->waiting) return false;
      MOS_FALLTHROUGH;
    case 1:
      say("%s has %d", f->name, (int)f->value);
      f->result = f->value;
      mos_handle_drop(f->t);
  }
  return true;
}
static void H_wait_cancel(mos_task *task) { mos_handle_drop(((H_wait *)task)->t); }
static const mos_task_kind H_wait_kind = {sizeof(H_wait), offsetof(H_wait, result), sizeof(int32_t), H_wait_run, H_wait_cancel, NULL};
static mos_task *H_wait_new(mos_handle t, const char *name, int32_t *result) {
  H_wait f = {.task = {.kind = &H_wait_kind}, .t = mos_handle_keep(t), .name = name};
  mos_task *call = mos_task_go(&f.task);
  if (!call) *result = f.result;
  return call;
}

typedef struct H_click { mos_task task; mos_inst *self; mos_handle t; int32_t a, b, again; } H_click;
static bool H_click_run(mos_task *task) {
  H_click *f = (H_click *)task;
  switch (task->state) {
    case 0: {
      H_load load = {.task = {.kind = &H_load_kind}};
      int32_t ignored;
      mos_task *call = mos_task_go(&load.task);
      f->t = mos_handle_new(f->self, call, &load.result, &plain_i32);
      mos_task_own(f->self, H_wait_new(f->t, "first", &ignored));
      mos_task_own(f->self, H_wait_new(f->t, "second", &ignored));
      mos_wait_start(task, 1);
      mos_wait_for(task, 0, offsetof(H_click, a), H_wait_new(f->t, "third", &f->a));
      mos_wait_for(task, 1, offsetof(H_click, b), H_wait_new(f->t, "fourth", &f->b));
      if (task->waiting) return false;
      MOS_FALLTHROUGH;
    }
    case 1:
      say("both: %d", (int)mos_add_i32(f->a, f->b, 0));
      mos_wait_start(task, 2);
      mos_wait_for(task, 0, offsetof(H_click, again), mos_handle_wait(f->t, &f->again));
      if (task->waiting) return false;
      MOS_FALLTHROUGH;
    case 2:
      say("again: %d", (int)f->again);
      mos_handle_drop(f->t);
  }
  return true;
}
static void H_click_cancel(mos_task *task) { mos_handle_drop(((H_click *)task)->t); }
static const mos_task_kind H_click_kind = {sizeof(H_click), 0, 0, H_click_run, H_click_cancel, NULL};
static bool H_go(void *cx, const void *data) {
  MOS_UNUSED(data);
  H_click f = {.task = {.kind = &H_click_kind}, .self = cx};
  mos_task_own(cx, mos_task_go(&f.task));
  return true;
}
static const mos_kind H_App_kind = {.size = sizeof(mos_inst)};
static mos_frame *H_open(mos_node parent) {
  mos_inst *self = mos_frame_new(&H_App_kind, MOS_FRAME_INST, NULL, 0, parent);
  self->frame.root = box_new(parent, 0);
  button_new(self->frame.root, H_go, self);
  return &self->frame;
}

// callback_after_the_end ----------------------------------------------------------------------------------------------

MOS_FN0(Fn_void, void)
static void nothing_call(const struct Fn_void_data *fn) { MOS_UNUSED(fn); }
static const struct Fn_void_data nothing = {MOS_FN_STATIC, nothing_call};

typedef struct notes { mos_inst inst; Fn_void run; } notes;
static void notes_drop(mos_frame *f) { Fn_void_drop(((notes *)f)->run); }
static void notes_visit(const void *f, mos_visitor *v) { mos_see_fn(v, &((const notes *)f)->run->head); }
static const mos_kind notes_kind = {.size = sizeof(notes), .drop = notes_drop, .visit = notes_visit};
static notes *the_notes;
static notes *notes_use(void) {
  if (!the_notes) {
    the_notes = mos_frame_new(&notes_kind, MOS_FRAME_INST, NULL, 0, 0);
    the_notes->run = (Fn_void)&nothing;
    mos_global_add(&the_notes->inst, &the_notes);
  }
  return the_notes;
}
static void notes_keep_run(notes *self, Fn_void run) {
  Fn_void old = self->run;
  self->run = Fn_void_keep(run);
  Fn_void_drop(old);
  mos_changed(&self->inst, 1, 0);
}
static void notes_call(notes *self) {
  Fn_void run = Fn_void_keep(self->run); // it may be replaced while it runs
  run->call(run);
  Fn_void_drop(run);
}

typedef struct I_Editor_events { void (*changed)(void *cx); } I_Editor_events;
typedef struct I_Editor {
  mos_inst inst;
  const I_Editor_events *on;
  void *cx;
  notes *notes;
  int32_t undone, undone_seen;
} I_Editor;
static void I_Editor_undo(I_Editor *self) {
  self->undone = mos_add_i32(self->undone, 1, 0);
  mos_changed(&self->inst, 1, 0);
  say("undone %d", (int)self->undone);
  if (self->on && self->on->changed) self->on->changed(self->cx);
  mos_task_own(&self->inst, nap_new("late", " starts", " ends", "never", 1));
}
// `undo` as a value: a closure that keeps its instance.
typedef struct I_undo_fn { struct Fn_void_data fn; I_Editor *self; } I_undo_fn;
static void I_undo_call(const struct Fn_void_data *fn) { I_Editor_undo(((const I_undo_fn *)fn)->self); }
static void I_undo_drop(void *fn) { mos_frame_drop(&((I_undo_fn *)fn)->self->inst.frame); }
static void I_undo_visit(const void *fn, mos_visitor *v) { mos_see(v, ((const I_undo_fn *)fn)->self, mos_frame_visit); }
static const mos_fn_kind I_undo_kind = {sizeof(I_undo_fn), I_undo_drop, I_undo_visit MOS_FN_MARK(NULL)};
static bool I_Editor_watch(mos_inst *i) {
  I_Editor *self = (I_Editor *)i;
  if (self->undone == self->undone_seen) return false;
  self->undone_seen = self->undone;
  say("never");
  return true;
}
static void I_Editor_mounted(mos_frame *f) {
  I_Editor *self = (I_Editor *)f;
  I_undo_fn undo = {{MOS_FN_OWNED(&I_undo_kind), I_undo_call}, mos_frame_keep(f)};
  Fn_void run = mos_fn_new(&undo.fn.head);
  notes_keep_run(self->notes, run);
  Fn_void_drop(run);
}
static void I_Editor_remove(mos_frame *f) { ((I_Editor *)f)->on = NULL; }
static void I_Editor_drop(mos_frame *f) { mos_frame_drop(&((I_Editor *)f)->notes->inst.frame); }
static void I_Editor_visit(const void *f, mos_visitor *v) { mos_see(v, ((const I_Editor *)f)->notes, mos_frame_visit); }
static const mos_kind I_Editor_kind = {.size = sizeof(I_Editor), .visit = I_Editor_visit, .watch = I_Editor_watch, .mounted = I_Editor_mounted, .remove = I_Editor_remove, .drop = I_Editor_drop};

typedef struct I_App {
  mos_inst inst;
  notes *notes;
  bool open;
  I_Editor *editor;
} I_App;
static void I_changed(void *cx) { MOS_UNUSED(cx), say("never"); }
static const I_Editor_events I_on = {I_changed};
static void I_App_update(mos_frame *f, uint32_t dirty) {
  I_App *self = (I_App *)f;
  MOS_UNUSED(dirty);
  mos_walk(f, 1);
  if (!self->open && self->editor) mos_frame_remove(&self->editor->inst.frame, true), self->editor = NULL;
}
static bool I_close(void *cx, const void *data) {
  I_App *self = cx;
  MOS_UNUSED(data);
  self->open = false;
  mos_changed(&self->inst, 1, 0);
  return true;
}
static bool I_undo(void *cx, const void *data) { return MOS_UNUSED(data), notes_call(((I_App *)cx)->notes), true; }
static void I_App_drop(mos_frame *f) { mos_frame_drop(&((I_App *)f)->notes->inst.frame); }
static const mos_kind I_App_kind = {.size = sizeof(I_App), .update = I_App_update, .drop = I_App_drop};
static mos_frame *I_open(mos_node parent) {
  I_App *self = mos_frame_new(&I_App_kind, MOS_FRAME_INST, NULL, 0, parent);
  mos_frame *f = &self->inst.frame;
  self->notes = mos_frame_keep(&notes_use()->inst.frame);
  self->open = true;
  f->root = box_new(parent, 0);
  button_new(f->root, I_close, self), button_new(f->root, I_undo, self);
  I_Editor *editor = self->editor = mos_frame_new(&I_Editor_kind, MOS_FRAME_INST, f, 3, f->root);
  editor->on = &I_on, editor->cx = self;
  editor->notes = mos_frame_keep(&notes_use()->inst.frame);
  editor->inst.frame.root = box_new(f->root, 0);
  return f;
}
static void I_test(void) {
  click(0), click(1), click(1);
  fake_wait(10);
}

// removed_while_another_is_ready --------------------------------------------------------------------------------------

typedef struct J_App {
  mos_inst inst;
  mos_handle wait; // the closure captures only this. Null is `none`
  mos_inst *item;
} J_App;
typedef struct J_mount { mos_task task; mos_handle t; } J_mount;
static bool J_mount_run(mos_task *task) {
  J_mount *f = (J_mount *)task;
  switch (task->state) {
    case 0:
      mos_wait_start(task, 1);
      mos_wait_for(task, 0, 0, mos_handle_wait(f->t, NULL));
      if (task->waiting) return false;
      MOS_FALLTHROUGH;
    case 1:
      say("the item goes on");
      mos_wait_start(task, 2);
      mos_wait_for(task, 0, 0, mos_sleep(100));
      if (task->waiting) return false;
      MOS_FALLTHROUGH;
    case 2:
      say("never");
      mos_handle_drop(f->t);
      say("the item ends");
  }
  return true;
}
static void J_mount_cancel(mos_task *task) { mos_handle_drop(((J_mount *)task)->t), say("the item ends"); }
static const mos_task_kind J_mount_kind = {sizeof(J_mount), 0, 0, J_mount_run, J_mount_cancel, NULL};
typedef struct J_close { mos_task task; J_App *self; mos_handle t; } J_close;
static bool J_close_run(mos_task *task) {
  J_close *f = (J_close *)task;
  switch (task->state) {
    case 0:
      mos_wait_start(task, 1);
      mos_wait_for(task, 0, 0, mos_handle_wait(f->t, NULL));
      if (task->waiting) return false;
      MOS_FALLTHROUGH;
    case 1:
      mos_handle_drop(f->self->wait), f->self->wait = NULL;
      mos_changed(&f->self->inst, 1, 0);
      say("closed");
      mos_handle_drop(f->t);
  }
  return true;
}
static void J_close_cancel(mos_task *task) { mos_handle_drop(((J_close *)task)->t); }
static const mos_task_kind J_close_kind = {sizeof(J_close), 0, 0, J_close_run, J_close_cancel, NULL};
typedef struct J_Item { mos_inst inst; mos_handle wait; } J_Item;
static void J_Item_mounted(mos_frame *f) {
  J_mount t = {.task = {.kind = &J_mount_kind}, .t = mos_handle_keep(((J_Item *)f)->wait)};
  mos_task_own((mos_inst *)f, mos_task_go(&t.task));
}
static void J_Item_drop(mos_frame *f) { mos_handle_drop(((J_Item *)f)->wait); }
static const mos_kind J_Item_kind = {.size = sizeof(J_Item), .mounted = J_Item_mounted, .drop = J_Item_drop};
static bool J_go(void *cx, const void *data) {
  J_App *self = cx;
  MOS_UNUSED(data);
  mos_handle t = mos_handle_new(&self->inst, nap_new("", NULL, NULL, NULL, 100), NULL, NULL);
  J_close f = {.task = {.kind = &J_close_kind}, .self = self, .t = mos_handle_keep(t)};
  mos_task_own(&self->inst, mos_task_go(&f.task));
  self->wait = t;
  mos_changed(&self->inst, 1, 0);
  return true;
}
static void J_App_update(mos_frame *f, uint32_t dirty) {
  J_App *self = (J_App *)f;
  MOS_UNUSED(dirty);
  mos_walk(f, 1);
  if (self->wait && !self->item) {
    J_Item *item = mos_frame_new(&J_Item_kind, MOS_FRAME_INST, f, 3, f->root);
    item->wait = mos_handle_keep(self->wait);
    item->inst.frame.root = box_new(f->root, 0);
    self->item = &item->inst;
  }
  if (!self->wait && self->item) mos_frame_remove(&self->item->frame, true), self->item = NULL;
}
static const mos_kind J_App_kind = {.size = sizeof(J_App), .update = J_App_update};
static mos_frame *J_open(mos_node parent) {
  J_App *self = mos_frame_new(&J_App_kind, MOS_FRAME_INST, NULL, 0, parent);
  self->inst.frame.root = box_new(parent, 0);
  button_new(self->inst.frame.root, J_go, self);
  return &self->inst.frame;
}
static void J_test(void) {
  click(0);
  fake_wait(200);
}

// reload_while_loading ------------------------------------------------------------------------------------------------

typedef struct Load_i32 { // Load<int, never>
  int32_t value;
  bool ready, has_value; // the last value stays while it loads again
} Load_i32;
typedef struct K_App {
  mos_inst inst;
  int32_t runs;
  Load_i32 data, data_seen;
  bool data_reload;
  mos_run data_run;
} K_App;
enum { K_DATA = 1, K_DATA_INPUTS = 2 };
typedef struct K_fetch { mos_task task; int32_t result; K_App *self; int32_t run; } K_fetch;
static bool K_fetch_run(mos_task *task) {
  K_fetch *f = (K_fetch *)task;
  switch (task->state) {
    case 0:
      f->self->runs++;
      f->run = f->self->runs;
      say("run %d", (int)f->run);
      mos_wait_start(task, 1);
      mos_wait_for(task, 0, 0, mos_sleep(100));
      if (task->waiting) return false;
      MOS_FALLTHROUGH;
    case 1: f->result = f->run;
  }
  return true;
}
static const mos_task_kind K_fetch_kind = {sizeof(K_fetch), offsetof(K_fetch, result), sizeof(int32_t), K_fetch_run, NULL, NULL};
static void K_data_told(mos_run *run, void *result) {
  K_App *self = (K_App *)(void *)((char *)run - offsetof(K_App, data_run));
  self->data = (Load_i32){*(int32_t *)result, true, true};
  mos_changed(&self->inst, K_DATA, 0);
}
static void K_data_start(K_App *self) {
  self->data_reload = false;
  mos_run_stop(&self->data_run);
  self->data.ready = false;
  mos_changed(&self->inst, K_DATA, 0);
  K_fetch f = {.task = {.kind = &K_fetch_kind}, .self = self};
  mos_task *call = mos_task_go(&f.task);
  mos_run_go(&self->data_run, &self->inst, call, &f.result);
}
static bool K_fetch_changed(mos_inst *i) {
  K_App *self = (K_App *)i;
  if (!self->data_reload) return false;
  K_data_start(self);
  return true;
}
static bool K_watch(mos_inst *i) {
  K_App *self = (K_App *)i;
  Load_i32 *now = &self->data, *old = &self->data_seen;
  if (now->ready == old->ready && now->has_value == old->has_value && now->value == old->value) return false;
  *old = *now;
  if (now->ready) say("now it is ready with %d, and the last value is %d", (int)now->value, (int)now->value);
  else say("now it is loading, and the last value is %d", now->has_value ? (int)now->value : 0);
  return true;
}
static bool K_again(void *cx, const void *data) {
  K_App *self = cx;
  MOS_UNUSED(data);
  self->data_reload = true, mos_changed(&self->inst, 0, 0);
  self->data_reload = true, mos_changed(&self->inst, 0, 0);
  if (self->data.ready) say("asked while it is ready with %d", (int)self->data.value);
  else say("asked while it is loading");
  return true;
}
static const mos_kind K_App_kind = {.size = sizeof(K_App), .watch = K_watch, .fetch = K_fetch_changed};
static mos_frame *K_open(mos_node parent) {
  K_App *self = mos_frame_new(&K_App_kind, MOS_FRAME_INST, NULL, 0, parent);
  self->data_run.told = K_data_told;
  self->data_reload = true, mos_loads_new(&self->inst);
  self->inst.frame.root = box_new(parent, 0);
  button_new(self->inst.frame.root, K_again, self);
  self->data_seen = self->data;
  return &self->inst.frame;
}
static void K_test(void) {
  fake_wait(50);
  click(0);
  fake_wait(100);
  click(0);
  fake_wait(100);
}

// things_that_wait_for_a_size -----------------------------------------------------------------------------------------

typedef struct Cell { mos_inst inst; int32_t number, content_for; } Cell;
static void Cell_start(Cell *self) {
  self->content_for = self->number;
  say("make cell %d", (int)self->number);
}
static bool Cell_fetch(mos_inst *i) {
  Cell *self = (Cell *)i;
  if (self->number == self->content_for) return false;
  mos_due_load(0);
  Cell_start(self);
  return true;
}
static const mos_kind Cell_kind = {.size = sizeof(Cell), .fetch = Cell_fetch};
static Cell *Cell_new(mos_frame *up, uint32_t pos, mos_node parent, mos_node before, int32_t number) {
  Cell *self = mos_frame_new(&Cell_kind, MOS_FRAME_INST, up, pos, parent);
  self->number = number, self->content_for = -1;
  mos_loads_new(&self->inst);
  self->inst.frame.root = box_new(parent, before);
  return self;
}

typedef struct Sizes {
  mos_inst inst;
  mos_size size;
  bool sized; // `self.width` and `self.height` are known
  int32_t columns;
  int32_t content_for;
  bool content_started;
  double width_seen;
  mos_each each;
  Cell *many, *last;
} Sizes;
enum { SIZES_SIZED = 1, SIZES_WIDTH = 2, SIZES_COLUMNS = 4 };
static int32_t Sizes_columns(Sizes *self) {
  if (self->inst.frame.stale & SIZES_COLUMNS) {
    self->inst.frame.stale &= ~(uint32_t)SIZES_COLUMNS;
    int32_t value = mos_floor_i32(self->size.width / 100, 0);
    if (value != self->columns) self->columns = value, self->inst.frame.dirty |= SIZES_COLUMNS;
  }
  return self->columns;
}
static void Sizes_resized(mos_inst *i, mos_size size) {
  Sizes *self = (Sizes *)i;
  uint32_t cells = (self->sized ? 0 : SIZES_SIZED) | (size.width != self->size.width ? SIZES_WIDTH : 0);
  self->size = size, self->sized = true;
  if (cells) mos_changed(i, cells, cells & SIZES_WIDTH ? SIZES_COLUMNS : 0);
}
static bool Sizes_watch(mos_inst *i) {
  Sizes *self = (Sizes *)i;
  if (!self->sized || self->size.width == self->width_seen) return false;
  bool first = self->width_seen < 0;
  self->width_seen = self->size.width;
  if (first) return false; // there was nothing to compare with
  say("now %.0f wide", self->size.width);
  return true;
}
static bool Sizes_fetch(mos_inst *i) {
  Sizes *self = (Sizes *)i;
  if (!self->sized || (self->content_started && Sizes_columns(self) == self->content_for)) return false;
  self->content_started = true, self->content_for = Sizes_columns(self);
  say("load %d columns", (int)self->content_for);
  return true;
}
static void Sizes_mounted(mos_frame *f) { say("%.0f wide", ((Sizes *)f)->size.width); }
typedef struct Sizes_1 { mos_block block; Cell *cell; } Sizes_1;
static void Sizes_1_remove(mos_frame *f) { mos_frame_remove(&((Sizes_1 *)f)->cell->inst.frame, false); }
static const mos_kind Sizes_1_kind = {.size = sizeof(Sizes_1), .remove = Sizes_1_remove};
static mos_frame *Sizes_1_make(void *cx, uint32_t i, mos_node before) {
  Sizes *self = cx;
  Sizes_1 *b = mos_item_new(&Sizes_1_kind, &self->inst.frame, 1, self->inst.frame.root, self, i);
  b->cell = Cell_new(&b->block.frame, 0, self->inst.frame.root, before, (int32_t)i);
  b->block.frame.root = b->cell->inst.frame.root;
  return &b->block.frame;
}
static bool Sizes_1_same(void *cx, uint32_t i, mos_frame *f) { return MOS_UNUSED(cx), MOS_UNUSED(i), MOS_UNUSED(f), true; }
static void Sizes_1_set(void *cx, uint32_t i, mos_frame *f) { MOS_UNUSED(cx), MOS_UNUSED(i), MOS_UNUSED(f); }
static const mos_each_kind Sizes_1_each = {NULL, Sizes_1_same, Sizes_1_make, Sizes_1_set, 0};
static mos_node Sizes_at(mos_frame *f, uint32_t pos, uint32_t index) {
  Sizes *self = (Sizes *)f;
  mos_node n;
  switch (pos) {
    case 1:
      if ((n = mos_each_at(&self->each, index))) return n;
      MOS_FALLTHROUGH;
    case 2:
      if ((n = mos_node_first((mos_frame *)self->many))) return n;
      MOS_FALLTHROUGH;
    case 4: return mos_node_first((mos_frame *)self->last);
  }
  return MOS_END;
}
static void Sizes_update(mos_frame *f, uint32_t dirty) {
  Sizes *self = (Sizes *)f;
  if (!self->sized) return;
  Sizes_columns(self), dirty |= f->dirty, f->dirty = 0;
  if (!(dirty & (SIZES_SIZED | SIZES_COLUMNS))) return;
  mos_walk(f, 1);
  mos_each_update(&self->each, &Sizes_1_each, self, (uint32_t)self->columns, f, 1);
  mos_walk(f, 3);
  int32_t number = mos_mul_i32(self->columns, 10, 0);
  if (!self->many) {
    self->many = Cell_new(f, 3, f->root, mos_node_after(f, 3), number);
    return;
  }
  if (number != self->many->number) self->many->number = number, mos_props_changed(&self->many->inst, 0, 0);
  mos_frame_update(&self->many->inst.frame);
}
static void Sizes_remove(mos_frame *f) {
  Sizes *self = (Sizes *)f;
  mos_frame_remove(&self->last->inst.frame, false);
  mos_frame_remove((mos_frame *)self->many, false);
  mos_each_remove(&self->each, false);
}
static const mos_kind Sizes_kind = {.size = sizeof(Sizes), .update = Sizes_update, .remove = Sizes_remove, .at = Sizes_at, .resized = Sizes_resized, .mounted = Sizes_mounted, .watch = Sizes_watch, .fetch = Sizes_fetch};

static const mos_prop sized_props[] = {MOS_PROP_SLOT(MOS_P_WIDTH, 0)}, whole_props[] = {MOS_PROP_EXTENT(MOS_P_WIDTH, MOS_EXTENT_PART, 1)};
static mos_style sized_box = {sized_props, NULL, 1, 0, 1, 0}, whole_box = {whole_props, NULL, 1, 0, 0, 0};
typedef struct L_App {
  mos_inst inst;
  double size;
  mos_node box;
  Sizes *panel;
} L_App;
static void L_App_update(mos_frame *f, uint32_t dirty) {
  L_App *self = (L_App *)f;
  if (dirty & 1) mos_set_extent(self->box, MOS_AT_SLOT(0, 0), (mos_extent){MOS_EXTENT_LENGTH, self->size});
}
static void L_App_remove(mos_frame *f) { mos_frame_remove(&((L_App *)f)->panel->inst.frame, false); }
static bool L_grow(void *cx, const void *data) {
  L_App *self = cx;
  MOS_UNUSED(data);
  self->size = 300;
  mos_changed(&self->inst, 1, 0);
  return true;
}
static const mos_kind L_App_kind = {.size = sizeof(L_App), .update = L_App_update, .remove = L_App_remove};
static mos_frame *L_open(mos_node parent) {
  L_App *self = mos_frame_new(&L_App_kind, MOS_FRAME_INST, NULL, 0, parent);
  mos_frame *f = &self->inst.frame;
  self->size = 200;
  f->root = box_new(parent, 0);
  button_new(f->root, L_grow, self);
  self->box = mos_node_new(f->root, 0, MOS_NODE_BOX, &sized_box);
  L_App_update(f, UINT32_MAX);
  Sizes *panel = self->panel = mos_frame_new(&Sizes_kind, MOS_FRAME_INST, f, 1, self->box);
  mos_frame *p = &panel->inst.frame;
  panel->width_seen = -1, p->stale = SIZES_COLUMNS;
  p->root = mos_node_new(self->box, 0, MOS_NODE_BOX, &whole_box);
  mos_node_watch_size(p->root, panel, true, false, NULL);
  panel->last = Cell_new(p, 4, p->root, 0, 99);
  return f;
}
static void L_test(void) { click(0); }

// branches_that_depend_on_the_width -----------------------------------------------------------------------------------

typedef struct Width_Page { mos_inst inst; const char *name; bool loads; } Width_Page;
static void Width_Page_disappear(mos_frame *f) { say("the %s page goes", ((Width_Page *)f)->name); }
static bool Width_Page_fetch(mos_inst *i) {
  Width_Page *self = (Width_Page *)i;
  if (!self->loads) return false;
  self->loads = false;
  say("load the %s page", self->name);
  return true;
}
static const mos_kind Width_Page_kind = {.size = sizeof(Width_Page), .fetch = Width_Page_fetch, .disappear = Width_Page_disappear};
typedef struct M_App {
  mos_inst inst;
  mos_size size;
  bool sized;
  uint8_t branch;
  mos_node box; // of the branch, or an empty one that stands in for it
  Width_Page *page;
} M_App;
static void M_App_resized(mos_inst *i, mos_size size) {
  M_App *self = (M_App *)i;
  if (self->sized && self->size.width == size.width) return;
  self->size = size, self->sized = true;
  mos_changed(i, 1, 0);
}
static mos_node M_App_at(mos_frame *f, uint32_t pos, uint32_t index) { return MOS_UNUSED(index), pos == 0 ? ((M_App *)f)->box : MOS_END; }
static void M_App_nodes(mos_frame *f, void (*each)(mos_node)) { each(((M_App *)f)->box); }
static void M_App_update(mos_frame *f, uint32_t dirty) {
  M_App *self = (M_App *)f;
  MOS_UNUSED(dirty);
  mos_walk(f, 0);
  uint8_t branch = !self->sized ? 0 : self->size.width >= 800 ? 1 : 2;
  if (branch == self->branch && self->box) return;
  if (self->box) mos_node_remove(self->box), mos_frame_remove((mos_frame *)self->page, false), self->page = NULL;
  self->box = mos_node_new(f->parent, mos_node_after(f, 0), MOS_NODE_BOX, &whole_box);
  mos_node_watch_size(self->box, self, true, false, NULL);
  self->branch = branch;
  if (!branch) return;
  Width_Page *page = self->page = mos_frame_new(&Width_Page_kind, MOS_FRAME_INST, f, branch + 1u, self->box);
  page->name = branch == 1 ? "wide" : "narrow";
  page->loads = true, mos_loads_new(&page->inst);
  page->inst.frame.root = box_new(self->box, 0);
}
static void M_App_remove(mos_frame *f) { mos_frame_remove((mos_frame *)((M_App *)f)->page, false); }
static const mos_kind M_App_kind = {.size = sizeof(M_App), .update = M_App_update, .remove = M_App_remove, .at = M_App_at, .nodes = M_App_nodes, .resized = M_App_resized};
static mos_frame *M_open(mos_node parent) {
  M_App *self = mos_frame_new(&M_App_kind, MOS_FRAME_INST, NULL, 0, parent);
  M_App_update(&self->inst.frame, UINT32_MAX);
  return &self->inst.frame;
}

// watch_order ---------------------------------------------------------------------------------------------------------

typedef struct N_App { mos_inst inst; int32_t a, b, a_seen, b_seen; } N_App;
static bool N_watch(mos_inst *i) {
  N_App *self = (N_App *)i;
  bool started = false;
  if (self->a != self->a_seen) {
    self->a_seen = self->a, started = true;
    say("a is %d, b is %d", (int)self->a, (int)self->b);
    self->b += 10;
    mos_changed(i, 2, 0);
  }
  if (self->b != self->b_seen) {
    self->b_seen = self->b, started = true;
    say("b is %d", (int)self->b);
    if (self->a < 3) self->a++, mos_changed(i, 1, 0);
  }
  return started;
}
static bool N_go(void *cx, const void *data) {
  N_App *self = cx;
  MOS_UNUSED(data);
  self->a = 1, self->b = 1;
  mos_changed(&self->inst, 3, 0);
  return true;
}
static const mos_kind N_App_kind = {.size = sizeof(N_App), .watch = N_watch};
static mos_frame *N_open(mos_node parent) {
  N_App *self = mos_frame_new(&N_App_kind, MOS_FRAME_INST, NULL, 0, parent);
  self->inst.frame.root = box_new(parent, 0);
  button_new(self->inst.frame.root, N_go, self);
  return &self->inst.frame;
}

// mounts_that_never_end -----------------------------------------------------------------------------------------------

typedef struct O_App { mos_inst inst; int32_t n; mos_each each; } O_App;
typedef struct O_item { mos_block block; } O_item;
static void O_item_mounted(mos_frame *f) {
  O_App *self = ((O_item *)f)->block.self;
  self->n++;
  mos_changed(&self->inst, 1, 0);
}
static const mos_kind O_item_kind = {.size = sizeof(O_item), .mounted = O_item_mounted};
static mos_frame *O_make(void *cx, uint32_t i, mos_node before) {
  O_App *self = cx;
  O_item *b = mos_item_new(&O_item_kind, &self->inst.frame, 1, self->inst.frame.root, self, i);
  b->block.frame.root = box_new(self->inst.frame.root, before);
  return &b->block.frame;
}
static const mos_each_kind O_each = {NULL, Sizes_1_same, O_make, Sizes_1_set, 0};
static mos_node O_App_at(mos_frame *f, uint32_t pos, uint32_t index) { return MOS_UNUSED(f), MOS_UNUSED(index), pos <= 2 ? 0 : MOS_END; }
static void O_App_update(mos_frame *f, uint32_t dirty) {
  MOS_UNUSED(dirty);
  mos_walk(f, 1);
  mos_each_update(&((O_App *)f)->each, &O_each, f, (uint32_t)((O_App *)f)->n, f, 1);
}
static void O_App_remove(mos_frame *f) { mos_each_remove(&((O_App *)f)->each, false); }
static bool O_go(void *cx, const void *data) {
  O_App *self = cx;
  MOS_UNUSED(data);
  self->n = 1;
  mos_changed(&self->inst, 1, 0);
  return true;
}
static const mos_kind O_App_kind = {.size = sizeof(O_App), .update = O_App_update, .remove = O_App_remove, .at = O_App_at};
static mos_frame *O_open(mos_node parent) {
  O_App *self = mos_frame_new(&O_App_kind, MOS_FRAME_INST, NULL, 0, parent);
  self->inst.frame.root = box_new(parent, 0);
  button_new(self->inst.frame.root, O_go, self);
  return &self->inst.frame;
}
static void O_test(void) {
  click(0);
  say("never");
}

// watch_writes_what_it_reads, watch_never_settles, watch_nan, watch_there_and_back ----------------------------------------

typedef struct P_App {
  mos_inst inst;
  int32_t n, n_seen, number;
  double part, part_seen;
  bool open, open_seen;
} P_App;
static bool P_watch(mos_inst *i) {
  P_App *self = (P_App *)i;
  bool started = false;
  if (self->n != self->n_seen) {
    mos_due(0);
    self->n_seen = self->n, started = true;
    if (self->number == 0) say("n is %d", (int)self->n);
    if (self->number == 1 || self->n < 4) self->n++, mos_changed(i, self->number == 0, 0);
  }
  if (!mos_same_f64(self->part, self->part_seen)) {
    mos_due(0);
    self->part_seen = self->part, started = true;
    say("changed");
    self->part = self->part + 1, mos_changed(i, 0, 0);
  }
  if (self->open != self->open_seen) {
    mos_due(0);
    self->open_seen = self->open, started = true;
    say("changed");
  }
  return started;
}
static volatile double no_part = 0;
static bool P_click(void *cx, const void *data) {
  P_App *self = cx;
  MOS_UNUSED(data);
  switch (self->number) {
    case 2: self->part = no_part / no_part; break;
    case 3:
      self->open = true;
      say("open is %s", self->open ? "true" : "false");
      self->open = false;
      break;
    default: self->n++;
  }
  mos_changed(&self->inst, self->number == 0, 0);
  return true;
}
static void P_update(mos_frame *f, uint32_t dirty) { MOS_UNUSED(f), MOS_UNUSED(dirty); }
static const mos_kind P_App_kind = {.size = sizeof(P_App), .watch = P_watch, .update = P_update};
static mos_frame *P_new(mos_node parent, int32_t number) {
  P_App *self = mos_frame_new(&P_App_kind, MOS_FRAME_INST, NULL, 0, parent);
  self->number = number, self->part = self->part_seen = 1;
  self->inst.frame.root = box_new(parent, 0);
  button_new(self->inst.frame.root, P_click, self);
  return &self->inst.frame;
}
static mos_frame *P0_open(mos_node parent) { return P_new(parent, 0); }
static mos_frame *P1_open(mos_node parent) { return P_new(parent, 1); }
static mos_frame *P2_open(mos_node parent) { return P_new(parent, 2); }
static mos_frame *P3_open(mos_node parent) { return P_new(parent, 3); }

// sleeping_for_no_time, sleeping_for_no_time_in_a_test ----------------------------------------------------------------

typedef struct Q_App { mos_inst inst; int32_t most; } Q_App;
typedef struct Q_mount { mos_task task; Q_App *self; int32_t turn; } Q_mount;
static bool Q_mount_run(mos_task *task) {
  Q_mount *f = (Q_mount *)task;
  switch (task->state) {
    case 0:
      for (f->turn = 1; f->turn <= f->self->most; f->turn++) {
        mos_wait_start(task, 1);
        mos_wait_for(task, 0, 0, mos_sleep(0));
        if (task->waiting) return false;
        MOS_FALLTHROUGH;
        case 1:
          if (f->self->most == 3) say("turn %d", (int)f->turn);
      }
  }
  return true;
}
static const mos_task_kind Q_mount_kind = {sizeof(Q_mount), 0, 0, Q_mount_run, NULL, NULL};
static void Q_mounted(mos_frame *f) {
  Q_mount one = {.task = {.kind = &Q_mount_kind}, .self = (Q_App *)f};
  mos_task_own((mos_inst *)f, mos_task_go(&one.task));
}
static const mos_kind Q_App_kind = {.size = sizeof(Q_App), .mounted = Q_mounted};
static mos_frame *Q_new(mos_node parent, int32_t most) {
  Q_App *self = mos_frame_new(&Q_App_kind, MOS_FRAME_INST, NULL, 0, parent);
  self->most = most;
  self->inst.frame.root = box_new(parent, 0);
  return &self->inst.frame;
}
static mos_frame *Q0_open(mos_node parent) { return Q_new(parent, 3); }
static mos_frame *Q1_open(mos_node parent) { return Q_new(parent, INT32_MAX); }
static void Q0_test(void) {
  say("--");
  fake_wait(0);
}
static void Q1_test(void) {
  fake_wait(1);
  say("never");
}

// await_that_does_not_wait --------------------------------------------------------------------------------------------

static int32_t R_quick(void) {
  say("quick");
  return 1;
}
typedef struct R_go_on { mos_task task; mos_inst *self; } R_go_on;
static bool R_go_on_run(mos_task *task) {
  R_go_on *f = (R_go_on *)task;
  switch (task->state) {
    case 0:
      mos_task_own(f->self, nap_new("slow", NULL, "", NULL, 0));
      say("got %d", (int)R_quick());
      mos_wait_start(task, 1);
      mos_wait_for(task, 0, 0, nap_new("slow", NULL, "", NULL, 0));
      if (task->waiting) return false;
      MOS_FALLTHROUGH;
    case 1: say("end");
  }
  return true;
}
static const mos_task_kind R_go_on_kind = {sizeof(R_go_on), 0, 0, R_go_on_run, NULL, NULL};
static bool R_click(void *cx, const void *data) {
  R_go_on f = {.task = {.kind = &R_go_on_kind}, .self = cx};
  MOS_UNUSED(data);
  mos_task_own(cx, mos_task_go(&f.task));
  say("clicked");
  return true;
}
static mos_frame *R_open(mos_node parent) {
  mos_inst *self = mos_frame_new(&H_App_kind, MOS_FRAME_INST, NULL, 0, parent);
  self->frame.root = box_new(parent, 0);
  button_new(self->frame.root, R_click, self);
  return &self->frame;
}
static void R_test(void) {
  click(0);
  fake_wait(0);
}

// child_that_tells_its_parent_at_once ---------------------------------------------------------------------------------

typedef struct S_App { mos_inst inst; int32_t count, count_seen; mos_node text; mos_frame *children[3]; } S_App;
typedef struct S_Child { mos_inst inst; const char *name; bool loads; } S_Child;
static void S_add(void *cx, const char *name) {
  S_App *self = cx;
  say("%s is ready", name);
  self->count++, mos_changed(&self->inst, 1, 0);
}
static bool S_Child_fetch(mos_inst *i) {
  S_Child *self = (S_Child *)i;
  if (!self->loads) return false;
  self->loads = false;
  S_add(self->inst.frame.up, self->name); // `load` sends `ready`
  return true;
}
static const mos_kind S_Child_kind = {.size = sizeof(S_Child), .fetch = S_Child_fetch};
static mos_frame *S_Child_new(mos_frame *up, uint32_t pos, mos_node parent, mos_node before, const char *name) {
  S_Child *self = mos_frame_new(&S_Child_kind, MOS_FRAME_INST, up, pos, parent);
  self->name = name, self->loads = true;
  mos_loads_new(&self->inst);
  self->inst.frame.root = box_new(parent, before);
  return &self->inst.frame;
}
static bool S_watch(mos_inst *i) {
  S_App *self = (S_App *)i;
  if (self->count == self->count_seen) return false;
  mos_due(0);
  self->count_seen = self->count;
  say("count is %d", (int)self->count);
  return true;
}
static const mos_prop S_text_props[] = {MOS_PROP_SLOT(MOS_P_TEXT, 0)};
static mos_style S_text = {S_text_props, NULL, 1, 0, 1, 0};
static MOS_LITERAL(s_ready, 6, 6, " ready");
static void S_App_update(mos_frame *f, uint32_t dirty) {
  S_App *self = (S_App *)f;
  if (dirty & 1) mos_set_str(self->text, MOS_AT_SLOT(0, 0), MOS_FORMAT(MOS_I(self->count), MOS_S(MOS_STR(s_ready))));
  if (!self->children[0]) self->children[0] = S_Child_new(f, 1, f->root, 0, "a");
  if (!self->children[1]) self->children[1] = S_Child_new(f, 2, f->root, 0, "b");
  mos_walk(f, 3);
  if (self->count >= 2 && !self->children[2]) self->children[2] = S_Child_new(f, 4, f->root, mos_node_after(f, 3), "c");
}
static void S_App_remove(mos_frame *f) {
  for (int i = 2; i >= 0; i--) mos_frame_remove(((S_App *)f)->children[i], false);
}
static mos_node S_App_at(mos_frame *f, uint32_t pos, uint32_t index) { return MOS_UNUSED(f), MOS_UNUSED(pos), MOS_UNUSED(index), 0; }
static const mos_kind S_App_kind = {.size = sizeof(S_App), .update = S_App_update, .watch = S_watch, .remove = S_App_remove, .at = S_App_at};
static mos_node S_shown;
static mos_frame *S_open(mos_node parent) {
  S_App *self = mos_frame_new(&S_App_kind, MOS_FRAME_INST, NULL, 0, parent);
  self->inst.frame.root = box_new(parent, 0);
  S_shown = self->text = mos_node_new(self->inst.frame.root, 0, MOS_NODE_TEXT, &S_text);
  S_App_update(&self->inst.frame, UINT32_MAX);
  self->count_seen = self->count;
  return &self->inst.frame;
}
static void S_test(void) {
  mos_str text = fake_text(S_shown, MOS_P_TEXT);
  CHECK(text->bytes == 7 && text->text[0] == '3', "the text is %.*s", FAKE_TEXT(text));
}

// event_for_something_that_is_gone ------------------------------------------------------------------------------------

typedef struct T_App { mos_inst inst; bool open; mos_node box, inner; } T_App;
static bool T_app(void *cx, const void *data) { return MOS_UNUSED(cx), MOS_UNUSED(data), say("app"), true; }
static bool T_never(void *cx, const void *data) { return MOS_UNUSED(cx), MOS_UNUSED(data), say("never"), true; }
static bool T_inner(void *cx, const void *data) {
  T_App *self = cx;
  MOS_UNUSED(data);
  say("inner");
  self->open = false, mos_changed(&self->inst, 1, 0);
  return true;
}
static void T_App_update(mos_frame *f, uint32_t dirty) {
  static const mos_handler box_on[] = {{MOS_ON_POINTER_DOWN, T_never}}, inner_on[] = {{MOS_ON_POINTER_DOWN, T_inner}};
  T_App *self = (T_App *)f;
  MOS_UNUSED(dirty);
  mos_walk(f, 1);
  if (!self->open && self->box) mos_node_remove(self->box), self->box = self->inner = 0;
  if (self->open && !self->box) {
    self->box = box_new(f->root, 0), mos_node_on(self->box, box_on, 1, self);
    self->inner = box_new(self->box, 0), mos_node_on(self->inner, inner_on, 1, self);
  }
}
static const mos_kind T_App_kind = {.size = sizeof(T_App), .update = T_App_update};
static T_App *T_opened;
static mos_frame *T_open(mos_node parent) {
  static const mos_handler app_on[] = {{MOS_ON_POINTER_DOWN, T_app}};
  T_App *self = T_opened = mos_frame_new(&T_App_kind, MOS_FRAME_INST, NULL, 0, parent);
  self->open = true;
  self->inst.frame.root = box_new(parent, 0), mos_node_on(self->inst.frame.root, app_on, 1, self);
  T_App_update(&self->inst.frame, UINT32_MAX);
  return &self->inst.frame;
}
static void T_test(void) { fake_send_all(T_opened->inner, MOS_ON_POINTER_DOWN, NULL); }

// load_of_a_load ------------------------------------------------------------------------------------------------------

typedef struct U_App {
  mos_inst inst;
  const char *mail, *user, *mail_for; // null is nobody; `mail_for` is the input of the last run
  bool loads, mail_ready;
  mos_run mail_run, user_run;
} U_App;
typedef struct U_find { mos_task task; const char *result; } U_find;
static bool U_find_run(mos_task *task) {
  switch (task->state) {
    case 0:
      mos_wait_start(task, 1);
      mos_wait_for(task, 0, 0, mos_sleep(100));
      if (task->waiting) return false;
      MOS_FALLTHROUGH;
    case 1: ((U_find *)task)->result = "Ana";
  }
  return true;
}
static const mos_task_kind U_find_kind = {sizeof(U_find), offsetof(U_find, result), sizeof(const char *), U_find_run, NULL, NULL};
static void U_user_told(mos_run *run, void *result) {
  U_App *self = (U_App *)(void *)((char *)run - offsetof(U_App, user_run));
  self->user = *(const char **)result, mos_changed(&self->inst, 0, 0);
}
static void U_mail_told(mos_run *run, void *result) {
  U_App *self = (U_App *)(void *)((char *)run - offsetof(U_App, mail_run));
  self->mail = *(const char **)result, self->mail_ready = true, mos_changed(&self->inst, 1, 0);
}
static void U_mail_start(U_App *self) {
  mos_run_stop(&self->mail_run);
  self->mail_ready = false, self->mail_for = self->user;
  mos_changed(&self->inst, 1, 0);
  say("mail of %s", self->mail_for ? self->mail_for : "nobody");
  mos_run_go(&self->mail_run, &self->inst, NULL, &self->mail_for);
}
static bool U_fetch(mos_inst *i) {
  U_App *self = (U_App *)i;
  if (self->loads) {
    self->loads = false;
    U_mail_start(self);
    U_find f = {.task = {.kind = &U_find_kind}};
    mos_task *call = mos_task_go(&f.task);
    mos_run_go(&self->user_run, &self->inst, call, &f.result);
    return true;
  }
  if (self->user == self->mail_for) return false;
  mos_due(0);
  U_mail_start(self);
  return true;
}
static const mos_kind U_App_kind = {.size = sizeof(U_App), .fetch = U_fetch};
static mos_frame *U_open(mos_node parent) {
  U_App *self = mos_frame_new(&U_App_kind, MOS_FRAME_INST, NULL, 0, parent);
  self->mail_run.told = U_mail_told, self->user_run.told = U_user_told;
  self->loads = true, mos_loads_new(&self->inst);
  self->inst.frame.root = box_new(parent, 0);
  return &self->inst.frame;
}
static void U_test(void) { fake_wait(100); }

// load_that_counts_its_runs, load_that_never_waits, reload_in_a_defer -----------------------------------------------------

typedef struct V_App {
  mos_inst inst;
  int32_t number, n, input, tries, asked, value, value_seen; // `n` is the album in the first program
  bool reload, ready, ready_seen;
  mos_run run;
} V_App;
typedef struct V_fetch { mos_task task; int32_t result; V_App *self; int32_t n; bool done; } V_fetch;
static void V_fetch_defer(V_fetch *f) {
  V_App *self = f->self;
  if (f->done || self->asked >= 2) return;
  say("stopped");
  self->asked++, mos_changed(&self->inst, 0, 0);
  self->reload = true, mos_changed(&self->inst, 0, 0);
}
static bool V_fetch_run(mos_task *task) {
  V_fetch *f = (V_fetch *)task;
  V_App *self = f->self;
  switch (task->state) {
    case 0:
      if (self->number == 1) {
        say("fetch %d", (int)f->n);
        f->result = f->n * 10;
        return true;
      }
      if (self->number == 0) self->tries++, mos_changed(&self->inst, 0, 0), say("try %d of %c", (int)self->tries, 'a' + (int)self->n);
      else say("start %d", (int)f->n);
      mos_wait_start(task, 1);
      mos_wait_for(task, 0, 0, mos_sleep(100));
      if (task->waiting) return false;
      MOS_FALLTHROUGH;
    case 1:
      f->done = true;
      f->result = f->n;
      if (self->number == 2) V_fetch_defer(f);
  }
  return true;
}
static void V_fetch_cancel(mos_task *task) {
  if (((V_fetch *)task)->self->number == 2) V_fetch_defer((V_fetch *)task);
}
static const mos_task_kind V_fetch_kind = {sizeof(V_fetch), offsetof(V_fetch, result), sizeof(int32_t), V_fetch_run, V_fetch_cancel, NULL};
static void V_told(mos_run *run, void *result) {
  V_App *self = (V_App *)(void *)((char *)run - offsetof(V_App, run));
  self->value = *(int32_t *)result, self->ready = true, mos_changed(&self->inst, 1, 0);
}
static void V_start(V_App *self) {
  self->reload = false, self->input = self->n; // before the old run is cancelled, which can ask for another one
  mos_run_stop(&self->run);
  self->ready = false, mos_changed(&self->inst, 1, 0);
  V_fetch f = {.task = {.kind = &V_fetch_kind}, .self = self, .n = self->n};
  mos_task *call = mos_task_go(&f.task);
  mos_run_go(&self->run, &self->inst, call, &f.result);
}
static bool V_fetch_changed(mos_inst *i) {
  V_App *self = (V_App *)i;
  if (!self->reload && self->n == self->input) return false;
  mos_due(0);
  V_start(self);
  return true;
}
static bool V_watch(mos_inst *i) {
  V_App *self = (V_App *)i;
  if (self->number != 1 || (self->ready == self->ready_seen && self->value == self->value_seen)) return false;
  mos_due(0);
  self->ready_seen = self->ready, self->value_seen = self->value;
  if (self->ready) say("ready with %d", (int)self->value);
  else say("loading");
  return true;
}
static bool V_next(void *cx, const void *data) {
  V_App *self = cx;
  MOS_UNUSED(data);
  self->n++, mos_changed(&self->inst, 0, 0);
  return true;
}
static const mos_kind V_App_kind = {.size = sizeof(V_App), .watch = V_watch, .fetch = V_fetch_changed};
static mos_frame *V_new(mos_node parent, int32_t number) {
  V_App *self = mos_frame_new(&V_App_kind, MOS_FRAME_INST, NULL, 0, parent);
  self->number = number, self->n = number > 0, self->run.told = V_told;
  self->reload = true, mos_loads_new(&self->inst);
  self->inst.frame.root = box_new(parent, 0);
  button_new(self->inst.frame.root, V_next, self);
  self->ready_seen = self->ready, self->value_seen = self->value;
  return &self->inst.frame;
}
static mos_frame *V0_open(mos_node parent) { return V_new(parent, 0); }
static mos_frame *V1_open(mos_node parent) { return V_new(parent, 1); }
static mos_frame *V2_open(mos_node parent) { return V_new(parent, 2); }
static void V0_test(void) {
  fake_wait(100);
  click(0);
  fake_wait(100);
}
static void V1_test(void) { click(0); }
static void V2_test(void) {
  click(0);
  fake_wait(100);
}

// mount_changes_state -------------------------------------------------------------------------------------------------

static const mos_prop W_props[] = {MOS_PROP_EXTENT(MOS_P_WIDTH, MOS_EXTENT_LENGTH, 300)};
static mos_style W_style = {W_props, NULL, 1, 0, 0, 0};
typedef struct W_Panel { mos_inst inst; double width; bool sized; mos_node text; } W_Panel;
static void W_Panel_resized(mos_inst *i, mos_size size) { ((W_Panel *)i)->width = size.width, ((W_Panel *)i)->sized = true, mos_changed(i, 1, 0); }
static void W_Panel_mounted(mos_frame *f) {
  W_Panel *self = (W_Panel *)f;
  CHECK(self->sized && self->text, "the panel doesn't know its size");
  say("panel is %d wide", (int)mos_round(self->width, 0));
}
static void W_Panel_update(mos_frame *f, uint32_t dirty) {
  W_Panel *self = (W_Panel *)f;
  if (dirty & 1 && self->sized && !self->text) self->text = box_new(f->root, 0);
}
static const mos_kind W_Panel_kind = {.size = sizeof(W_Panel), .update = W_Panel_update, .mounted = W_Panel_mounted, .resized = W_Panel_resized};
typedef struct W_App { mos_inst inst; bool ready; W_Panel *panel; } W_App;
static void W_App_mounted(mos_frame *f) { say("app is mounted"), ((W_App *)f)->ready = true, mos_changed((mos_inst *)f, 1, 0); }
static void W_App_update(mos_frame *f, uint32_t dirty) {
  W_App *self = (W_App *)f;
  MOS_UNUSED(dirty);
  mos_walk(f, 1);
  if (!self->ready || self->panel) return;
  W_Panel *panel = self->panel = mos_frame_new(&W_Panel_kind, MOS_FRAME_INST, f, 2, f->root);
  panel->inst.frame.root = mos_node_new(f->root, 0, MOS_NODE_BOX, &W_style);
  mos_node_watch_size(panel->inst.frame.root, panel, true, false, NULL);
}
static void W_App_remove(mos_frame *f) { mos_frame_remove((mos_frame *)((W_App *)f)->panel, false); }
static const mos_kind W_App_kind = {.size = sizeof(W_App), .update = W_App_update, .mounted = W_App_mounted, .remove = W_App_remove};
static mos_frame *W_open(mos_node parent) {
  W_App *self = mos_frame_new(&W_App_kind, MOS_FRAME_INST, NULL, 0, parent);
  self->inst.frame.root = box_new(parent, 0);
  return &self->inst.frame;
}

// services_around_services --------------------------------------------------------------------------------------------
// A service is a pointer to an instance that starts with a table of functions, which the default and every implementation have.

typedef struct bank bank;
struct bank {
  mos_inst inst;
  void (*ask)(bank *self); // prints, with a space after each part
  const char *name;
  bank *around; // what `Around` consumes
};
static void bank_ask(bank *self) { printf("%s", self->name); }
static void Around_ask(bank *self) { self->around->ask(self->around), printf(" %s", self->name); }
static void bank_drop(mos_frame *f) { if (((bank *)f)->around) mos_frame_drop(&((bank *)f)->around->inst.frame); }
static const mos_kind bank_kind = {.size = sizeof(bank), .drop = bank_drop};
static bank *the_bank;
static bank *bank_new(mos_frame *up, uint32_t pos, const char *name, bank *given_around) {
  bank *self = mos_frame_new(&bank_kind, MOS_FRAME_INST, up, pos, 0);
  self->ask = given_around ? Around_ask : bank_ask, self->name = name, self->around = given_around;
  say("make %s", name);
  return self;
}
// `provide bank = Around(name: …)`: made when somebody asks for it, with what is provided outside of it.
typedef struct bank_place { const char *name; bank *made; mos_frame *in; uint32_t pos; } bank_place;
enum { BANK = 1 };
static bank_place *bank_replaced; // by the test
static bank *bank_use(mos_frame *up, uint32_t pos) {
  bank_place *place = (bank_place *)mos_provided(up, pos, BANK);
  bank *found;
  if (place || bank_replaced) {
    if (!place) place = bank_replaced;
    if (!place->made) {
      bank_place *replaced = bank_replaced;
      if (place == bank_replaced) bank_replaced = NULL; // it consumes the default
      bank *around = bank_use(place->in ? place->in->up : NULL, place->in ? place->in->pos : 0);
      bank_replaced = replaced;
      place->made = bank_new(place->in, place->pos, place->name, around);
      if (place == bank_replaced) mos_global_add(&place->made->inst, &place->made);
    }
    found = place->made;
  } else {
    if (!the_bank) the_bank = bank_new(NULL, 0, "default", NULL), mos_global_add(&the_bank->inst, &the_bank);
    found = the_bank;
  }
  return mos_frame_keep(&found->inst.frame);
}
// A frame that is a `provide` with what is in it.
typedef struct Provides { mos_inst inst; bank_place place; mos_frame *in[2]; } Provides;
static const void *Provides_provided(mos_frame *f, uint32_t pos, uint32_t id) { return MOS_UNUSED(pos), id == BANK ? &((Provides *)f)->place : NULL; }
static void Provides_remove(mos_frame *f) {
  Provides *self = (Provides *)f;
  mos_frame_remove(self->in[1], false), mos_frame_remove(self->in[0], false);
  if (self->place.made) mos_frame_remove(&self->place.made->inst.frame, false);
}
static const mos_kind Provides_kind = {.size = sizeof(Provides), .provided = Provides_provided, .remove = Provides_remove};
static Provides *Provides_new(mos_frame *up, uint32_t pos, const char *name) {
  Provides *self = mos_frame_new(&Provides_kind, MOS_FRAME_INST, up, pos, up->root);
  self->place = (bank_place){name, NULL, &self->inst.frame, 0};
  self->inst.frame.root = box_new(up->root, 0);
  return self;
}
typedef struct Asks { mos_inst inst; const char *at; bank *bank; } Asks;
static void Asks_mounted(mos_frame *f) { printf("%s: ", ((Asks *)f)->at), ((Asks *)f)->bank->ask(((Asks *)f)->bank), printf("\n"); }
static void Asks_drop(mos_frame *f) { mos_frame_drop(&((Asks *)f)->bank->inst.frame); }
static const mos_kind Asks_kind = {.size = sizeof(Asks), .mounted = Asks_mounted, .drop = Asks_drop};
static mos_frame *Asks_new(mos_frame *up, uint32_t pos, const char *at) {
  Asks *self = mos_frame_new(&Asks_kind, MOS_FRAME_INST, up, pos, up->root);
  self->at = at, self->bank = bank_use(up, pos);
  self->inst.frame.root = box_new(up->root, 0);
  return &self->inst.frame;
}
typedef struct X_App { mos_inst inst; bank *bank; Provides *in[3]; } X_App;
static bool X_click(void *cx, const void *data) { return MOS_UNUSED(data), printf("app: "), ((X_App *)cx)->bank->ask(((X_App *)cx)->bank), printf("\n"), true; }
static void X_App_remove(mos_frame *f) {
  for (int i = 2; i >= 0; i--) mos_frame_remove(&((X_App *)f)->in[i]->inst.frame, false);
}
static void X_App_drop(mos_frame *f) { mos_frame_drop(&((X_App *)f)->bank->inst.frame); }
static const mos_kind X_App_kind = {.size = sizeof(X_App), .remove = X_App_remove, .drop = X_App_drop};
static mos_frame *X_open(mos_node parent) {
  static bank_place with;
  X_App *self = mos_frame_new(&X_App_kind, MOS_FRAME_INST, NULL, 0, parent);
  mos_frame *f = &self->inst.frame;
  with.name = "with", bank_replaced = &with;
  self->bank = bank_use(f, 0);
  f->root = box_new(parent, 0);
  Provides *outer = self->in[0] = Provides_new(f, 1, "outer");
  outer->in[0] = Asks_new(&outer->inst.frame, 1, "outer");
  Provides *inner = Provides_new(&outer->inst.frame, 2, "inner");
  outer->in[1] = &inner->inst.frame;
  inner->in[0] = Asks_new(&inner->inst.frame, 1, "inner");
  self->in[1] = Provides_new(f, 2, "unused");
  self->in[2] = Provides_new(f, 3, "slot"); // Gives
  self->in[2]->in[0] = Asks_new(&self->in[2]->inst.frame, 1, "slot");
  button_new(self->in[2]->inst.frame.root, X_click, self);
  return f;
}

// replaced_services_see_each_other ------------------------------------------------------------------------------------
// `clock` of the test is the one of the runtime, and `payments` is a Bank.

typedef struct Y_App { mos_inst inst; mos_inst *payments, *ticker; } Y_App;
static const mos_kind Y_service_kind = {.size = sizeof(mos_inst)};
static mos_inst *Y_payments, *Y_ticker;
static mos_inst *Y_use(mos_inst **slot) {
  if (!*slot) *slot = mos_frame_new(&Y_service_kind, MOS_FRAME_INST, NULL, 0, 0), mos_global_add(*slot, slot);
  return mos_frame_keep(&(*slot)->frame);
}
static bool Y_tick_run(mos_task *task) {
  switch (task->state) {
    case 0:
      for (;;) {
        mos_wait_start(task, 1);
        mos_wait_for(task, 0, 0, mos_sleep(400));
        if (task->waiting) return false;
        MOS_FALLTHROUGH;
        case 1: say("tick");
      }
  }
  return true;
}
static const mos_task_kind Y_tick_kind = {sizeof(mos_task), 0, 0, Y_tick_run, NULL, NULL};
typedef struct Y_pay { mos_task task; const char *result; } Y_pay;
static bool Y_pay_run(mos_task *task) {
  switch (task->state) {
    case 0:
      mos_wait_start(task, 1);
      mos_wait_for(task, 0, 0, mos_sleep(1000));
      if (task->waiting) return false;
      MOS_FALLTHROUGH;
    case 1: ((Y_pay *)task)->result = "paid";
  }
  return true;
}
static const mos_task_kind Y_pay_kind = {sizeof(Y_pay), offsetof(Y_pay, result), sizeof(const char *), Y_pay_run, NULL, NULL};
typedef struct Y_click { mos_task task; const char *paid; } Y_click;
static bool Y_click_run(mos_task *task) {
  Y_click *f = (Y_click *)task;
  switch (task->state) {
    case 0: {
      mos_task tick = {.kind = &Y_tick_kind};
      mos_task_own(Y_ticker, mos_task_go(&tick));
      Y_pay pay = {.task = {.kind = &Y_pay_kind}};
      mos_task *call = mos_task_go(&pay.task);
      mos_wait_start(task, 1);
      mos_wait_for(task, 0, offsetof(Y_click, paid), call);
      if (task->waiting) return false;
      MOS_FALLTHROUGH;
    }
    case 1: say("%s", f->paid);
  }
  return true;
}
static const mos_task_kind Y_click_kind = {sizeof(Y_click), 0, 0, Y_click_run, NULL, NULL};
static bool Y_go(void *cx, const void *data) {
  Y_click f = {.task = {.kind = &Y_click_kind}};
  MOS_UNUSED(data);
  mos_task_own(cx, mos_task_go(&f.task));
  return true;
}
static void Y_App_drop(mos_frame *f) { mos_frame_drop(&((Y_App *)f)->ticker->frame), mos_frame_drop(&((Y_App *)f)->payments->frame); }
static const mos_kind Y_App_kind = {.size = sizeof(Y_App), .drop = Y_App_drop};
static mos_frame *Y_open(mos_node parent) {
  Y_App *self = mos_frame_new(&Y_App_kind, MOS_FRAME_INST, NULL, 0, parent);
  self->payments = Y_use(&Y_payments), self->ticker = Y_use(&Y_ticker);
  self->inst.frame.root = box_new(parent, 0);
  button_new(self->inst.frame.root, Y_go, self);
  return &self->inst.frame;
}
static void Y_test(void) {
  click(0);
  fake_wait(1000);
}

// sizes_that_never_settle ---------------------------------------------------------------------------------------------

typedef struct Z_App { mos_inst inst; double width; } Z_App;
static void Z_App_update(mos_frame *f, uint32_t dirty) {
  if (dirty & 1) mos_set_extent(f->root, MOS_AT_SLOT(0, 0), (mos_extent){MOS_EXTENT_LENGTH, ((Z_App *)f)->width});
}
static bool Z_resize(void *cx, const void *data) {
  Z_App *self = cx;
  self->width = ((const mos_size *)data)->width + 1, mos_changed(&self->inst, 1, 0);
  return true;
}
static const mos_kind Z_App_kind = {.size = sizeof(Z_App), .update = Z_App_update};
static mos_frame *Z_open(mos_node parent) {
  static const mos_handler on[] = {{MOS_ON_RESIZE, Z_resize}};
  Z_App *self = mos_frame_new(&Z_App_kind, MOS_FRAME_INST, NULL, 0, parent);
  self->width = 100;
  self->inst.frame.root = mos_node_new(parent, 0, MOS_NODE_BOX, &sized_box);
  mos_node_on(self->inst.frame.root, on, 1, self);
  Z_App_update(&self->inst.frame, UINT32_MAX);
  return &self->inst.frame;
}
static void Z_test(void) { say("never"); }

// sizes_that_depend_on_sizes ------------------------------------------------------------------------------------------

static const mos_prop AA_props[] = {MOS_PROP_EXTENT(MOS_P_WIDTH, MOS_EXTENT_PART, 1), MOS_PROP_SLOT(MOS_P_PAD_END, 0), MOS_PROP_SLOT(MOS_P_PAD_START, 0)};
static mos_style AA_style = {AA_props, NULL, 3, 0, 1, 0};
typedef struct AA_Part { mos_inst inst; const char *name; double width, width_seen; bool sized; struct AA_Part *in; } AA_Part;
static void AA_Part_resized(mos_inst *i, mos_size size) {
  AA_Part *self = (AA_Part *)i;
  self->width = size.width;
  if (!self->sized) self->sized = true, self->width_seen = size.width;
  mos_changed(i, 1, 0);
}
static bool AA_Part_watch(mos_inst *i) {
  AA_Part *self = (AA_Part *)i;
  if (!self->sized || self->width == self->width_seen) return false;
  mos_due(0);
  self->width_seen = self->width;
  say("%s is %d wide", self->name, (int)mos_round(self->width, 0));
  return true;
}
static AA_Part *AA_Part_new(mos_frame *up, mos_node parent, const char *names);
static void AA_Part_update(mos_frame *f, uint32_t dirty) { // the box is empty until its size is known
  AA_Part *self = (AA_Part *)f;
  if (!self->sized || !(dirty & 1)) return;
  mos_set_f32(f->root, MOS_AT_SLOT(0, 0), self->width > 500 ? 10 : 20);
  if (!self->in && self->name[2]) self->in = AA_Part_new(f, f->root, self->name + 2);
}
static void AA_Part_remove(mos_frame *f) { mos_frame_remove((mos_frame *)((AA_Part *)f)->in, false); }
static const mos_kind AA_Part_kind = {.size = sizeof(AA_Part), .update = AA_Part_update, .watch = AA_Part_watch, .remove = AA_Part_remove, .resized = AA_Part_resized};
static AA_Part *AA_Part_new(mos_frame *up, mos_node parent, const char *names) {
  AA_Part *self = mos_frame_new(&AA_Part_kind, MOS_FRAME_INST, up, 1, parent);
  mos_frame *f = &self->inst.frame;
  self->name = names;
  f->root = mos_node_new(parent, 0, MOS_NODE_BOX, &AA_style);
  mos_node_watch_size(f->root, self, true, false, NULL);
  return self;
}
static bool AA_shrink(void *cx, const void *data) {
  MOS_UNUSED(data);
  ((L_App *)cx)->size = 520, mos_changed(cx, 1, 0);
  return true;
}
static void AA_App_remove(mos_frame *f) { mos_frame_remove((mos_frame *)((L_App *)f)->panel, false); }
static const mos_kind AA_App_kind = {.size = sizeof(L_App), .update = L_App_update, .remove = AA_App_remove};
static mos_frame *AA_open(mos_node parent) {
  L_App *self = mos_frame_new(&AA_App_kind, MOS_FRAME_INST, NULL, 0, parent);
  mos_frame *f = &self->inst.frame;
  self->size = 600;
  f->root = box_new(parent, 0);
  button_new(f->root, AA_shrink, self);
  self->box = mos_node_new(f->root, 0, MOS_NODE_BOX, &sized_box);
  L_App_update(f, UINT32_MAX);
  self->panel = (Sizes *)(void *)AA_Part_new(f, self->box, "a\0b\0c\0d\0");
  return f;
}

// gone_before_it_appears ----------------------------------------------------------------------------------------------

typedef struct AB_App {
  mos_inst inst;
  bool open, shy;
  mos_node before;
  mos_frame *before_wait;
  mos_frame *panel;
} AB_App;
typedef struct AB_mount { mos_task task; } AB_mount;
static bool AB_mount_run(mos_task *task) {
  if (task->state == 0) {
    say("panel: mount");
    mos_wait_start(task, 1);
    mos_wait_for(task, 0, 0, mos_sleep(1000));
    return false;
  }
  say("panel: defer");
  return true;
}
static void AB_mount_cancel(mos_task *task) { MOS_UNUSED(task), say("panel: defer"); }
static const mos_task_kind AB_mount_kind = {sizeof(AB_mount), 0, 0, AB_mount_run, AB_mount_cancel, NULL};
static void AB_Panel_mounted(mos_frame *f) {
  AB_mount one = {.task = {.kind = &AB_mount_kind}};
  mos_task_own((mos_inst *)f, mos_task_go(&one.task));
}
static bool AB_Panel_appear(void *cx, const void *data) { return MOS_UNUSED(cx), MOS_UNUSED(data), say("panel: appear"), true; }
static bool AB_before_appear(void *cx, const void *data) { return MOS_UNUSED(cx), MOS_UNUSED(data), say("before: appear"), true; }
static void AB_Panel_disappear(mos_frame *f) { MOS_UNUSED(f), say("panel: disappear"); }
typedef struct AB_Panel { mos_inst inst; bool loads; } AB_Panel;
static bool AB_Panel_fetch(mos_inst *i) {
  AB_App *app = (AB_App *)i->frame.up;
  if (!((AB_Panel *)i)->loads) return false;
  ((AB_Panel *)i)->loads = false;
  say("asks to be closed"); // `ask`, which ends at once
  if (app->shy) app->open = false, mos_changed(&app->inst, 1, 0);
  return true;
}
static const mos_kind AB_Panel_kind = {.size = sizeof(AB_Panel), .fetch = AB_Panel_fetch, .mounted = AB_Panel_mounted, .disappear = AB_Panel_disappear};
static mos_frame *AB_Panel_new(mos_frame *up, uint32_t pos, mos_node parent, mos_node before) {
  mos_inst *self = mos_frame_new(&AB_Panel_kind, MOS_FRAME_INST, up, pos, parent);
  ((AB_Panel *)self)->loads = true, mos_loads_new(self);
  self->frame.root = box_new(parent, before);
  mos_appear(&self->frame, 0, AB_Panel_appear, &self->frame, NULL);
  return &self->frame;
}
static bool AB_before_disappear(void *cx, const void *data) { return MOS_UNUSED(cx), MOS_UNUSED(data), say("before: disappear"), true; }
static void AB_App_close(AB_App *self, bool nodes) {
  if (!self->before) return;
  mos_frame_remove(self->panel, nodes), self->panel = NULL;
  if (nodes) mos_node_remove(self->before);
  self->before = 0;
  if (mos_appeared(&self->before_wait)) mos_ending(&self->inst.frame, AB_before_disappear);
}
static void AB_App_update(mos_frame *f, uint32_t dirty) {
  AB_App *self = (AB_App *)f;
  if (!(dirty & 1)) return;
  if (!self->open) AB_App_close(self, true);
  if (self->open && !self->before) {
    self->before = box_new(f->root, 0);
    mos_appear(f, 3, AB_before_appear, f, &self->before_wait);
    self->panel = AB_Panel_new(f, 4, f->root, 0);
  }
}
static void AB_App_remove(mos_frame *f) { AB_App_close((AB_App *)f, false); }
static const mos_kind AB_App_kind = {.size = sizeof(AB_App), .update = AB_App_update, .remove = AB_App_remove};
static bool AB_open_it(void *cx, const void *data) { return MOS_UNUSED(data), ((AB_App *)cx)->open = true, mos_changed(cx, 1, 0), true; }
static bool AB_dare(void *cx, const void *data) { return MOS_UNUSED(data), ((AB_App *)cx)->shy = false, true; }
static bool AB_close(void *cx, const void *data) { return MOS_UNUSED(data), ((AB_App *)cx)->open = false, mos_changed(cx, 1, 0), true; }
static mos_frame *AB_open(mos_node parent) {
  AB_App *self = mos_frame_new(&AB_App_kind, MOS_FRAME_INST, NULL, 0, parent);
  mos_frame *f = &self->inst.frame;
  self->shy = true;
  f->root = box_new(parent, 0);
  button_new(f->root, AB_open_it, self), button_new(f->root, AB_dare, self), button_new(f->root, AB_close, self);
  AB_App_update(f, UINT32_MAX);
  return f;
}
static void AB_test(void) {
  AB_App *self = (AB_App *)main_frame;
  click(0);
  CHECK(!self->before && !self->panel, "the panel is still there");
  fake_layout();
  say("--");
  click(1), click(0), fake_layout();
  say("--");
  click(2);
}

// services_take_their_places ------------------------------------------------------------------------------------------

// The `mount` of an instance that only waits for its end, where a `defer` runs.
typedef struct AC_mount { mos_task task; mos_inst *self; void (*ends)(mos_inst *self); } AC_mount;
static bool AC_mount_run(mos_task *task) { return mos_rest(task, 1); }
static void AC_mount_cancel(mos_task *task) { ((AC_mount *)task)->ends(((AC_mount *)task)->self); }
static const mos_task_kind AC_mount_kind = {sizeof(AC_mount), 0, 0, AC_mount_run, AC_mount_cancel, NULL};
static void AC_mount_go(mos_inst *self, void (*ends)(mos_inst *self)) {
  AC_mount one = {.task = {.kind = &AC_mount_kind}, .self = self, .ends = ends};
  mos_task_own(self, mos_task_go(&one.task));
}

typedef struct AC_Numbered { mos_inst inst; const char *last, *last_seen; int32_t count; } AC_Numbered;
static void AC_Numbered_write(AC_Numbered *self, const char *line) {
  self->count = mos_add_i32(self->count, 1, 0);
  self->last = line, mos_changed(&self->inst, 0, 0);
}
static bool AC_Numbered_watch(mos_inst *i) {
  AC_Numbered *self = (AC_Numbered *)i;
  if (!strcmp(self->last, self->last_seen)) return false;
  mos_due(0);
  self->last_seen = self->last;
  say("%d: %s", (int)self->count, self->last);
  return true;
}
static void AC_Numbered_ends(mos_inst *i) { say("journal ends with %d lines", (int)((AC_Numbered *)i)->count); }
static void AC_Numbered_mounted(mos_frame *f) {
  say("journal");
  AC_mount_go((mos_inst *)f, AC_Numbered_ends);
}
static const mos_kind AC_Numbered_kind = {.size = sizeof(AC_Numbered), .watch = AC_Numbered_watch, .mounted = AC_Numbered_mounted};
static AC_Numbered *AC_journal;
static AC_Numbered *AC_journal_use(void) {
  if (AC_journal) return AC_journal;
  AC_Numbered *self = mos_frame_new(&AC_Numbered_kind, MOS_FRAME_INST, NULL, 0, 0);
  say("make journal");
  self->last = self->last_seen = "";
  mos_global_add(&self->inst, &AC_journal);
  return AC_journal = self;
}

typedef struct AC_Store { mos_inst inst; AC_Numbered *journal; int32_t count; } AC_Store;
static void AC_Store_ends(mos_inst *i) {
  say("store ends with %d", (int)((AC_Store *)i)->count);
  AC_Numbered_write(((AC_Store *)i)->journal, "store is gone");
}
static void AC_Store_mounted(mos_frame *f) {
  say("store");
  AC_Numbered_write(((AC_Store *)f)->journal, "store is there");
  AC_mount_go((mos_inst *)f, AC_Store_ends);
}
static void AC_Store_drop(mos_frame *f) { mos_frame_drop(&((AC_Store *)f)->journal->inst.frame); }
static const mos_kind AC_Store_kind = {.size = sizeof(AC_Store), .mounted = AC_Store_mounted, .drop = AC_Store_drop};
static AC_Store *AC_store;
static AC_Store *AC_store_use(void) {
  if (AC_store) return AC_store;
  AC_Store *self = mos_frame_new(&AC_Store_kind, MOS_FRAME_INST, NULL, 0, 0);
  self->journal = mos_frame_keep(&AC_journal_use()->inst.frame);
  say("make store");
  mos_global_add(&self->inst, &AC_store);
  return AC_store = self;
}

typedef struct AC_App { mos_inst inst; AC_Store *store; } AC_App;
static bool AC_click(void *cx, const void *data) {
  AC_Store *store = ((AC_App *)cx)->store;
  return MOS_UNUSED(data), store->count++, mos_changed(&store->inst, 0, 0), true;
}
static void AC_App_ends(mos_inst *i) { MOS_UNUSED(i), say("window ends"); }
static void AC_App_mounted(mos_frame *f) {
  say("window");
  AC_mount_go((mos_inst *)f, AC_App_ends);
}
static void AC_App_drop(mos_frame *f) { mos_frame_drop(&((AC_App *)f)->store->inst.frame); }
static const mos_kind AC_App_kind = {.size = sizeof(AC_App), .mounted = AC_App_mounted, .drop = AC_App_drop};
static mos_frame *AC_open(mos_node parent) {
  AC_App *self = mos_frame_new(&AC_App_kind, MOS_FRAME_INST, NULL, 0, parent);
  self->store = mos_frame_keep(&AC_store_use()->inst.frame);
  self->inst.frame.root = box_new(parent, 0);
  button_new(self->inst.frame.root, AC_click, self);
  return &self->inst.frame;
}
static void AC_test(void) { click(0); }

// the_time_between_two_frames -----------------------------------------------------------------------------------------

typedef struct AD_mount { mos_task task; int32_t i; double start, time; } AD_mount;
static mos_task *AD_frame(void) {
  static const mos_task_kind kind = MOS_OP_KIND(double, NULL);
  mos_op *op = mos_op_new(&kind);
  mos_clock_frame(op);
  return op;
}
static bool AD_mount_run(mos_task *task) {
  AD_mount *f = (AD_mount *)task;
  switch (task->state) {
    case 0:
      f->start = mos_time();
      for (; f->i < 3; f->i++) {
        mos_wait_start(task, 1);
        mos_wait_for(task, 0, offsetof(AD_mount, time), AD_frame());
        if (task->waiting) return false;
        MOS_FALLTHROUGH;
        case 1: say("%d, at %d", (int)f->time, (int)(mos_time() - f->start));
      }
      mos_wait_start(task, 2);
      mos_wait_for(task, 0, 0, mos_sleep(10));
      if (task->waiting) return false;
      MOS_FALLTHROUGH;
    case 2:
      mos_wait_start(task, 3);
      mos_wait_for(task, 0, offsetof(AD_mount, time), AD_frame());
      if (task->waiting) return false;
      MOS_FALLTHROUGH;
    case 3: say("%d, at %d", (int)f->time, (int)(mos_time() - f->start));
  }
  return true;
}
static void AD_App_mounted(mos_frame *f) {
  static const mos_task_kind kind = {sizeof(AD_mount), 0, 0, AD_mount_run, NULL, NULL};
  AD_mount one = {.task = {.kind = &kind}};
  mos_task_own((mos_inst *)f, mos_task_go(&one.task));
}
static const mos_kind AD_App_kind = {.size = sizeof(mos_inst), .mounted = AD_App_mounted};
static mos_frame *AD_open(mos_node parent) {
  mos_frame *f = mos_frame_new(&AD_App_kind, MOS_FRAME_INST, NULL, 0, parent);
  f->root = box_new(parent, 0);
  return f;
}
static void AD_test(void) {
  fake_wait(20);
  say("20");
  fake_wait(100);
}

// tasks_of_a_service --------------------------------------------------------------------------------------------------

typedef struct AE_Store { mos_inst inst; int32_t items; } AE_Store;
static const mos_kind AE_Store_kind = {.size = sizeof(AE_Store)};
static AE_Store *AE_store;
static AE_Store *AE_store_use(void) {
  if (AE_store) return AE_store;
  AE_Store *self = mos_frame_new(&AE_Store_kind, MOS_FRAME_INST, NULL, 0, 0);
  mos_global_add(&self->inst, &AE_store);
  return AE_store = self;
}

typedef struct AE_add { mos_task task; AE_Store *self; const char *name; } AE_add;
static bool AE_add_run(mos_task *task) {
  AE_add *f = (AE_add *)task;
  switch (task->state) {
    case 0:
      mos_wait_start(task, 1);
      mos_wait_for(task, 0, 0, mos_sleep(400));
      if (task->waiting) return false;
      MOS_FALLTHROUGH;
    case 1:
      f->self->items++, mos_changed(&f->self->inst, 0, 0);
      say("%s: saved", f->name);
  }
  return true;
}
static void AE_add_cancel(mos_task *task) { say("%s: cancelled", ((AE_add *)task)->name); }
static mos_task *AE_Store_add(AE_Store *self, const char *name) {
  static const mos_task_kind kind = {sizeof(AE_add), 0, 0, AE_add_run, AE_add_cancel, NULL};
  AE_add f = {.task = {.kind = &kind}, .self = self, .name = name};
  return mos_task_go(&f.task);
}
static mos_task *AE_Store_read(void) { return nap_new("reading", NULL, " ends", NULL, 1000); }
static const mos_type AE_void = {0, NULL, NULL};
static mos_handle AE_spawn_add(AE_Store *store, const char *name) { return mos_handle_new(&store->inst, AE_Store_add(store, name), NULL, &AE_void); }

typedef struct AE_Screen { mos_inst inst; AE_Store *store; bool loads; mos_run all_run; } AE_Screen;
// `await store.add(name)` and nothing else: in the handler of a click, and in `save`.
typedef struct AE_save { mos_task task; AE_Store *store; const char *name; } AE_save;
static bool AE_save_run(mos_task *task) {
  AE_save *f = (AE_save *)task;
  switch (task->state) {
    case 0:
      mos_wait_start(task, 1);
      mos_wait_for(task, 0, 0, AE_Store_add(f->store, f->name));
      if (task->waiting) return false;
      MOS_FALLTHROUGH;
    case 1:;
  }
  return true;
}
static mos_task *AE_Screen_save(AE_Screen *self, const char *name) {
  static const mos_task_kind kind = {sizeof(AE_save), 0, 0, AE_save_run, NULL, NULL};
  AE_save f = {.task = {.kind = &kind}, .store = self->store, .name = name};
  return mos_task_go(&f.task);
}
typedef struct AE_later { mos_task task; AE_Store *store; const char *name; mos_handle spawned; } AE_later;
static bool AE_later_run(mos_task *task) {
  AE_later *f = (AE_later *)task;
  switch (task->state) {
    case 0:
      mos_wait_start(task, 1);
      mos_wait_for(task, 0, 0, mos_sleep(100));
      if (task->waiting) return false;
      MOS_FALLTHROUGH;
    case 1:
      f->spawned = AE_spawn_add(f->store, f->name);
      mos_wait_start(task, 2);
      mos_wait_for(task, 0, 0, mos_sleep(1000));
      if (task->waiting) return false;
      MOS_FALLTHROUGH;
    case 2:
      say("later ends");
      mos_handle_drop(f->spawned);
  }
  return true;
}
static void AE_later_cancel(mos_task *task) {
  say("later ends");
  if (((AE_later *)task)->spawned) mos_handle_drop(((AE_later *)task)->spawned);
}
static mos_task *AE_later_new(AE_Store *store, const char *name) {
  static const mos_task_kind kind = {sizeof(AE_later), 0, 0, AE_later_run, AE_later_cancel, NULL};
  AE_later f = {.task = {.kind = &kind}, .store = store, .name = name};
  return mos_task_go(&f.task);
}

// Who calls says who gets the task. A click on the button with this name:
static void AE_Screen_click(AE_Screen *self, const char *button) {
  if (!strcmp(button, "call")) mos_task_own(&self->store->inst, AE_Store_add(self->store, "called"));
  if (!strcmp(button, "spawn")) mos_handle_drop(AE_spawn_add(self->store, "spawned"));
  if (!strcmp(button, "await")) mos_task_own(&self->inst, AE_Screen_save(self, "awaited"));
  if (!strcmp(button, "own")) mos_task_own(&self->inst, AE_Screen_save(self, "by its own function"));
  if (!strcmp(button, "module")) mos_task_own(&self->inst, AE_later_new(self->store, "from a module"));
  mos_settle(), fake_layout();
}
static void AE_Screen_drop(mos_frame *f) { mos_frame_drop(&((AE_Screen *)f)->store->inst.frame); }
static bool AE_Screen_fetch(mos_inst *i) {
  AE_Screen *self = (AE_Screen *)i;
  if (!self->loads) return false;
  self->loads = false;
  mos_run_go(&self->all_run, i, AE_Store_read(), NULL);
  return true;
}
static const mos_kind AE_Screen_kind = {.size = sizeof(AE_Screen), .fetch = AE_Screen_fetch, .drop = AE_Screen_drop};
static AE_Screen *AE_Screen_new(mos_frame *up, uint32_t pos, mos_node parent, mos_node before) {
  AE_Screen *self = mos_frame_new(&AE_Screen_kind, MOS_FRAME_INST, up, pos, parent);
  self->store = mos_frame_keep(&AE_store_use()->inst.frame);
  self->loads = true, mos_loads_new(&self->inst);
  self->inst.frame.root = box_new(parent, before);
  return self;
}

typedef struct AE_App { mos_inst inst; AE_Store *store; bool open; AE_Screen *screen; } AE_App;
static void AE_App_update(mos_frame *f, uint32_t dirty) {
  AE_App *self = (AE_App *)f;
  MOS_UNUSED(dirty);
  mos_walk(f, 1);
  if (!self->open && self->screen) mos_frame_remove(&self->screen->inst.frame, true), self->screen = NULL;
  if (self->open && !self->screen) self->screen = AE_Screen_new(f, 2, f->root, 0);
}
static void AE_App_remove(mos_frame *f) { mos_frame_remove((mos_frame *)((AE_App *)f)->screen, false); }
static void AE_App_drop(mos_frame *f) { mos_frame_drop(&((AE_App *)f)->store->inst.frame); }
static const mos_kind AE_App_kind = {.size = sizeof(AE_App), .update = AE_App_update, .remove = AE_App_remove, .drop = AE_App_drop};
static void AE_App_set_open(AE_App *self, bool open) {
  self->open = open, mos_changed(&self->inst, 1, 0);
  mos_settle(), fake_layout();
}
static mos_frame *AE_open(mos_node parent) {
  AE_App *self = mos_frame_new(&AE_App_kind, MOS_FRAME_INST, NULL, 0, parent);
  self->store = mos_frame_keep(&AE_store_use()->inst.frame);
  self->open = true;
  self->inst.frame.root = box_new(parent, 0);
  AE_App_update(&self->inst.frame, UINT32_MAX);
  return &self->inst.frame;
}
static void AE_test(void) {
  static const char *const names[] = {"call", "spawn", "await", "own", "module"};
  AE_App *app = (AE_App *)main_frame;
  for (int i = 0; i < 5; i++) {
    say("-- %s", names[i]);
    AE_Screen_click(app->screen, names[i]);
    fake_wait(200);
    AE_App_set_open(app, false);
    fake_wait(400);
    AE_App_set_open(app, true);
  }
  say("-- the end");
  AE_Screen_click(app->screen, "call");
}

// ---------------------------------------------------------------------------------------------------------------------

static const struct {
  const char *name;
  mos_frame *(*open)(mos_node parent);
  void (*test)(void);
} programs[] = {
  {"order_of_making_and_removing", A_open, A_test}, {"disappearing_changes_what_comes_later", B_open, B_test},
  {"children_of_something_that_closes", C_open, C_test}, {"items_of_a_list", D_open, A_test}, {"the_end_of_the_program", E_open, NULL},
  {"cancel_from_the_inside_out", F_open, F_test}, {"tasks_of_the_removed", G_open, G_test}, {"two_awaits_in_one_turn", H_open, G_test},
  {"callback_after_the_end", I_open, I_test}, {"removed_while_another_is_ready", J_open, J_test}, {"reload_while_loading", K_open, K_test},
  {"things_that_wait_for_a_size", L_open, L_test}, {"branches_that_depend_on_the_width", M_open, NULL}, {"watch_order", N_open, B_test},
  {"mounts_that_never_end", O_open, O_test}, {"watch_writes_what_it_reads", P0_open, B_test}, {"watch_never_settles", P1_open, O_test},
  {"watch_nan", P2_open, B_test}, {"watch_there_and_back", P3_open, B_test}, {"sleeping_for_no_time", Q0_open, Q0_test},
  {"sleeping_for_no_time_in_a_test", Q1_open, Q1_test}, {"await_that_does_not_wait", R_open, R_test},
  {"child_that_tells_its_parent_at_once", S_open, S_test}, {"event_for_something_that_is_gone", T_open, T_test}, {"load_of_a_load", U_open, U_test},
  {"load_that_counts_its_runs", V0_open, V0_test}, {"load_that_never_waits", V1_open, V1_test}, {"reload_in_a_defer", V2_open, V2_test},
  {"mount_changes_state", W_open, NULL}, {"services_around_services", X_open, B_test}, {"replaced_services_see_each_other", Y_open, Y_test},
  {"sizes_that_never_settle", Z_open, Z_test}, {"sizes_that_depend_on_sizes", AA_open, B_test},
  {"gone_before_it_appears", AB_open, AB_test}, {"services_take_their_places", AC_open, AC_test},
  {"the_time_between_two_frames", AD_open, AD_test}, {"tasks_of_a_service", AE_open, AE_test},
};

int main(int argc, char **argv) {
  uint32_t number = argc > 1 ? (uint32_t)atoi(argv[1]) : 0;
  if (number >= sizeof programs / sizeof *programs) {
    printf("end\n");
    return 0;
  }
  printf("%s\n", programs[number].name);
  mos_window windows[] = {{.name = "App", .open = programs[number].open}};
  mos_app app = {.interface = MOS_INTERFACE, .windows = windows, .window_count = 1};
  static const mos_surroundings around = {800, 600, false, false, false, 0, true, 0, MOS_NO_CASE, true, true, false, false};
  mos_start(&app);
  main_frame = mos_window_open(0, fake_window(), &around);
  mos_settle();
  fake_layout();
  if (programs[number].test) programs[number].test();
  mos_window_closed(main_frame);
  mos_end();
  fake_reset();
  NO_BLOCKS_LEFT();
  return 0;
}
