// Turns at their edges, which chapter 14 of the specification describes: things that are removed before anyone saw them, the end of windows and services,
// the last round, code that removes what it belongs to, and events that change what a pass is going through. Each part prints what happens; what
// must happen stands above it.
#include "test.h"

static void say(const char *what, int32_t n) { printf("  %s %d\n", what, n); }

static mos_style plain;
static mos_node box_new(mos_node parent, mos_node before) { return mos_node_new(parent, before, MOS_NODE_BOX, &plain); }
static mos_frame *(*opens)(mos_node parent);
static mos_frame *open_app(mos_node parent) { return opens(parent); }
static mos_frame *open_window(void) {
  static const mos_surroundings around = {800, 600, false, false, false, 0, true, 0, MOS_NO_CASE, true, true, false, false};
  mos_frame *main = mos_window_open(0, fake_window(), &around);
  mos_settle();
  fake_layout();
  return main;
}
static void begin(const char *what, mos_frame *(*open)(mos_node parent)) {
  static const mos_window windows[] = {{.name = "App", .open = open_app}};
  static const mos_app app = {.interface = MOS_INTERFACE, .windows = windows, .window_count = 1};
  printf("%s\n", what);
  mos_start(&app);
  opens = open;
}
static void finish(void) {
  mos_end();
  fake_reset();
  NO_BLOCKS_LEFT();
}

// A component of one node that says everything that happens to it.
typedef struct Loud { mos_inst inst; int32_t number; } Loud;
static void Loud_mounted(mos_frame *f) { say("mount", ((Loud *)f)->number); }
static void Loud_disappear(mos_frame *f) { say("disappear", ((Loud *)f)->number); }
static const mos_kind Loud_kind = {.size = sizeof(Loud), .mounted = Loud_mounted, .disappear = Loud_disappear};
static Loud *Loud_new(mos_frame *up, uint32_t pos, mos_node parent, mos_node before, int32_t number) {
  Loud *self = mos_frame_new(&Loud_kind, MOS_FRAME_INST, up, pos, parent);
  self->number = number;
  self->inst.frame.root = box_new(parent, before);
  say("make", number);
  return self;
}

// Removed before the first layout -------------------------------------------------------------------------------------
//
//   component App {
//     state count = 0
//     Column {
//       if count == 1 { Text("a", on appear => print("appear 9"), on disappear => print("disappear 9"))  Loud(1, on made => count += 1) }
//       if count >= 1 { Loud(2) }
//     }
//   }
// Loud 1 and the text are made in the first round after `count = 1`, and are gone in the next one: they get neither `mount` nor `appear`, and then no
// `disappear` either. The second time `made` isn't sent.

typedef struct Early {
  mos_inst inst;
  int32_t count;
  Loud *one, *two;
  mos_node text; // of the branch with Loud 1
  mos_frame *text_wait;
} Early;
static bool Early_text_appear(void *cx, const void *data) { return MOS_UNUSED(cx), MOS_UNUSED(data), say("appear", 9), true; }
static mos_node Early_at(mos_frame *f, uint32_t pos, uint32_t index) {
  Early *self = (Early *)f;
  MOS_UNUSED(index);
  switch (pos) {
    case 0:
    case 1: if (self->one) return self->one->inst.frame.root; MOS_FALLTHROUGH;
    case 2: if (self->two) return self->two->inst.frame.root; MOS_FALLTHROUGH;
    default: return 0;
  }
}
static bool Early_text_disappear(void *cx, const void *data) { return MOS_UNUSED(cx), MOS_UNUSED(data), say("disappear", 9), true; }
static void Early_if_remove(Early *self, bool nodes) {
  if (!self->one) return;
  if (nodes) mos_node_remove(self->text);
  mos_frame_remove(&self->one->inst.frame, nodes), self->one = NULL;
  if (mos_appeared(&self->text_wait)) mos_ending(&self->inst.frame, Early_text_disappear);
}
static void Early_update(mos_frame *f, uint32_t dirty) {
  Early *self = (Early *)f;
  MOS_UNUSED(dirty);
  mos_walk(f, 1);
  if (self->count != 1) Early_if_remove(self, true);
  if (self->count == 1 && !self->one) {
    mos_node before = mos_node_after(f, 1);
    self->text = box_new(f->root, before);
    mos_appear(f, 1, Early_text_appear, f, &self->text_wait);
    self->one = Loud_new(f, 3, f->root, before, 1);
    // An event that the child sends while it is made. A cell that changed again is a reason for another pass.
    if (self->two == NULL) self->count++, mos_changed(&self->inst, 1, 0);
  }
  mos_walk(f, 4);
  if (self->count >= 1 && !self->two) self->two = Loud_new(f, 5, f->root, 0, 2);
}
static void Early_remove(mos_frame *f) {
  Early *self = (Early *)f;
  if (self->two) mos_frame_remove(&self->two->inst.frame, false);
  Early_if_remove(self, false);
}
static const mos_kind Early_kind = {.size = sizeof(Early), .update = Early_update, .remove = Early_remove, .at = Early_at};
static mos_frame *Early_open(mos_node parent) {
  Early *self = mos_frame_new(&Early_kind, MOS_FRAME_INST, NULL, 0, parent);
  self->inst.frame.root = box_new(parent, 0);
  return &self->inst.frame;
}
static void removed_before_the_first_layout(void) {
  begin("removed before the first layout", Early_open);
  Early *app = (Early *)open_window();
  app->count = 1, mos_changed(&app->inst, 1, 0), mos_settle(), fake_layout();
  app->count = 0, mos_changed(&app->inst, 1, 0), mos_settle(), fake_layout();
  say("--", 0);
  app->count = 1, mos_changed(&app->inst, 1, 0), mos_settle(), fake_layout(); // with Loud 2 there, Loud 1 stays
  finish();
}

