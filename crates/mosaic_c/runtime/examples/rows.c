// What the code generator writes for examples/rows.mos.
#include "mosaic/program.h"

static MOS_LITERAL(s_system, 6, 6, "system");
static MOS_LITERAL(s_rows, 4, 4, "Rows");
static MOS_LITERAL(s_space, 1, 1, " ");
static MOS_LITERAL(s_marks, 4, 4, " !!!");
static MOS_LITERAL(s_remove, 6, 6, "Remove");
static MOS_LITERAL(s_tbody, 5, 5, "tbody");
static MOS_LITERAL(s_run, 3, 3, "run");
static MOS_LITERAL(s_run_text, 17, 17, "Create 1,000 rows");
static MOS_LITERAL(s_runlots, 7, 7, "runlots");
static MOS_LITERAL(s_runlots_text, 18, 18, "Create 10,000 rows");
static MOS_LITERAL(s_add, 3, 3, "add");
static MOS_LITERAL(s_add_text, 17, 17, "Append 1,000 rows");
static MOS_LITERAL(s_update, 6, 6, "update");
static MOS_LITERAL(s_update_text, 21, 21, "Update every 10th row");
static MOS_LITERAL(s_clear, 5, 5, "clear");
static MOS_LITERAL(s_clear_text, 5, 5, "Clear");
static MOS_LITERAL(s_swaprows, 8, 8, "swaprows");
static MOS_LITERAL(s_swaprows_text, 9, 9, "Swap rows");
static MOS_LITERAL(s_x, 1, 1, "x");
static MOS_LITERAL(s_x_path, 20, 20, "M18 6 6 18M6 6l12 12");
static MOS_LITERAL(w_pretty, 6, 6, "pretty");
static MOS_LITERAL(w_large, 5, 5, "large");
static MOS_LITERAL(w_big, 3, 3, "big");
static MOS_LITERAL(w_small, 5, 5, "small");
static MOS_LITERAL(w_tall, 4, 4, "tall");
static MOS_LITERAL(w_short, 5, 5, "short");
static MOS_LITERAL(w_long, 4, 4, "long");
static MOS_LITERAL(w_handsome, 8, 8, "handsome");
static MOS_LITERAL(w_plain, 5, 5, "plain");
static MOS_LITERAL(w_quaint, 6, 6, "quaint");
static MOS_LITERAL(w_clean, 5, 5, "clean");
static MOS_LITERAL(w_elegant, 7, 7, "elegant");
static MOS_LITERAL(w_easy, 4, 4, "easy");
static MOS_LITERAL(w_angry, 5, 5, "angry");
static MOS_LITERAL(w_crazy, 5, 5, "crazy");
static MOS_LITERAL(w_helpful, 7, 7, "helpful");
static MOS_LITERAL(w_mushy, 5, 5, "mushy");
static MOS_LITERAL(w_odd, 3, 3, "odd");
static MOS_LITERAL(w_unsightly, 9, 9, "unsightly");
static MOS_LITERAL(w_adorable, 8, 8, "adorable");
static MOS_LITERAL(w_important, 9, 9, "important");
static MOS_LITERAL(w_inexpensive, 11, 11, "inexpensive");
static MOS_LITERAL(w_cheap, 5, 5, "cheap");
static MOS_LITERAL(w_expensive, 9, 9, "expensive");
static MOS_LITERAL(w_fancy, 5, 5, "fancy");
static MOS_LITERAL(w_red, 3, 3, "red");
static MOS_LITERAL(w_yellow, 6, 6, "yellow");
static MOS_LITERAL(w_blue, 4, 4, "blue");
static MOS_LITERAL(w_green, 5, 5, "green");
static MOS_LITERAL(w_pink, 4, 4, "pink");
static MOS_LITERAL(w_brown, 5, 5, "brown");
static MOS_LITERAL(w_purple, 6, 6, "purple");
static MOS_LITERAL(w_white, 5, 5, "white");
static MOS_LITERAL(w_black, 5, 5, "black");
static MOS_LITERAL(w_orange, 6, 6, "orange");
static MOS_LITERAL(w_table, 5, 5, "table");
static MOS_LITERAL(w_chair, 5, 5, "chair");
static MOS_LITERAL(w_house, 5, 5, "house");
static MOS_LITERAL(w_bbq, 3, 3, "bbq");
static MOS_LITERAL(w_desk, 4, 4, "desk");
static MOS_LITERAL(w_car, 3, 3, "car");
static MOS_LITERAL(w_pony, 4, 4, "pony");
static MOS_LITERAL(w_cookie, 6, 6, "cookie");
static MOS_LITERAL(w_sandwich, 8, 8, "sandwich");
static MOS_LITERAL(w_burger, 6, 6, "burger");
static MOS_LITERAL(w_pizza, 5, 5, "pizza");
static MOS_LITERAL(w_mouse, 5, 5, "mouse");
static MOS_LITERAL(w_keyboard, 8, 8, "keyboard");

