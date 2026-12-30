// Stops: WHY=sum for a sum that is too large, WHY=watch for a turn that never ends, and WHY=depth for a function that calls itself forever.
#include <stdlib.h>
#include <string.h>

#include "mosaic/program.h"

typedef struct App { mos_inst inst; } App;
static const mos_prop box_props[] = {MOS_PROP_EXTENT(MOS_P_HEIGHT, MOS_EXTENT_LENGTH, 20), MOS_PROP_EXTENT(MOS_P_WIDTH, MOS_EXTENT_LENGTH, 20)};
static mos_style box = {box_props, NULL, 2, 0, 0, 0};
static mos_style column = {NULL, NULL, 0, 0, 0, 0};

static volatile int32_t most = INT32_MAX;
static int32_t deep(int32_t n) {
  volatile char room[64];
  MOS_CHECK_DEPTH(MOS_AT(0, 9));
  room[0] = (char)n;
  return deep(n + 1) + room[0];
}
static bool App_watch(mos_inst *self) {
  if (strcmp(getenv("WHY"), "watch") != 0) return false;
  mos_due(MOS_AT(0, 8));
  return mos_changed(self, 1, 0), true;
}
static bool App_click(void *cx, const void *data) {
  MOS_UNUSED(data);
  if (strcmp(getenv("WHY"), "depth") == 0) deep(0);
  return mos_changed(cx, 1, 0), true;
}
static const mos_handler on[] = {{MOS_ON_CLICK, App_click}};
static void App_update(mos_frame *f, uint32_t dirty) { MOS_UNUSED(f), MOS_UNUSED(dirty); }
static const mos_kind App_kind = {.name = "App", .size = sizeof(App), .update = App_update, .watch = App_watch};
static mos_frame *App_open(mos_node parent) {
  App *self = mos_frame_new(&App_kind, MOS_FRAME_INST, NULL, 0, parent);
  self->inst.frame.root = mos_node_new(parent, 0, MOS_NODE_COLUMN, &column);
  mos_node_on(mos_node_new(self->inst.frame.root, 0, MOS_NODE_BOX, &box), on, 1, self);
  if (strcmp(getenv("WHY"), "sum") == 0) mos_add_i32(most, 1, MOS_AT(0, 7));
  return &self->inst.frame;
}

static const char *const files[] = {"stops.mos"};
static const mos_theme themes[] = {{"Base", false, 0, NULL}, {"BaseDark", true, 0, NULL}};
static const mos_window windows[] = {{.name = "App", .open = App_open}};
static const mos_app app = {
  .interface = MOS_INTERFACE, .id = "stops", .name = "stops", .title = "stops", .version = "0.1.0",
  .files = files, .themes = themes, .windows = windows, .theme_count = 2, .window_count = 1, .dark_theme = 1, .terminal_theme = 1,
};
int main(int argc, char **argv) { return mos_main(&app, argc, argv); }