// Windows and services at the end -------------------------------------------------------------------------------------
//
//   component App { consume counter  Text("app", on disappear => counter.add(1))  mount { defer counter.add(10) } }
//   service counter { consume last  state count = 0  func add(n: int) { count += n }  watch count { print("count $count"); last.add(100) } }
//   service last { state sum = 0  func add(n: int) { sum += n }  watch sum { print("sum $sum") }  … }
//
// Closing a window is a turn, so the watches see both changes at its end, and the services are still there. Then the services
// are removed in one turn, `counter` first: `last` is gone too when watches could hear what `counter` has added to it.

typedef struct Counter { mos_inst inst; int32_t count, watched, number; struct Counter *next; } Counter;
static Counter *counters[2]; // `last`, `counter`
static void Counter_add(Counter *self, int32_t n) { self->count += n, mos_changed(&self->inst, 0, 0); }
static bool Counter_watch(mos_inst *i) {
  Counter *self = (Counter *)i;
  if (self->count == self->watched) return false;
  mos_due(0);
  self->watched = self->count;
  say(self->next ? "count" : "sum", self->count);
  if (self->next) Counter_add(self->next, 100);
  return true;
}
static void Counter_disappear(mos_frame *f) { MOS_UNUSED(f); }
static bool Counter_mount_run(mos_task *task) { return mos_rest(task, 1); }
typedef struct { mos_task task; Counter *self; } Counter_mount;
static void Counter_mount_cancel(mos_task *task) {
  Counter *self = ((Counter_mount *)task)->self;
  say("service ends", self->number);
  CHECK(counters[self->number] == self, "what a service does last finds another one in its place");
  if (self->next) Counter_add(self->next, 1000); // from a `defer`
}
static void Counter_drop(mos_frame *f) { if (((Counter *)f)->next) mos_frame_drop(&((Counter *)f)->next->inst.frame); }
static const mos_kind Counter_kind = {.size = sizeof(Counter), .watch = Counter_watch, .disappear = Counter_disappear, .drop = Counter_drop};
static Counter *counter_use(int32_t number) {
  if (!counters[number]) {
    static const mos_task_kind kind = {sizeof(Counter_mount), 0, 0, Counter_mount_run, Counter_mount_cancel, NULL};
    Counter *next = number ? counter_use(number - 1) : NULL, *self = mos_frame_new(&Counter_kind, MOS_FRAME_INST, NULL, 0, 0);
    self->number = number, self->next = next;
    Counter_mount m = {.task = {.kind = &kind}, .self = self};
    mos_task_own(&self->inst, mos_task_go(&m.task));
    mos_global_add(&self->inst, &counters[number]);
    counters[number] = self;
  }
  return mos_frame_keep(&counters[number]->inst.frame);
}
typedef struct User { mos_inst inst; Counter *counter; } User;
typedef struct { mos_task task; User *self; } User_mount;
static bool User_mount_run(mos_task *task) { return mos_rest(task, 1); }
static void User_mount_cancel(mos_task *task) { Counter_add(((User_mount *)task)->self->counter, 10); }
static void User_mounted(mos_frame *f) {
  static const mos_task_kind kind = {sizeof(User_mount), 0, 0, User_mount_run, User_mount_cancel, NULL};
  User_mount m = {.task = {.kind = &kind}, .self = (User *)f};
  mos_task_own((mos_inst *)f, mos_task_go(&m.task));
}
static void User_disappear(mos_frame *f) { Counter_add(((User *)f)->counter, 1); }
static void User_drop(mos_frame *f) { mos_frame_drop(&((User *)f)->counter->inst.frame); }
static const mos_kind User_kind = {.size = sizeof(User), .mounted = User_mounted, .disappear = User_disappear, .drop = User_drop};
static mos_frame *User_open(mos_node parent) {
  User *self = mos_frame_new(&User_kind, MOS_FRAME_INST, NULL, 0, parent);
  self->counter = counter_use(1);
  self->inst.frame.root = box_new(parent, 0);
  return &self->inst.frame;
}
static void the_end(void) {
  begin("the end of windows and services", User_open);
  open_window();
  mos_frame *second = open_window();
  open_window();
  say("close one", 0);
  mos_window_closed(second);
  say("end", 0);
  finish();
  CHECK(!counters[0] && !counters[1], "services are still there");
}

// A service that changes while it is made ------------------------------------------------------------------------------
//
//   component App { state open = false  if open { Reading() } }
//   component Reading { consume ledger }
//   service ledger {
//     consume notes  state n = 0  state made = begin()
//     func begin() -> int { n += 1  notes.add()  return 0 }
//     watch n { print("ledger $n") }
//   }
//   service notes { state n = 0  func add() { n += 1 }  watch n { print("notes $n") } }
//
// `ledger` waits for its watches before it has a place in the tree. When it is complete it stands after `notes`, so its watch is the second one.