static const mos_icon x = {MOS_STR(s_x), 24, MOS_STR(s_x_path), 2, 0, false};
static const mos_font font_title = {MOS_STR(s_system), 28, 34, 650, -0.5, false, false, true};
static const mos_font font_label = {MOS_STR(s_system), 14, 20, 500, 0, false, false, true};

enum { // what MOS_LARGE refers to
  C_s_run, C_s_runlots, C_s_add, C_s_update, C_s_clear, C_s_swaprows, C_s_tbody, C_s_remove, C_x, C_font_title, C_font_label,
};
static const void *const constants[] = {
  &s_run, &s_runlots, &s_add, &s_update, &s_clear, &s_swaprows, &s_tbody, &s_remove, &x, &font_title, &font_label,
};

enum { // tokens
  T_color_text, T_font_title, T_space_md, T_color_accent, T_radius_sm, T_color_on_accent, T_font_label, T_space_lg, T_space_sm, T_color_line,
  T_color_danger_soft, T_color_text_accent, T_color_surface,
};
static const mos_prop Base_tokens[] = {
  MOS_PROP_U32(0, 0x151A20FF), MOS_PROP_LARGE(0, C_font_title), MOS_PROP_F32(0, 12), MOS_PROP_U32(0, 0x2269DCFF), MOS_PROP_F32(0, 6),
  MOS_PROP_U32(0, 0xFFFFFFFF), MOS_PROP_LARGE(0, C_font_label), MOS_PROP_F32(0, 16), MOS_PROP_F32(0, 8), MOS_PROP_U32(0, 0xE1E3E7FF),
  MOS_PROP_U32(0, 0xFFE6E3FF), MOS_PROP_U32(0, 0x0C57C9FF), MOS_PROP_U32(0, 0xFDFDFFFF),
};
static const mos_prop BaseDark_tokens[] = {
  MOS_PROP_U32(0, 0xECEFF3FF), MOS_PROP_LARGE(0, C_font_title), MOS_PROP_F32(0, 12), MOS_PROP_U32(0, 0x296CD8FF), MOS_PROP_F32(0, 6),
  MOS_PROP_U32(0, 0xFFFFFFFF), MOS_PROP_LARGE(0, C_font_label), MOS_PROP_F32(0, 16), MOS_PROP_F32(0, 8), MOS_PROP_U32(0, 0x282C31FF),
  MOS_PROP_U32(0, 0x47211DFF), MOS_PROP_U32(0, 0x88B5FFFF), MOS_PROP_U32(0, 0x0F1216FF),
};
static const mos_theme themes[] = {
  {"Base", false, 0, Base_tokens},
  {"BaseDark", true, 0, BaseDark_tokens},
};

// Styles -----------------------------------------------------------------------------------------------------------------

