// View values, contexts and lists of views without a node around them, against a function that says what must be on the screen.
//
//   context level: int = 100
//
//   component App {
//     state a = 0, b = 0, which = 0, twice = false
//     provide level = b % 5
//     func badge(n: int) -> View { Text("badge $n $a")  if b % 2 == 1 { Text("odd") } }
//     Column {
//       Text("a $a")
//       Frame(twice: twice) { Text("in $a")  Frame(twice: b % 3 == 0) { Text("inner $b")  Level() } }
//       Frame(twice: twice, children: match which { case 0 => badge(a)  case 1 => badge(b)  case 2 => "plain"  case _ => .empty })
//       Text("end")
//     }
//   }
//   component Frame {
//     property twice: bool
//     property children: View
//     consume level as up
//     provide level = up + 1
//     Text("up $up")  children  if twice { Text("again")  children }
//   }
//   component Level { consume level  Text("level $level") }
#include "test.h"

static const mos_prop text_props[] = {MOS_PROP_SLOT(MOS_P_TEXT, 0)};
static mos_style text_style = {text_props, NULL, 1, 0, 1, 0};
static mos_style plain = {NULL, NULL, 0, 0, 0, 0};
static MOS_LITERAL(s_end, 3, 3, "end");
static MOS_LITERAL(s_odd, 3, 3, "odd");
static MOS_LITERAL(s_again, 5, 5, "again");
static MOS_LITERAL(s_plain, 5, 5, "plain");
static MOS_LITERAL(s_a, 2, 2, "a ");
static MOS_LITERAL(s_in, 3, 3, "in ");
static MOS_LITERAL(s_up, 3, 3, "up ");
static MOS_LITERAL(s_inner, 6, 6, "inner ");
static MOS_LITERAL(s_badge, 6, 6, "badge ");
static MOS_LITERAL(s_level, 6, 6, "level ");
static MOS_LITERAL(s_space, 1, 1, " ");

static mos_node text_new(mos_node parent, mos_node before) { return mos_node_new(parent, before, MOS_NODE_TEXT, &text_style); }
static void text_set(mos_node node, mos_str given) { mos_set_str(node, MOS_AT_SLOT(0, 0), given); }

// The context ---------------------------------------------------------------------------------------------------------

typedef struct level_context {
  mos_source source;
  mos_inst *in; // the instance that provides it; null for the default
  int32_t (*get)(mos_inst *in);
  int32_t value;
} level_context;
static level_context level_default = {{NULL, 0}, NULL, NULL, 100};
enum { LEVEL_ID = 1 };
static int32_t level_get(const level_context *c) { return c->get ? c->get(c->in) : c->value; }
static level_context *level_use(mos_frame *up, uint32_t pos) {
  level_context *c = (level_context *)mos_provided(up, pos, LEVEL_ID);
  if (!c) return &level_default;
  if (c->in) mos_keep(&c->in->frame);
  return c;
}
static void level_leave(level_context *c) {
  if (c->in) mos_frame_drop(&c->in->frame);
}

// Level ---------------------------------------------------------------------------------------------------------------

typedef struct Level {
  mos_inst inst;
  level_context *level;
  mos_link link_level;
} Level;
enum { LEVEL_LEVEL = 1 };
static const mos_follow Level_level_cells[] = {{LEVEL_LEVEL, 0}};
static void Level_update(mos_frame *f, uint32_t dirty) {
  Level *self = (Level *)f;
  if (!(dirty & LEVEL_LEVEL)) return;
  mos_look(&self->link_level);
  text_set(f->root, MOS_FORMAT(MOS_S(MOS_STR(s_level)), MOS_I(level_get(self->level))));
}
static void Level_drop(mos_frame *f) { mos_follow_end(&((Level *)f)->link_level), level_leave(((Level *)f)->level); }
static const mos_kind Level_kind = {.name = "Level", .size = sizeof(Level), .update = Level_update, .drop = Level_drop};
static Level *Level_new(mos_frame *up, uint32_t pos, mos_node parent, mos_node before) {
  Level *self = mos_frame_new(&Level_kind, MOS_FRAME_INST, up, pos, parent);
  self->level = level_use(up, pos);
  mos_follow_start(&self->link_level, &self->level->source, &self->inst, Level_level_cells);
  self->inst.frame.root = text_new(parent, before);
  Level_update(&self->inst.frame, UINT32_MAX);
  return self;
}