typedef struct Book { mos_inst inst; const char *name; int32_t n, watched; } Book;
static Book *notes, *ledger;
static bool Book_watch(mos_inst *i) {
  Book *self = (Book *)i;
  if (self->n == self->watched) return false;
  mos_due(0);
  self->watched = self->n;
  say(self->name, self->n);
  return true;
}
static const mos_kind Book_kind = {.size = sizeof(Book), .watch = Book_watch};
static Book *Book_new(const char *name) {
  Book *self = mos_frame_new(&Book_kind, MOS_FRAME_INST, NULL, 0, 0);
  self->name = name;
  return self;
}
static Book *notes_use(void) {
  if (notes) return notes;
  Book *self = Book_new("notes");
  mos_global_add(&self->inst, &notes);
  return notes = self;
}
static Book *ledger_use(void) {
  if (ledger) return ledger;
  Book *other = notes_use(), *self = Book_new("ledger");
  self->n++, mos_changed(&self->inst, 0, 0);
  other->n++, mos_changed(&other->inst, 0, 0);
  mos_global_add(&self->inst, &ledger);
  return ledger = self;
}
static void Reading_update(mos_frame *f, uint32_t dirty) { MOS_UNUSED(dirty), mos_walk(f, 1), ledger_use(); }
static const mos_kind Reading_kind = {.size = sizeof(mos_inst), .update = Reading_update};
static mos_frame *Reading_open(mos_node parent) { return mos_frame_new(&Reading_kind, MOS_FRAME_INST, NULL, 0, parent); }
static void a_service_that_changes_while_it_is_made(void) {
  begin("a service that changes while it is made", Reading_open);
  mos_changed((mos_inst *)open_window(), 1, 0), mos_settle();
  finish();
  CHECK(!notes && !ledger, "services are still there");
}

// The last round ------------------------------------------------------------------------------------------------------
//
//   component App { property limit: int  property shown: bool  state n = 0  if shown { "$n" }  watch n { if n < limit { n += 1 } } }
//
// `n = 1` starts the watch `limit` times, in as many rounds. With 100 the turn ends when no view shows `n`, because nothing is out of date after round
// 100. Views are updated in a round that starts nothing, so with a view the most is 99.

typedef struct Rounds { mos_inst inst; int32_t n, watched, limit, runs, updates; bool shown; } Rounds;
static bool Rounds_watch(mos_inst *i) {
  Rounds *self = (Rounds *)i;
  if (self->n == self->watched) return false;
  mos_due(0);
  self->watched = self->n;
  self->runs++;
  if (self->n < self->limit) self->n++, mos_changed(i, self->shown, 0);
  return true;
}
static void Rounds_update(mos_frame *f, uint32_t dirty) { ((Rounds *)f)->updates += dirty; }
static const mos_kind Rounds_kind = {.size = sizeof(Rounds), .watch = Rounds_watch, .update = Rounds_update};
static mos_frame *Rounds_open(mos_node parent) { return mos_frame_new(&Rounds_kind, MOS_FRAME_INST, NULL, 0, parent); }
static void rounds(int32_t limit, bool shown) {
  begin("rounds", Rounds_open);
  Rounds *app = (Rounds *)open_window();
  app->shown = shown, app->limit = limit, app->n = 1;
  mos_changed(&app->inst, shown, 0);
  mos_settle();
  say(shown ? "runs of the watch, with a view" : "runs of the watch", app->runs);
  say("updates", app->updates);
  // Every turn counts from zero.
  app->n = app->limit - 97, mos_changed(&app->inst, shown, 0), mos_settle();
  say("runs of the watch", app->runs);
  finish();
}

// Code that removes what it belongs to --------------------------------------------------------------------------------
//
//   component App {
//     state items = [0, 1, 2, 3, 4]  state log = 0
//     for i in items key i { Child(i, on close(i) => items = items.filter(x => x != i)) }
//   }
//   component Child {
//     property number: int  event close(number: int)  state count = 0
//     Box(on click { close(number)  count += 1  print("click $count")  close(number + 1) })
//     watch count { print("watch $count")  if count % 2 == 1 { close(number)  count += 1 } }
//     mount { await clock.sleep(5ms)  close(number)  print("woke $number")  await clock.sleep(5ms)  print("never") }
//   }

