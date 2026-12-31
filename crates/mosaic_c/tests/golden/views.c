// ===== program.c
// Made by the Mosaic compiler. Changes are lost.
#include "mosaic/program.h"

typedef struct Views_Main Views_Main;
typedef struct List List;
typedef struct List_34 List_34;
struct Views_Main {
  mos_inst inst;
  List *list_40;
};
typedef struct Task {
  int32_t id;
  bool done;
  mos_str title;
} Task;
MOS_INLINE void Task_keep(const Task *x) { mos_keep(x->title); }
MOS_INLINE void Task_drop(Task *x) { mos_str_drop(x->title); }
MOS_COPIES(Task)
typedef struct Tuple_int_Task {
  int32_t _0;
  Task _1;
} Tuple_int_Task;
MOS_INLINE void Tuple_int_Task_keep(const Tuple_int_Task *x) { Task_keep(&x->_1); }
MOS_INLINE void Tuple_int_Task_drop(Tuple_int_Task *x) { Task_drop(&x->_1); }
MOS_COPIES(Tuple_int_Task)
MOS_TYPE(Tuple_int_Task)
MOS_LIST(List_Tuple_int_Task, Tuple_int_Task, Tuple_int_Task_type)
typedef struct Line Line;
typedef struct Line_events Line_events;
MOS_TYPE(Task)
MOS_LIST(List_Task, Task, Task_type)
struct List_34_list {
  List *self;
  mos_node parent;
  List_Tuple_int_Task items;
  uint32_t count, dirty;
};
struct List_34 {
  mos_block block;
  int32_t i;
  Task task_;
  Line *line_35;
};
struct List {
  mos_inst inst;
  List_Task tasks;
  int32_t left;
  int32_t watch_24;
  mos_run watch_24_run;
  mos_node text_33;
  mos_each for_34;
};

static int32_t List_left(List *self) {
  if (self->inst.frame.stale & 1) {
    self->inst.frame.stale &= ~(uint32_t)1;
    int32_t value_;
    {
      int32_t out = 0;
      List_Task t1 = List_Task_keep(self->tasks);
      MOS_EACH(Task, x, t1) {
        int32_t n = out;
        out = x->done ? n : n + 1;
      }
      List_Task_drop(t1);
      value_ = out;
    }
    self->left = value_;
  }
  return self->left;
}

static MOS_LITERAL(s__of_b6ec9766, 4, 4, " of ");
struct Line_events {
  void (*toggle)(void *cx);
};
struct Line {
  mos_inst inst;
  const Line_events *on;
  void *cx;
  Task task_;
  int32_t seen;
  mos_node text_16, text_17;
  uint8_t if_17;
};
enum {T_color_surface, T_color_text, T_color_focus, T_font_body, T_motion_settle, T_motion_enter, T_motion_exit};
static const mos_prop List_text_33_props[] = {MOS_PROP_SLOT(MOS_P_TEXT, 0)};
static mos_style List_text_33 = {List_text_33_props, NULL, 1, 0, 1, 0};
static MOS_LITERAL(s_done_81a316c3, 5, 5, "done ");
static const mos_prop Line_row_7_props[] = {MOS_PROP_F32(MOS_P_GAP, 4.0f), MOS_PROP_SLOT(MOS_P_OPACITY, 0)};
static const mos_cond Line_row_7_when_0[] = {{MOS_WHEN_INTERACTION, MOS_IS_HOVERED, 0, 0}};
static const mos_prop Line_row_7_if_0[] = {MOS_PROP_U32(MOS_P_BACKGROUND, 0xEEEEEEFF)};
static const mos_rule Line_row_7_rules[] = {{Line_row_7_when_0, Line_row_7_if_0, 1}};
static mos_style Line_row_7 = {Line_row_7_props, Line_row_7_rules, 2, 1, 1, 0};
typedef struct Point {
  double x;
  double y;
} Point;
typedef struct Size {
  double width;
  double height;
} Size;
typedef struct Modifiers {
  bool shift;
  bool control;
  bool alt;
  bool meta;
} Modifiers;
typedef struct Pointer {
  Point position;
  Point window_position;
  Size view_size;
  uint8_t kind;
  uint8_t button;
  double pressure;
  Modifiers modifiers;
  int32_t id;
  int32_t clicks;
} Pointer;

static void Line_on_click(Line *self, const Pointer *it) {
  MOS_UNUSED(it);
  self->seen = mos_add_i32(self->seen, 1, MOS_AT(0, 11));
  mos_changed(&self->inst, 2, 0);
  if (self->on && self->on->toggle) self->on->toggle(self->cx);
}

