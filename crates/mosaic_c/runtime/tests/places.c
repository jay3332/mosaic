// What a view has around it: the theme of a part of a window, who hears an event first, and the route that fits a path.
#include "test.h"

static mos_style plain = {NULL, NULL, 0, 0, 0, 0};

// The theme of a part --------------------------------------------------------------------------------------------------
//
//   component Mark { print("$dark ${window.width}")  … }
//   component App { Mark()  Column(theme: first) { Mark()  Box(theme: second) { Mark() } } }

typedef struct Mark { mos_inst inst; mos_around *around; mos_link link; uint32_t number; } Mark;
static void Mark_update(mos_frame *f, uint32_t dirty) {
  Mark *self = (Mark *)f;
  printf("  %u: %s, %d wide%s\n", self->number, self->around->now.dark ? "dark" : "light", (int)self->around->now.window_width, dirty == UINT32_MAX ? ", new" : "");
}
static void Mark_drop(mos_frame *f) { mos_around_leave(&((Mark *)f)->around, &((Mark *)f)->link); }
static const mos_kind Mark_kind = {.name = "Mark", .size = sizeof(Mark), .update = Mark_update, .drop = Mark_drop};
static const mos_follow Mark_around[MOS_AROUND_TYPING + 1] = {{1, 0}, {0, 0}, {2, 0}, {0, 0}, {0, 0}, {4, 0}, {0, 0}};
static Mark *Mark_new(mos_frame *up, uint32_t pos, uint32_t number) {
  Mark *self = mos_frame_new(&Mark_kind, MOS_FRAME_INST, up, pos, 0);
  self->number = number;
  self->around = mos_around_of(up, pos);
  mos_follow_start(&self->link, &self->around->source, &self->inst, Mark_around);
  Mark_update(&self->inst.frame, UINT32_MAX);
  return self;
}

typedef struct App { mos_inst inst; uint32_t first, second; mos_around *outer, *inner; mos_link link_outer, link_inner; Mark *marks[3]; } App;
static void App_update(mos_frame *f, uint32_t dirty) {
  App *self = (App *)f;
  bool new = dirty == UINT32_MAX;
  mos_walk(f, 1);
  if (new) self->marks[0] = Mark_new(f, 1, 1);
  if (new || dirty & 1) mos_around_enter(&self->outer, f, 2, self->first);
  mos_walk(f, 2);
  if (new) self->marks[1] = Mark_new(f, 2, 2);
  if (new || dirty & 2) mos_around_enter(&self->inner, f, 3, self->second);
  mos_walk(f, 3);
  if (new) self->marks[2] = Mark_new(f, 3, 3);
}
static const void *App_provided(mos_frame *f, uint32_t pos, uint32_t id) {
  App *self = (App *)f;
  if (id != (uint32_t)MOS_AROUND_ID) return NULL;
  if (self->inner && pos == 3) return self->inner;
  return self->outer && pos >= 2 ? self->outer : NULL;
}
static void App_remove(mos_frame *f) {
  for (int i = 3; i--;) mos_frame_remove(&((App *)f)->marks[i]->inst.frame, false);
}
static void App_drop(mos_frame *f) { mos_around_leave(&((App *)f)->outer, &((App *)f)->link_outer), mos_around_leave(&((App *)f)->inner, &((App *)f)->link_inner); }
static const mos_kind App_kind = {.name = "App", .size = sizeof(App), .update = App_update, .provided = App_provided, .remove = App_remove, .drop = App_drop};
static mos_frame *App_open(mos_node parent) {
  App *self = mos_frame_new(&App_kind, MOS_FRAME_INST, NULL, 0, parent);
  self->first = 1, self->second = MOS_NO_THEME;
  self->inst.frame.root = mos_node_new(parent, 0, MOS_NODE_COLUMN, &plain);
  App_update(&self->inst.frame, UINT32_MAX);
  return &self->inst.frame;
}
static void change(App *app, uint32_t first, uint32_t second) {
  printf("themes %d and %d\n", (int)first, (int)second);
  uint32_t bits = (first != app->first ? 1 : 0) | (second != app->second ? 2 : 0);
  app->first = first, app->second = second;
  mos_changed(&app->inst, bits, 0), mos_settle();
}
static void themes(void) {
  static const mos_window windows[] = {{.name = "App", .open = App_open}};
  static const mos_theme all[] = {{"Day", false, 0, NULL}, {"Night", true, 0, NULL}};
  static const mos_app app = {.interface = MOS_INTERFACE, .windows = windows, .window_count = 1, .themes = all, .theme_count = 2};
  mos_surroundings around = {800, 600, false, false, false, 0, true, 0, MOS_NO_CASE, true, true, false, false};
  mos_start(&app);
  App *main = (App *)mos_window_open(0, fake_window(), &around);
  mos_settle();
  change(main, 1, 0);
  change(main, 0, 0);
  change(main, MOS_NO_THEME, 1);
  change(main, MOS_NO_THEME, MOS_NO_THEME);
  printf("the window is narrow and dark\n");
  around = (mos_surroundings){400, 600, true, false, false, 1, true, 0, MOS_NO_CASE, true, true, false, false};
  mos_surroundings_set(&main->inst.frame, &around), mos_settle();
  change(main, 1, MOS_NO_THEME); // the same theme again
  change(main, 0, MOS_NO_THEME);
  mos_end();
  fake_reset();
  NO_BLOCKS_LEFT();
}