// Frame ---------------------------------------------------------------------------------------------------------------

typedef struct Frame {
  mos_inst inst;
  bool twice;
  mos_view children;
  level_context *up;
  mos_link link_up;
  level_context level;
  mos_node text_up, text_again;
  mos_slot slot_1, slot_2;
} Frame;
enum { FRAME_TWICE = 1, FRAME_CHILDREN = 2, FRAME_UP = 4, FRAME_LEVEL = 8 };
static const mos_follow Frame_up_cells[] = {{FRAME_UP, FRAME_LEVEL}};

static int32_t Frame_level(mos_inst *i) {
  Frame *self = (Frame *)i;
  if (i->frame.stale & FRAME_LEVEL) {
    i->frame.stale &= ~(uint32_t)FRAME_LEVEL;
    mos_look(&self->link_up);
    int32_t value = mos_add_i32(level_get(self->up), 1, 0);
    if (value != self->level.value) self->level.value = value, i->frame.dirty |= FRAME_LEVEL;
  }
  return self->level.value;
}
static void Frame_tell(mos_inst *i, uint32_t cells) {
  if (cells & FRAME_LEVEL) mos_source_stale(&((Frame *)i)->level.source, 1);
}
static bool Frame_spread(mos_inst *i) {
  Frame_level(i);
  return i->frame.dirty & FRAME_LEVEL && mos_source_changed(&((Frame *)i)->level.source, 1);
}
static const void *Frame_provided(mos_frame *f, uint32_t pos, uint32_t id) { return MOS_UNUSED(pos), id == LEVEL_ID ? &((Frame *)f)->level : NULL; }

static mos_node Frame_at(mos_frame *f, uint32_t pos, uint32_t index) {
  Frame *self = (Frame *)f;
  MOS_UNUSED(index);
  switch (pos) {
    case 0: return self->text_up;
    case 2: // after `children`
      if (self->text_again) return self->text_again;
      break;
  }
  return MOS_END; // after `if`, and after the `children` in it
}
static void Frame_nodes(mos_frame *f, void (*each)(mos_node)) {
  Frame *self = (Frame *)f;
  each(self->text_up);
  mos_frame_nodes(self->slot_1.shown, each);
  if (self->text_again) each(self->text_again);
  mos_frame_nodes(self->slot_2.shown, each);
}
static void Frame_show(Frame *self, uint32_t dirty) {
  mos_frame *f = &self->inst.frame;
  if (dirty & FRAME_UP) {
    mos_look(&self->link_up);
    text_set(self->text_up, MOS_FORMAT(MOS_S(MOS_STR(s_up)), MOS_I(level_get(self->up))));
  }
  if (dirty & FRAME_CHILDREN) {
    mos_walk(f, 1);
    mos_slot_change(&self->slot_1, self->children, f, 1, f->parent);
  }
  if (dirty & FRAME_TWICE) {
    mos_walk(f, 3);
    if (self->twice && !self->text_again) {
      mos_node before = mos_node_after(f, 3);
      self->text_again = text_new(f->parent, before);
      text_set(self->text_again, MOS_STR(s_again));
      mos_slot_change(&self->slot_2, self->children, f, 5, f->parent); // as generated code does the first time and later
      return;
    }
    if (!self->twice && self->text_again) {
      mos_slot_remove(&self->slot_2, true);
      mos_node_remove(self->text_again), self->text_again = 0;
    }
  }
  if (dirty & FRAME_CHILDREN && self->text_again) {
    mos_walk(f, 5);
    mos_slot_change(&self->slot_2, self->children, f, 5, f->parent);
  }
}
static void Frame_update(mos_frame *f, uint32_t dirty) { Frame_show((Frame *)f, dirty); }
static void Frame_remove(mos_frame *f) {
  Frame *self = (Frame *)f;
  mos_slot_remove(&self->slot_2, false);
  mos_slot_remove(&self->slot_1, false);
}
static void Frame_drop(mos_frame *f) {
  Frame *self = (Frame *)f;
  mos_view_drop(self->children), mos_follow_end(&self->link_up), level_leave(self->up);
}
static const mos_kind Frame_kind = {.name = "Frame", .size = sizeof(Frame), .update = Frame_update, .remove = Frame_remove, .drop = Frame_drop, .at = Frame_at, .nodes = Frame_nodes,
  .tell = Frame_tell, .spread = Frame_spread, .provided = Frame_provided};
