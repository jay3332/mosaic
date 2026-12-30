// What the code generator writes for examples/counter.mos.
#include "mosaic/program.h"

static MOS_LITERAL(s_system, 6, 6, "system");
static MOS_LITERAL(s_less, 4, 4, "Less");
static MOS_LITERAL(s_more, 4, 4, "More");
static MOS_LITERAL(s_minus, 5, 5, "minus");
static MOS_LITERAL(s_minus_path, 8, 8, "M5 12h14");
static MOS_LITERAL(s_plus, 4, 4, "plus");
static MOS_LITERAL(s_plus_path, 16, 16, "M5 12h14M12 5v14");

static const mos_shadow no_shadow = {MOS_LIST_OF(mos_shadow_layers, mos_no_items)};
static MOS_LIST_LITERAL(shadow_sm_layers, mos_shadow_layer, 1) = MOS_ITEMS(1, {0, 1, 2, 0, 0x050B180F, false});
static const mos_shadow shadow_sm = {MOS_LIST_OF(mos_shadow_layers, shadow_sm_layers)};
static const mos_font font_label = {MOS_STR(s_system), 14, 20, 500, 0, false, false, true};
static const mos_motion motion_quick = {MOS_MOTION_CURVE, {.curve = {120, 0, 0, 0.58, 1, 0}}};
static const mos_font font_display_numeric = {MOS_STR(s_system), 52, 56, 680, -1.4, false, true, true};
static MOS_LIST_LITERAL(shadow_sm_dark_layers, mos_shadow_layer, 1) = MOS_ITEMS(1, {0, 1, 2, 0, 0x050B182E, false});
static const mos_shadow shadow_sm_dark = {MOS_LIST_OF(mos_shadow_layers, shadow_sm_dark_layers)};
static const mos_icon minus = {MOS_STR(s_minus), 24, MOS_STR(s_minus_path), 2, 0, false};
static const mos_icon plus = {MOS_STR(s_plus), 24, MOS_STR(s_plus_path), 2, 0, false};

enum { // what MOS_LARGE refers to
  C_no_shadow, C_shadow_sm, C_font_label, C_motion_quick, C_font_display_numeric, C_shadow_sm_dark,
};
static const void *const constants[] = {
  &no_shadow, &shadow_sm, &font_label, &motion_quick, &font_display_numeric, &shadow_sm_dark,
};

enum { // tokens
  T_control_height, T_space_lg, T_space_sm, T_color_surface_raised, T_color_line, T_radius_md, T_shadow_sm, T_color_text, T_font_label,
  T_motion_quick, T_button_hovered, T_button_pressed, T_control_icon, T_font_display_numeric, T_color_accent, T_color_on_accent,
  T_color_accent_strong, T_color_on_accent_strong, T_color_surface,
};
static const mos_prop Base_tokens[] = {
  MOS_PROP_F32(0, 36), MOS_PROP_F32(0, 16), MOS_PROP_F32(0, 8), MOS_PROP_U32(0, 0xFFFFFFFF), MOS_PROP_U32(0, 0xE1E3E7FF), MOS_PROP_F32(0, 8),
  MOS_PROP_LARGE(0, C_shadow_sm), MOS_PROP_U32(0, 0x151A20FF), MOS_PROP_LARGE(0, C_font_label), MOS_PROP_LARGE(0, C_motion_quick),
  MOS_PROP_U32(0, 0xF3F3F4FF), MOS_PROP_U32(0, 0xE7E8E8FF), MOS_PROP_F32(0, 16), MOS_PROP_LARGE(0, C_font_display_numeric),
  MOS_PROP_U32(0, 0x2269DCFF), MOS_PROP_U32(0, 0xFFFFFFFF), MOS_PROP_U32(0, 0x0E59CBFF), MOS_PROP_U32(0, 0xFFFFFFFF), MOS_PROP_U32(0, 0xFDFDFFFF),
};
static const mos_prop BaseDark_tokens[] = {
  MOS_PROP_F32(0, 36), MOS_PROP_F32(0, 16), MOS_PROP_F32(0, 8), MOS_PROP_U32(0, 0x171B20FF), MOS_PROP_U32(0, 0x282C31FF), MOS_PROP_F32(0, 8),
  MOS_PROP_LARGE(0, C_shadow_sm_dark), MOS_PROP_U32(0, 0xECEFF3FF), MOS_PROP_LARGE(0, C_font_label), MOS_PROP_LARGE(0, C_motion_quick),
  MOS_PROP_U32(0, 0x282C31FF), MOS_PROP_U32(0, 0x33363BFF), MOS_PROP_F32(0, 16), MOS_PROP_LARGE(0, C_font_display_numeric),
  MOS_PROP_U32(0, 0x296CD8FF), MOS_PROP_U32(0, 0xFFFFFFFF), MOS_PROP_U32(0, 0x397BE9FF), MOS_PROP_U32(0, 0x0B0C0EFF), MOS_PROP_U32(0, 0x0F1216FF),
};
static const mos_theme themes[] = {
  {"Base", false, 0, Base_tokens},
  {"BaseDark", true, 0, BaseDark_tokens},
};