static void Line_if_17_remove(Line *self, bool nodes) {
  if (self->if_17 == 1) {
    if (nodes) {
      mos_node_remove(self->text_17);
    }
  }
  self->if_17 = 0;
}
static void Line_if_17(Line *self, uint32_t dirty) {
  mos_frame *f = &self->inst.frame;
  mos_node before = 0;
  if (dirty & 1) {
    mos_walk(f, 1);
    uint8_t branch = self->task_.done ? 1 : 0;
    if (branch != self->if_17) {
      Line_if_17_remove(self, true);
      before = mos_node_after(f, 1);
      self->if_17 = branch;
      dirty = UINT32_MAX;
      if (branch) self->text_17 = mos_node_new(f->root, before, MOS_NODE_TEXT, &List_text_33);
    }
  }
  switch (self->if_17) {
    case 1:
      if (dirty & 2) {
        mos_set_str(self->text_17, MOS_AT_SLOT(0, 0), MOS_FORMAT(MOS_S(MOS_STR(s_done_81a316c3)), MOS_I(self->seen)));
      }
      break;
  }
}
static void Line_show(mos_frame *f, uint32_t dirty) {
  Line *self = (Line *)f;
  if (dirty & 1) mos_set_f32(f->root, MOS_AT_SLOT(0, 0), self->task_.done ? 0.5 : 1.0);
  if (dirty & 1) {
    mos_set_str(self->text_16, MOS_AT_SLOT(0, 0), mos_str_keep(self->task_.title));
  }
  if (dirty & 3) Line_if_17(self, dirty);
}
static bool Line_row_7_click(void *cx, const void *data) {
  Line *self = cx;
  Line_on_click(self, (Pointer const *)data);
  return true;
}
static const mos_handler Line_row_7_on[] = {{MOS_ON_CLICK, Line_row_7_click}};
static mos_node Line_at(mos_frame *f, uint32_t pos, uint32_t index) {
  Line *self = (Line *)f;
  MOS_UNUSED(index);
  switch (pos) {
    case 0:
      return f->root;
    case 1:
      if (self->if_17 == 1) return self->text_17;
      MOS_FALLTHROUGH;
    case 2:
      return 0;
  }
  return MOS_END;
}
static void Line_remove(mos_frame *f) {
  Line *self = (Line *)f;
  self->on = NULL;
  Line_if_17_remove(self, false);
}
static void Line_drop(mos_frame *f) {
  Line *self = (Line *)f;
  Task_drop(&self->task_);
}
static const mos_kind Line_kind = {.name = "Line", .size = sizeof(Line), .update = Line_show, .at = Line_at, .remove = Line_remove, .drop = Line_drop};
static Line *Line_new(mos_frame *up, uint32_t pos, mos_node parent, mos_node before, const Line_events *on, void *cx, Task task_) {
  Line *self = mos_frame_new(&Line_kind, MOS_FRAME_INST, up, pos, parent);
  mos_frame *f = &self->inst.frame;
  self->on = on;
  self->cx = cx;
  self->task_ = task_;
  self->seen = 0;
  f->root = mos_node_new(parent, before, MOS_NODE_ROW, &Line_row_7);
  mos_node_on(f->root, Line_row_7_on, 1, self);
  self->text_16 = mos_node_new(f->root, 0, MOS_NODE_TEXT, &List_text_33);
  Line_show(f, UINT32_MAX);
  return self;
}

static void List_on_toggle(List_34 *b) {
  List *self = b->block.self;
  bool t1 = !b->task_.done;
  List_Task_change(&self->tasks, b->i, MOS_AT(0, 35))->done = t1;
  mos_changed(&self->inst, 1, 1);
}

static const mos_prop List_line_outer_35_props[] = {MOS_PROP_F32(MOS_P_PAD_TOP, 2.0f), MOS_PROP_F32(MOS_P_PAD_END, 2.0f), MOS_PROP_F32(MOS_P_PAD_BOTTOM, 2.0f),
  MOS_PROP_F32(MOS_P_PAD_START, 2.0f)};
static mos_style List_line_outer_35 = {List_line_outer_35_props, NULL, 4, 0, 0, 0};
MOS_LOCAL bool Task_eq(const Task *x, const Task *y) {
  return x->id == y->id && mos_str_eq(x->title, y->title) && x->done == y->done;
}

static void Line_set_task_(Line *self, Task given) {
  if (Task_eq(&self->task_, &given)) {
    Task_drop(&given);
    return;
  }
  Task_set(&self->task_, given);
  mos_props_changed(&self->inst, 1, 0);
}

static void List_34_line_35_toggle(void *cx) {
  List_34 *b = cx;
  List_on_toggle(b);
}
static const Line_events List_34_line_35_events = {.toggle = List_34_line_35_toggle};
static void List_34_show(mos_frame *f, uint32_t dirty) {
  List_34 *b = (List_34 *)f;
  if (!b->line_35) {
    b->line_35 = Line_new(f, 1, f->parent, f->root, &List_34_line_35_events, b, Task_copy(&b->task_));
    f->root = b->line_35->inst.frame.root;
    mos_node_layer(b->line_35->inst.frame.root, &List_line_outer_35);
  }
  else if (dirty & 2) {
    mos_walk(f, 1);
    Line_set_task_(b->line_35, Task_copy(&b->task_));
    mos_frame_update(&b->line_35->inst.frame);
  }
}
static void List_34_remove(mos_frame *f) {
  List_34 *b = (List_34 *)f;
  mos_frame_remove((mos_frame *)b->line_35, false);
}
static void List_34_drop(mos_frame *f) {
  List_34 *b = (List_34 *)f;
  Task_drop(&b->task_);
}
static const mos_kind List_34_kind = {.name = "List.for", .size = sizeof(List_34), .update = List_34_show, .remove = List_34_remove, .drop = List_34_drop};
static mos_frame *List_34_make(void *cx, uint32_t i, mos_node before) {
  const struct List_34_list *c = cx;
  List_34 *b = mos_item_new(&List_34_kind, &c->self->inst.frame, 1, c->parent, c->self, i);
  mos_frame *f = &b->block.frame;
  b->i = c->items->at[i]._0;
  b->task_ = Task_copy(&c->items->at[i]._1);
  f->root = before;
  List_34_show(f, UINT32_MAX);
  return f;
}
static uint32_t List_34_hash(void *cx, uint32_t i) {
  const struct List_34_list *c = cx;
  int32_t key = c->items->at[i]._1.id;
  uint32_t result = mos_hash_u64((uint64_t)key);
  return result;
}
static bool List_34_same(void *cx, uint32_t i, mos_frame *item) {
  List_34 *b = (List_34 *)item;
  const struct List_34_list *c = cx;
  int32_t key = c->items->at[i]._1.id;
  int32_t old = b->task_.id;
  bool result = key == old;
  return result;
}
static void List_34_set(void *cx, uint32_t i, mos_frame *item) {
  const struct List_34_list *c = cx;
  List_34 *b = (List_34 *)item;
  if (b->i != c->items->at[i]._0) b->i = c->items->at[i]._0;
  if (!(Task_eq(&b->task_, &c->items->at[i]._1))) {
    Task_set(&b->task_, Task_copy(&c->items->at[i]._1));
    item->dirty |= 2;
  }
  item->dirty |= c->dirty;
  mos_frame_update(item);
}
static const mos_each_kind List_34_each = {List_34_hash, List_34_same, List_34_make, List_34_set, MOS_AT(0, 34)};

