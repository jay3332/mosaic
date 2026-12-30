// A program with places: it writes the ones that it is given. One link leads to a place in it, and one out of it.
#include <stdio.h>

#include "mosaic/program.h"

static MOS_LITERAL(s_inside, 6, 6, "inside");
static MOS_LITERAL(s_outside, 7, 7, "outside");
static MOS_LITERAL(s_note, 8, 8, "/notes/7");
static MOS_LITERAL(s_site, 20, 20, "https://example.org/");
enum { C_inside, C_outside, C_note, C_site };
static const void *const constants[] = {&s_inside, &s_outside, &s_note, &s_site};

static mos_style column = {NULL, NULL, 0, 0, 0, 0};
#define LINK(name, href) \
  static const mos_prop name##_props[] = { \
    MOS_PROP_EXTENT(MOS_P_WIDTH, MOS_EXTENT_LENGTH, 40), MOS_PROP_EXTENT(MOS_P_HEIGHT, MOS_EXTENT_LENGTH, 40), MOS_PROP_LARGE(MOS_P_HREF, href), \
    MOS_PROP_LARGE(MOS_P_ID, C_##name), \
  }; \
  static mos_style name = {name##_props, NULL, 4, 0, 0, 0}
LINK(inside, C_note);
LINK(outside, C_site);

static const mos_kind App_kind = {.name = "App", .size = sizeof(mos_inst)};
static mos_frame *App_open(mos_node parent) {
  mos_inst *self = mos_frame_new(&App_kind, MOS_FRAME_INST, NULL, 0, parent);
  mos_node root = self->frame.root = mos_node_new(parent, 0, MOS_NODE_COLUMN, &column);
  mos_node_new(root, 0, MOS_NODE_BOX, &inside), mos_node_new(root, 0, MOS_NODE_BOX, &outside);
  return &self->frame;
}

static void push(mos_frame *window, mos_str path) {
  printf("place: %.*s%s\n", (int)path->bytes, path->text, window ? "" : ", nowhere");
}

static const mos_theme themes[] = {{"Base", false, 0, NULL}, {"BaseDark", true, 0, NULL}};
static const char *const schemes[] = {"places", NULL};
static const mos_window windows[] = {{.name = "App", .open = App_open}};
static const mos_app app = {
  .interface = MOS_INTERFACE, .id = "places", .name = "places", .title = "places", .version = "1", .constants = constants, .constant_count = 4,
  .themes = themes, .windows = windows, .theme_count = 2, .window_count = 1, .dark_theme = 1, .push = push, .schemes = schemes,
};
int main(int argc, char **argv) {
  setvbuf(stdout, NULL, _IONBF, 0); // in order with what the library writes
  return mos_main(&app, argc, argv);
}