// Styles -----------------------------------------------------------------------------------------------------------------

// std/ui/buttons.mos:12 Row
static const mos_prop Button_12_props[] = {
  MOS_PROP_LENGTH_TOKEN(MOS_P_HEIGHT, T_control_height), MOS_PROP_TOKEN(MOS_P_PAD_END, T_space_lg), MOS_PROP_TOKEN(MOS_P_PAD_START, T_space_lg),
  MOS_PROP_TOKEN(MOS_P_GAP, T_space_sm), MOS_PROP_U32(MOS_P_JUSTIFY, MOS_JUSTIFY_CENTER), MOS_PROP_TOKEN(MOS_P_BACKGROUND, T_color_surface_raised),
  MOS_PROP_F32(MOS_P_BORDER_TOP, 1), MOS_PROP_F32(MOS_P_BORDER_END, 1), MOS_PROP_F32(MOS_P_BORDER_BOTTOM, 1), MOS_PROP_F32(MOS_P_BORDER_START, 1),
  MOS_PROP_TOKEN(MOS_P_BORDER_TOP_COLOR, T_color_line), MOS_PROP_TOKEN(MOS_P_RADIUS_TOP_START, T_radius_md),
  MOS_PROP_TOKEN(MOS_P_RADIUS_TOP_END, T_radius_md), MOS_PROP_TOKEN(MOS_P_RADIUS_BOTTOM_END, T_radius_md),
  MOS_PROP_TOKEN(MOS_P_RADIUS_BOTTOM_START, T_radius_md), MOS_PROP_TOKEN(MOS_P_SHADOW, T_shadow_sm), MOS_PROP_U32(MOS_P_CURSOR, MOS_CURSOR_POINTER),
  MOS_PROP_TOKEN(MOS_P_COLOR, T_color_text), MOS_PROP_TOKEN(MOS_P_FONT, T_font_label), MOS_PROP_TOKEN(MOS_P_ANIMATE, T_motion_quick),
  MOS_PROP_U32(MOS_P_ROLE, MOS_ROLE_BUTTON), MOS_PROP_TOKEN(MOS_P_BORDER_END_COLOR, T_color_line),
  MOS_PROP_TOKEN(MOS_P_BORDER_BOTTOM_COLOR, T_color_line), MOS_PROP_TOKEN(MOS_P_BORDER_START_COLOR, T_color_line),
};
static const mos_prop Button_12_when_0[] = {
  MOS_PROP_TOKEN(MOS_P_BACKGROUND, T_button_hovered),
};
static const mos_cond Button_12_if_0[] = {{MOS_WHEN_INTERACTION, MOS_IS_HOVERED, 0, 0}};
static const mos_prop Button_12_when_1[] = {
  MOS_PROP_TOKEN(MOS_P_BACKGROUND, T_button_pressed), MOS_PROP_LARGE(MOS_P_SHADOW, C_no_shadow),
};
static const mos_cond Button_12_if_1[] = {{MOS_WHEN_INTERACTION, MOS_IS_PRESSED, 0, 0}};
static const mos_prop Button_12_when_2[] = {
  MOS_PROP_LARGE(MOS_P_SHADOW, C_no_shadow), MOS_PROP_F32(MOS_P_OPACITY, 0.5f), MOS_PROP_U32(MOS_P_CURSOR, MOS_CURSOR_NOT_ALLOWED),
};
static const mos_cond Button_12_if_2[] = {{MOS_WHEN_INTERACTION, MOS_IS_DISABLED, 0, 0}};
static const mos_rule Button_12_rules[] = {{Button_12_if_0, Button_12_when_0, 1}, {Button_12_if_1, Button_12_when_1, 2}, {Button_12_if_2, Button_12_when_2, 3}};
static mos_style Button_12 = {Button_12_props, Button_12_rules, 24, 3, 0, 0};
// std/ui/buttons.mos:24 Icon
static const mos_prop Button_24_props[] = {
  MOS_PROP_LENGTH_TOKEN(MOS_P_WIDTH, T_control_icon), MOS_PROP_LENGTH_TOKEN(MOS_P_HEIGHT, T_control_icon), MOS_PROP_SLOT(MOS_P_DATA, 0),
};
static mos_style Button_24 = {Button_24_props, NULL, 3, 0, 1, 0};
// examples/counter.mos:13 Column
static const mos_prop Counter_13_props[] = {
  MOS_PROP_EXTENT(MOS_P_WIDTH, MOS_EXTENT_WEIGHT, 1), MOS_PROP_EXTENT(MOS_P_HEIGHT, MOS_EXTENT_WEIGHT, 1), MOS_PROP_TOKEN(MOS_P_GAP, T_space_lg),
  MOS_PROP_U32(MOS_P_ALIGN, MOS_ALIGN_CENTER), MOS_PROP_U32(MOS_P_JUSTIFY, MOS_JUSTIFY_CENTER),
};
static mos_style Counter_13 = {Counter_13_props, NULL, 5, 0, 0, 0};
// examples/counter.mos:14 Text
static const mos_prop Counter_14_props[] = {
  MOS_PROP_TOKEN(MOS_P_FONT, T_font_display_numeric), MOS_PROP_SLOT(MOS_P_TEXT, 0), MOS_PROP_U32(MOS_P_LIVE, MOS_LIVE_POLITE),
};
static mos_style Counter_14 = {Counter_14_props, NULL, 3, 0, 1, 0};
// examples/counter.mos:15 Row
static const mos_prop Counter_15_props[] = {
  MOS_PROP_TOKEN(MOS_P_GAP, T_space_sm),
};
static mos_style Counter_15 = {Counter_15_props, NULL, 1, 0, 0, 0};
// examples/counter.mos:16 what is set on Button
static const mos_prop Counter_16_props[] = {
  MOS_PROP_SLOT(MOS_P_DISABLED, 0),
};
static mos_style Counter_16 = {Counter_16_props, NULL, 1, 0, 1, 0};
// examples/counter.mos:17 what is set on Button, with Primary of std/ui/buttons.mos:31
static const mos_prop Counter_17_props[] = {
  MOS_PROP_TOKEN(MOS_P_BACKGROUND, T_color_accent), MOS_PROP_F32(MOS_P_BORDER_TOP, 0), MOS_PROP_F32(MOS_P_BORDER_END, 0),
  MOS_PROP_F32(MOS_P_BORDER_BOTTOM, 0), MOS_PROP_F32(MOS_P_BORDER_START, 0), MOS_PROP_TOKEN(MOS_P_COLOR, T_color_on_accent),
};
static const mos_prop Counter_17_when_0[] = {
  MOS_PROP_TOKEN(MOS_P_BACKGROUND, T_color_accent_strong), MOS_PROP_TOKEN(MOS_P_COLOR, T_color_on_accent_strong),
};
static const mos_cond Counter_17_if_0[] = {{MOS_WHEN_INTERACTION, MOS_IS_HOVERED, 0, 0}};
static const mos_prop Counter_17_when_1[] = {
  MOS_PROP_TOKEN(MOS_P_BACKGROUND, T_color_accent_strong), MOS_PROP_F32(MOS_P_SCALE, 0.98f), MOS_PROP_TOKEN(MOS_P_COLOR, T_color_on_accent_strong),
};
static const mos_cond Counter_17_if_1[] = {{MOS_WHEN_INTERACTION, MOS_IS_PRESSED, 0, 0}};
static const mos_rule Counter_17_rules[] = {{Counter_17_if_0, Counter_17_when_0, 2}, {Counter_17_if_1, Counter_17_when_1, 3}};
static mos_style Counter_17 = {Counter_17_props, Counter_17_rules, 6, 2, 0, 0};