static MOS_LITERAL(s__left_8de8e8f6, 5, 5, " left");

typedef struct List_watch__frame {
  mos_task task;
  List *self;
} List_watch__frame;
static bool List_watch__run(mos_task *task) {
  List_watch__frame *f = (List_watch__frame *)task;
  List *self = f->self;
  mos_str t1 = MOS_FORMAT(MOS_I(List_left(self)), MOS_S(MOS_STR(s__left_8de8e8f6)));
  mos_print(t1);
  mos_str_drop(t1);
  return true;
}
static const mos_task_kind List_watch__kind = {sizeof(List_watch__frame), 0, 0, List_watch__run, NULL, NULL};
static mos_task *List_watch_(List *self) {
  List_watch__frame f = {.task = {.kind = &List_watch__kind}, .self = self};
  return mos_task_go(&f.task);
}

static const mos_prop List_column_25_props[] = {MOS_PROP_EXTENT(MOS_P_WIDTH, MOS_EXTENT_LENGTH, 200.0f)};
static mos_style List_column_25 = {List_column_25_props, NULL, 1, 0, 0, 0};
typedef struct Key {
  uint8_t named;
  mos_str text;
  Modifiers modifiers;
  bool repeated;
  bool command;
  mos_str base;
} Key;
MOS_INLINE void Key_keep(const Key *x) { mos_keep(x->text), mos_keep(x->base); }
MOS_INLINE void Key_drop(Key *x) { mos_str_drop(x->base), mos_str_drop(x->text); }
MOS_COPIES(Key)
enum { NAMEDKEY_CHARACTER, NAMEDKEY_ENTER, NAMEDKEY_TAB, NAMEDKEY_SPACE, NAMEDKEY_ESCAPE, NAMEDKEY_BACKSPACE, NAMEDKEY_DELETE, NAMEDKEY_UP, NAMEDKEY_DOWN, NAMEDKEY_LEFT, NAMEDKEY_RIGHT, NAMEDKEY_HOME,
  NAMEDKEY_END, NAMEDKEY_PAGE_UP, NAMEDKEY_PAGE_DOWN, NAMEDKEY_INSERT, NAMEDKEY_MENU, NAMEDKEY_F1, NAMEDKEY_F2, NAMEDKEY_F3, NAMEDKEY_F4, NAMEDKEY_F5, NAMEDKEY_F6, NAMEDKEY_F7,
  NAMEDKEY_F8, NAMEDKEY_F9, NAMEDKEY_F10, NAMEDKEY_F11, NAMEDKEY_F12, NAMEDKEY_OTHER };

static bool Key_is(const Key *self, uint8_t key) {
  return self->named == key && !self->command && !self->modifiers.control && !self->modifiers.alt && !self->modifiers.meta;
}

static MOS_LITERAL(s_new, 3, 3, "new");

static bool List_on_key(List *self, const Key *k) {
  if (!Key_is(k, NAMEDKEY_ENTER)) return false;
  List_Task_push(&self->tasks, (Task){.id = mos_add_i32((int32_t)self->tasks->head.count, 1, MOS_AT(0, 29)), .title = MOS_STR(s_new), .done = false});
  mos_changed(&self->inst, 1, 1);
  return true;
}

static MOS_LITERAL(s_one, 3, 3, "one");
static MOS_LITERAL(s_two, 3, 3, "two");

