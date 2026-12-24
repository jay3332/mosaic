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
static void Part_drop(mos_frame *f) { mos_view_drop(((Part *)f)->children); }
static mos_node Part_at(mos_frame *f, uint32_t pos, uint32_t index) { return MOS_UNUSED(index), pos == 2 ? ((Part *)f)->text : MOS_END; }
static const mos_kind Part_kind = {.size = sizeof(Part), .mounted = Part_mounted, .remove = Part_remove, .disappear = Part_disappear, .drop = Part_drop, .at = Part_at};
static Part *Part_new(mos_frame *up, uint32_t pos, mos_node parent, mos_node before, const char *name, mos_view children) {
  Part *self = mos_frame_new(&Part_kind, MOS_FRAME_INST, up, pos, parent);
  mos_frame *f = &self->inst.frame;
  self->name = name, self->children = children;
  say("%s: state", name);
  mos_run_go(&self->loaded_run, &self->inst, nap_new(name, ": load starts", ": load ends", NULL, 1000), NULL);
  f->root = box_new(parent, before);
  mos_slot_show(&self->slot, self->children, f, 1, f->root, 0);
  self->text = box_new(f->root, 0);
  mos_appear(f, 3, Part_text_appear, f);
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
static void A_block_if_remove(A_block *b, bool nodes) {
  if (!b->text) return;
  if (nodes) mos_node_remove(b->text);
  b->text = 0;
  mos_frame_remove(&b->b->inst.frame, nodes), b->b = NULL;
  say("text: disappear");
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
static void B_App_update(mos_frame *f, uint32_t dirty) {
  B_App *self = (B_App *)f;
  if (dirty & B_OPEN) {
    mos_walk(f, 1);
    if (self->open && !self->old) self->old = box_new(f->root, mos_node_after(f, 1));
    if (!self->open && self->old) {
      mos_node_remove(self->old), self->old = 0;
      self->n = 1;
      mos_changed(&self->inst, B_N, 0);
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
    mos_global_add(&the_store->inst, (void **)(void *)&the_store);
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
static void G_Editor_disappear(mos_frame *f) {
  E_App *self = (E_App *)f;
  say("noted");
  mos_task_own(&self->inst, nap_new("the draft", " starts", " ends", " is saved", 100));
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
    mos_global_add(&the_notes->inst, (void **)(void *)&the_notes);
    the_notes->run = (Fn_void)&nothing;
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
static const mos_fn_kind I_undo_kind = {sizeof(I_undo_fn), I_undo_drop, I_undo_visit};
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
  K_data_start(self);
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

typedef struct Cell { mos_inst inst; int32_t number; } Cell;
static const mos_kind Cell_kind = {.size = sizeof(Cell)};
static Cell *Cell_new(mos_frame *up, uint32_t pos, mos_node parent, mos_node before, int32_t number) {
  Cell *self = mos_frame_new(&Cell_kind, MOS_FRAME_INST, up, pos, parent);
  self->number = number;
  say("make cell %d", (int)number);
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
  if (!self->many) self->many = Cell_new(f, 3, f->root, mos_node_after(f, 3), mos_mul_i32(self->columns, 10, 0));
  else self->many->number = mos_mul_i32(self->columns, 10, 0);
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
  mos_node_watch_size(p->root, panel);
  panel->last = Cell_new(p, 4, p->root, 0, 99);
  return f;
}
static void L_test(void) { click(0); }

// branches_that_depend_on_the_width -----------------------------------------------------------------------------------

typedef struct Width_Page { mos_inst inst; const char *name; } Width_Page;
static void Width_Page_disappear(mos_frame *f) { say("the %s page goes", ((Width_Page *)f)->name); }
static const mos_kind Width_Page_kind = {.size = sizeof(Width_Page), .disappear = Width_Page_disappear};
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
  mos_node_watch_size(self->box, self);
  self->branch = branch;
  if (!branch) return;
  Width_Page *page = self->page = mos_frame_new(&Width_Page_kind, MOS_FRAME_INST, f, branch + 1u, self->box);
  page->name = branch == 1 ? "wide" : "narrow";
  say("load the %s page", page->name);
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
  {"mounts_that_never_end", O_open, O_test},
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
  static const mos_surroundings around = {800, 600, false, false, false, 0};
  mos_start(&app);
  mos_frame *main = mos_window_open(0, fake_window(), &around);
  mos_settle();
  fake_layout();
  if (programs[number].test) programs[number].test();
  mos_window_closed(main);
  mos_end();
  NO_BLOCKS_LEFT();
  return 0;
}