typedef struct Child { mos_inst inst; int32_t number, count, watched; void (*close)(void *cx, int32_t number); void *cx; } Child;
typedef struct Parent { mos_inst inst; int32_t items[5]; uint32_t count; mos_each each; } Parent;
static void close(Child *self, int32_t number) { if (self->close) self->close(self->cx, number); }
static bool Child_click(void *cx, const void *data) {
  Child *self = cx;
  MOS_UNUSED(data);
  close(self, self->number);
  self->count++, mos_changed(&self->inst, 1, 0);
  say("click", self->number);
  close(self, self->number + 1);
  return true;
}
static bool Child_watch(mos_inst *i) {
  Child *self = (Child *)i;
  if (self->count == self->watched) return false;
  mos_due(0);
  self->watched = self->count;
  say("watch", self->count);
  if (self->count % 2) {
    close(self, self->number);
    self->count++, mos_changed(i, 1, 0); // starts it once more, in the next round, before the views are updated
  }
  return true;
}
static void Child_update(mos_frame *f, uint32_t dirty) { MOS_UNUSED(dirty), say("update", ((Child *)f)->number); }
typedef struct { mos_task task; Child *self; mos_str kept; } Child_mount;
static bool Child_mount_run(mos_task *task) {
  Child_mount *f = (Child_mount *)task;
  switch (task->state) {
    case 0:
      f->kept = mos_str_of_i64(f->self->number);
      mos_wait_start(task, 1);
      mos_wait_for(task, 0, 0, mos_sleep(5));
      if (task->waiting) return false;
      MOS_FALLTHROUGH;
    case 1:
      if (f->self->number == 3) close(f->self, 3);
      say("woke", f->self->number);
      mos_wait_start(task, 2);
      mos_wait_for(task, 0, 0, mos_sleep(5));
      if (task->waiting) return false;
      MOS_FALLTHROUGH;
    case 2: say("woke again", f->self->number);
  }
  mos_str_drop(f->kept);
  return true;
}
static void Child_mount_cancel(mos_task *task) { say("cancelled", ((Child_mount *)task)->self->number), mos_str_drop(((Child_mount *)task)->kept); }
static void Child_mounted(mos_frame *f) {
  static const mos_task_kind kind = {sizeof(Child_mount), 0, 0, Child_mount_run, Child_mount_cancel, NULL};
  Child_mount m = {.task = {.kind = &kind}, .self = (Child *)f};
  mos_task_own((mos_inst *)f, mos_task_go(&m.task));
}
static void Child_remove(mos_frame *f) { ((Child *)f)->close = NULL; }
static void Child_disappear(mos_frame *f) { say("disappear", ((Child *)f)->number); }
static const mos_kind Child_kind = {.size = sizeof(Child), .watch = Child_watch, .update = Child_update, .mounted = Child_mounted, .remove = Child_remove, .disappear = Child_disappear};
static void Parent_close(void *cx, int32_t number) {
  Parent *self = cx;
  for (uint32_t i = 0; i < self->count; i++)
    if (self->items[i] == number) {
      memmove(self->items + i, self->items + i + 1, (--self->count - i) * sizeof *self->items);
      mos_changed(&self->inst, 1, 0);
      return;
    }
}
static uint32_t Parent_hash(void *cx, uint32_t i) { return mos_hash_u32((uint32_t)((Parent *)cx)->items[i]); }
static bool Parent_same(void *cx, uint32_t i, mos_frame *item) { return ((Child *)item)->number == ((Parent *)cx)->items[i]; }
static mos_frame *Parent_make(void *cx, uint32_t i, mos_node before) {
  static const mos_handler on[] = {{MOS_ON_CLICK, Child_click}};
  Parent *self = cx;
  mos_frame *f = &self->inst.frame;
  Child *c = mos_frame_new(&Child_kind, MOS_FRAME_INST | MOS_FRAME_ITEM, f, 1, f->root);
  c->number = self->items[i], c->close = Parent_close, c->cx = self;
  c->inst.frame.root = box_new(f->root, before);
  mos_node_on(c->inst.frame.root, on, 1, c);
  return &c->inst.frame;
}
static void Parent_set(void *cx, uint32_t i, mos_frame *item) { MOS_UNUSED(cx), MOS_UNUSED(i), mos_frame_update(item); }
static const mos_each_kind Parent_each = {Parent_hash, Parent_same, Parent_make, Parent_set, 0};
static void Parent_update(mos_frame *f, uint32_t dirty) {
  Parent *self = (Parent *)f;
  MOS_UNUSED(dirty);
  mos_walk(f, 1);
  mos_each_update(&self->each, &Parent_each, self, self->count, f, 1);
}
static mos_node Parent_at(mos_frame *f, uint32_t pos, uint32_t index) { return pos <= 1 ? mos_each_at(&((Parent *)f)->each, index) : 0; }
static void Parent_remove(mos_frame *f) { mos_each_remove(&((Parent *)f)->each, false); }
static const mos_kind Parent_kind = {.size = sizeof(Parent), .update = Parent_update, .remove = Parent_remove, .at = Parent_at};
static mos_frame *Parent_open(mos_node parent) {
  Parent *self = mos_frame_new(&Parent_kind, MOS_FRAME_INST, NULL, 0, parent);
  self->inst.frame.root = box_new(parent, 0);
  for (int32_t i = 0; i < 5; i++) self->items[self->count++] = i;
  Parent_update(&self->inst.frame, UINT32_MAX);
  return &self->inst.frame;
}
static void removing_oneself(void) {
  begin("code that removes what it belongs to", Parent_open);
  Parent *app = (Parent *)open_window();
  Child *zero = (Child *)app->each.items[0], *four = (Child *)app->each.items[4];
  mos_frame_keep(&zero->inst.frame); // as a function that captured it does
  fake_send(zero->inst.frame.root, MOS_ON_CLICK, NULL); // removes 0 and 1. The watch of 0 still runs before that, twice
  say("left", (int32_t)app->count);
  // A function that still has the instance changes it: nobody looks, and nobody is told.
  Child_click(zero, NULL);
  mos_settle();
  mos_frame_drop(&zero->inst.frame);
  four->count = 1, mos_changed(&four->inst, 1, 0), mos_settle(), fake_layout(); // the watch of 4 removes 4
  say("left", (int32_t)app->count);
  fake_wait(20); // 3 removes itself in its task
  finish();
}

// What still works after a component is gone ---------------------------------------------------------------------------
//
//   component App { state open = true  provide level = count + 1  state count = 0  if open { Reader() } }
//   component Reader {
//     consume level  state own = 0
//     computed sum = level * 10000 + window.width
//     computed twice = own * 2
//     state undo = () => {}
//     "$sum"
//     mount { let say = () => { own += 1  print("sum $sum, twice $twice") }  undo = say  … say is also kept elsewhere … }
//     on click => focus.to("x")
//   }
// The function goes on after Reader is removed, and after its window is closed: computed values follow what they are made of, and `focus.to` does nothing.