// std/ui/basics.mos:24 Text
static const mos_prop Heading_24_props[] = {
  MOS_PROP_TOKEN(MOS_P_COLOR, T_color_text), MOS_PROP_TOKEN(MOS_P_FONT, T_font_title), MOS_PROP_SLOT(MOS_P_TEXT, 0),
  MOS_PROP_U32(MOS_P_ROLE, MOS_ROLE_HEADING), MOS_PROP_I32(MOS_P_LEVEL, 1),
};
static mos_style Heading_24 = {Heading_24_props, NULL, 5, 0, 1, 0};
// examples/rows.mos:76 Box
static const mos_prop Action_76_props[] = {
  MOS_PROP_EXTENT(MOS_P_HEIGHT, MOS_EXTENT_LENGTH, 36), MOS_PROP_TOKEN(MOS_P_PAD_END, T_space_md), MOS_PROP_TOKEN(MOS_P_PAD_START, T_space_md),
  MOS_PROP_U32(MOS_P_ALIGN, MOS_ALIGN_CENTER), MOS_PROP_TOKEN(MOS_P_BACKGROUND, T_color_accent), MOS_PROP_TOKEN(MOS_P_RADIUS_TOP_START, T_radius_sm),
  MOS_PROP_TOKEN(MOS_P_RADIUS_TOP_END, T_radius_sm), MOS_PROP_TOKEN(MOS_P_RADIUS_BOTTOM_END, T_radius_sm),
  MOS_PROP_TOKEN(MOS_P_RADIUS_BOTTOM_START, T_radius_sm), MOS_PROP_U32(MOS_P_CURSOR, MOS_CURSOR_POINTER),
  MOS_PROP_TOKEN(MOS_P_COLOR, T_color_on_accent), MOS_PROP_U32(MOS_P_ROLE, MOS_ROLE_BUTTON),
};
static mos_style Action_76 = {Action_76_props, NULL, 12, 0, 0, 0};
// examples/rows.mos:77 Text
static const mos_prop Action_77_props[] = {
  MOS_PROP_TOKEN(MOS_P_FONT, T_font_label), MOS_PROP_SLOT(MOS_P_TEXT, 0),
};
static mos_style Action_77 = {Action_77_props, NULL, 2, 0, 1, 0};
// examples/rows.mos:47 Scroll
static const mos_prop App_47_props[] = {
  MOS_PROP_EXTENT(MOS_P_WIDTH, MOS_EXTENT_WEIGHT, 1), MOS_PROP_EXTENT(MOS_P_HEIGHT, MOS_EXTENT_WEIGHT, 1),
};
static mos_style App_47 = {App_47_props, NULL, 2, 0, 0, 0};
// examples/rows.mos:48 Column
static const mos_prop App_48_props[] = {
  MOS_PROP_TOKEN(MOS_P_PAD_TOP, T_space_lg), MOS_PROP_TOKEN(MOS_P_PAD_END, T_space_lg), MOS_PROP_TOKEN(MOS_P_PAD_BOTTOM, T_space_lg),
  MOS_PROP_TOKEN(MOS_P_PAD_START, T_space_lg), MOS_PROP_TOKEN(MOS_P_GAP, T_space_lg),
};
static mos_style App_48 = {App_48_props, NULL, 5, 0, 0, 0};
// examples/rows.mos:50 Flow
static const mos_prop App_50_props[] = {
  MOS_PROP_TOKEN(MOS_P_GAP, T_space_sm),
};
static mos_style App_50 = {App_50_props, NULL, 1, 0, 0, 0};
// examples/rows.mos:51 what is set on Action
static const mos_prop App_51_props[] = {
  MOS_PROP_LARGE(MOS_P_ID, C_s_run),
};
static mos_style App_51 = {App_51_props, NULL, 1, 0, 0, 0};
// examples/rows.mos:52 what is set on Action
static const mos_prop App_52_props[] = {
  MOS_PROP_LARGE(MOS_P_ID, C_s_runlots),
};
static mos_style App_52 = {App_52_props, NULL, 1, 0, 0, 0};
// examples/rows.mos:53 what is set on Action
static const mos_prop App_53_props[] = {
  MOS_PROP_LARGE(MOS_P_ID, C_s_add),
};
static mos_style App_53 = {App_53_props, NULL, 1, 0, 0, 0};
// examples/rows.mos:54 what is set on Action
static const mos_prop App_54_props[] = {
  MOS_PROP_LARGE(MOS_P_ID, C_s_update),
};
static mos_style App_54 = {App_54_props, NULL, 1, 0, 0, 0};
// examples/rows.mos:55 what is set on Action
static const mos_prop App_55_props[] = {
  MOS_PROP_LARGE(MOS_P_ID, C_s_clear),
};
static mos_style App_55 = {App_55_props, NULL, 1, 0, 0, 0};
// examples/rows.mos:56 what is set on Action
static const mos_prop App_56_props[] = {
  MOS_PROP_LARGE(MOS_P_ID, C_s_swaprows),
};
static mos_style App_56 = {App_56_props, NULL, 1, 0, 0, 0};
// examples/rows.mos:58 Column
static const mos_prop App_58_props[] = {
  MOS_PROP_U32(MOS_P_ROLE, MOS_ROLE_TABLE), MOS_PROP_LARGE(MOS_P_ID, C_s_tbody),
};
static mos_style App_58 = {App_58_props, NULL, 2, 0, 0, 0};
// examples/rows.mos:60 Row
static const mos_prop App_60_props[] = {
  MOS_PROP_F32(MOS_P_BORDER_TOP, 1), MOS_PROP_TOKEN(MOS_P_BORDER_TOP_COLOR, T_color_line), MOS_PROP_U32(MOS_P_ROLE, MOS_ROLE_TABLE_ROW),
  MOS_PROP_SLOT(MOS_P_SELECTED, 0),
};
static const mos_prop App_60_when_0[] = {
  MOS_PROP_TOKEN(MOS_P_BACKGROUND, T_color_danger_soft),
};
static const mos_cond App_60_if_0[] = {{MOS_WHEN_INTERACTION, MOS_IS_SELECTED, 0, 0}};
static const mos_rule App_60_rules[] = {{App_60_if_0, App_60_when_0, 1}};
static mos_style App_60 = {App_60_props, App_60_rules, 4, 1, 1, 0};
// examples/rows.mos:61 Text
static const mos_prop App_61_props[] = {
  MOS_PROP_EXTENT(MOS_P_WIDTH, MOS_EXTENT_LENGTH, 80), MOS_PROP_TOKEN(MOS_P_PAD_TOP, T_space_sm), MOS_PROP_TOKEN(MOS_P_PAD_END, T_space_sm),
  MOS_PROP_TOKEN(MOS_P_PAD_BOTTOM, T_space_sm), MOS_PROP_TOKEN(MOS_P_PAD_START, T_space_sm), MOS_PROP_SLOT(MOS_P_TEXT, 0),
};
static mos_style App_61 = {App_61_props, NULL, 6, 0, 1, 0};
// examples/rows.mos:62 Box
static const mos_prop App_62_props[] = {
  MOS_PROP_F32(MOS_P_FILL, 1), MOS_PROP_TOKEN(MOS_P_PAD_TOP, T_space_sm), MOS_PROP_TOKEN(MOS_P_PAD_END, T_space_sm),
  MOS_PROP_TOKEN(MOS_P_PAD_BOTTOM, T_space_sm), MOS_PROP_TOKEN(MOS_P_PAD_START, T_space_sm), MOS_PROP_U32(MOS_P_CURSOR, MOS_CURSOR_POINTER),
  MOS_PROP_TOKEN(MOS_P_COLOR, T_color_text_accent), MOS_PROP_U32(MOS_P_ROLE, MOS_ROLE_BUTTON),
};
static mos_style App_62 = {App_62_props, NULL, 8, 0, 0, 0};
// examples/rows.mos:62 Text
static const mos_prop App_62b_props[] = {
  MOS_PROP_SLOT(MOS_P_TEXT, 0),
};
static mos_style App_62b = {App_62b_props, NULL, 1, 0, 1, 0};
// examples/rows.mos:63 Box
static const mos_prop App_63_props[] = {
  MOS_PROP_EXTENT(MOS_P_WIDTH, MOS_EXTENT_LENGTH, 80), MOS_PROP_TOKEN(MOS_P_PAD_TOP, T_space_sm), MOS_PROP_TOKEN(MOS_P_PAD_END, T_space_sm),
  MOS_PROP_TOKEN(MOS_P_PAD_BOTTOM, T_space_sm), MOS_PROP_TOKEN(MOS_P_PAD_START, T_space_sm), MOS_PROP_U32(MOS_P_CURSOR, MOS_CURSOR_POINTER),
  MOS_PROP_TOKEN(MOS_P_COLOR, T_color_text_accent), MOS_PROP_U32(MOS_P_ROLE, MOS_ROLE_BUTTON), MOS_PROP_LARGE(MOS_P_LABEL, C_s_remove),
};
static mos_style App_63 = {App_63_props, NULL, 9, 0, 0, 0};
// examples/rows.mos:64 Icon
static const mos_prop App_64_props[] = {
  MOS_PROP_EXTENT(MOS_P_WIDTH, MOS_EXTENT_LENGTH, 14), MOS_PROP_EXTENT(MOS_P_HEIGHT, MOS_EXTENT_LENGTH, 14), MOS_PROP_LARGE(MOS_P_DATA, C_x),
};
static mos_style App_64 = {App_64_props, NULL, 3, 0, 0, 0};