static void List_show(mos_frame *f, uint32_t dirty) {
  List *self = (List *)f;
  if (dirty & 1) {
    mos_set_str(self->text_33, MOS_AT_SLOT(0, 0), MOS_FORMAT(MOS_I(List_left(self)), MOS_S(MOS_STR(s__of_b6ec9766)), MOS_I((int32_t)self->tasks->head.count)));
  }
  if (dirty & 1) {
    mos_walk(f, 1);
    List_Tuple_int_Task items_;
    {
      List_Task self_2 = self->tasks;
      List_Tuple_int_Task out = (List_Tuple_int_Task)&mos_no_items;
      for (int32_t i = 0, t1 = (int32_t)self_2->head.count; i < t1; i++) {
        List_Tuple_int_Task_push(&out, (Tuple_int_Task){._0 = i, ._1 = Task_copy(&self_2->at[i])});
      }
      items_ = out;
    }
    struct List_34_list c = {self, f->root, items_, 0, 0};
    c.count = c.items->head.count;
    mos_each_update(&self->for_34, &List_34_each, &c, c.count, f, 1);
    List_Tuple_int_Task_drop(c.items);
  }
}
static bool List_column_25_key(void *cx, const void *data) {
  List *self = cx;
  return List_on_key(self, (Key const *)data);
}
static const mos_handler List_column_25_on[] = {{MOS_ON_KEY, List_column_25_key}};
static mos_node List_at(mos_frame *f, uint32_t pos, uint32_t index) {
  List *self = (List *)f;
  switch (pos) {
    case 0:
      return f->root;
    case 1: {
      mos_node node = mos_each_at(&self->for_34, index);
      if (node) return node;
      index = 0; // of another list
      MOS_FALLTHROUGH;
    }
    case 2:
      return 0;
  }
  return MOS_END;
}
static void List_remove(mos_frame *f) {
  List *self = (List *)f;
  mos_each_remove(&self->for_34, false);
}
static bool List_watch(mos_inst *i) {
  List *self = (List *)i;
  bool started = false;
  {
    int32_t now = List_left(self);
    if (self->watch_24 != now) {
      self->watch_24 = now;
      mos_due(MOS_AT(0, 24));
      mos_run_stop(&self->watch_24_run);
      mos_run_go(&self->watch_24_run, i, List_watch_(self), NULL);
      started = true;
    }
  }
  return started;
}
static void List_drop(mos_frame *f) {
  List *self = (List *)f;
  List_Task_drop(self->tasks);
}
static const mos_kind List_kind = {.name = "List", .size = sizeof(List), .update = List_show, .at = List_at, .remove = List_remove, .watch = List_watch, .drop = List_drop};
static List *List_new(mos_frame *up, uint32_t pos, mos_node parent, mos_node before) {
  List *self = mos_frame_new(&List_kind, MOS_FRAME_INST, up, pos, parent);
  mos_frame *f = &self->inst.frame;
  f->stale = 1;
  List_Task tasks_;
  {
    static MOS_LIST_LITERAL(t1, Task, 2) = MOS_ITEMS(2, {1, false, MOS_STR(s_one)}, {2, true, MOS_STR(s_two)});
    tasks_ = MOS_LIST_OF(List_Task, t1);
  }
  self->tasks = tasks_;
  f->root = mos_node_new(parent, before, MOS_NODE_COLUMN, &List_column_25);
  mos_node_on(f->root, List_column_25_on, 1, self);
  self->text_33 = mos_node_new(f->root, 0, MOS_NODE_TEXT, &List_text_33);
  List_show(f, UINT32_MAX);
  self->watch_24 = List_left(self);
  return self;
}

static void Views_Main_show(mos_frame *f, uint32_t dirty) {
  Views_Main *self = (Views_Main *)f;
  MOS_UNUSED(dirty);
  if (!self->list_40) {
    self->list_40 = List_new(f, 1, f->parent, f->root);
    f->root = self->list_40->inst.frame.root;
  }
}
static void Views_Main_remove(mos_frame *f) {
  Views_Main *self = (Views_Main *)f;
  mos_frame_remove((mos_frame *)self->list_40, false);
}
static const mos_kind Views_Main_kind = {.name = "Views.Main", .size = sizeof(Views_Main), .update = Views_Main_show, .remove = Views_Main_remove};
static Views_Main *Views_Main_new(mos_frame *up, uint32_t pos, mos_node parent, mos_node before) {
  Views_Main *self = mos_frame_new(&Views_Main_kind, MOS_FRAME_INST, up, pos, parent);
  mos_frame *f = &self->inst.frame;
  f->root = before;
  Views_Main_show(f, UINT32_MAX);
  return self;
}

static mos_frame *Views_Main_open_2(mos_node root) {
  return &Views_Main_new(NULL, 0, root, 0)->inst.frame;
}

static const mos_window windows[] = {
  {.name = "Main", .open = Views_Main_open_2},
};
static MOS_LITERAL(s_system, 6, 6, "system");
typedef struct Font {
  mos_str family;
  double size;
  double line;
  int32_t weight;
  double tracking;
  bool italic;
  bool tabular;
  bool ligatures;
} Font;
MOS_INLINE void Font_keep(const Font *x) { mos_keep(x->family); }
MOS_INLINE void Font_drop(Font *x) { mos_str_drop(x->family); }
MOS_COPIES(Font)
typedef struct Motion {
  uint8_t tag;
  union {
    struct {
      double duration;
      double x1;
      double y1;
      double x2;
      double y2;
      double delay;
    } curve;
    struct {
      double stiffness;
      double damping;
      double mass;
      double delay;
    } spring;
    struct {
      int32_t count;
      double duration;
      double delay;
    } steps;
  } as;
} Motion;
enum { MOTION_INSTANT, MOTION_CURVE, MOTION_SPRING, MOTION_STEPS };
static const Font c_0 = {…};
MOS_SAME_LAYOUT(Font, mos_font);
static const Motion c_1 = {…};
MOS_SAME_LAYOUT(Motion, mos_motion);
static const Motion c_2 = {…};
static const Motion c_3 = {…};
static const Font c_4 = {…};
static const Font c_5 = {…};
static const Font c_6 = {…};
static const Font c_7 = {…};
static const Font c_8 = {…};
static const void *const constants[] = {&c_0, &c_1, &c_2, &c_3, &c_4, &c_5, &c_6, &c_7, &c_8};
static const mos_prop Plain_tokens[] = {…};
static const mos_prop TerminalTheme_tokens[] = {…};
static const mos_prop PlainDark_tokens[] = {…};
static const mos_prop TerminalThemeDark_tokens[] = {…};
static const mos_prop Plain_tokens_1[] = {MOS_PROP_U32(0, 0xFDFDFFFF), MOS_PROP_U32(0, 0x151A20FF), MOS_PROP_U32(0, 0x2D74E8FF), MOS_PROP_LARGE(0, 4),
  MOS_PROP_LARGE(0, 1), MOS_PROP_LARGE(0, 2), MOS_PROP_LARGE(0, 3)};
static const mos_prop TerminalTheme_tokens_1[] = {MOS_PROP_U32(0, 0xFDFDFDFF), MOS_PROP_U32(0, 0x191919FF), MOS_PROP_U32(0, 0x2D74E8FF), MOS_PROP_LARGE(0, 4),
  MOS_PROP_LARGE(0, 1), MOS_PROP_LARGE(0, 2), MOS_PROP_LARGE(0, 3)};
