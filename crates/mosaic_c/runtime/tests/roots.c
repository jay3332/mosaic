// A component whose root view is another one in each branch, with attributes and handlers from its use, as the compiler would write it:
//
//   component Label { property text: string  Text(text) }
//   component Shape {
//     property round: bool
//     property name: string
//     if round { Box(role: .button) { Text(name) } } else { Label(text: name, opacity: 50%) }
//   }
//   export component App {
//     state round = false  state name = "a"  state gap: px = 1px
//     Column { Text("before")  Shape(round: round, name: name, gap: gap, on click => name += "!")  Text("after") }
//   }
#include "test.h"

static const mos_prop text_props[] = {MOS_PROP_SLOT(MOS_P_TEXT, 0)};
static mos_style text_style = {text_props, NULL, 1, 0, 1, 0};
static const mos_prop button_props[] = {MOS_PROP_U32(MOS_P_ROLE, MOS_ROLE_BUTTON)};
static mos_style button_style = {button_props, NULL, 1, 0, 0, 0};
static mos_style plain_style = {NULL, NULL, 0, 0, 0, 0};
static const mos_prop half_props[] = {MOS_PROP_F32(MOS_P_OPACITY, 0.5f)};
static mos_style half_style = {half_props, NULL, 1, 0, 0, 0};
static const mos_prop use_props[] = {MOS_PROP_SLOT(MOS_P_GAP, 0)};
static mos_style use_style = {use_props, NULL, 1, 0, 1, 0};
static MOS_LITERAL(s_a, 1, 1, "a");
static MOS_LITERAL(s_mark, 1, 1, "!");
static MOS_LITERAL(s_before, 6, 6, "before");
static MOS_LITERAL(s_after, 5, 5, "after");

typedef struct Label { mos_inst inst; mos_str text; } Label;
enum { LABEL_TEXT = 1 };
static void Label_update(mos_frame *f, uint32_t dirty) {
  if (dirty & LABEL_TEXT) mos_set_str(f->root, MOS_AT_SLOT(0, 0), mos_str_keep(((Label *)f)->text));
}
static void Label_drop(mos_frame *f) { mos_str_drop(((Label *)f)->text); }
static const mos_kind Label_kind = {.name = "Label", .size = sizeof(Label), .update = Label_update, .drop = Label_drop};
static Label *Label_new(mos_frame *up, uint32_t pos, mos_node parent, mos_node before, mos_str text) {
  Label *self = mos_frame_new(&Label_kind, MOS_FRAME_INST, up, pos, parent);
  self->text = text;
  self->inst.frame.root = mos_node_new(parent, before, MOS_NODE_TEXT, &text_style);
  Label_update(&self->inst.frame, UINT32_MAX);
  return self;
}

typedef struct Shape {
  mos_inst inst;
  void (*dress)(void *cx, mos_node root); // puts on what the use gives to the root view
  void *cx;
  bool round;
  mos_str name;
  uint8_t if_7;
  mos_node text_7;
  Label *label_7;
} Shape;
enum { SHAPE_ROUND = 1, SHAPE_NAME = 2 };
static void Shape_if_7_remove(Shape *self, bool nodes) {
  if (self->if_7 == 1) {
    if (nodes) mos_node_remove(self->inst.frame.root);
    self->text_7 = 0;
  } else if (self->if_7 == 2) {
    mos_frame_remove(&self->label_7->inst.frame, nodes), self->label_7 = NULL;
  }
  self->if_7 = 0;
}
static void Shape_show(Shape *self, uint32_t dirty) {
  mos_frame *f = &self->inst.frame;
  if (dirty & SHAPE_ROUND) {
    mos_walk(f, 0);
    uint8_t branch = self->round ? 1 : 2;
    if (branch != self->if_7) {
      Shape_if_7_remove(self, true);
      mos_node before = mos_node_after(f, 0);
      if (branch == 1) {
        f->root = mos_node_new(f->parent, before, MOS_NODE_BOX, &button_style);
        self->text_7 = mos_node_new(f->root, 0, MOS_NODE_TEXT, &text_style);
        mos_set_str(self->text_7, MOS_AT_SLOT(0, 0), mos_str_keep(self->name));
      } else {
        self->label_7 = Label_new(f, 2, f->parent, before, mos_str_keep(self->name));
        f->root = self->label_7->inst.frame.root;
        mos_node_layer(f->root, &half_style);
      }
      self->dress(self->cx, f->root);
      self->if_7 = branch;
      return;
    }
  }
  if (!(dirty & SHAPE_NAME)) return;
  if (self->if_7 == 1) {
    mos_set_str(self->text_7, MOS_AT_SLOT(0, 0), mos_str_keep(self->name));
  } else {
    mos_walk(f, 2);
    mos_prop_str(&self->label_7->inst, &self->label_7->text, mos_str_keep(self->name), LABEL_TEXT, 0);
    mos_frame_update(&self->label_7->inst.frame);
  }
}
static void Shape_update(mos_frame *f, uint32_t dirty) { Shape_show((Shape *)f, dirty); }
static void Shape_remove(mos_frame *f) { Shape_if_7_remove((Shape *)f, false); }
static mos_node Shape_at(mos_frame *f, uint32_t pos, uint32_t index) { return MOS_UNUSED(f), MOS_UNUSED(pos), MOS_UNUSED(index), MOS_END; }
static void Shape_drop(mos_frame *f) { mos_str_drop(((Shape *)f)->name); }
static const mos_kind Shape_kind = {.name = "Shape", .size = sizeof(Shape), .update = Shape_update, .remove = Shape_remove, .drop = Shape_drop, .at = Shape_at};