static Frame *Frame_new(mos_frame *up, uint32_t pos, mos_node parent, mos_node before, bool twice, mos_view children) {
  Frame *self = mos_frame_new(&Frame_kind, MOS_FRAME_INST, up, pos, parent);
  mos_frame *f = &self->inst.frame;
  self->twice = twice, self->children = children;
  self->up = level_use(up, pos);
  mos_follow_start(&self->link_up, &self->up->source, &self->inst, Frame_up_cells);
  self->level = (level_context){{NULL, 0}, &self->inst, Frame_level, 0};
  f->stale = FRAME_LEVEL;
  Frame_level(&self->inst), f->dirty = 0;
  self->text_up = text_new(parent, before);
  Frame_show(self, UINT32_MAX);
  return self;
}
static void Frame_set_twice(Frame *self, bool twice) {
  if (twice == self->twice) return;
  self->twice = twice;
  mos_props_changed(&self->inst, FRAME_TWICE, 0);
}
static void Frame_set_children(Frame *self, mos_view children) {
  if (children.kind == self->children.kind && children.of == self->children.of) {
    mos_view_drop(children);
    return;
  }
  mos_view old = self->children;
  self->children = children;
  mos_view_drop(old);
  mos_props_changed(&self->inst, FRAME_CHILDREN, 0);
}

// App -----------------------------------------------------------------------------------------------------------------

typedef struct App {
  mos_inst inst;
  int32_t a, b, which;
  bool twice;
  level_context level;
  mos_shows shows;
  mos_node text_a, text_end;
  Frame *frame_1, *frame_3;
} App;
enum { APP_A = 1, APP_B = 2, APP_WHICH = 4, APP_TWICE = 8, APP_LEVEL = 16 };

// `badge(n)`: a block with a captured value
typedef struct App_badge_value {
  uint32_t owners;
  App *self;
  int32_t n;
} App_badge_value;
typedef struct App_badge {
  mos_shown shown;
  int32_t n;
  mos_node text, text_odd;
} App_badge;
enum { APP_BADGE_N = 1 << 8 };
static void App_badge_show(App_badge *b, uint32_t dirty) {
  App *self = b->shown.block.self;
  mos_frame *f = &b->shown.block.frame;
  if (dirty & (APP_BADGE_N | APP_A)) text_set(b->text, MOS_FORMAT(MOS_S(MOS_STR(s_badge)), MOS_I(b->n), MOS_S(MOS_STR(s_space)), MOS_I(self->a)));
  if (dirty & APP_B) {
    mos_walk(f, 1);
    bool odd = mos_rem_i32(self->b, 2, 0) == 1;
    if (odd && !b->text_odd) b->text_odd = text_new(f->parent, mos_node_after(f, 1)), text_set(b->text_odd, MOS_STR(s_odd));
    if (!odd && b->text_odd) mos_node_remove(b->text_odd), b->text_odd = 0;
  }
}
static void App_badge_update(mos_frame *f, uint32_t dirty) { App_badge_show((App_badge *)f, dirty); }
static mos_node App_badge_at(mos_frame *f, uint32_t pos, uint32_t index) { return MOS_UNUSED(index), pos == 0 ? ((App_badge *)f)->text : MOS_END; }
static void App_badge_nodes(mos_frame *f, void (*each)(mos_node)) {
  each(((App_badge *)f)->text);
  if (((App_badge *)f)->text_odd) each(((App_badge *)f)->text_odd);
}
static void App_badge_remove(mos_frame *f) { mos_shown_unlink((mos_shown *)f); }
static void App_shown_drop(mos_frame *f) { mos_shown_drop((mos_shown *)f); }
static const mos_kind App_badge_kind = {.name = "App.badge", .size = sizeof(App_badge), .update = App_badge_update, .remove = App_badge_remove, .drop = App_shown_drop, .at = App_badge_at, .nodes = App_badge_nodes};
static mos_frame *App_badge_make(void *of, mos_frame *up, uint32_t pos, mos_node parent, mos_node before);
static bool App_badge_change(mos_frame *shown, void *of) {
  App_badge *b = (App_badge *)shown;
  App_badge_value *v = of;
  if (b->shown.block.self != v->self) return false;
  mos_view old = b->shown.view;
  b->shown.view = mos_view_keep((mos_view){old.kind, of});
  mos_view_drop(old);
  if (v->n != b->n) b->n = v->n, shown->dirty |= APP_BADGE_N;
  mos_frame_update(shown);
  return true;
}
static void App_badge_free(void *of) {
  mos_frame_drop(&((App_badge_value *)of)->self->inst.frame);
  mos_free(of, sizeof(App_badge_value));
}
static const mos_view_kind App_badge_view = {App_badge_free, App_badge_make, App_badge_change, NULL};
static mos_frame *App_badge_make(void *of, mos_frame *up, uint32_t pos, mos_node parent, mos_node before) {
  App_badge_value *v = of;
  App_badge *b = mos_shown_new(&App_badge_kind, (mos_view){&App_badge_view, of}, v->self, &v->self->shows, up, pos, parent);
  b->n = v->n;
  b->text = text_new(parent, before);
  App_badge_show(b, UINT32_MAX);
  return &b->shown.block.frame;
}
static mos_view App_badge_new(App *self, int32_t n) {
  App_badge_value *v = mos_alloc(sizeof *v);
  *v = (App_badge_value){1, mos_frame_keep(&self->inst.frame), n};
  return (mos_view){&App_badge_view, v};
}

