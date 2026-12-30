// A program that waits for a long time, and has a hint that is shown when the pointer rests on it.
#include "mosaic/program.h"

static MOS_LITERAL(s_rest, 9, 9, "rest here");
static MOS_LITERAL(s_hint, 8, 8, "the hint");
enum { C_rest, C_hint };
static const void *const constants[] = {&s_rest, &s_hint};

#define STYLE(name, ...) \
  static const mos_prop name##_props[] = {__VA_ARGS__}; \
  static mos_style name = {name##_props, NULL, sizeof(name##_props) / sizeof(mos_prop), 0, 0, 0}
STYLE(box, MOS_PROP_EXTENT(MOS_P_WIDTH, MOS_EXTENT_LENGTH, 160), MOS_PROP_EXTENT(MOS_P_HEIGHT, MOS_EXTENT_LENGTH, 32));
STYLE(layer, MOS_PROP_U32(MOS_P_ANCHOR, MOS_ANCHOR_BELOW), MOS_PROP_U32(MOS_P_HOVER_ONLY, true));
STYLE(words, MOS_PROP_LARGE(MOS_P_TEXT, C_rest));
STYLE(hint, MOS_PROP_LARGE(MOS_P_TEXT, C_hint));

static void App_mounted(mos_frame *f) { mos_task_own((mos_inst *)f, mos_sleep(1e7)); }
static const mos_kind App_kind = {.name = "App", .size = sizeof(mos_inst), .mounted = App_mounted};
static mos_frame *App_open(mos_node parent) {
  mos_inst *self = mos_frame_new(&App_kind, MOS_FRAME_INST, NULL, 0, parent);
  mos_node root = self->frame.root = mos_node_new(parent, 0, MOS_NODE_BOX, &box);
  mos_node_new(root, 0, MOS_NODE_TEXT, &words);
  mos_node_new(mos_node_new(root, 0, MOS_NODE_LAYER, &layer), 0, MOS_NODE_TEXT, &hint);
  return &self->frame;
}

static const mos_theme themes[] = {{"Base", false, 0, NULL}, {"BaseDark", true, 0, NULL}};
static const mos_window windows[] = {{.name = "App", .open = App_open}};
static const mos_app app = {
  .interface = MOS_INTERFACE, .id = "hint", .name = "hint", .title = "hint", .version = "1", .constants = constants, .constant_count = 2,
  .themes = themes, .windows = windows, .theme_count = 2, .window_count = 1, .dark_theme = 1, .terminal_theme = 1,
};
int main(int argc, char **argv) { return mos_main(&app, argc, argv); }