typedef struct Provider { mos_inst inst; mos_source level_source; int32_t count; struct Reader *reader; bool open; } Provider;
typedef struct Reader {
  mos_inst inst;
  Provider *level;
  mos_link link_level, link_window;
  mos_around *window;
  int32_t own, sum, twice, updates;
  struct Reader *undo; // what the function captured
} Reader;
enum { READER_LEVEL = 1, READER_WIDTH = 2, READER_SUM = 4, READER_TWICE = 8 };
static const mos_follow Reader_level_cells[] = {{0, READER_SUM}};
static const mos_follow Reader_window_cells[] = {{0, READER_SUM}, {0, 0}, {0, 0}, {0, 0}, {0, 0}, {0, 0}, {0, 0}};
static int32_t Reader_sum(Reader *self) {
  if (self->inst.frame.stale & READER_SUM) {
    self->inst.frame.stale &= ~(uint32_t)READER_SUM;
    mos_look(&self->link_level), mos_look(&self->link_window);
    int32_t value = (self->level->count + 1) * 10000 + (int32_t)self->window->now.window_width;
    if (value != self->sum) self->sum = value, self->inst.frame.dirty |= READER_SUM;
  }
  return self->sum;
}
static int32_t Reader_twice(Reader *self) {
  if (self->inst.frame.stale & READER_TWICE) self->inst.frame.stale &= ~(uint32_t)READER_TWICE, self->twice = self->own * 2;
  return self->twice;
}
static void Reader_say(Reader *self) {
  self->own++, mos_changed(&self->inst, 0, READER_TWICE);
  printf("  sum %d, twice %d\n", Reader_sum(self), Reader_twice(self));
}
static void Reader_update(mos_frame *f, uint32_t dirty) {
  Reader *self = (Reader *)f;
  Reader_sum(self), dirty |= f->dirty, f->dirty = 0;
  if (dirty & READER_SUM) say("shows", self->sum);
}
static void Reader_drop(mos_frame *f) {
  Reader *self = (Reader *)f;
  if (self->undo) mos_frame_drop(&self->undo->inst.frame);
  mos_follow_end(&self->link_level), mos_frame_drop(&self->level->inst.frame);
  mos_follow_end(&self->link_window), mos_around_drop(self->window);
  say("dropped", self->own);
}
static void Reader_visit(const void *f, mos_visitor *v) { mos_see(v, ((const Reader *)f)->undo, mos_frame_visit), mos_see(v, ((const Reader *)f)->level, mos_frame_visit); }
static const mos_kind Reader_kind = {.size = sizeof(Reader), .update = Reader_update, .drop = Reader_drop, .visit = Reader_visit};
static bool Provider_spread(mos_inst *i) { return i->frame.dirty & 1 && mos_source_changed(&((Provider *)i)->level_source, 1); }
static void Provider_tell(mos_inst *i, uint32_t cells) { mos_source_stale(&((Provider *)i)->level_source, cells & 1); }
static void Provider_update(mos_frame *f, uint32_t dirty) {
  Provider *self = (Provider *)f;
  MOS_UNUSED(dirty);
  mos_walk(f, 1);
  if (self->open && !self->reader) {
    Reader *r = self->reader = mos_frame_new(&Reader_kind, MOS_FRAME_INST, f, 2, f->root);
    r->level = mos_frame_keep(f), r->window = mos_around_of(f, 0);
    mos_follow_start(&r->link_level, &self->level_source, &r->inst, Reader_level_cells);
    mos_follow_start(&r->link_window, &r->window->source, &r->inst, Reader_window_cells);
    r->inst.frame.stale = READER_SUM | READER_TWICE;
    r->inst.frame.root = box_new(f->root, 0);
    r->undo = mos_frame_keep(&r->inst.frame);
    Reader_update(&r->inst.frame, UINT32_MAX);
  }
  if (!self->open && self->reader) mos_frame_remove(&self->reader->inst.frame, true), self->reader = NULL;
}
static void Provider_remove(mos_frame *f) {
  if (((Provider *)f)->reader) mos_frame_remove(&((Provider *)f)->reader->inst.frame, false), ((Provider *)f)->reader = NULL;
}
static void Provider_drop(mos_frame *f) { say("dropped the provider", ((Provider *)f)->count); }
static void Provider_visit(const void *f, mos_visitor *v) { MOS_UNUSED(f), MOS_UNUSED(v); }
static const mos_kind Provider_kind = {.size = sizeof(Provider), .update = Provider_update, .remove = Provider_remove, .drop = Provider_drop, .spread = Provider_spread, .tell = Provider_tell, .visit = Provider_visit};
static mos_frame *Provider_open(mos_node parent) {
  Provider *self = mos_frame_new(&Provider_kind, MOS_FRAME_INST, NULL, 0, parent);
  self->inst.frame.root = box_new(parent, 0);
  self->open = true;
  Provider_update(&self->inst.frame, UINT32_MAX);
  return &self->inst.frame;
}
static void after_removing(void) {
  static mos_surroundings around = {500, 600, false, false, false, 0, true, 0, MOS_NO_CASE, true, true, false, false};
  begin("what still works after a component is gone", Provider_open);
  open_window();
  Provider *app = (Provider *)open_window();
  Reader *reader = mos_frame_keep(&app->reader->inst.frame);
  mos_focus_in(&reader->inst, MOS_EMPTY);
  Reader_say(reader);
  app->count = 1, mos_changed(&app->inst, 1, 0), mos_settle();
  mos_surroundings_set(&app->inst.frame, &around), mos_settle();
  Reader_say(reader), mos_settle();
  app->open = false, mos_changed(&app->inst, 2, 0), mos_settle();
  say("removed", 0);
  Reader_say(reader), mos_settle();
  app->count = 2, mos_changed(&app->inst, 1, 0), mos_settle();
  Reader_say(reader);
  around.window_width = 400, mos_surroundings_set(&app->inst.frame, &around), mos_settle();
  Reader_say(reader), mos_settle();
  mos_focus_in(&reader->inst, MOS_EMPTY); // its node may be another one by now
  say("closed", 0);
  mos_window_closed(&app->inst.frame);
  Reader_say(reader);
  reader->level->count = 3, mos_changed(&reader->level->inst, 1, 0); // a function of App that somebody has
  Reader_say(reader);
  mos_frame_drop(&reader->inst.frame);
  finish();
}