static const mos_prop PlainDark_tokens_1[] = {MOS_PROP_U32(0, 0x0F1216FF), MOS_PROP_U32(0, 0xECEFF3FF), MOS_PROP_U32(0, 0x6CA4FFFF), MOS_PROP_LARGE(0, 4),
  MOS_PROP_LARGE(0, 1), MOS_PROP_LARGE(0, 2), MOS_PROP_LARGE(0, 3)};
static const mos_prop TerminalThemeDark_tokens_1[] = {MOS_PROP_U32(0, 0x121212FF), MOS_PROP_U32(0, 0xEEEEEEFF), MOS_PROP_U32(0, 0x6CA4FFFF), MOS_PROP_LARGE(0, 4),
  MOS_PROP_LARGE(0, 1), MOS_PROP_LARGE(0, 2), MOS_PROP_LARGE(0, 3)};
static const mos_prop Plain_tokens_2[] = {MOS_PROP_U32(0, 0xFDFDFFFF), MOS_PROP_U32(0, 0x151A20FF), MOS_PROP_U32(0, 0x2D74E8FF), MOS_PROP_LARGE(0, 5),
  MOS_PROP_LARGE(0, 1), MOS_PROP_LARGE(0, 2), MOS_PROP_LARGE(0, 3)};
static const mos_prop TerminalTheme_tokens_2[] = {MOS_PROP_U32(0, 0xFDFDFDFF), MOS_PROP_U32(0, 0x191919FF), MOS_PROP_U32(0, 0x2D74E8FF), MOS_PROP_LARGE(0, 5),
  MOS_PROP_LARGE(0, 1), MOS_PROP_LARGE(0, 2), MOS_PROP_LARGE(0, 3)};
static const mos_prop PlainDark_tokens_2[] = {MOS_PROP_U32(0, 0x0F1216FF), MOS_PROP_U32(0, 0xECEFF3FF), MOS_PROP_U32(0, 0x6CA4FFFF), MOS_PROP_LARGE(0, 5),
  MOS_PROP_LARGE(0, 1), MOS_PROP_LARGE(0, 2), MOS_PROP_LARGE(0, 3)};
static const mos_prop TerminalThemeDark_tokens_2[] = {MOS_PROP_U32(0, 0x121212FF), MOS_PROP_U32(0, 0xEEEEEEFF), MOS_PROP_U32(0, 0x6CA4FFFF), MOS_PROP_LARGE(0, 5),
  MOS_PROP_LARGE(0, 1), MOS_PROP_LARGE(0, 2), MOS_PROP_LARGE(0, 3)};
static const mos_prop Plain_tokens_3[] = {MOS_PROP_U32(0, 0xFDFDFFFF), MOS_PROP_U32(0, 0x151A20FF), MOS_PROP_U32(0, 0x2D74E8FF), MOS_PROP_LARGE(0, 6),
  MOS_PROP_LARGE(0, 1), MOS_PROP_LARGE(0, 2), MOS_PROP_LARGE(0, 3)};
static const mos_prop TerminalTheme_tokens_3[] = {MOS_PROP_U32(0, 0xFDFDFDFF), MOS_PROP_U32(0, 0x191919FF), MOS_PROP_U32(0, 0x2D74E8FF), MOS_PROP_LARGE(0, 6),
  MOS_PROP_LARGE(0, 1), MOS_PROP_LARGE(0, 2), MOS_PROP_LARGE(0, 3)};
static const mos_prop PlainDark_tokens_3[] = {MOS_PROP_U32(0, 0x0F1216FF), MOS_PROP_U32(0, 0xECEFF3FF), MOS_PROP_U32(0, 0x6CA4FFFF), MOS_PROP_LARGE(0, 6),
  MOS_PROP_LARGE(0, 1), MOS_PROP_LARGE(0, 2), MOS_PROP_LARGE(0, 3)};
static const mos_prop TerminalThemeDark_tokens_3[] = {MOS_PROP_U32(0, 0x121212FF), MOS_PROP_U32(0, 0xEEEEEEFF), MOS_PROP_U32(0, 0x6CA4FFFF), MOS_PROP_LARGE(0, 6),
  MOS_PROP_LARGE(0, 1), MOS_PROP_LARGE(0, 2), MOS_PROP_LARGE(0, 3)};
static const mos_prop Plain_tokens_4[] = {MOS_PROP_U32(0, 0xFDFDFFFF), MOS_PROP_U32(0, 0x151A20FF), MOS_PROP_U32(0, 0x2D74E8FF), MOS_PROP_LARGE(0, 7),
  MOS_PROP_LARGE(0, 1), MOS_PROP_LARGE(0, 2), MOS_PROP_LARGE(0, 3)};
static const mos_prop TerminalTheme_tokens_4[] = {MOS_PROP_U32(0, 0xFDFDFDFF), MOS_PROP_U32(0, 0x191919FF), MOS_PROP_U32(0, 0x2D74E8FF), MOS_PROP_LARGE(0, 7),
  MOS_PROP_LARGE(0, 1), MOS_PROP_LARGE(0, 2), MOS_PROP_LARGE(0, 3)};
static const mos_prop PlainDark_tokens_4[] = {MOS_PROP_U32(0, 0x0F1216FF), MOS_PROP_U32(0, 0xECEFF3FF), MOS_PROP_U32(0, 0x6CA4FFFF), MOS_PROP_LARGE(0, 7),
  MOS_PROP_LARGE(0, 1), MOS_PROP_LARGE(0, 2), MOS_PROP_LARGE(0, 3)};
