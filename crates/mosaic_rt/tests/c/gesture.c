// A gesture that claims each press when it begins, and nobody else listens to its box. It writes what it hears.
#include <stdio.h>

#include "mosaic/program.h"

static const mos_prop box_props[] = {MOS_PROP_EXTENT(MOS_P_WIDTH, MOS_EXTENT_LENGTH, 200), MOS_PROP_EXTENT(MOS_P_HEIGHT, MOS_EXTENT_LENGTH, 100)};
static mos_style box = {box_props, NULL, 2, 0, 0, 0};

static void say(const char *what, const void *data) { printf("%s %g\n", what, ((const mos_pointer *)data)->position.x); }
static bool down(void *cx, const void *data) { return say("down", data), mos_claim(cx), false; }
static bool move(void *cx, const void *data) { return say(mos_has_press(cx) ? "move" : "move of others", data), false; }
static bool up(void *cx, const void *data) { return MOS_UNUSED(cx), say("up", data), false; }
static bool cancel(void *cx, const void *data) { return MOS_UNUSED(cx), say("cancel", data), false; }
static const mos_handler on[] = {{MOS_ON_POINTER_DOWN, down}, {MOS_ON_POINTER_MOVE, move}, {MOS_ON_POINTER_UP, up}, {MOS_ON_POINTER_CANCEL, cancel}};

static const mos_kind App_kind = {.name = "App", .size = sizeof(mos_inst)};
static const mos_kind Trace_kind = {.name = "Trace", .size = sizeof(mos_inst)};
static mos_frame *App_open(mos_node parent) {
  mos_inst *self = mos_frame_new(&App_kind, MOS_FRAME_INST, NULL, 0, parent);
  self->frame.root = mos_node_new(parent, 0, MOS_NODE_BOX, &box);
  mos_inst *trace = mos_frame_new(&Trace_kind, MOS_FRAME_INST, &self->frame, 0, self->frame.root);
  mos_node_gesture(self->frame.root, on, 4, trace);
  return &self->frame;
}

static const mos_theme themes[] = {{"Base", false, 0, NULL}, {"BaseDark", true, 0, NULL}};
static const mos_window windows[] = {{.name = "App", .open = App_open}};
static const mos_app app = {
  .interface = MOS_INTERFACE, .id = "gesture", .name = "gesture", .title = "gesture", .version = "1",
  .themes = themes, .windows = windows, .theme_count = 2, .window_count = 1, .dark_theme = 1,
};
int main(int argc, char **argv) {
  setvbuf(stdout, NULL, _IONBF, 0); // in order with what the library writes
  return mos_main(&app, argc, argv);
}