// A handler reads `sum` before anybody was told that `level` has changed: that notes the bit of `sum`, and Reader still has to be updated, now and
// with every later change.
static void read_early(void) {
  begin("a value that is read before others hear of its change", Provider_open);
  static const mos_follow level_cells[] = {{READER_SUM, READER_SUM}};
  Provider *app = (Provider *)open_window();
  app->reader->link_level.map = level_cells;
  app->count = 1, mos_changed(&app->inst, 1, 0);
  say("reads", Reader_sum(app->reader)), mos_settle();
  app->count = 2, mos_changed(&app->inst, 1, 0), mos_settle();
  finish();
}

// Changes behind the pass ---------------------------------------------------------------------------------------------
//
//   component App {
//     state a = 0  state page: View = "first"
//     Column {
//       Counted(a: a)
//       if a == 0 { Text("old", on disappear => counted.n += 1) }     // through a function that Counted gave away
//       page                                                          // the block "first" has `on disappear => page = "third"`
//     }
//   }
//   component Counted {
//     property a: int  state n = 0
//     "$a $n"  if a == 0 { Text("its own old", on disappear => n += 10) }
//     watch n { print("watch $n") }
//   }
//
// `a`, `n` and `page` are changed together. When both "old" disappear, the pass has been at "$a $n" already, so it is updated in the next round, after
// the watch. `page` is written while "second" is taking the place of "first".

typedef struct Counted { mos_inst inst; int32_t a, n, n_seen; bool old; } Counted;
static bool Counted_watch(mos_inst *i) {
  Counted *self = (Counted *)i;
  if (self->n == self->n_seen) return false;
  mos_due(0);
  self->n_seen = self->n;
  say("watch", self->n);
  return true;
}
static void Counted_update(mos_frame *f, uint32_t dirty) {
  Counted *self = (Counted *)f;
  MOS_UNUSED(dirty);
  printf("  shows %d %d\n", self->a, self->n);
  mos_walk(f, 0);
  if (self->a && self->old) self->old = false, say("its own old goes", 0), self->n += 10, mos_changed(&self->inst, 2, 0);
}
static const mos_kind Counted_kind = {.size = sizeof(Counted), .watch = Counted_watch, .update = Counted_update};
typedef struct Behind { mos_inst inst; int32_t a; Counted *counted; bool old; mos_view page; mos_slot slot; } Behind;
typedef struct Paged { mos_frame frame; Behind *app; } Paged;
static mos_str Behind_text(const char *text) { return mos_str_utf8(text, strlen(text)); }
static void Behind_set_page(Behind *self, mos_view given) {
  mos_view old = self->page;
  self->page = given;
  mos_view_drop(old);
  mos_changed(&self->inst, 1, 0);
}
static void Paged_disappear(mos_frame *f) {
  say("the first page goes", 0);
  Behind_set_page(((Paged *)f)->app, mos_view_text(Behind_text("third")));
}
static const mos_kind Paged_kind = {.size = sizeof(Paged), .disappear = Paged_disappear};
static mos_frame *Paged_show(void *of, mos_frame *up, uint32_t pos, mos_node parent, mos_node before) {
  Paged *p = mos_frame_new(&Paged_kind, 0, up, pos, parent);
  p->app = (Behind *)up, p->frame.root = box_new(parent, before);
  return MOS_UNUSED(of), &p->frame;
}
static const mos_view_kind Paged_view = {NULL, Paged_show, mos_view_same, NULL};
static mos_node Behind_at(mos_frame *f, uint32_t pos, uint32_t index) { return MOS_UNUSED(index), pos == 4 ? mos_node_first(((Behind *)f)->slot.shown) : 0; }
static void Behind_update(mos_frame *f, uint32_t dirty) {
  Behind *self = (Behind *)f;
  MOS_UNUSED(dirty);
  mos_walk(f, 0);
  if (self->counted->a != self->a) self->counted->a = self->a, mos_props_changed(&self->counted->inst, 1, 0);
  mos_frame_update(&self->counted->inst.frame);
  mos_walk(f, 1);
  if (self->a && self->old) self->old = false, say("old goes", 0), self->counted->n++, mos_changed(&self->counted->inst, 2, 0);
  mos_walk(f, 4);
  mos_slot_change(&self->slot, self->page, f, 4, f->root);
  mos_str text = self->slot.kind == &mos_text_view ? fake_text(self->slot.shown->root, MOS_P_TEXT) : NULL;
  if (text) printf("  the page is %.*s\n", FAKE_TEXT(text));
}
static void Behind_remove(mos_frame *f) { mos_slot_remove(&((Behind *)f)->slot, false), mos_frame_remove(&((Behind *)f)->counted->inst.frame, false); }
static void Behind_drop(mos_frame *f) { mos_view_drop(((Behind *)f)->page); }
static const mos_kind Behind_kind = {.size = sizeof(Behind), .update = Behind_update, .remove = Behind_remove, .drop = Behind_drop, .at = Behind_at};
static mos_frame *Behind_open(mos_node parent) {
  Behind *self = mos_frame_new(&Behind_kind, MOS_FRAME_INST, NULL, 0, parent);
  mos_frame *f = &self->inst.frame;
  f->root = box_new(parent, 0);
  self->old = true, self->page = (mos_view){&Paged_view, NULL};
  self->counted = mos_frame_new(&Counted_kind, MOS_FRAME_INST, f, 0, f->root);
  self->counted->inst.frame.root = box_new(f->root, 0), self->counted->old = true;
  mos_slot_show(&self->slot, self->page, f, 4, f->root, 0);
  return f;
}
static void behind_the_pass(void) {
  begin("changes behind the pass", Behind_open);
  Behind *app = (Behind *)open_window();
  app->counted->n = 1, mos_changed(&app->counted->inst, 2, 0);
  app->a = 1, mos_changed(&app->inst, 1, 0);
  Behind_set_page(app, mos_view_text(Behind_text("second")));
  mos_settle();
  finish();
}