typedef struct App {
  mos_inst inst;
  bool round;
  mos_str name;
  double gap;
  Shape *shape_11;
  uint32_t layer_11; // of the use on the root of `shape_11`, which isn't the same in each of its branches
  mos_node text_11;
} App;
enum { APP_ROUND = 1, APP_NAME = 2, APP_GAP = 4 };
static App *app_now;
static bool App_11_click(void *cx, const void *data) {
  App *self = cx;
  MOS_UNUSED(data);
  mos_str_append(&self->name, MOS_STR(s_mark));
  mos_changed(&self->inst, APP_NAME, 0);
  return true;
}
static const mos_handler App_11_on[] = {{MOS_ON_CLICK, App_11_click}};
static void App_11_dress(void *cx, mos_node root) {
  App *self = cx;
  self->layer_11 = mos_node_layer(root, &use_style);
  mos_set_f32(root, MOS_AT_SLOT(self->layer_11, 0), self->gap);
  mos_node_on(root, App_11_on, 1, self);
}
static mos_node App_at(mos_frame *f, uint32_t pos, uint32_t index) {
  App *self = (App *)f;
  MOS_UNUSED(index);
  switch (pos) {
    case 0: return self->shape_11->inst.frame.root;
    case 1: return self->text_11;
  }
  return MOS_END;
}
static void App_update(mos_frame *f, uint32_t dirty) {
  App *self = (App *)f;
  if (dirty & (APP_ROUND | APP_NAME)) {
    mos_walk(f, 0);
    if (dirty & APP_ROUND && self->round != self->shape_11->round) self->shape_11->round = self->round, mos_props_changed(&self->shape_11->inst, SHAPE_ROUND, 0);
    if (dirty & APP_NAME) mos_prop_str(&self->shape_11->inst, &self->shape_11->name, mos_str_keep(self->name), SHAPE_NAME, 0);
    mos_frame_update(&self->shape_11->inst.frame);
  }
  if (dirty & APP_GAP) mos_set_f32(self->shape_11->inst.frame.root, MOS_AT_SLOT(self->layer_11, 0), self->gap);
}
static void App_remove(mos_frame *f) { mos_frame_remove(&((App *)f)->shape_11->inst.frame, false); }
static void App_drop(mos_frame *f) { mos_str_drop(((App *)f)->name); }
static const mos_kind App_kind = {.name = "App", .size = sizeof(App), .update = App_update, .remove = App_remove, .drop = App_drop, .at = App_at};
static mos_frame *App_open(mos_node parent) {
  App *self = app_now = mos_frame_new(&App_kind, MOS_FRAME_INST, NULL, 0, parent);
  mos_frame *f = &self->inst.frame;
  self->name = MOS_STR(s_a), self->gap = 1;
  f->root = mos_node_new(parent, 0, MOS_NODE_COLUMN, &plain_style);
  mos_set_str(mos_node_new(f->root, 0, MOS_NODE_TEXT, &text_style), MOS_AT_SLOT(0, 0), MOS_STR(s_before));
  Shape *shape = self->shape_11 = mos_frame_new(&Shape_kind, MOS_FRAME_INST, f, 0, f->root);
  shape->dress = App_11_dress, shape->cx = self;
  shape->round = self->round, shape->name = mos_str_keep(self->name);
  Shape_show(shape, UINT32_MAX);
  self->text_11 = mos_node_new(f->root, 0, MOS_NODE_TEXT, &text_style);
  mos_set_str(self->text_11, MOS_AT_SLOT(0, 0), MOS_STR(s_after));
  return f;
}

static mos_node window_root;
static void step(const char *what) {
  mos_settle();
  fake_layout();
  printf("%s\n", what);
  fake_tree(window_root, true);
}

int main(void) {
  static const mos_window windows[] = {{.name = "App", .open = App_open}};
  static const mos_app app = {.interface = MOS_INTERFACE, .windows = windows, .window_count = 1};
  static const mos_surroundings around = {800, 600, false, false, false, 0, true, 0, MOS_NO_CASE, true, true, false, false};
  mos_start(&app);
  window_root = fake_window();
  mos_frame *window = mos_window_open(0, window_root, &around);
  step("start");
  CHECK(fake_send(app_now->shape_11->inst.frame.root, MOS_ON_CLICK, NULL), "nobody listens");
  step("clicked");
  app_now->round = true, mos_changed(&app_now->inst, APP_ROUND, 0);
  step("round");
  app_now->gap = 2, mos_changed(&app_now->inst, APP_GAP, 0);
  CHECK(fake_send(app_now->shape_11->inst.frame.root, MOS_ON_CLICK, NULL), "nobody listens");
  step("clicked, with another gap");
  app_now->round = false, app_now->gap = 3, mos_changed(&app_now->inst, APP_ROUND | APP_GAP, 0);
  step("not round, and another gap");
  mos_window_closed(window);
  mos_end();
  fake_reset();
  NO_BLOCKS_LEFT();
  return 0;
}