static MOS_LIST_LITERAL(adjectives, mos_str, 25) = MOS_ITEMS(25, MOS_STR(w_pretty), MOS_STR(w_large), MOS_STR(w_big), MOS_STR(w_small), MOS_STR(w_tall), MOS_STR(w_short), MOS_STR(w_long), MOS_STR(w_handsome), MOS_STR(w_plain), MOS_STR(w_quaint), MOS_STR(w_clean), MOS_STR(w_elegant), MOS_STR(w_easy), MOS_STR(w_angry), MOS_STR(w_crazy), MOS_STR(w_helpful), MOS_STR(w_mushy), MOS_STR(w_odd), MOS_STR(w_unsightly), MOS_STR(w_adorable), MOS_STR(w_important), MOS_STR(w_inexpensive), MOS_STR(w_cheap), MOS_STR(w_expensive), MOS_STR(w_fancy));
static MOS_LIST_LITERAL(colours, mos_str, 11) = MOS_ITEMS(11, MOS_STR(w_red), MOS_STR(w_yellow), MOS_STR(w_blue), MOS_STR(w_green), MOS_STR(w_pink), MOS_STR(w_brown), MOS_STR(w_purple), MOS_STR(w_brown), MOS_STR(w_white), MOS_STR(w_black), MOS_STR(w_orange));
static MOS_LIST_LITERAL(nouns, mos_str, 13) = MOS_ITEMS(13, MOS_STR(w_table), MOS_STR(w_chair), MOS_STR(w_house), MOS_STR(w_bbq), MOS_STR(w_desk), MOS_STR(w_car), MOS_STR(w_pony), MOS_STR(w_cookie), MOS_STR(w_sandwich), MOS_STR(w_burger), MOS_STR(w_pizza), MOS_STR(w_mouse), MOS_STR(w_keyboard));