// A change of something that is still being made ---------------------------------------------------------------------
//
//   component App { state shown = false  Column { if shown { Quick() } } }
//   component Quick { async computed answer = known()  Column { for part in answer?.parts ?? [] { Text(part) }  Loud(3) } }
//
// `answer` is there at once, which changes Quick before it has its views. The list asks for all that comes before it in the tree, and Quick itself
// must not be updated then: it has only half of its views. It is updated in the next pass.

typedef struct Quick { mos_inst inst; Loud *loud; } Quick;
typedef struct Shows { mos_inst inst; Quick *quick; bool shown; } Shows;
static void Quick_update(mos_frame *f, uint32_t dirty) { say(((Quick *)f)->loud ? "update, complete" : "update of a half", (int32_t)dirty); }
static void Quick_remove(mos_frame *f) { mos_frame_remove(&((Quick *)f)->loud->inst.frame, false); }
static const mos_kind Quick_kind = {.size = sizeof(Quick), .update = Quick_update, .remove = Quick_remove};
static Quick *Quick_new(mos_frame *up, uint32_t pos, mos_node parent) {
  Quick *self = mos_frame_new(&Quick_kind, MOS_FRAME_INST, up, pos, parent);
  mos_frame *f = &self->inst.frame;
  mos_changed(&self->inst, 1, 0);
  f->root = box_new(parent, 0);
  mos_walk(f, 1);
  self->loud = Loud_new(f, 3, f->root, 0, 3);
  return self;
}
static void Shows_update(mos_frame *f, uint32_t dirty) {
  Shows *self = (Shows *)f;
  MOS_UNUSED(dirty);
  mos_walk(f, 1);
  if (self->shown && !self->quick) self->quick = Quick_new(f, 2, f->root);
}
static void Shows_remove(mos_frame *f) { mos_frame_remove(&((Shows *)f)->quick->inst.frame, false); }
static const mos_kind Shows_kind = {.size = sizeof(Shows), .update = Shows_update, .remove = Shows_remove};
static mos_frame *Shows_open(mos_node parent) {
  Shows *self = mos_frame_new(&Shows_kind, MOS_FRAME_INST, NULL, 0, parent);
  self->inst.frame.root = box_new(parent, 0);
  return &self->inst.frame;
}
static void changed_while_it_is_made(void) {
  begin("a change of something that is still being made", Shows_open);
  Shows *app = (Shows *)open_window();
  app->shown = true, mos_changed(&app->inst, 1, 0), mos_settle(), fake_layout();
  finish();
}

// What is done in a root view --------------------------------------------------------------------------------------------
//
//   component Asks {
//     state shown = true
//     watch self.hovered { print("hovered ${self.hovered}") }
//     watch self.focused { print("focused ${self.focused}") }
//     if shown { Box() } else { Box() }
//   }
// Both change in one turn. What nobody asks for makes none. Another root begins with what the last one had, so that only a difference is told.

typedef struct Asks { mos_inst inst; bool is_hovered, is_focused, hovered_seen, focused_seen; } Asks;
static void Asks_states(mos_inst *i, uint32_t holds) {
  Asks *self = (Asks *)i;
  if (self->is_hovered != (holds >> MOS_IS_HOVERED & 1)) self->is_hovered = !self->is_hovered, mos_changed(i, 0, 0);
  if (self->is_focused != (holds >> MOS_IS_FOCUSED & 1)) self->is_focused = !self->is_focused, mos_changed(i, 0, 0);
}
static bool Asks_watch(mos_inst *i) {
  Asks *self = (Asks *)i;
  bool started = false;
  if (self->is_hovered != self->hovered_seen) self->hovered_seen = self->is_hovered, say("hovered", self->is_hovered), started = true;
  if (self->is_focused != self->focused_seen) self->focused_seen = self->is_focused, say("focused", self->is_focused), started = true;
  return started;
}
static const mos_kind Asks_kind = {.size = sizeof(Asks), .watch = Asks_watch, .states = Asks_states};
static void Asks_root(Asks *self, mos_node parent) {
  mos_frame *f = &self->inst.frame;
  if (f->root) mos_node_remove(f->root);
  f->root = box_new(parent, 0);
  mos_node_watch_state(f->root, self, 1 << MOS_IS_HOVERED | 1 << MOS_IS_FOCUSED,
                       (uint32_t)self->is_hovered << MOS_IS_HOVERED | (uint32_t)self->is_focused << MOS_IS_FOCUSED);
}
static mos_frame *Asks_open(mos_node parent) {
  Asks *self = mos_frame_new(&Asks_kind, MOS_FRAME_INST, NULL, 0, parent);
  Asks_root(self, parent);
  return &self->inst.frame;
}
static void in_a_root_view(void) {
  begin("what is done in a root view", Asks_open);
  Asks *app = (Asks *)open_window();
  uint32_t turn = mos_turn;
  fake_states(app->inst.frame.root, 1 << MOS_IS_HOVERED | 1 << MOS_IS_FOCUSED);
  say("turns", (int32_t)(mos_turn - turn));
  fake_states(app->inst.frame.root, 1 << MOS_IS_HOVERED | 1 << MOS_IS_PRESSED | 1 << MOS_IS_FOCUSED);
  say("turns", (int32_t)(mos_turn - turn));
  Asks_root(app, app->inst.frame.parent);
  fake_states(app->inst.frame.root, 1 << MOS_IS_FOCUSED);
  // Without a root it hears after the next layout that nothing holds, but not if it has another one by then.
  mos_root_gone(&app->inst.frame);
  fake_layout();
  say("turns", (int32_t)(mos_turn - turn));
  mos_node_remove(app->inst.frame.root), app->inst.frame.root = 0;
  mos_root_gone(&app->inst.frame);
  fake_layout();
  say("turns", (int32_t)(mos_turn - turn));
  finish();
}