// Types ----------------------------------------------------------------------------------------------------------------

typedef struct Opt_IconData { // IconData?
  mos_icon value;
  bool has;
} Opt_IconData;
static void Opt_IconData_drop(Opt_IconData *x) {
  if (x->has) mos_str_drop(x->value.name), mos_str_drop(x->value.path);
}

// std/ui/buttons.mos:5 ------------------------------------------------------------------------------------------------
// Nobody sets `busy`, so it is always false, and what depends on it isn't here.

typedef struct Button_events {
  void (*click)(void *cx);
} Button_events;
typedef struct Button {
  mos_inst inst;
  const Button_events *on; // what the use listens to, and the frame where it is written
  void *cx;
  mos_view children;
  Opt_IconData icon;
  uint8_t if_21;
  mos_node icon_24;
  mos_slot slot_26;
} Button;
enum { BUTTON_CHILDREN = 1, BUTTON_ICON = 2 };

static mos_node Button_at(mos_frame *f, uint32_t pos, uint32_t index) {
  Button *self = (Button *)f;
  mos_node n;
  MOS_UNUSED(index);
  switch (pos) {
    case 2: // in Row 12, after `if` 21
      if ((n = mos_node_first(self->slot_26.shown))) return n;
      MOS_FALLTHROUGH;
    case 4: return 0;
  }
  return MOS_END;
}

