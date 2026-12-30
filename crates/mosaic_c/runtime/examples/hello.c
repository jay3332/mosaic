// What the code generator writes for examples/hello.mos.
#include "mosaic/program.h"

static MOS_LITERAL(s_system, 6, 6, "system");
static MOS_LITERAL(s_hello, 12, 12, "Hello, world");

static const mos_font font_title = {MOS_STR(s_system), 28, 34, 650, -0.5, false, false, true};

enum { // what MOS_LARGE refers to
  C_s_hello, C_font_title,
};
static const void *const constants[] = {
  &s_hello, &font_title,
};

enum { // tokens
  T_font_title, T_color_surface,
};
static const mos_prop Base_tokens[] = {
  MOS_PROP_LARGE(0, C_font_title), MOS_PROP_U32(0, 0xFDFDFFFF),
};
static const mos_prop BaseDark_tokens[] = {
  MOS_PROP_LARGE(0, C_font_title), MOS_PROP_U32(0, 0x0F1216FF),
};
static const mos_theme themes[] = {
  {"Base", false, 0, Base_tokens},
  {"BaseDark", true, 0, BaseDark_tokens},
};

// Styles -----------------------------------------------------------------------------------------------------------------

// examples/hello.mos:4 Box
static const mos_prop style_4_props[] = {
  MOS_PROP_EXTENT(MOS_P_WIDTH, MOS_EXTENT_WEIGHT, 1), MOS_PROP_EXTENT(MOS_P_HEIGHT, MOS_EXTENT_WEIGHT, 1), MOS_PROP_U32(MOS_P_ALIGN, MOS_ALIGN_CENTER),
};
static mos_style style_4 = {style_4_props, NULL, 3, 0, 0, 0};
// examples/hello.mos:4 Text
static const mos_prop style_4b_props[] = {
  MOS_PROP_TOKEN(MOS_P_FONT, T_font_title), MOS_PROP_LARGE(MOS_P_TEXT, C_s_hello),
};
static mos_style style_4b = {style_4b_props, NULL, 2, 0, 0, 0};

// Components -----------------------------------------------------------------------------------------------------------

typedef struct App {
  mos_inst inst;
} App;
static const mos_kind App_kind = {.name = "App", .size = sizeof(App)};

static mos_frame *App_open(mos_node parent) {
  App *self = mos_frame_new(&App_kind, MOS_FRAME_INST, NULL, 0, parent);
  mos_frame *f = &self->inst.frame;
#line 4 "examples/hello.mos"
  f->root = mos_node_new(parent, 0, MOS_NODE_BOX, &style_4);
#line 4 "examples/hello.mos"
  mos_node_new(f->root, 0, MOS_NODE_TEXT, &style_4b);
  return f;
}
#line 60 "hello.c"

// Program --------------------------------------------------------------------------------------------------------------

static const char *const files[] = {"examples/hello.mos"};
static const mos_window windows[] = {{.name = "App", .open = App_open}};
static const mos_app app = {
  .interface = MOS_INTERFACE, .id = "hello", .name = "hello", .title = "hello", .version = "0.1.0",
  .files = files, .constants = constants, .themes = themes, .windows = windows,
  .constant_count = sizeof constants / sizeof *constants, .theme_count = 2, .token_count = sizeof Base_tokens / sizeof *Base_tokens, .window_count = 1,
  .light_theme = 0, .dark_theme = 1, .terminal_theme = 1, .terminal_dark_theme = 1, .surface_token = 1 + T_color_surface,
};
int main(int argc, char **argv) { return mos_main(&app, argc, argv); }