// Types ----------------------------------------------------------------------------------------------------------------

typedef struct Item {
  int32_t id;
  mos_str label;
} Item;
MOS_INLINE void Item_keep(const Item *x) { mos_keep(x->label); }
MOS_INLINE void Item_drop(Item *x) { mos_str_drop(x->label); }
MOS_INLINE Item Item_copy(const Item *x) { return Item_keep(x), *x; }
MOS_INLINE void Item_set(Item *slot, Item value) {
  Item old = *slot;
  *slot = value;
  Item_drop(&old);
}
MOS_TYPE(Item)
MOS_LIST(List_Item, Item, Item_type)

// std/ui/basics.mos:20 -------------------------------------------------------------------------------------------------
// Every use has `level: 1`.

typedef struct Heading {
  mos_inst inst;
  mos_str text;
} Heading;
enum { HEADING_TEXT = 1 };
static void Heading_show(Heading *self, uint32_t dirty) {
#line 25 "std/ui/basics.mos"
  if (dirty & HEADING_TEXT) mos_set_str(self->inst.frame.root, MOS_AT_SLOT(0, 0), mos_str_keep(self->text));
}
#line 252 "rows.c"
static void Heading_update(mos_frame *f, uint32_t dirty) { Heading_show((Heading *)f, dirty); }
static void Heading_drop(mos_frame *f) { mos_str_drop(((Heading *)f)->text); }
static const mos_kind Heading_kind = {.name = "Heading", .size = sizeof(Heading), .update = Heading_update, .drop = Heading_drop};
static Heading *Heading_new(mos_frame *up, uint32_t pos, mos_node parent, mos_node before, mos_str text) {
  Heading *self = mos_frame_new(&Heading_kind, MOS_FRAME_INST, up, pos, parent);
  self->text = text;
#line 24 "std/ui/basics.mos"
  self->inst.frame.root = mos_node_new(parent, before, MOS_NODE_TEXT, &Heading_24);
  Heading_show(self, UINT32_MAX);
  return self;
}
#line 264 "rows.c"

// examples/rows.mos:73 -------------------------------------------------------------------------------------------------

typedef struct Action_events {
  void (*click)(void *cx);
} Action_events;
typedef struct Action {
  mos_inst inst;
  const Action_events *on;
  void *cx;
  mos_str text;
  mos_node text_77;
} Action;
enum { ACTION_TEXT = 1 };
static void Action_show(Action *self, uint32_t dirty) {
#line 77 "examples/rows.mos"
  if (dirty & ACTION_TEXT) mos_set_str(self->text_77, MOS_AT_SLOT(0, 0), mos_str_keep(self->text));
}
#line 283 "rows.c"
static void Action_update(mos_frame *f, uint32_t dirty) { Action_show((Action *)f, dirty); }
static bool Action_76_click(void *cx, const void *data) {
  Action *self = cx;
  MOS_UNUSED(data);
#line 76 "examples/rows.mos"
  if (self->on && self->on->click) self->on->click(self->cx);
  return true;
}
#line 292 "rows.c"
static const mos_handler Action_76_on[] = {{MOS_ON_CLICK, Action_76_click}};
static void Action_remove(mos_frame *f) { ((Action *)f)->on = NULL; }
static void Action_drop(mos_frame *f) { mos_str_drop(((Action *)f)->text); }
static const mos_kind Action_kind = {.name = "Action", .size = sizeof(Action), .update = Action_update, .remove = Action_remove, .drop = Action_drop};
static Action *Action_new(mos_frame *up, uint32_t pos, mos_node parent, mos_node before, const Action_events *on, void *cx, mos_str text) {
  Action *self = mos_frame_new(&Action_kind, MOS_FRAME_INST, up, pos, parent);
  mos_frame *f = &self->inst.frame;
  self->on = on, self->cx = cx;
  self->text = text;
#line 76 "examples/rows.mos"
  f->root = mos_node_new(parent, before, MOS_NODE_BOX, &Action_76);
  mos_node_on(f->root, Action_76_on, 1, self);
#line 77 "examples/rows.mos"
  self->text_77 = mos_node_new(f->root, 0, MOS_NODE_TEXT, &Action_77);
  Action_show(self, UINT32_MAX);
  return self;
}
#line 310 "rows.c"

// examples/rows.mos:15 -------------------------------------------------------------------------------------------------

typedef struct App {
  mos_inst inst;
  List_Item rows;
  mos_opt_i32 selected;
  int32_t seed, last_id;
  Heading *heading_49;
  Action *actions[6];
  mos_node column_58;
  mos_each for_59;
} App;
enum { APP_ROWS = 1, APP_SELECTED = 2 }; // no view reads `seed` and `last_id`