static void Button_if_21(Button *self) {
  mos_frame *f = &self->inst.frame;
#line 23 "std/ui/buttons.mos"
  mos_walk(f, 1);
  uint8_t branch = self->icon.has ? 1 : 0;
  if (branch != self->if_21) {
    if (self->if_21 == 1) mos_node_remove(self->icon_24), self->icon_24 = 0;
    self->if_21 = 0;
    mos_node before = mos_node_after(f, 1);
#line 24 "std/ui/buttons.mos"
    if (branch == 1) self->icon_24 = mos_node_new(f->root, before, MOS_NODE_ICON, &Button_24);
    self->if_21 = branch;
  }
#line 24 "std/ui/buttons.mos"
  if (branch == 1) mos_set_icon(self->icon_24, MOS_AT_SLOT(0, 0), &self->icon.value);
}
#line 179 "counter.c"
static void Button_show(Button *self, uint32_t dirty) {
  if (dirty & BUTTON_ICON) Button_if_21(self);
#line 26 "std/ui/buttons.mos"
  if (dirty & BUTTON_CHILDREN) {
    mos_walk(&self->inst.frame, 3);
    mos_slot_change(&self->slot_26, self->children, &self->inst.frame, 3, self->inst.frame.root);
  }
}
#line 188 "counter.c"
static void Button_update(mos_frame *f, uint32_t dirty) { Button_show((Button *)f, dirty); }

static bool Button_12_click(void *cx, const void *data) {
  Button *self = cx;
  MOS_UNUSED(data);
#line 19 "std/ui/buttons.mos"
  if (self->on && self->on->click) self->on->click(self->cx);
  return true;
}
#line 198 "counter.c"
static const mos_handler Button_12_on[] = {{MOS_ON_CLICK, Button_12_click}};

static void Button_remove(mos_frame *f) {
  Button *self = (Button *)f;
  self->on = NULL;
  mos_slot_remove(&self->slot_26, false);
}
static void Button_drop(mos_frame *f) {
  Button *self = (Button *)f;
  mos_view_drop(self->children), Opt_IconData_drop(&self->icon);
}
static const mos_kind Button_kind = {.name = "Button", .size = sizeof(Button), .update = Button_update, .remove = Button_remove, .drop = Button_drop, .at = Button_at};

static Button *Button_new(mos_frame *up, uint32_t pos, mos_node parent, mos_node before, const Button_events *on, void *cx, mos_view children, Opt_IconData icon) {
  Button *self = mos_frame_new(&Button_kind, MOS_FRAME_INST, up, pos, parent);
  mos_frame *f = &self->inst.frame;
  self->on = on, self->cx = cx;
  self->children = children, self->icon = icon;
#line 12 "std/ui/buttons.mos"
  f->root = mos_node_new(parent, before, MOS_NODE_ROW, &Button_12);
  mos_node_on(f->root, Button_12_on, 1, self);
  Button_show(self, UINT32_MAX);
  return self;
}
#line 223 "counter.c"

// examples/counter.mos:3 ----------------------------------------------------------------------------------------------

typedef struct Counter_events {
  void (*change)(void *cx, int32_t count);
} Counter_events;
typedef struct Counter {
  mos_inst inst;
  const Counter_events *on;
  void *cx;
  int32_t step, count;
  mos_node text_14;
  Button *button_16, *button_17;
} Counter;
enum { COUNTER_STEP = 1, COUNTER_COUNT = 2 };