// `{ Text("inner $b")  Level() }`
typedef struct App_2 {
  mos_shown shown;
  mos_node text;
  Level *level;
} App_2;
static void App_2_update(mos_frame *f, uint32_t dirty) {
  App_2 *b = (App_2 *)f;
  if (dirty & APP_B) text_set(b->text, MOS_FORMAT(MOS_S(MOS_STR(s_inner)), MOS_I(((App *)b->shown.block.self)->b)));
}
static mos_node App_2_at(mos_frame *f, uint32_t pos, uint32_t index) { return MOS_UNUSED(index), pos == 0 ? ((App_2 *)f)->text : MOS_END; }
static void App_2_nodes(mos_frame *f, void (*each)(mos_node)) { each(((App_2 *)f)->text), each(((App_2 *)f)->level->inst.frame.root); }
static void App_2_remove(mos_frame *f) { mos_shown_unlink((mos_shown *)f), mos_frame_remove(&((App_2 *)f)->level->inst.frame, false); }
static const mos_kind App_2_kind = {.name = "App.Frame.Frame", .size = sizeof(App_2), .update = App_2_update, .remove = App_2_remove, .drop = App_shown_drop, .at = App_2_at, .nodes = App_2_nodes};
static mos_frame *App_2_make(void *of, mos_frame *up, uint32_t pos, mos_node parent, mos_node before);
static const mos_view_kind App_2_view = {mos_view_free, App_2_make, mos_view_same, mos_frame_visit};
static mos_frame *App_2_make(void *of, mos_frame *up, uint32_t pos, mos_node parent, mos_node before) {
  App_2 *b = mos_shown_new(&App_2_kind, (mos_view){&App_2_view, of}, of, &((App *)of)->shows, up, pos, parent);
  mos_frame *f = &b->shown.block.frame;
  b->text = text_new(parent, before);
  b->level = Level_new(f, 1, parent, before);
  App_2_update(f, UINT32_MAX);
  return f;
}