static mos_str App_pick(App *self, mos_strs words) {
#line 22 "examples/rows.mos"
  self->seed = mos_rem_i32(mos_mul_i32(self->seed, 2141, MOS_AT(1, 22)), 1000003, MOS_AT(1, 22));
#line 23 "examples/rows.mos"
  return mos_str_keep(*mos_strs_at(words, mos_rem_i32(self->seed, (int32_t)words->head.count, MOS_AT(1, 23)), MOS_AT(1, 23)));
}
#line 332 "rows.c"
static List_Item App_build(App *self, int32_t count) {
  List_Item made = List_Item_new(0);
  for (int32_t i = 0; i < count; i++) {
#line 28 "examples/rows.mos"
    self->last_id = mos_add_i32(self->last_id, 1, MOS_AT(1, 28));
#line 29 "examples/rows.mos"
    mos_str t1 = App_pick(self, MOS_LIST_OF(mos_strs, adjectives)), t2 = App_pick(self, MOS_LIST_OF(mos_strs, colours)), t3 = App_pick(self, MOS_LIST_OF(mos_strs, nouns));
    List_Item_push(&made, (Item){self->last_id, MOS_FORMAT(MOS_S(t1), MOS_S(MOS_STR(s_space)), MOS_S(t2), MOS_S(MOS_STR(s_space)), MOS_S(t3))});
    mos_str_drop(t3), mos_str_drop(t2), mos_str_drop(t1);
  }
  return made;
}
#line 345 "rows.c"
static void App_create(App *self, int32_t count) {
#line 34 "examples/rows.mos"
  List_Item_set(&self->rows, App_build(self, count));
#line 35 "examples/rows.mos"
  self->selected = (mos_opt_i32){0, false};
  mos_changed(&self->inst, APP_ROWS | APP_SELECTED, 0);
}
#line 353 "rows.c"
static void App_change(App *self) {
  for (int32_t i = 0, end = (int32_t)self->rows->head.count; i < end; i++) {
#line 38 "examples/rows.mos"
    if (i % 10 == 0) mos_str_append(&List_Item_change(&self->rows, i, MOS_AT(1, 38))->label, MOS_STR(s_marks));
  }
  mos_changed(&self->inst, APP_ROWS, 0);
}
#line 361 "rows.c"
static void App_swap(App *self) {
#line 41 "examples/rows.mos"
  if ((int32_t)self->rows->head.count < 999) return;
#line 42 "examples/rows.mos"
  Item second = Item_copy(List_Item_at(self->rows, 1, MOS_AT(1, 42)));
#line 43 "examples/rows.mos"
  Item t1 = Item_copy(List_Item_at(self->rows, 998, MOS_AT(1, 43)));
  Item_set(List_Item_change(&self->rows, 1, MOS_AT(1, 43)), t1);
#line 44 "examples/rows.mos"
  Item_set(List_Item_change(&self->rows, 998, MOS_AT(1, 44)), second);
  mos_changed(&self->inst, APP_ROWS, 0);
}
#line 374 "rows.c"

// `for row in rows key row.id`

typedef struct App_59 {
  mos_block block;
  Item row;
  uint8_t selected_60; // what the slot has, because it depends on more than the row
  mos_node text_61, text_62;
} App_59;
enum { APP_59_ID = 4, APP_59_LABEL = 8 };

static void App_59_show(App_59 *b, uint32_t dirty) {
  App *self = b->block.self;
#line 60 "examples/rows.mos"
  if (dirty & (APP_59_ID | APP_SELECTED)) {
    uint8_t selected = self->selected.has && b->row.id == self->selected.value;
    if (selected != b->selected_60) b->selected_60 = selected, mos_set_bool(b->block.frame.root, MOS_AT_SLOT(0, 0), selected);
  }
#line 61 "examples/rows.mos"
  if (dirty & APP_59_ID) mos_set_str(b->text_61, MOS_AT_SLOT(0, 0), mos_str_of_i64(b->row.id));
#line 62 "examples/rows.mos"
  if (dirty & APP_59_LABEL) mos_set_str(b->text_62, MOS_AT_SLOT(0, 0), mos_str_keep(b->row.label));
}
#line 398 "rows.c"
static bool App_62_click(void *cx, const void *data) {
  App_59 *b = cx;
  App *self = b->block.self;
  MOS_UNUSED(data);
#line 62 "examples/rows.mos"
  self->selected = (mos_opt_i32){b->row.id, true};
  mos_changed(&self->inst, APP_SELECTED, 0);
  return true;
}
#line 408 "rows.c"
static bool App_63_click(void *cx, const void *data) {
  App_59 *b = cx;
  App *self = b->block.self;
  MOS_UNUSED(data);
#line 63 "examples/rows.mos"
  Item *xs = List_Item_own(&self->rows);
  uint32_t stay = 0;
  for (uint32_t i = 0, n = self->rows->head.count; i < n; i++) {
    if (xs[i].id != b->row.id) xs[stay++] = xs[i];
    else Item_drop(&xs[i]);
  }
  List_Item_cut(self->rows, stay);
  mos_changed(&self->inst, APP_ROWS, 0);
  return true;
}
#line 424 "rows.c"
static const mos_handler App_62_on[] = {{MOS_ON_CLICK, App_62_click}};
static const mos_handler App_63_on[] = {{MOS_ON_CLICK, App_63_click}};