// Who looks at the program, for services --------------------------------------------------------------------------------

static void look(App *app, bool visible, bool active, const char *what) {
  const mos_surroundings around = {800, 600, false, false, false, 0, true, 0, MOS_NO_CASE, visible, active, false, false};
  mos_surroundings_set(&app->inst.frame, &around), mos_settle();
  const mos_surroundings *any = &mos_around_everywhere()->now;
  printf("%s: %s, %s\n", what, any->visible ? "visible" : "hidden", any->active ? "active" : "not active");
}
static void types(App *app, bool active, bool typing, const char *what) {
  const mos_surroundings around = {800, 600, false, false, false, 0, true, 0, MOS_NO_CASE, true, active, typing, false};
  mos_surroundings_set(&app->inst.frame, &around), mos_settle();
  printf("%s: %s\n", what, mos_around_everywhere()->now.typing ? "typing" : "keys");
}
static void windows(void) {
  static const mos_window all[] = {{.name = "App", .open = App_open}};
  static const mos_theme themes[] = {{"Day", false, 0, NULL}, {"Night", true, 0, NULL}};
  static const mos_app app = {.interface = MOS_INTERFACE, .windows = all, .window_count = 1, .themes = themes, .theme_count = 2};
  const mos_surroundings around = {800, 600, false, false, false, 0, true, 0, MOS_NO_CASE, true, true, false, false};
  mos_start(&app);
  App *one = (App *)mos_window_open(0, fake_window(), &around), *two = (App *)mos_window_open(0, fake_window(), &around);
  mos_settle();
  look(one, true, false, "the second is in front");
  look(two, false, false, "the second is minimized");
  look(one, true, true, "the first has the keyboard");
  look(two, true, false, "the second is behind it");
  look(one, false, false, "the first is minimized");
  look(two, false, false, "both are");
  types(one, false, true, "a field in the first, and no window is in front");
  types(two, true, false, "the second is in front");
  types(two, true, true, "a field in it");
  types(two, false, true, "it goes back");
  types(one, true, false, "the first is in front, without a field");
  mos_end();
  printf("the next program: %s\n", mos_around_everywhere()->now.visible ? "visible" : "hidden");
  fake_reset();
  NO_BLOCKS_LEFT();
}

// Who hears an event ---------------------------------------------------------------------------------------------------

static bool hears(void *cx, const void *data) {
  MOS_UNUSED(data);
  printf(" %s", (const char *)cx);
  return false;
}
static void gestures(void) {
  static const mos_handler on[] = {{MOS_ON_POINTER_DOWN, hears}};
  static const mos_app app = {.interface = MOS_INTERFACE};
  mos_start(&app);
  mos_node node = mos_node_new(fake_window(), 0, MOS_NODE_BOX, &plain);
  mos_node_on(node, on, 1, "handler");
  mos_node_gesture(node, on, 1, "gesture");
  mos_node_on(node, on, 1, "outer");
  mos_node_gesture(node, on, 1, "second");
  const mos_pointer pointer = {0};
  printf("heard by");
  fake_send_all(node, MOS_ON_POINTER_DOWN, &pointer);
  printf("\n");
  mos_end();
  fake_reset();
}

// Routes ----------------------------------------------------------------------------------------------------------------

static void route(const char *pattern, const char *path) {
  mos_str a = mos_str_utf8(pattern, (uint32_t)strlen(pattern)), b = mos_str_utf8(path, (uint32_t)strlen(path)), found[4] = {0};
  bool fits = mos_route_fits(a, b, found);
  printf("  %s %s %s", path, fits ? "is" : "isn't", pattern);
  for (int i = 0; i < 4; i++)
    if (fits && found[i]) printf(" [%.*s]", FAKE_TEXT(found[i])), mos_str_drop(found[i]);
  printf("\n"), mos_str_drop(a), mos_str_drop(b);
}
static void routes(void) {
  route("/", "/"), route("/", ""), route("/", "/a");
  route("/a/b", "a//b/"), route("/a/b", "/a"), route("/a", "/a/b"), route("/a", "/A");
  route("/notes/:id", "/notes/7?tab=2#top"), route("/notes/:id", "/notes/"), route("/:a/x/:b", "/1/x/2"), route("/:a/x/:b", "/1/y/2");
  route("/notes/:id", "/notes/caf%C3%A9%20au%2Flait"), route("/notes/:id", "/notes/%FF%4"), route("/a%20b", "/a%20b"), route("/a b", "/a%20b");
  route("/files/*rest", "/files/a//b%20c/d/?x"), route("/files/*rest", "/files"), route("/:a/*rest", "/x/y/z"), route("/files/*rest", "/file/x");
  NO_BLOCKS_LEFT();
}

int main(void) {
  themes();
  windows();
  gestures();
  routes();
  return 0;
}