static const mos_prop TerminalThemeDark_tokens_4[] = {MOS_PROP_U32(0, 0x121212FF), MOS_PROP_U32(0, 0xEEEEEEFF), MOS_PROP_U32(0, 0x6CA4FFFF), MOS_PROP_LARGE(0, 7),
  MOS_PROP_LARGE(0, 1), MOS_PROP_LARGE(0, 2), MOS_PROP_LARGE(0, 3)};
static const mos_prop Plain_tokens_5[] = {MOS_PROP_U32(0, 0xFDFDFFFF), MOS_PROP_U32(0, 0x151A20FF), MOS_PROP_U32(0, 0x2D74E8FF), MOS_PROP_LARGE(0, 8),
  MOS_PROP_LARGE(0, 1), MOS_PROP_LARGE(0, 2), MOS_PROP_LARGE(0, 3)};
static const mos_prop TerminalTheme_tokens_5[] = {MOS_PROP_U32(0, 0xFDFDFDFF), MOS_PROP_U32(0, 0x191919FF), MOS_PROP_U32(0, 0x2D74E8FF), MOS_PROP_LARGE(0, 8),
  MOS_PROP_LARGE(0, 1), MOS_PROP_LARGE(0, 2), MOS_PROP_LARGE(0, 3)};
static const mos_prop PlainDark_tokens_5[] = {MOS_PROP_U32(0, 0x0F1216FF), MOS_PROP_U32(0, 0xECEFF3FF), MOS_PROP_U32(0, 0x6CA4FFFF), MOS_PROP_LARGE(0, 8),
  MOS_PROP_LARGE(0, 1), MOS_PROP_LARGE(0, 2), MOS_PROP_LARGE(0, 3)};
static const mos_prop TerminalThemeDark_tokens_5[] = {MOS_PROP_U32(0, 0x121212FF), MOS_PROP_U32(0, 0xEEEEEEFF), MOS_PROP_U32(0, 0x6CA4FFFF), MOS_PROP_LARGE(0, 8),
  MOS_PROP_LARGE(0, 1), MOS_PROP_LARGE(0, 2), MOS_PROP_LARGE(0, 3)};
static const mos_prop Plain_tokens_6[] = {MOS_PROP_U32(0, 0xFDFDFFFF), MOS_PROP_U32(0, 0x151A20FF), MOS_PROP_U32(0, 0x2D74E8FF), MOS_PROP_LARGE(0, 0),
  MOS_PROP_LARGE(0, 1), MOS_PROP_LARGE(0, 2), MOS_PROP_LARGE(0, 3)};
static const mos_prop TerminalTheme_tokens_6[] = {MOS_PROP_U32(0, 0xFDFDFDFF), MOS_PROP_U32(0, 0x191919FF), MOS_PROP_U32(0, 0x0044A9FF), MOS_PROP_LARGE(0, 0),
  MOS_PROP_LARGE(0, 1), MOS_PROP_LARGE(0, 2), MOS_PROP_LARGE(0, 3)};
static const mos_prop PlainDark_tokens_6[] = {MOS_PROP_U32(0, 0x0F1216FF), MOS_PROP_U32(0, 0xECEFF3FF), MOS_PROP_U32(0, 0x6CA4FFFF), MOS_PROP_LARGE(0, 0),
  MOS_PROP_LARGE(0, 1), MOS_PROP_LARGE(0, 2), MOS_PROP_LARGE(0, 3)};
static const mos_prop TerminalThemeDark_tokens_6[] = {MOS_PROP_U32(0, 0x121212FF), MOS_PROP_U32(0, 0xEEEEEEFF), MOS_PROP_U32(0, 0x98BFFFFF), MOS_PROP_LARGE(0, 0),
  MOS_PROP_LARGE(0, 1), MOS_PROP_LARGE(0, 2), MOS_PROP_LARGE(0, 3)};
static const mos_prop Plain_tokens_7[] = {MOS_PROP_U32(0, 0xFDFDFFFF), MOS_PROP_U32(0, 0x151A20FF), MOS_PROP_U32(0, 0x2D74E8FF), MOS_PROP_LARGE(0, 4),
  MOS_PROP_LARGE(0, 1), MOS_PROP_LARGE(0, 2), MOS_PROP_LARGE(0, 3)};
static const mos_prop TerminalTheme_tokens_7[] = {MOS_PROP_U32(0, 0xFDFDFDFF), MOS_PROP_U32(0, 0x191919FF), MOS_PROP_U32(0, 0x0044A9FF), MOS_PROP_LARGE(0, 4),
  MOS_PROP_LARGE(0, 1), MOS_PROP_LARGE(0, 2), MOS_PROP_LARGE(0, 3)};
static const mos_prop PlainDark_tokens_7[] = {MOS_PROP_U32(0, 0x0F1216FF), MOS_PROP_U32(0, 0xECEFF3FF), MOS_PROP_U32(0, 0x6CA4FFFF), MOS_PROP_LARGE(0, 4),
  MOS_PROP_LARGE(0, 1), MOS_PROP_LARGE(0, 2), MOS_PROP_LARGE(0, 3)};
static const mos_prop TerminalThemeDark_tokens_7[] = {MOS_PROP_U32(0, 0x121212FF), MOS_PROP_U32(0, 0xEEEEEEFF), MOS_PROP_U32(0, 0x98BFFFFF), MOS_PROP_LARGE(0, 4),
  MOS_PROP_LARGE(0, 1), MOS_PROP_LARGE(0, 2), MOS_PROP_LARGE(0, 3)};
static const mos_prop Plain_tokens_8[] = {MOS_PROP_U32(0, 0xFDFDFFFF), MOS_PROP_U32(0, 0x151A20FF), MOS_PROP_U32(0, 0x2D74E8FF), MOS_PROP_LARGE(0, 5),
  MOS_PROP_LARGE(0, 1), MOS_PROP_LARGE(0, 2), MOS_PROP_LARGE(0, 3)};