// `{ Text("in $a")  Frame(twice: b % 3 == 0) { … } }`
typedef struct App_1 {
  mos_shown shown;
  mos_node text;
  Frame *frame;
} App_1;
static void App_1_update(mos_frame *f, uint32_t dirty) {
  App_1 *b = (App_1 *)f;
  App *self = b->shown.block.self;
  if (dirty & APP_A) text_set(b->text, MOS_FORMAT(MOS_S(MOS_STR(s_in)), MOS_I(self->a)));
  if (dirty & APP_B) {
    mos_walk(f, 1);
    Frame_set_twice(b->frame, mos_rem_i32(self->b, 3, 0) == 0);
    mos_frame_update(&b->frame->inst.frame);
  }
}
static mos_node App_1_at(mos_frame *f, uint32_t pos, uint32_t index) { return MOS_UNUSED(index), pos == 0 ? ((App_1 *)f)->text : MOS_END; }
static void App_1_nodes(mos_frame *f, void (*each)(mos_node)) { each(((App_1 *)f)->text), mos_frame_nodes(&((App_1 *)f)->frame->inst.frame, each); }
static void App_1_remove(mos_frame *f) { mos_shown_unlink((mos_shown *)f), mos_frame_remove(&((App_1 *)f)->frame->inst.frame, false); }
static const mos_kind App_1_kind = {.name = "App.Frame", .size = sizeof(App_1), .update = App_1_update, .remove = App_1_remove, .drop = App_shown_drop, .at = App_1_at, .nodes = App_1_nodes};
static mos_frame *App_1_make(void *of, mos_frame *up, uint32_t pos, mos_node parent, mos_node before);
static const mos_view_kind App_1_view = {mos_view_free, App_1_make, mos_view_same, mos_frame_visit};
static mos_frame *App_1_make(void *of, mos_frame *up, uint32_t pos, mos_node parent, mos_node before) {
  App *self = of;
  App_1 *b = mos_shown_new(&App_1_kind, (mos_view){&App_1_view, of}, self, &self->shows, up, pos, parent);
  mos_frame *f = &b->shown.block.frame;
  b->text = text_new(parent, before);
  b->frame = Frame_new(f, 1, parent, before, mos_rem_i32(self->b, 3, 0) == 0, (mos_view){&App_2_view, mos_frame_keep(&self->inst.frame)});
  App_1_update(f, APP_A);
  return f;
}

static int32_t App_level(mos_inst *i) {
  App *self = (App *)i;
  if (i->frame.stale & APP_LEVEL) {
    i->frame.stale &= ~(uint32_t)APP_LEVEL;
    int32_t value = mos_rem_i32(self->b, 5, 0);
    if (value != self->level.value) self->level.value = value, i->frame.dirty |= APP_LEVEL;
  }
  return self->level.value;
}
static void App_tell(mos_inst *i, uint32_t cells) {
  if (cells & APP_LEVEL) mos_source_stale(&((App *)i)->level.source, 1);
}
static bool App_spread(mos_inst *i) {
  App_level(i);
  return i->frame.dirty & APP_LEVEL && mos_source_changed(&((App *)i)->level.source, 1);
}
static const void *App_provided(mos_frame *f, uint32_t pos, uint32_t id) { return MOS_UNUSED(pos), id == LEVEL_ID ? &((App *)f)->level : NULL; }

static mos_view App_which(App *self) {
  switch (self->which) {
    case 0: return App_badge_new(self, self->a);
    case 1: return App_badge_new(self, self->b);
    case 2: return mos_view_text(MOS_STR(s_plain));
    default: return MOS_NO_VIEW;
  }
}
static mos_node App_at(mos_frame *f, uint32_t pos, uint32_t index) {
  App *self = (App *)f;
  mos_node n;
  MOS_UNUSED(index);
  switch (pos) {
    case 2: // in Column, after the first Frame; what follows may not be made yet
      if ((n = mos_node_first((mos_frame *)self->frame_3))) return n;
      MOS_FALLTHROUGH;
    case 4: return self->text_end;
  }
  return MOS_END;
}
static void App_update(mos_frame *f, uint32_t dirty) {
  App *self = (App *)f;
  mos_shows_changed(&self->shows, dirty);
  if (dirty & APP_A) text_set(self->text_a, MOS_FORMAT(MOS_S(MOS_STR(s_a)), MOS_I(self->a)));
  mos_walk(f, 1);
  if (dirty & APP_TWICE) Frame_set_twice(self->frame_1, self->twice);
  mos_frame_update(&self->frame_1->inst.frame);
  mos_walk(f, 3);
  if (dirty & APP_TWICE) Frame_set_twice(self->frame_3, self->twice);
  if (dirty & (APP_WHICH | APP_A | APP_B)) Frame_set_children(self->frame_3, App_which(self));
  mos_frame_update(&self->frame_3->inst.frame);
}
static void App_remove(mos_frame *f) {
  mos_frame_remove(&((App *)f)->frame_3->inst.frame, false);
  mos_frame_remove(&((App *)f)->frame_1->inst.frame, false);
}
static const mos_kind App_kind = {.name = "App", .size = sizeof(App), .update = App_update, .remove = App_remove, .at = App_at, .tell = App_tell, .spread = App_spread, .provided = App_provided};
static mos_frame *App_open(mos_node parent) {
  App *self = mos_frame_new(&App_kind, MOS_FRAME_INST, NULL, 0, parent);
  mos_frame *f = &self->inst.frame;
  self->level = (level_context){{NULL, 0}, &self->inst, App_level, 0};
  f->root = mos_node_new(parent, 0, MOS_NODE_COLUMN, &plain);
  self->text_a = text_new(f->root, 0);
  text_set(self->text_a, MOS_FORMAT(MOS_S(MOS_STR(s_a)), MOS_I(self->a)));
  self->frame_1 = Frame_new(f, 1, f->root, 0, self->twice, (mos_view){&App_1_view, mos_frame_keep(f)});
  self->frame_3 = Frame_new(f, 3, f->root, 0, self->twice, App_which(self));
  self->text_end = text_new(f->root, 0);
  text_set(self->text_end, MOS_STR(s_end));
  return f;
}