// Values that can't be worked out -------------------------------------------------------------------------------------
//
//   component App {
//     state items = [0, 1]  state rounds = 0
//     if items.length > 1 { Item(items, 1) }
//     watch rounds { if rounds > 0 { rounds -= 1  if rounds == 0 { items.add(…) } } }
//   }
//   component Item { property items: List<int>  property index: int  watch items[index] { print("item") } }
// Item goes away in the same turn in which its item does, or the item comes back before anybody needs it: the program goes on. What is still needed
// when nothing else is left to do stops the program, which is in stops.c.

typedef struct Item Item;
typedef struct Lists { mos_inst inst; int32_t count, rounds, added; Item *item; } Lists;
struct Item { mos_inst inst; Lists *of; int32_t index, seen; };
static void Item_now(mos_inst *i, void *now) {
  Item *self = (Item *)i;
  int32_t found = (int32_t)mos_index(self->index, (uint32_t)self->of->count, 0) + self->of->added * 10;
  if (now) *(int32_t *)now = found;
}
static bool Item_watch(mos_inst *i) {
  Item *self = (Item *)i;
  int32_t now;
  if (!mos_has_value(i, Item_now, &now)) return mos_put_off(i, Item_now), false;
  if (now == self->seen) return false;
  mos_due(0);
  self->seen = now;
  return say("item", now), true;
}
static const mos_kind Item_kind = {.size = sizeof(Item), .watch = Item_watch};
static bool Lists_watch(mos_inst *i) {
  Lists *self = (Lists *)i;
  if (!self->rounds) return false;
  mos_due(0);
  if (!--self->rounds) self->count++, self->added++, mos_changed(&self->item->inst, 0, 0);
  mos_changed(i, 1, 0);
  return true;
}
static void Lists_update(mos_frame *f, uint32_t dirty) {
  Lists *self = (Lists *)f;
  MOS_UNUSED(dirty);
  mos_walk(f, 1);
  if (self->count > 1 || !self->item) return;
  say("no item", self->item->index);
  mos_frame_remove(&self->item->inst.frame, true), self->item = NULL;
}
static void Lists_remove(mos_frame *f) { if (((Lists *)f)->item) mos_frame_remove(&((Lists *)f)->item->inst.frame, false); }
static const mos_kind Lists_kind = {.size = sizeof(Lists), .watch = Lists_watch, .update = Lists_update, .remove = Lists_remove};
static mos_frame *Lists_open(mos_node parent) {
  Lists *self = mos_frame_new(&Lists_kind, MOS_FRAME_INST, NULL, 0, parent);
  self->inst.frame.root = box_new(parent, 0);
  self->count = 2;
  self->item = mos_frame_new(&Item_kind, MOS_FRAME_INST, &self->inst.frame, 1, self->inst.frame.root);
  self->item->inst.frame.root = box_new(self->inst.frame.root, 0);
  self->item->of = self, self->item->index = self->item->seen = 1;
  return &self->inst.frame;
}
static void says_why(mos_inst *i, void *into) {
  MOS_UNUSED(i);
  if (!into) mos_stop_str("program.panic", mos_str_ascii("nobody gets to know why", 23), 0);
}
static void put_off(void) {
  begin("a value that is missing until the views are updated", Lists_open);
  Lists *app = (Lists *)open_window();
  // It comes back in the second round, after the item has looked for it.
  app->count = 1, app->rounds = 2;
  mos_changed(&app->inst, 1, 0), mos_changed(&app->item->inst, 0, 0), mos_settle(), fake_layout();
  app->count = 1;
  mos_changed(&app->inst, 1, 0), mos_changed(&app->item->inst, 0, 0), mos_settle(), fake_layout();
  say("is there", app->item != NULL);
  say("has a value", mos_has_value(&app->inst, says_why, NULL)); // and `finish` finds no message
  finish();
}

int main(int argc, char **argv) {
  MOS_UNUSED(argc), MOS_UNUSED(argv);
  removed_before_the_first_layout();
  the_end();
  a_service_that_changes_while_it_is_made();
  rounds(99, true);
  rounds(100, false); // what comes after is in stops.c
  removing_oneself();
  after_removing();
  read_early();
  behind_the_pass();
  changed_while_it_is_made();
  in_a_root_view();
  put_off();
  return 0;
}