static const mos_prop TerminalTheme_tokens_8[] = {MOS_PROP_U32(0, 0xFDFDFDFF), MOS_PROP_U32(0, 0x191919FF), MOS_PROP_U32(0, 0x0044A9FF), MOS_PROP_LARGE(0, 5),
  MOS_PROP_LARGE(0, 1), MOS_PROP_LARGE(0, 2), MOS_PROP_LARGE(0, 3)};
static const mos_prop PlainDark_tokens_8[] = {MOS_PROP_U32(0, 0x0F1216FF), MOS_PROP_U32(0, 0xECEFF3FF), MOS_PROP_U32(0, 0x6CA4FFFF), MOS_PROP_LARGE(0, 5),
  MOS_PROP_LARGE(0, 1), MOS_PROP_LARGE(0, 2), MOS_PROP_LARGE(0, 3)};
static const mos_prop TerminalThemeDark_tokens_8[] = {MOS_PROP_U32(0, 0x121212FF), MOS_PROP_U32(0, 0xEEEEEEFF), MOS_PROP_U32(0, 0x98BFFFFF), MOS_PROP_LARGE(0, 5),
  MOS_PROP_LARGE(0, 1), MOS_PROP_LARGE(0, 2), MOS_PROP_LARGE(0, 3)};
static const mos_prop Plain_tokens_9[] = {MOS_PROP_U32(0, 0xFDFDFFFF), MOS_PROP_U32(0, 0x151A20FF), MOS_PROP_U32(0, 0x2D74E8FF), MOS_PROP_LARGE(0, 6),
  MOS_PROP_LARGE(0, 1), MOS_PROP_LARGE(0, 2), MOS_PROP_LARGE(0, 3)};
static const mos_prop TerminalTheme_tokens_9[] = {MOS_PROP_U32(0, 0xFDFDFDFF), MOS_PROP_U32(0, 0x191919FF), MOS_PROP_U32(0, 0x0044A9FF), MOS_PROP_LARGE(0, 6),
  MOS_PROP_LARGE(0, 1), MOS_PROP_LARGE(0, 2), MOS_PROP_LARGE(0, 3)};
static const mos_prop PlainDark_tokens_9[] = {MOS_PROP_U32(0, 0x0F1216FF), MOS_PROP_U32(0, 0xECEFF3FF), MOS_PROP_U32(0, 0x6CA4FFFF), MOS_PROP_LARGE(0, 6),
  MOS_PROP_LARGE(0, 1), MOS_PROP_LARGE(0, 2), MOS_PROP_LARGE(0, 3)};
static const mos_prop TerminalThemeDark_tokens_9[] = {MOS_PROP_U32(0, 0x121212FF), MOS_PROP_U32(0, 0xEEEEEEFF), MOS_PROP_U32(0, 0x98BFFFFF), MOS_PROP_LARGE(0, 6),
  MOS_PROP_LARGE(0, 1), MOS_PROP_LARGE(0, 2), MOS_PROP_LARGE(0, 3)};
static const mos_prop Plain_tokens_10[] = {MOS_PROP_U32(0, 0xFDFDFFFF), MOS_PROP_U32(0, 0x151A20FF), MOS_PROP_U32(0, 0x2D74E8FF), MOS_PROP_LARGE(0, 7),
  MOS_PROP_LARGE(0, 1), MOS_PROP_LARGE(0, 2), MOS_PROP_LARGE(0, 3)};
static const mos_prop TerminalTheme_tokens_10[] = {MOS_PROP_U32(0, 0xFDFDFDFF), MOS_PROP_U32(0, 0x191919FF), MOS_PROP_U32(0, 0x0044A9FF), MOS_PROP_LARGE(0, 7),
  MOS_PROP_LARGE(0, 1), MOS_PROP_LARGE(0, 2), MOS_PROP_LARGE(0, 3)};
static const mos_prop PlainDark_tokens_10[] = {MOS_PROP_U32(0, 0x0F1216FF), MOS_PROP_U32(0, 0xECEFF3FF), MOS_PROP_U32(0, 0x6CA4FFFF), MOS_PROP_LARGE(0, 7),
  MOS_PROP_LARGE(0, 1), MOS_PROP_LARGE(0, 2), MOS_PROP_LARGE(0, 3)};
static const mos_prop TerminalThemeDark_tokens_10[] = {MOS_PROP_U32(0, 0x121212FF), MOS_PROP_U32(0, 0xEEEEEEFF), MOS_PROP_U32(0, 0x98BFFFFF), MOS_PROP_LARGE(0, 7),
  MOS_PROP_LARGE(0, 1), MOS_PROP_LARGE(0, 2), MOS_PROP_LARGE(0, 3)};
static const mos_prop Plain_tokens_11[] = {MOS_PROP_U32(0, 0xFDFDFFFF), MOS_PROP_U32(0, 0x151A20FF), MOS_PROP_U32(0, 0x2D74E8FF), MOS_PROP_LARGE(0, 8),
  MOS_PROP_LARGE(0, 1), MOS_PROP_LARGE(0, 2), MOS_PROP_LARGE(0, 3)};
static const mos_prop TerminalTheme_tokens_11[] = {MOS_PROP_U32(0, 0xFDFDFDFF), MOS_PROP_U32(0, 0x191919FF), MOS_PROP_U32(0, 0x0044A9FF), MOS_PROP_LARGE(0, 8),
  MOS_PROP_LARGE(0, 1), MOS_PROP_LARGE(0, 2), MOS_PROP_LARGE(0, 3)};