// What must be there --------------------------------------------------------------------------------------------------

static mos_node next_node;
static uint32_t next_index;
static App *app_now;
static void expect(const char *format, int32_t x, int32_t y) {
  char want[64];
  snprintf(want, sizeof want, format, (int)x, (int)y);
  mos_node n = fake_child(next_node, next_index++);
  mos_str s = n ? fake_text(n, MOS_P_TEXT) : NULL;
  see(want, strlen(want));
  CHECK(s && s->bytes == strlen(want) && memcmp(s->text, want, s->bytes) == 0, "view %u is \"%.*s\" and not \"%s\"", next_index - 1, s ? (int)s->bytes : 0, s ? s->text : "", want);
}
static void inner(int32_t level) { expect("inner %d", app_now->b, 0), expect("level %d", level, 0); }
static void first(int32_t level) {
  expect("in %d", app_now->a, 0);
  expect("up %d", level, 0);
  inner(level + 1);
  if (app_now->b % 3 == 0) expect("again", 0, 0), inner(level + 1);
}
static void second(int32_t level) {
  MOS_UNUSED(level);
  if (app_now->which == 2) expect("plain", 0, 0);
  if (app_now->which > 1) return;
  expect("badge %d %d", app_now->which ? app_now->b : app_now->a, app_now->a);
  if (app_now->b % 2 == 1) expect("odd", 0, 0);
}
static void expect_all(void) {
  int32_t level = app_now->b % 5;
  next_node = app_now->inst.frame.root, next_index = 0;
  expect("a %d", app_now->a, 0);
  expect("up %d", level, 0), first(level + 1);
  if (app_now->twice) expect("again", 0, 0), first(level + 1);
  expect("up %d", level, 0), second(level + 1);
  if (app_now->twice) expect("again", 0, 0), second(level + 1);
  expect("end", 0, 0);
  CHECK(!fake_child(next_node, next_index), "there are more views");
}

int main(void) {
  static const mos_window windows[] = {{.name = "App", .open = App_open}};
  static const mos_app app = {.interface = MOS_INTERFACE, .windows = windows, .window_count = 1};
  mos_start(&app);
  for (int round = 0; round < 1000; round++) {
    static const mos_surroundings around = {800, 600, false, false, false, 0, true, 0, MOS_NO_CASE, true, true, false, false};
    app_now = (App *)mos_window_open(0, fake_window(), &around);
    expect_all();
    for (int step = 0; step < 20; step++) {
      uint32_t cells = 0;
      if (below(3) == 0) app_now->a = (int32_t)below(6), cells |= APP_A;
      if (below(3) == 0) app_now->b = (int32_t)below(12), cells |= APP_B;
      if (below(3) == 0) app_now->which = (int32_t)below(4), cells |= APP_WHICH;
      if (below(3) == 0) app_now->twice = below(2), cells |= APP_TWICE;
      if (cells) mos_changed(&app_now->inst, cells, cells & APP_B ? APP_LEVEL : 0);
      uint64_t same = fake_same;
      mos_settle();
      expect_all();
      see_number(fake_same - same);
    }
    mos_window_closed(&app_now->inst.frame);
    mos_end();
    fake_reset();
    NO_BLOCKS_LEFT();
  }
  report("views");
  return 0;
}