static void App_59_drop(mos_frame *f) { Item_drop(&((App_59 *)f)->row); }
static const mos_kind App_59_kind = {.name = "App.for", .size = sizeof(App_59), .drop = App_59_drop};

typedef struct App_59_cx {
  App *self;
  List_Item rows;
  uint32_t dirty;
} App_59_cx;
static uint32_t App_59_hash(void *cx, uint32_t i) { return mos_hash_u32((uint32_t)((App_59_cx *)cx)->rows->at[i].id); }
static bool App_59_same(void *cx, uint32_t i, mos_frame *f) { return ((App_59_cx *)cx)->rows->at[i].id == ((App_59 *)f)->row.id; }
static mos_frame *App_59_make(void *cx, uint32_t i, mos_node before) {
  App *self = ((App_59_cx *)cx)->self;
  App_59 *b = mos_frame_new(&App_59_kind, 0, &self->inst.frame, 8, self->column_58);
  mos_frame *f = &b->block.frame;
  b->block.self = self;
  b->row = Item_copy(&((App_59_cx *)cx)->rows->at[i]);
  b->selected_60 = 2;
#line 60 "examples/rows.mos"
  f->root = mos_node_new(self->column_58, before, MOS_NODE_ROW, &App_60);
#line 61 "examples/rows.mos"
  b->text_61 = mos_node_new(f->root, 0, MOS_NODE_TEXT, &App_61);
#line 62 "examples/rows.mos"
  mos_node box_62 = mos_node_new(f->root, 0, MOS_NODE_BOX, &App_62);
  mos_node_on(box_62, App_62_on, 1, b);
#line 62 "examples/rows.mos"
  b->text_62 = mos_node_new(box_62, 0, MOS_NODE_TEXT, &App_62b);
#line 63 "examples/rows.mos"
  mos_node box_63 = mos_node_new(f->root, 0, MOS_NODE_BOX, &App_63);
  mos_node_on(box_63, App_63_on, 1, b);
#line 64 "examples/rows.mos"
  mos_node_new(box_63, 0, MOS_NODE_ICON, &App_64);
  App_59_show(b, UINT32_MAX);
  return f;
}
#line 462 "rows.c"
static void App_59_set(void *cx, uint32_t i, mos_frame *f) {
  App_59 *b = (App_59 *)f;
  uint32_t dirty = ((App_59_cx *)cx)->dirty & APP_SELECTED;
  const Item *row = &((App_59_cx *)cx)->rows->at[i];
  if (row->id != b->row.id) dirty |= APP_59_ID;
  if (!mos_str_eq(row->label, b->row.label)) dirty |= APP_59_LABEL;
  if (dirty & (APP_59_ID | APP_59_LABEL)) Item_set(&b->row, Item_copy(row));
  if (dirty) App_59_show(b, dirty);
}
static const mos_each_kind App_59_each = {App_59_hash, App_59_same, App_59_make, App_59_set, MOS_AT(1, 59)};

static mos_node App_at(mos_frame *f, uint32_t pos, uint32_t index) {
  App *self = (App *)f;
  mos_node n;
  switch (pos) {
    case 8: // in Column 60
      if ((n = mos_each_at(&self->for_59, index))) return n;
      MOS_FALLTHROUGH;
    case 9: return 0;
  }
  return MOS_END;
}
static void App_show(App *self, uint32_t dirty) {
#line 59 "examples/rows.mos"
  if (dirty & (APP_ROWS | APP_SELECTED)) {
    mos_walk(&self->inst.frame, 8);
    mos_each_update(&self->for_59, &App_59_each, &(App_59_cx){self, self->rows, dirty}, self->rows->head.count, &self->inst.frame, 8);
  }
}
#line 492 "rows.c"
static void App_update(mos_frame *f, uint32_t dirty) { App_show((App *)f, dirty); }