static void Counter_show(Counter *self, uint32_t dirty) {
  if (dirty & COUNTER_COUNT) {
#line 14 "examples/counter.mos"
    mos_set_str(self->text_14, MOS_AT_SLOT(0, 0), mos_str_of_i64(self->count));
#line 16 "examples/counter.mos"
    mos_set_bool(self->button_16->inst.frame.root, MOS_AT_SLOT(1, 0), self->count == 0);
  }
}
#line 248 "counter.c"
static void Counter_update(mos_frame *f, uint32_t dirty) { Counter_show((Counter *)f, dirty); }

static void Counter_add(Counter *self, int32_t by) {
#line 9 "examples/counter.mos"
  self->count = mos_add_i32(self->count, by, MOS_AT(1, 9));
  mos_changed(&self->inst, COUNTER_COUNT, 0);
#line 10 "examples/counter.mos"
  if (self->on && self->on->change) self->on->change(self->cx, self->count);
}
#line 258 "counter.c"
static void Counter_16_click(void *cx) {
  Counter *self = cx;
#line 16 "examples/counter.mos"
  Counter_add(self, mos_neg_i32(self->step, MOS_AT(1, 16)));
}
#line 264 "counter.c"
static void Counter_17_click(void *cx) {
  Counter *self = cx;
#line 17 "examples/counter.mos"
  Counter_add(self, self->step);
}
#line 270 "counter.c"
static const Button_events Counter_16_on = {Counter_16_click}, Counter_17_on = {Counter_17_click};

static void Counter_remove(mos_frame *f) {
  Counter *self = (Counter *)f;
  self->on = NULL;
  mos_frame_remove(&self->button_17->inst.frame, false);
  mos_frame_remove(&self->button_16->inst.frame, false);
}
static const mos_kind Counter_kind = {.name = "Counter", .size = sizeof(Counter), .update = Counter_update, .remove = Counter_remove};

static Counter *Counter_new(mos_frame *up, uint32_t pos, mos_node parent, mos_node before, const Counter_events *on, void *cx, int32_t step) {
  Counter *self = mos_frame_new(&Counter_kind, MOS_FRAME_INST, up, pos, parent);
  mos_frame *f = &self->inst.frame;
  self->on = on, self->cx = cx;
  self->step = step;
#line 13 "examples/counter.mos"
  f->root = mos_node_new(parent, before, MOS_NODE_COLUMN, &Counter_13);
#line 14 "examples/counter.mos"
  self->text_14 = mos_node_new(f->root, 0, MOS_NODE_TEXT, &Counter_14);
#line 15 "examples/counter.mos"
  mos_node row_15 = mos_node_new(f->root, 0, MOS_NODE_ROW, &Counter_15);
#line 16 "examples/counter.mos"
  self->button_16 = Button_new(f, 1, row_15, 0, &Counter_16_on, self, mos_view_text(MOS_STR(s_less)), (Opt_IconData){minus, true});
  mos_node_layer(self->button_16->inst.frame.root, &Counter_16);
#line 17 "examples/counter.mos"
  self->button_17 = Button_new(f, 2, row_15, 0, &Counter_17_on, self, mos_view_text(MOS_STR(s_more)), (Opt_IconData){plus, true});
  mos_node_layer(self->button_17->inst.frame.root, &Counter_17);
  Counter_show(self, UINT32_MAX);
  return self;
}
#line 301 "counter.c"

static mos_frame *Counter_open(mos_node parent) { return &Counter_new(NULL, 0, parent, 0, NULL, NULL, 1)->inst.frame; }

// Program --------------------------------------------------------------------------------------------------------------

static const char *const files[] = {"std/ui/buttons.mos", "examples/counter.mos"};
static const mos_window windows[] = {{.name = "Counter", .open = Counter_open}};
static const mos_app app = {
  .interface = MOS_INTERFACE, .id = "counter", .name = "counter", .title = "counter", .version = "0.1.0",
  .files = files, .constants = constants, .themes = themes, .windows = windows,
  .constant_count = sizeof constants / sizeof *constants, .theme_count = 2, .token_count = sizeof Base_tokens / sizeof *Base_tokens, .window_count = 1,
  .light_theme = 0, .dark_theme = 1, .terminal_theme = 1, .terminal_dark_theme = 1, .surface_token = 1 + T_color_surface,
};
int main(int argc, char **argv) { return mos_main(&app, argc, argv); }