static const mos_prop PlainDark_tokens_11[] = {MOS_PROP_U32(0, 0x0F1216FF), MOS_PROP_U32(0, 0xECEFF3FF), MOS_PROP_U32(0, 0x6CA4FFFF), MOS_PROP_LARGE(0, 8),
  MOS_PROP_LARGE(0, 1), MOS_PROP_LARGE(0, 2), MOS_PROP_LARGE(0, 3)};
static const mos_prop TerminalThemeDark_tokens_11[] = {MOS_PROP_U32(0, 0x121212FF), MOS_PROP_U32(0, 0xEEEEEEFF), MOS_PROP_U32(0, 0x98BFFFFF), MOS_PROP_LARGE(0, 8),
  MOS_PROP_LARGE(0, 1), MOS_PROP_LARGE(0, 2), MOS_PROP_LARGE(0, 3)};
static const mos_theme themes[] = {{"Plain", false, Plain_tokens}, {"Base", false, NULL}, {"BaseDark", true, NULL},
  {"TerminalTheme", false, TerminalTheme_tokens}, {"PlainDark", true, PlainDark_tokens}, {"TerminalThemeDark", true, TerminalThemeDark_tokens},
  {"Plain", false, Plain_tokens_1}, {"Base", false, NULL}, {"BaseDark", true, NULL}, {"TerminalTheme", false, TerminalTheme_tokens_1},
  {"PlainDark", true, PlainDark_tokens_1}, {"TerminalThemeDark", true, TerminalThemeDark_tokens_1}, {"Plain", false, Plain_tokens_2},
  {"Base", false, NULL}, {"BaseDark", true, NULL}, {"TerminalTheme", false, TerminalTheme_tokens_2}, {"PlainDark", true, PlainDark_tokens_2},
  {"TerminalThemeDark", true, TerminalThemeDark_tokens_2}, {"Plain", false, Plain_tokens_3}, {"Base", false, NULL}, {"BaseDark", true, NULL},
  {"TerminalTheme", false, TerminalTheme_tokens_3}, {"PlainDark", true, PlainDark_tokens_3}, {"TerminalThemeDark", true, TerminalThemeDark_tokens_3},
  {"Plain", false, Plain_tokens_4}, {"Base", false, NULL}, {"BaseDark", true, NULL}, {"TerminalTheme", false, TerminalTheme_tokens_4},
  {"PlainDark", true, PlainDark_tokens_4}, {"TerminalThemeDark", true, TerminalThemeDark_tokens_4}, {"Plain", false, Plain_tokens_5},
  {"Base", false, NULL}, {"BaseDark", true, NULL}, {"TerminalTheme", false, TerminalTheme_tokens_5}, {"PlainDark", true, PlainDark_tokens_5},
  {"TerminalThemeDark", true, TerminalThemeDark_tokens_5}, {"Plain", false, Plain_tokens_6}, {"Base", false, NULL}, {"BaseDark", true, NULL},
  {"TerminalTheme", false, TerminalTheme_tokens_6}, {"PlainDark", true, PlainDark_tokens_6}, {"TerminalThemeDark", true, TerminalThemeDark_tokens_6},
  {"Plain", false, Plain_tokens_7}, {"Base", false, NULL}, {"BaseDark", true, NULL}, {"TerminalTheme", false, TerminalTheme_tokens_7},
  {"PlainDark", true, PlainDark_tokens_7}, {"TerminalThemeDark", true, TerminalThemeDark_tokens_7}, {"Plain", false, Plain_tokens_8},
  {"Base", false, NULL}, {"BaseDark", true, NULL}, {"TerminalTheme", false, TerminalTheme_tokens_8}, {"PlainDark", true, PlainDark_tokens_8},
  {"TerminalThemeDark", true, TerminalThemeDark_tokens_8}, {"Plain", false, Plain_tokens_9}, {"Base", false, NULL}, {"BaseDark", true, NULL},
  {"TerminalTheme", false, TerminalTheme_tokens_9}, {"PlainDark", true, PlainDark_tokens_9}, {"TerminalThemeDark", true, TerminalThemeDark_tokens_9},
  {"Plain", false, Plain_tokens_10}, {"Base", false, NULL}, {"BaseDark", true, NULL}, {"TerminalTheme", false, TerminalTheme_tokens_10},
  {"PlainDark", true, PlainDark_tokens_10}, {"TerminalThemeDark", true, TerminalThemeDark_tokens_10}, {"Plain", false, Plain_tokens_11},
  {"Base", false, NULL}, {"BaseDark", true, NULL}, {"TerminalTheme", false, TerminalTheme_tokens_11}, {"PlainDark", true, PlainDark_tokens_11},
  {"TerminalThemeDark", true, TerminalThemeDark_tokens_11}};
static const char *const source_files[] = {[0] = "views.mos"};
static const mos_app app = {
  .interface = MOS_INTERFACE, .id = "app.views", .name = "Views", .title = "Views", .version = "0.1.0",
  .files = source_files, .constants = (const void *const *)constants, .themes = themes, .windows = windows,
  .constant_count = 9, .theme_count = 72, .token_count = 7, .window_count = 1, .dark_theme = 4,
  .terminal_theme = 3, .terminal_dark_theme = 5, .fidelity = 1, .enter_motion = 1 + T_motion_enter, .exit_motion = 1 + T_motion_exit,
  .surface_token = 1 + T_color_surface, .settle_token = 1 + T_motion_settle, .color_token = 1 + T_color_text, .font_token = 1 + T_font_body,
  .focus_token = 1 + T_color_focus, .size_themes = 6, .contrast_themes = 36, .films = mos_tape_films
};
int main(int argc, char **argv) { return mos_main(&app, argc, argv); }