static void App_run_click(void *cx) {
  App *self = cx;
#line 51 "examples/rows.mos"
  App_create(self, 1000);
}
#line 500 "rows.c"
static void App_runlots_click(void *cx) {
  App *self = cx;
#line 52 "examples/rows.mos"
  App_create(self, 10000);
}
#line 506 "rows.c"
static void App_add_click(void *cx) {
  App *self = cx;
#line 53 "examples/rows.mos"
  List_Item more = App_build(self, 1000);
  self->rows = List_Item_concat(self->rows, more);
  List_Item_drop(more);
  mos_changed(&self->inst, APP_ROWS, 0);
}
#line 515 "rows.c"
static void App_update_click(void *cx) {
  App *self = cx;
#line 54 "examples/rows.mos"
  App_change(self);
}
#line 521 "rows.c"
static void App_clear_click(void *cx) {
  App *self = cx;
#line 55 "examples/rows.mos"
  App_create(self, 0);
}
#line 527 "rows.c"
static void App_swaprows_click(void *cx) {
  App *self = cx;
#line 56 "examples/rows.mos"
  App_swap(self);
}
#line 533 "rows.c"
static const Action_events App_actions_on[] = {{App_run_click}, {App_runlots_click}, {App_add_click}, {App_update_click}, {App_clear_click}, {App_swaprows_click}};

static void App_remove(mos_frame *f) {
  App *self = (App *)f;
  mos_each_remove(&self->for_59, false);
  for (int i = 6; i-- > 0;) mos_frame_remove(&self->actions[i]->inst.frame, false);
  mos_frame_remove(&self->heading_49->inst.frame, false);
}
static void App_drop(mos_frame *f) { List_Item_drop(((App *)f)->rows); }
static const mos_kind App_kind = {.name = "App", .size = sizeof(App), .update = App_update, .remove = App_remove, .drop = App_drop, .at = App_at};

static mos_frame *App_open(mos_node parent) {
  App *self = mos_frame_new(&App_kind, MOS_FRAME_INST, NULL, 0, parent);
  mos_frame *f = &self->inst.frame;
  self->rows = List_Item_new(0), self->seed = 1;
#line 47 "examples/rows.mos"
  f->root = mos_node_new(parent, 0, MOS_NODE_SCROLL, &App_47);
#line 48 "examples/rows.mos"
  mos_node column_48 = mos_node_new(f->root, 0, MOS_NODE_COLUMN, &App_48);
#line 49 "examples/rows.mos"
  self->heading_49 = Heading_new(f, 1, column_48, 0, MOS_STR(s_rows));
#line 50 "examples/rows.mos"
  mos_node flow_50 = mos_node_new(column_48, 0, MOS_NODE_FLOW, &App_50);
#line 51 "examples/rows.mos"
  self->actions[0] = Action_new(f, 2, flow_50, 0, &App_actions_on[0], self, MOS_STR(s_run_text));
  mos_node_layer(self->actions[0]->inst.frame.root, &App_51);
#line 52 "examples/rows.mos"
  self->actions[1] = Action_new(f, 3, flow_50, 0, &App_actions_on[1], self, MOS_STR(s_runlots_text));
  mos_node_layer(self->actions[1]->inst.frame.root, &App_52);
#line 53 "examples/rows.mos"
  self->actions[2] = Action_new(f, 4, flow_50, 0, &App_actions_on[2], self, MOS_STR(s_add_text));
  mos_node_layer(self->actions[2]->inst.frame.root, &App_53);
#line 54 "examples/rows.mos"
  self->actions[3] = Action_new(f, 5, flow_50, 0, &App_actions_on[3], self, MOS_STR(s_update_text));
  mos_node_layer(self->actions[3]->inst.frame.root, &App_54);
#line 55 "examples/rows.mos"
  self->actions[4] = Action_new(f, 6, flow_50, 0, &App_actions_on[4], self, MOS_STR(s_clear_text));
  mos_node_layer(self->actions[4]->inst.frame.root, &App_55);
#line 56 "examples/rows.mos"
  self->actions[5] = Action_new(f, 7, flow_50, 0, &App_actions_on[5], self, MOS_STR(s_swaprows_text));
  mos_node_layer(self->actions[5]->inst.frame.root, &App_56);
#line 58 "examples/rows.mos"
  self->column_58 = mos_node_new(column_48, 0, MOS_NODE_COLUMN, &App_58);
  App_show(self, UINT32_MAX);
  return f;
}
#line 580 "rows.c"

// Program --------------------------------------------------------------------------------------------------------------

static const char *const files[] = {"std/ui/basics.mos", "examples/rows.mos"};
static const mos_window windows[] = {{.name = "App", .open = App_open}};
static const mos_app app = {
  .interface = MOS_INTERFACE, .id = "rows", .name = "rows", .title = "rows", .version = "0.1.0",
  .files = files, .constants = constants, .themes = themes, .windows = windows,
  .constant_count = sizeof constants / sizeof *constants, .theme_count = 2, .token_count = sizeof Base_tokens / sizeof *Base_tokens, .window_count = 1,
  .light_theme = 0, .dark_theme = 1, .terminal_theme = 1, .terminal_dark_theme = 1, .surface_token = 1 + T_color_surface,
};
int main(int argc, char **argv) { return mos_main(&app, argc, argv); }
