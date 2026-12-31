// See fake_scene.h. `mos_main` reads a script from the standard input, with one command in each line; `help` lists them.
#include "fake_scene.h"

#include <math.h>
#include <stdlib.h>

#include "names.h"

#if defined(MOS_COUNT_BLOCKS)
extern int64_t mos_blocks;
#endif

bool fake_log;
double fake_time;
uint32_t fake_nodes;
uint64_t fake_made, fake_set, fake_same, fake_moved, fake_removed;

static MOS_NORETURN void wrong(const char *what, uint32_t node) {
  printf("wrong use of the scene: %s (node %u)\n", what, node);
  fflush(stdout);
  abort();
}

// Memory of the scene itself isn't counted with that of the program.
static void *more(void *old, size_t size) {
  void *p = realloc(old, size);
  if (!p) wrong("out of memory", 0);
  return p;
}

// Values --------------------------------------------------------------------------------------------------------------

typedef struct {
  enum { EMPTY, UNSET, NUMBER, WHOLE, BOOL, ENUM, COLOR, EXTENT, TOKEN, TEXT, OTHER } what;
  uint8_t tag;
  union {
    double number;
    uint32_t bits;
    mos_str text; // TEXT, and OTHER as it is printed
  } as;
} value;

static void out_number(double x) {
  char text[MOS_NUMBER_ROOM];
  printf("%.*s", (int)mos_write_f64(text, x), text);
}
static void out_color(mos_color c) {
  mos_str s = mos_color_hex(c);
  printf("%.*s", FAKE_TEXT(s));
  mos_str_drop(s);
}
static void out_text(mos_str s) {
  putchar('"');
  for (uint32_t i = 0; i < s->bytes; i++) {
    if (s->text[i] == '\n') printf("\\n");
    else putchar(s->text[i]);
  }
  putchar('"');
}
static void out_extent(uint8_t tag, double x) {
  if (tag == MOS_EXTENT_AUTO) printf("auto");
  else if (tag == MOS_EXTENT_HUG) printf("hug");
  else if (tag == MOS_EXTENT_PART) out_number(x * 100), putchar('%');
  else out_number(x), printf(tag == MOS_EXTENT_WEIGHT ? "fr" : "");
}
static const char *const *cases_of(uint32_t prop) {
  switch (prop) {
    case MOS_P_ALIGN: case MOS_P_ALIGN_SELF: case MOS_P_TRANSFORM_ORIGIN: return align_names;
    case MOS_P_JUSTIFY: return justify_names;
    case MOS_P_AXIS: case MOS_P_FOCUS_GROUP: return axis_names;
    case MOS_P_STICKY: return sticky_names;
    case MOS_P_OVERFLOW: return overflow_names;
    case MOS_P_TEXT_ALIGN: return text_align_names;
    case MOS_P_BORDER_TOP_STYLE: case MOS_P_BORDER_END_STYLE: case MOS_P_BORDER_BOTTOM_STYLE: case MOS_P_BORDER_START_STYLE:
      return line_names;
    case MOS_P_CURSOR: return cursor_names;
    case MOS_P_BLEND: return blend_names;
    case MOS_P_FIT: return fit_names;
    case MOS_P_ANCHOR: return anchor_names;
    case MOS_P_ROLE: return role_names;
    case MOS_P_CHECKED: case MOS_P_EXPANDED: return tristate_names;
    case MOS_P_LIVE: return live_names;
    case MOS_P_INPUT: return input_names;
    default: return NULL;
  }
}
static void out_enum(uint32_t prop, uint32_t x) {
  const char *const *names = cases_of(prop);
  if (names) printf("%s", names[x]);
  else printf("case %u", x);
}
static void out_value(uint32_t prop, const value *v) {
  switch (v->what) {
    case EMPTY: printf("(not set)"); break;
    case UNSET: printf("unset"); break;
    case NUMBER: out_number(v->as.number); break;
    case WHOLE: printf("%d", (int32_t)v->as.bits); break;
    case BOOL: printf(v->as.bits ? "true" : "false"); break;
    case ENUM: out_enum(prop, v->as.bits); break;
    case COLOR: out_color(v->as.bits); break;
    case EXTENT: out_extent(v->tag, v->as.number); break;
    case TOKEN: printf("token %u", v->as.bits); break;
    case TEXT: out_text(v->as.text); break;
    case OTHER: printf("%.*s", FAKE_TEXT(v->as.text)); break;
  }
}
static void drop_value(value *v) {
  if (v->what >= TEXT) mos_str_drop(v->as.text);
  v->what = EMPTY;
}
static bool same_value(const value *a, const value *b) {
  if (a->what != b->what || a->tag != b->tag) return false;
  if (a->what >= TEXT) return mos_str_eq(a->as.text, b->as.text);
  return a->what == NUMBER || a->what == EXTENT ? a->as.number == b->as.number : a->as.bits == b->as.bits;
}

// Text of the larger values, written into a buffer.
static char buffer[4096];
static uint32_t filled;
static void put_bytes(const char *text, size_t n) {
  if (filled + n >= sizeof buffer) wrong("a value is too long", 0);
  memcpy(buffer + filled, text, n);
  filled += (uint32_t)n;
  buffer[filled] = 0;
}
static void put(const char *text) { put_bytes(text, strlen(text)); }
static void put_text(mos_str s) { put_bytes(s->text, s->bytes); }
static void put_number(double x) {
  char text[MOS_NUMBER_ROOM + 1];
  text[mos_write_f64(text, x)] = 0;
  put(text);
}
static void put_numbers(const char *name, const double *x, int n) {
  put(name);
  for (int i = 0; i < n; i++) put(i ? " " : "("), put_number(x[i]);
  put(")");
}
static void put_color(mos_color c) {
  mos_str s = mos_color_hex(c);
  put_text(s);
  mos_str_drop(s);
}
MOS_LIST(mos_stops, mos_stop_at, mos_plain16)
static const mos_type file_type = {sizeof(mos_file), NULL, NULL}; // only for lists that are given away
MOS_LIST(mos_file_list, mos_file, file_type)
static void put_stops(mos_stops stops) {
  MOS_EACH(mos_stop_at, s, stops) put(" "), put_color(s->color), put(" "), put_number(s->at);
  put(")");
}
static const mos_type paint_type = {sizeof(mos_paint), NULL, NULL};
MOS_LIST(mos_paints, mos_paint, paint_type)
static void put_paint(const mos_paint *p) {
  switch (p->tag) {
    case MOS_PAINT_SOLID: put_color(p->as.solid); break;
    case MOS_PAINT_LINEAR: put("linear("), put_number(p->as.linear.angle), put_stops(p->as.linear.stops); break;
    case MOS_PAINT_RADIAL: put_numbers("radial", &p->as.radial.x, 3), put("("), put_stops(p->as.radial.stops); break;
    case MOS_PAINT_CONIC: put_numbers("conic", &p->as.conic.x, 3), put("("), put_stops(p->as.conic.stops); break;
    case MOS_PAINT_LAYERS: {
      put("layers(");
      MOS_EACH(mos_paint, x, p->as.layers) put(x == p->as.layers->at ? "" : " "), put_paint(x);
      put(")");
      break;
    }
    default: put("picture");
  }
}
static void put_font(const mos_font *f) {
  put("font(\""), put_text(f->family), put("\" "), put_number(f->size), put("/"), put_number(f->line), put(" "), put_number(f->weight);
  if (f->tracking != 0) put(" tracking "), put_number(f->tracking);
  put(f->italic ? " italic" : ""), put(f->tabular ? " tabular" : ""), put(f->ligatures ? "" : " without ligatures"), put(")");
}
static const mos_type shadow_type = {sizeof(mos_shadow_layer), NULL, NULL};
MOS_LIST(mos_shadow_layers, mos_shadow_layer, shadow_type)
static void put_shadow(const mos_shadow *s) {
  put("shadow(");
  MOS_EACH(mos_shadow_layer, l, s->layers) put(l->inset ? "inset " : ""), put_numbers("", &l->x, 4), put_color(l->color);
  put(")");
}
static void put_motion(const mos_motion *m) {
  if (m->tag == MOS_MOTION_CURVE) put_numbers("curve", &m->as.curve.duration, 6);
  else if (m->tag == MOS_MOTION_SPRING) put_numbers("spring", &m->as.spring.stiffness, 4);
  else if (m->tag == MOS_MOTION_STEPS) put("steps("), put_number(m->as.steps.count), put_numbers(" in", &m->as.steps.duration, 2), put(")");
  else put("instant");
}
static void put_motions(const mos_motions *m) {
  const mos_opt_motion *parts[] = {&m->all, &m->place, &m->size, &m->color, &m->opacity};
  static const char *const names[] = {"all ", " place ", " size ", " color ", " opacity "};
  put("motions(");
  for (int i = 0; i < 5; i++) {
    if (parts[i]->has) put(names[i]), put_motion(&parts[i]->value);
  }
  put(")");
}
static void put_transition(const mos_transition *t) {
  const double numbers[] = {t->opacity, t->offset_x.length, t->offset_y.length, t->scale, t->rotate};
  put_numbers("transition", numbers, 5);
  if (t->offset_x.part != 0 || t->offset_y.part != 0) put_numbers(" part", (const double[]){t->offset_x.part, t->offset_y.part}, 2);
  put(t->collapse ? " collapse " : " "), t->motion.has ? put_motions(&t->motion.value) : put("usual");
  put(" delay "), put_number(t->delay), put(" "), put(repeat_names[t->repeats]), put(t->with_parent ? " with parent" : "");
}
static const mos_type extent_type = {sizeof(mos_extent), NULL, NULL};
MOS_LIST(mos_extents, mos_extent, extent_type)
static void put_tracks(const mos_tracks *t) {
  put("tracks(");
  if (t->tag == MOS_TRACKS_COUNT) put_number(t->as.count);
  else if (t->tag != MOS_TRACKS_LIST) {
    put(t->tag == MOS_TRACKS_FILL ? "fill " : "fit "), put_number(t->as.fit.min);
    if (t->as.fit.most > 0) put(" most "), put_number(t->as.fit.most);
  } else MOS_EACH(mos_extent, e, t->as.list) put_number(e->value), put(e->tag == MOS_EXTENT_WEIGHT ? "fr " : " ");
  put(")");
}
static void put_icon(const mos_icon *i) { put("icon("), put_text(i->name), put(" "), put_number(i->size), put(")"); }

static void put_large(uint32_t prop, uint8_t tag, const void *p) {
  filled = 0, buffer[0] = 0;
  switch (prop_names[prop].kind) {
    case KIND_PAINT: put_paint(p); break;
    case KIND_FONT: put_font(p); break;
    case KIND_SHADOW: put_shadow(p); break;
    case KIND_MOTION: tag ? put_motions(p) : put_motion(p); break;
    case KIND_TRANSITION: put_transition(p); break;
    case KIND_TRACKS: put_tracks(p); break;
    case KIND_ICON: put_icon(p); break;
    default: put("image");
  }
}

// Nodes ---------------------------------------------------------------------------------------------------------------

#define LAYERS 6
typedef struct {
  const mos_handler *handlers;
  uint32_t count;
  void *cx;
} listener;
typedef struct {
  void *cx;
  bool width, height; // what it uses
  bool knows;
  bool sized; // was told of a second size in this frame
  mos_size told;
} watcher;
typedef struct {
  void *cx;
  uint32_t wants, holds;
} asker;
typedef struct {
  bool alive;
  uint8_t kind, layers, listeners, gestures, watching, asking;
  uint32_t parent, first, last, before, after;
  mos_style *styles[LAYERS];
  value *slots[LAYERS];
  listener *listens;
  watcher watcher[5]; // the first is for `resize`
  asker asker[4];
  void *painter, *arranger, *lister;
  void (*items)(void *cx, const mos_range *ranges, uint32_t count);
  mos_range ranges[FAKE_RANGES]; // of items
  uint32_t range_count, total;
  void (*paint)(void *cx, mos_canvas *canvas, mos_size size);
  mos_size (*arrange)(void *cx, mos_children children, mos_limits limits);
} node;
static node *nodes;
static uint32_t node_count, node_room, style_count;

// Numbers aren't used again here, so that any use of a removed node is found.
static node *at(mos_node n) {
  if (n == 0 || n >= node_count || !nodes[n].alive) wrong("there is no such node", n);
  return &nodes[n];
}

static void take_out(mos_node n) {
  node *x = at(n);
  if (x->before) nodes[x->before].after = x->after;
  else if (x->parent) nodes[x->parent].first = x->after;
  if (x->after) nodes[x->after].before = x->before;
  else if (x->parent) nodes[x->parent].last = x->before;
}
static void put_in(mos_node n, mos_node parent, mos_node before) {
  node *x = at(n), *p = at(parent);
  if (before && at(before)->parent != parent) wrong("the node before which it goes is somewhere else", before);
  x->parent = parent, x->after = before;
  x->before = before ? nodes[before].before : p->last;
  if (x->before) nodes[x->before].after = n;
  else p->first = n;
  if (before) nodes[before].before = n;
  else p->last = n;
}

static mos_node add(uint32_t kind) {
  if (node_count == node_room) nodes = more(nodes, (node_room = node_room ? node_room * 2 : 64) * sizeof *nodes);
  if (node_count == 0) nodes[node_count++] = (node){0};
  nodes[node_count] = (node){.alive = true, .kind = (uint8_t)kind};
  fake_nodes++;
  return node_count++;
}

static uint32_t add_layer(mos_node n, mos_style *style) {
  node *x = at(n);
  if (x->layers == LAYERS) wrong("too many styles", n);
  if (!style->id) style->id = ++style_count;
  for (uint32_t i = 1; i < style->prop_count; i++)
    if (style->props[i - 1].prop >= style->props[i].prop) wrong("properties of a style are not in order", n);
  x->styles[x->layers] = style;
  x->slots[x->layers] = style->slot_count ? memset(more(NULL, style->slot_count * sizeof(value)), 0, style->slot_count * sizeof(value)) : NULL;
  return x->layers++;
}

mos_node mos_node_new(mos_node parent, mos_node before, uint32_t kind, mos_style *style) {
  mos_node n = add(kind);
  add_layer(n, style);
  put_in(n, parent, before);
  fake_made++;
  if (fake_log) {
    printf("  %u: %s in %u", n, node_names[kind], parent);
    if (before) printf(" before %u", before);
    printf(", style %u\n", style->id);
  }
  return n;
}
uint32_t mos_node_layer(mos_node n, mos_style *style) {
  uint32_t layer = add_layer(n, style);
  if (fake_log) printf("  %u: also style %u\n", n, style->id);
  return layer;
}
void mos_node_move(mos_node n, mos_node before) {
  uint32_t parent = at(n)->parent;
  take_out(n);
  put_in(n, parent, before);
  fake_moved++;
  if (fake_log) before ? printf("  %u: moves before %u\n", n, before) : printf("  %u: moves to the end\n", n);
}
static void forget(mos_node n) {
  node *x = at(n);
  for (uint32_t c = x->first; c; c = nodes[c].after) forget(c);
  for (int i = 0; i < x->layers; i++) {
    for (int s = 0; s < x->styles[i]->slot_count; s++) drop_value(&x->slots[i][s]);
    free(x->slots[i]);
  }
  free(x->listens);
  x->alive = false;
  fake_nodes--;
}
void mos_node_remove(mos_node n) {
  if (fake_log) printf("  %u: removed\n", n);
  take_out(n);
  forget(n);
  fake_removed++;
}
mos_node fake_window(void) {
  static mos_style none;
  mos_node n = add(MOS_NODE_BOX);
  add_layer(n, &none);
  return n;
}
void fake_reset(void) {
  for (uint32_t i = 1; i < node_count; i++)
    if (nodes[i].alive && !nodes[i].parent) forget(i);
  free(nodes);
  nodes = NULL, node_count = node_room = 0;
  fake_made = fake_set = fake_same = fake_moved = fake_removed = 0;
}

// What a slot is for.
static uint32_t prop_of(const mos_style *style, uint32_t slot) {
  for (int i = 0; i < style->prop_count; i++)
    if (style->props[i].from == MOS_SLOT && style->props[i].as.u32 == slot) return style->props[i].prop;
  for (int r = 0; r < style->rule_count; r++)
    for (int i = 0; i < style->rules[r].count; i++)
      if (style->rules[r].props[i].from == MOS_SLOT && style->rules[r].props[i].as.u32 == slot) return style->rules[r].props[i].prop;
  return UINT32_MAX; // a condition
}

static void set(mos_node n, uint32_t slot, value v) {
  node *x = at(n);
  uint32_t layer = slot >> 8;
  slot &= 255;
  if (layer >= x->layers || slot >= x->styles[layer]->slot_count) wrong("there is no such slot", n);
  value *old = &x->slots[layer][slot];
  bool same = same_value(old, &v);
  fake_set++, fake_same += same;
  if (fake_log) {
    uint32_t prop = prop_of(x->styles[layer], slot);
    if (prop == UINT32_MAX) printf("  %u: condition %u = ", n, slot);
    else printf("  %u: %s = ", n, prop_names[prop].name);
    out_value(prop, &v);
    printf(same ? " (as before)\n" : "\n");
  }
  drop_value(old);
  *old = v;
}
void mos_set_f32(mos_node n, uint32_t slot, double x) { set(n, slot, (value){NUMBER, 0, {.number = x}}); }
void mos_set_i32(mos_node n, uint32_t slot, int32_t x) { set(n, slot, (value){WHOLE, 0, {.bits = (uint32_t)x}}); }
void mos_set_bool(mos_node n, uint32_t slot, bool x) { set(n, slot, (value){BOOL, 0, {.bits = x}}); }
void mos_set_enum(mos_node n, uint32_t slot, uint32_t x) { set(n, slot, (value){ENUM, 0, {.bits = x}}); }
void mos_set_color(mos_node n, uint32_t slot, mos_color x) { set(n, slot, (value){COLOR, 0, {.bits = x}}); }
void mos_set_extent(mos_node n, uint32_t slot, mos_extent x) { set(n, slot, (value){EXTENT, x.tag, {.number = x.tag >= MOS_EXTENT_WEIGHT ? x.value : 0}}); }
void mos_set_token(mos_node n, uint32_t slot, uint32_t x) { set(n, slot, (value){TOKEN, 0, {.bits = x}}); }
void mos_set_unset(mos_node n, uint32_t slot) { set(n, slot, (value){UNSET, 0, {.bits = 0}}); }
void mos_set_str(mos_node n, uint32_t slot, mos_str given) { set(n, slot, (value){TEXT, 0, {.text = given}}); }
static void set_large(mos_node n, uint32_t slot) { set(n, slot, (value){OTHER, 0, {.text = mos_str_utf8(buffer, filled)}}); }
#define SET_LARGE(name, T) \
  void mos_set_##name(mos_node n, uint32_t slot, const T *x) { \
    filled = 0; \
    put_##name(x); \
    set_large(n, slot); \
  }
SET_LARGE(font, mos_font)
SET_LARGE(paint, mos_paint)
SET_LARGE(shadow, mos_shadow)
SET_LARGE(motion, mos_motion)
SET_LARGE(motions, mos_motions)
SET_LARGE(transition, mos_transition)
SET_LARGE(tracks, mos_tracks)
SET_LARGE(icon, mos_icon)
void mos_set_image(mos_node n, uint32_t slot, mos_image x) {
  filled = 0;
  put(x ? "an image" : "no image");
  set_large(n, slot);
}

void mos_node_on(mos_node n, const mos_handler *handlers, uint32_t count, void *cx) {
  node *x = at(n);
  x->listens = more(x->listens, (x->listeners + 1u) * sizeof *x->listens);
  x->listens[x->listeners++] = (listener){handlers, count, cx};
  if (fake_log) {
    printf("  %u: listens to", n);
    for (uint32_t i = 0; i < count; i++) printf(" %s", on_names[handlers[i].event]);
    printf("\n");
  }
}
void mos_node_gesture(mos_node n, const mos_handler *handlers, uint32_t count, void *cx) {
  mos_node_on(n, handlers, count, cx);
  node *x = at(n);
  listener new = x->listens[x->listeners - 1];
  memmove(x->listens + x->gestures + 1, x->listens + x->gestures, (x->listeners - 1u - x->gestures) * sizeof *x->listens);
  x->listens[x->gestures++] = new;
}
void mos_node_watch_size(mos_node n, void *cx, bool width, bool height, const mos_size *knows) {
  node *x = at(n);
  if (x->watching + 1 == sizeof x->watcher / sizeof *x->watcher) wrong("too many ask for the size", n);
  else {
    bool sized = false; // through its root from before
    for (uint32_t i = 1; i < node_count; i++)
      for (uint32_t w = 1; w <= nodes[i].watching; w++) sized |= nodes[i].watcher[w].cx == cx && nodes[i].watcher[w].sized;
    x->watcher[++x->watching] = (watcher){.cx = cx, .width = width, .height = height, .knows = knows, .sized = knows && sized};
    if (knows) x->watcher[x->watching].told = *knows;
  }
}
void mos_node_watch_state(mos_node n, void *cx, uint32_t wants, uint32_t holds) {
  node *x = at(n);
  if (x->asking == sizeof x->asker / sizeof *x->asker) wrong("too many ask for the pointer, a press or the focus", n);
  else x->asker[x->asking++] = (asker){cx, wants, holds};
}
void mos_node_claim(mos_node n, const void *gesture) {
  at(n), MOS_UNUSED(gesture);
  printf("  %u: claims the press\n", n);
}
bool mos_node_has_press(mos_node n, const void *gesture) { return at(n), MOS_UNUSED(gesture), false; }
void mos_node_theme(mos_node n, uint32_t theme) {
  if (theme != MOS_NO_THEME && theme >= mos_program->theme_count) wrong("there is no such theme", n);
  at(n);
  if (fake_log) theme == MOS_NO_THEME ? printf("  %u: the theme around it\n", n) : printf("  %u: theme %s\n", n, mos_program->themes[theme].name);
}
void mos_node_theme_around(mos_node n, uint32_t layer, uint32_t theme) {
  if (theme != MOS_NO_THEME && theme >= mos_program->theme_count) wrong("there is no such theme", n);
  at(n);
  if (fake_log) printf("  %u: theme %s from layer %u\n", n, theme == MOS_NO_THEME ? "of what is around it" : mos_program->themes[theme].name, layer);
}
void mos_node_lazy(mos_node n, void (*items)(void *cx, const mos_range *ranges, uint32_t count), void *cx) { at(n)->items = items, at(n)->lister = cx; }
void mos_node_splice(mos_node n, uint32_t from, uint32_t taken, uint32_t put) {
  node *x = at(n);
  if (from + taken > x->total) wrong("there are not so many items", n);
  x->total = x->total - taken + put;
  if (fake_log) printf("  %u: items at %u: %u taken out, %u put in\n", n, from, taken, put);
}
void mos_node_exist(mos_node n, const uint32_t *items, uint32_t count) {
  for (uint32_t i = 0; i < count; i++)
    if (items[i] >= at(n)->total || (i && items[i - 1] >= items[i])) wrong("there is no such item, or they aren't in order", n);
}
// Nothing is picked up here.
void mos_node_carry(mos_node n, int32_t what, mos_bring *bring, void *cx) {
  at(n), MOS_UNUSED(bring), MOS_UNUSED(cx);
  if (fake_log) printf("  %u: carries %s\n", n, what ? "something" : "nothing");
}
void mos_node_takes(mos_node n, const mos_take *takes, uint32_t count, void *cx) {
  at(n), MOS_UNUSED(takes), MOS_UNUSED(cx);
  if (fake_log) printf("  %u: takes %u of what is carried\n", n, count);
}
void mos_node_items(mos_node n, const uint32_t *count, void *f, uint32_t pos, const mos_places *places, uint32_t places_count, mos_at from) {
  at(n), MOS_UNUSED(count), MOS_UNUSED(f), MOS_UNUSED(pos), MOS_UNUSED(places), MOS_UNUSED(places_count), MOS_UNUSED(from);
}
void mos_node_items_end(const uint32_t *count) { MOS_UNUSED(count); }
void fake_ranges(mos_node n, const mos_range *ranges, uint32_t count) { memcpy(at(n)->ranges, ranges, count * sizeof *ranges), at(n)->range_count = count; }
uint32_t fake_total(mos_node n) { return at(n)->total; }
void mos_node_draw(mos_node n, void (*paint)(void *cx, mos_canvas *canvas, mos_size size), void *cx) { at(n)->paint = paint, at(n)->painter = cx; }
void mos_node_redraw(mos_node n) {
  at(n);
  if (fake_log) printf("  %u: draws again\n", n);
}
void mos_node_arrange(mos_node n, mos_size (*arrange)(void *cx, mos_children children, mos_limits limits), void *cx) { at(n)->arrange = arrange, at(n)->arranger = cx; }
void mos_node_rearrange(mos_node n) {
  at(n);
  if (fake_log) printf("  %u: arranges again\n", n);
}

// Looking at nodes ----------------------------------------------------------------------------------------------------

// The value of a property without looking at rules. Constants are copied to `spare`.
static const value *find_value(mos_node n, uint32_t prop, value *spare) {
  const node *x = at(n);
  for (int l = x->layers; l-- > 0;) {
    const mos_style *s = x->styles[l];
    for (int i = 0; i < s->prop_count; i++) {
      const mos_prop *p = &s->props[i];
      if (p->prop != prop) continue;
      if (p->from == MOS_SLOT) {
        if (x->slots[l][p->as.u32].what != UNSET) return &x->slots[l][p->as.u32];
      } else if (p->from == MOS_LARGE && prop_names[prop].kind == KIND_STR) {
        *spare = (value){TEXT, 0, {.text = (mos_str)(uintptr_t)mos_program->constants[p->as.u32]}};
        return spare;
      } else if (prop_names[prop].kind == KIND_EXTENT) {
        *spare = (value){EXTENT, p->tag, {.number = (double)p->as.f32}};
        return spare;
      } else {
        *spare = (value){WHOLE, 0, {.bits = p->as.u32}};
        return spare;
      }
    }
  }
  return NULL;
}
mos_str fake_text(mos_node n, uint32_t prop) {
  value spare;
  const value *v = find_value(n, prop, &spare);
  return v && v->what == TEXT ? v->as.text : NULL;
}
static bool is_disabled(mos_node n) {
  value spare;
  const value *v = find_value(n, MOS_P_DISABLED, &spare);
  return v && v->as.bits;
}
mos_node fake_child(mos_node parent, uint32_t index) {
  uint32_t c = at(parent)->first;
  while (c && index--) c = nodes[c].after;
  return c;
}

static void out_prop(const mos_prop *p) {
  uint32_t bits = p->as.u32, kind = prop_names[p->prop].kind;
  if (p->from == MOS_TOKEN) printf("token %u", bits);
  else if (p->from == MOS_SLOT) printf("slot %u", bits);
  else if (p->from == MOS_LARGE && kind == KIND_STR) out_text((mos_str)(uintptr_t)mos_program->constants[bits]);
  else if (p->from == MOS_LARGE) put_large(p->prop, p->tag, mos_program->constants[bits]), printf("%s", buffer);
  else if (kind == KIND_EXTENT) out_extent(p->tag, (double)p->as.f32);
  else if (kind == KIND_F32) out_number((double)p->as.f32);
  else if (kind == KIND_BOOL) printf(bits ? "true" : "false");
  else if (kind == KIND_ENUM) out_enum(p->prop, bits);
  else if (kind == KIND_COLOR || kind == KIND_PAINT) out_color(bits);
  else if (kind == KIND_TRACKS) printf("%u tracks", bits);
  else printf("%d", p->as.i32);
}
static const mos_cond *out_cond(const mos_cond *c) {
  const mos_cond *next = c + 1;
  switch (c->what) {
    case MOS_WHEN_INTERACTION: printf("%s", is_names[c->which]); break;
    case MOS_WHEN_DARK: printf("dark"); break;
    case MOS_WHEN_REDUCED_MOTION: printf("reduced motion"); break;
    case MOS_WHEN_CAN_HOVER: printf("can hover"); break;
    case MOS_WHEN_SELF_WIDTH: case MOS_WHEN_WINDOW_WIDTH:
      out_number((double)c->from), printf(c->what == MOS_WHEN_SELF_WIDTH ? " <= self < " : " <= window < "), out_number((double)c->below);
      break;
    case MOS_WHEN_SLOT: printf("condition %u", c->which); break;
    case MOS_WHEN_NOT: printf("not "), next = out_cond(next); break;
    default:
      printf("(");
      for (int i = 0; i < c->which; i++) {
        if (i) printf(c->what == MOS_WHEN_ALL ? " and " : " or ");
        next = out_cond(next);
      }
      printf(")");
  }
  return next;
}

static void out_node(mos_node n, bool styles, int depth) {
  const node *x = at(n);
  printf("%*s%s", depth * 2, "", node_names[x->kind]);
  for (int l = 0; l < x->layers; l++) {
    const mos_style *s = x->styles[l];
    if (styles && l) printf(" |");
    for (int i = 0; i < s->prop_count; i++) {
      const mos_prop *p = &s->props[i];
      bool text = p->from == MOS_LARGE && prop_names[p->prop].kind == KIND_STR;
      if (!styles && !text && p->from != MOS_SLOT && p->prop != MOS_P_ROLE) continue;
      printf(" %s=", prop_names[p->prop].name);
      if (p->from == MOS_SLOT) out_value(p->prop, &x->slots[l][p->as.u32]);
      else out_prop(p);
    }
    for (int slot = 0; slot < s->slot_count; slot++)
      if (prop_of(s, (uint32_t)slot) == UINT32_MAX) printf(" condition %d=", slot), out_value(0, &x->slots[l][slot]);
    if (styles)
      for (int r = 0; r < s->rule_count; r++) {
        printf(" [");
        out_cond(s->rules[r].cond);
        printf(":");
        for (int i = 0; i < s->rules[r].count; i++) printf(" %s=", prop_names[s->rules[r].props[i].prop].name), out_prop(&s->rules[r].props[i]);
        printf("]");
      }
  }
  if (styles && x->listeners) {
    printf(" on");
    for (int i = 0; i < x->listeners; i++)
      for (uint32_t j = 0; j < x->listens[i].count; j++) printf(" %s", on_names[x->listens[i].handlers[j].event]);
  }
  printf("\n");
  for (uint32_t c = x->first; c; c = nodes[c].after) out_node(c, styles, depth + 1);
}
void fake_tree(mos_node root, bool styles) {
  for (uint32_t c = at(root)->first; c; c = nodes[c].after) out_node(c, styles, 0);
}

// Drawing -------------------------------------------------------------------------------------------------------------

struct mos_canvas { int depth; };
static float fake_first(mos_image image);
static void draws(mos_canvas *c, const char *what, const double *x, int n) {
  printf("%*s%s", c->depth * 2 + 2, "", what);
  for (int i = 0; i < n; i++) printf(" "), out_number(x[i]);
}
static void with_paint(const mos_paint *p) { filled = 0, put_paint(p), printf(" %s\n", buffer); }
static void with_stroke(const mos_stroke *s) { printf(" stroke "), out_number(s->width), printf(" "), out_color(s->color), printf("\n"); }
void mos_canvas_fill_rect(mos_canvas *c, const mos_rect *r, const mos_paint *p, double radius) { draws(c, "fill_rect", &r->x, 4), draws(c, " radius", &radius, 1), with_paint(p); }
void mos_canvas_stroke_rect(mos_canvas *c, const mos_rect *r, const mos_stroke *s, double radius) { draws(c, "stroke_rect", &r->x, 4), draws(c, " radius", &radius, 1), with_stroke(s); }
void mos_canvas_fill_circle(mos_canvas *c, mos_point center, double radius, const mos_paint *p) { draws(c, "fill_circle", (double[]){center.x, center.y, radius}, 3), with_paint(p); }
void mos_canvas_stroke_circle(mos_canvas *c, mos_point center, double radius, const mos_stroke *s) { draws(c, "stroke_circle", (double[]){center.x, center.y, radius}, 3), with_stroke(s); }
void mos_canvas_line(mos_canvas *c, mos_point a, mos_point b, const mos_stroke *s) { draws(c, "line", (double[]){a.x, a.y, b.x, b.y}, 4), with_stroke(s); }
void mos_canvas_arc(mos_canvas *c, mos_point center, double radius, double start, double sweep, const mos_stroke *s) { draws(c, "arc", (double[]){center.x, center.y, radius, start, sweep}, 5), with_stroke(s); }
void mos_canvas_fill_path(mos_canvas *c, mos_path_commands path, const mos_paint *p, uint32_t rule) { MOS_UNUSED(path), draws(c, rule ? "fill_path even_odd" : "fill_path", NULL, 0), with_paint(p); }
void mos_canvas_stroke_path(mos_canvas *c, mos_path_commands path, const mos_stroke *s) { MOS_UNUSED(path), draws(c, "stroke_path", NULL, 0), with_stroke(s); }
void mos_canvas_text(mos_canvas *c, mos_str text, mos_point p, const mos_font *font, mos_color color, uint32_t align) {
  draws(c, "text", &p.x, 2), printf(" "), out_text(text), filled = 0, put_font(font), printf(" %s ", buffer), out_color(color), printf(" %s\n", text_align_names[align]);
}
// As in a terminal: letters are half as wide as they are high, lines break anywhere, and a width is the nearest one in whole letters.
void mos_text_measure(mos_str text, const mos_font *font, mos_opt_f64 width, int32_t max_lines, mos_text_size *size) {
  double letter = font->size / 2, whole = text->chars * letter;
  int32_t in_line = width.has && width.value < whole ? (int32_t)(width.value / letter + 0.5) : (int32_t)text->chars;
  if (in_line < 1) in_line = 1;
  int32_t lines = ((int32_t)text->chars + in_line - 1) / in_line;
  if (lines < 1) lines = 1;
  if (max_lines > 0 && lines > max_lines) lines = max_lines;
  *size = (mos_text_size){in_line < (int32_t)text->chars ? in_line * letter : whole, lines * font->line, lines};
}
double mos_canvas_measure(mos_canvas *c, mos_str text, const mos_font *font) { return MOS_UNUSED(c), text->chars * font->size / 2; }
void mos_canvas_image(mos_canvas *c, mos_image image, const mos_rect *r) { MOS_UNUSED(image), draws(c, "image", &r->x, 4), printf("\n"); }
void mos_canvas_sprites(mos_canvas *c, mos_image sheet, mos_sprites list, bool smooth) {
  MOS_UNUSED(sheet), draws(c, smooth ? "sprites\n" : "sprites hard\n", NULL, 0);
  const mos_list *head = (const mos_list *)list;
  const mos_sprite *s = (const mos_sprite *)(head + 1);
  for (uint32_t i = 0; i < head->count; i++, s++) {
    draws(c, "  at", &s->rect.x, 4);
    if (s->part.has) draws(c, " part", &s->part.value.x, 4);
    printf(s->mirrored ? " mirrored turned " : " turned "), out_number(s->rotate), printf(" opacity "), out_number(s->opacity), printf(" "), out_color(s->tint), printf("\n");
  }
}
// Behind an effect, everything is as red as it is far to the right, and as green as it is far down. Pictures are there with the first pixel of
// those that are made of numbers.
struct mos_sight { const mos_image *pictures; };
mos_color mos_sight_behind(const mos_sight *s, float x, float y) { return MOS_UNUSED(s), mos_color_from_channels((int32_t)x, (int32_t)y, 0, 255); }
float mos_sight_value(const mos_sight *s, uint32_t picture, float x, float y, bool is_smooth) {
  return MOS_UNUSED(x), MOS_UNUSED(y), MOS_UNUSED(is_smooth), fake_first(s->pictures[picture]);
}
mos_color mos_sight_picture(const mos_sight *s, uint32_t picture, float x, float y, bool is_smooth) {
  int32_t gray = (int32_t)(mos_sight_value(s, picture, x, y, is_smooth) * 255);
  return mos_color_from_channels(gray, gray, gray, 255);
}
void mos_canvas_pixels(mos_canvas *c, const mos_shader *shader, mos_size size, const float *numbers, const mos_image *pictures) {
  static const char *const reasons[] = {"", "int.overflow", "int.divide_by_zero", "int.shift", "float.to_int", "list.index", "program.panic", "gpu.too_long"};
  draws(c, shader->is_effect ? "effect" : "pixels", NULL, 0);
  mos_sight sight = {pictures};
  for (int i = 0; i < 4; i++) {
    uint32_t stop;
    mos_point at = {size.width * (i % 2 ? 0.75 : 0.25), size.height * (i / 2 ? 0.75 : 0.25)};
    printf(" "), out_color(shader->color(numbers, &sight, at, size, &stop));
    if (stop) printf(" (%s)", reasons[stop & 7]);
    if (stop && shader->stops) printf(" at line %u", shader->stops[stop >> 3].line);
  }
  printf("\n");
}
void mos_canvas_save(mos_canvas *c) { draws(c, "save\n", NULL, 0), c->depth++; }
void mos_canvas_restore(mos_canvas *c) { c->depth--, draws(c, "restore\n", NULL, 0); }
void mos_canvas_translate(mos_canvas *c, mos_point by) { draws(c, "translate", &by.x, 2), printf("\n"); }
void mos_canvas_rotate(mos_canvas *c, double degrees) { draws(c, "rotate", &degrees, 1), printf("\n"); }
void mos_canvas_scale(mos_canvas *c, double by) { draws(c, "scale", &by, 1), printf("\n"); }
void mos_canvas_clip_path(mos_canvas *c, mos_path_commands path, uint32_t rule) { MOS_UNUSED(path), draws(c, rule ? "clip_path even_odd\n" : "clip_path\n", NULL, 0); }
void mos_canvas_clip_rect(mos_canvas *c, const mos_rect *r, double radius) { draws(c, "clip", &r->x, 4), draws(c, " radius", &radius, 1), printf("\n"); }
void mos_child_place(mos_child child, double x, double y, mos_opt_f64 width, mos_opt_f64 height) {
  printf("  place %u at ", child), out_number(x), printf(" "), out_number(y);
  if (width.has) printf(" width "), out_number(width.value);
  if (height.has) printf(" height "), out_number(height.value);
  printf("\n");
}
mos_size mos_child_measure(mos_child child, mos_opt_f64 width) { return MOS_UNUSED(child), (mos_size){width.has && width.value < 100 ? width.value : 100, 20}; }
mos_size mos_child_size(mos_child child) { return MOS_UNUSED(child), (mos_size){100, 20}; }
double mos_child_natural_width(mos_child child) { return MOS_UNUSED(child), 100; }

// The platform --------------------------------------------------------------------------------------------------------

typedef struct waiting {
  mos_op *op;
  enum { HTTP, FRAME, CLIPBOARD, FILE_TEXT, FILE_BYTES, FILE_WRITE, FILE_REMOVE, FILE_ENTRY, FILE_ENTRIES, FILE_CHOOSE, YES, SHARED, CHOSEN, THERE, CHANGED } what;
  mos_str a, b;
  double since; // for a frame
  struct waiting *next;
} waiting;
static waiting *pending;
static mos_dict storage, files;
static mos_str clipboard;

static void later(mos_op *op, int what, mos_str a, mos_str b) {
  waiting *w = more(NULL, sizeof *w), **last = &pending;
  *w = (waiting){op, what, mos_str_keep_some(a), mos_str_keep_some(b), fake_time, NULL};
  while (*last) last = &(*last)->next;
  *last = w;
}
static void take_waiting(waiting **p) {
  waiting *w = *p;
  *p = w->next;
  mos_str_drop_some(w->a), mos_str_drop_some(w->b);
  free(w);
}
#include "fake_work.c"

void mos_op_dropped(mos_op *op) {
  if (drop_work(op)) return;
  for (waiting **p = &pending; *p; p = &(*p)->next)
    if ((*p)->op == op) {
      if (fake_log) printf("  an operation is dropped\n");
      take_waiting(p);
      return;
    }
  wrong("an operation that finished is dropped", 0);
}

static void finish(waiting **p, void *result) {
  mos_op *op = (*p)->op;
  take_waiting(p);
  mos_finished(op, result);
  fake_layout();
}
static mos_dict dict(mos_dict *slot) {
  if (!*slot) *slot = mos_dict_new(0);
  return *slot;
}
static mos_file file_of(mos_str path, mos_str text) { return (mos_file){mos_str_keep(path), mos_str_keep(path), text->bytes, {0, false}, false}; }
static void finish_one(waiting **p) {
  waiting *w = *p;
  const mos_str *found = w->a && w->what >= FILE_TEXT ? mos_dict_get(dict(&files), w->a) : NULL;
  switch (w->what) {
    case FRAME: {
      double ms = fake_time - w->since;
      finish(p, &ms);
      break;
    }
    case CLIPBOARD: {
      mos_str text = mos_str_keep_some(clipboard);
      finish(p, &text);
      break;
    }
    case FILE_TEXT: {
      mos_file_text r = {.tag = 1};
      if (found) r.tag = 0, r.as.ok = mos_str_keep(*found);
      finish(p, &r);
      break;
    }
    case FILE_BYTES: {
      mos_file_bytes r = {.tag = 1};
      if (found) r.tag = 0, r.as.ok = mos_str_to_bytes(*found);
      finish(p, &r);
      break;
    }
    case FILE_WRITE: {
      mos_file_done r = {.tag = 0};
      mos_dict_put(&files, w->a, mos_str_keep(w->b));
      finish(p, &r);
      break;
    }
    case FILE_REMOVE: {
      mos_file_done r = {.tag = !found};
      mos_str old;
      if (found && mos_dict_remove(&files, w->a, &old)) mos_str_drop(old);
      finish(p, &r);
      break;
    }
    case FILE_ENTRY: {
      mos_file_entry r = {.tag = 1};
      if (found) r.tag = 0, r.as.ok = file_of(w->a, *found);
      finish(p, &r);
      break;
    }
    case FILE_ENTRIES: {
      mos_file_entries r = {.tag = 0};
      r.as.ok = mos_file_list_new(0);
      MOS_ENTRIES(mos_dict, e, dict(&files)) if (mos_str_starts_with(e->key, w->a)) mos_file_list_push(&r.as.ok, file_of(e->key, e->value));
      finish(p, &r);
      break;
    }
    case FILE_CHOOSE: {
      mos_file_list none = mos_file_list_new(0);
      finish(p, &none);
      break;
    }
    case YES: {
      bool yes = true;
      finish(p, &yes);
      break;
    }
    case CHANGED: finish(p, NULL); break;
    case CHOSEN: {
      int32_t opened = -1;
      finish(p, &opened);
      break;
    }
    case SHARED: {
      uint8_t how = 0;
      finish(p, &how);
      break;
    }
    case THERE: {
      mos_file_done r = {.tag = 1, .as.error.tag = 3};
      finish(p, &r);
      break;
    }
    case HTTP: break;
  }
}

double mos_time(void) { return fake_time; }
double mos_clock_now(void) { return 1700000000000 + fake_time; }
double mos_clock_utc_offset(double when) { return MOS_UNUSED(when), 3600000; }
// A frame comes this long after somebody asks for it, as with a TestClock.
enum { FRAME_TIME = 16 };
void mos_clock_frame(mos_op *op) { later(op, FRAME, NULL, NULL); }
double mos_random_float(void) {
  static uint32_t x = 1;
  x = x * 1664525 + 1013904223;
  return x / 4294967296.0;
}
mos_str mos_random_fresh(int32_t bytes) { return MOS_UNUSED(bytes), mos_str_ascii("fresh", 5); }
mos_str mos_storage_get(mos_str key) {
  const mos_str *found = mos_dict_get(dict(&storage), key);
  return found ? mos_str_keep(*found) : NULL;
}
void mos_storage_set(mos_str key, mos_str text) {
  printf("  storage %.*s = %.*s\n", FAKE_TEXT(key), FAKE_TEXT(text));
  dict(&storage), mos_dict_put(&storage, key, mos_str_keep(text));
}
void mos_storage_remove(mos_str key) {
  mos_str old;
  printf("  storage %.*s removed\n", FAKE_TEXT(key));
  if (dict(&storage) && mos_dict_remove(&storage, key, &old)) mos_str_drop(old);
}
void mos_clipboard_read_text(mos_op *op) { later(op, CLIPBOARD, NULL, NULL); }
void mos_clipboard_write_text(mos_op *op, mos_str text) {
  mos_str_drop_some(clipboard);
  clipboard = mos_str_keep(text);
  printf("  clipboard: %.*s\n", FAKE_TEXT(text)), later(op, YES, NULL, NULL);
}
void mos_clipboard_read_picture(mos_op *op) { MOS_UNUSED(op); }
void mos_clipboard_write_picture(mos_op *op, mos_bytes data) { MOS_UNUSED(data), later(op, YES, NULL, NULL); }
void mos_takes_paste(void) {}
void mos_window_set_title(mos_node inside, mos_str title) { MOS_UNUSED(inside), printf("  title: %.*s\n", FAKE_TEXT(title)); }
bool mos_window_announce(mos_node inside, mos_str text, bool urgent) {
  MOS_UNUSED(inside), printf("  says %.*s%s\n", FAKE_TEXT(text), urgent ? " at once" : "");
  return true;
}
void mos_window_close(mos_node inside) { MOS_UNUSED(inside), printf("  the window closes\n"); }
void mos_window_closing(mos_op *op, mos_node inside) { MOS_UNUSED(op), MOS_UNUSED(inside); } // nobody wants to close it
void mos_window_keep_awake(mos_op *op, mos_node inside) { MOS_UNUSED(op), MOS_UNUSED(inside); } // it stays on
void mos_window_menu_choice(mos_op *op, mos_str menus, mos_node inside) { MOS_UNUSED(op), MOS_UNUSED(menus), MOS_UNUSED(inside); } // nobody chooses
void mos_window_set_full_screen(mos_op *op, bool on, mos_node inside) {
  MOS_UNUSED(inside), printf("  full screen: %s\n", on ? "on" : "off"), later(op, YES, NULL, NULL);
}
void mos_window_open_url(mos_str url) { printf("  opens %.*s\n", FAKE_TEXT(url)); }
void mos_haptics_tap(uint8_t tap) { printf("  tap %d\n", tap); }
void mos_speech_utter(mos_op *op, mos_str text, mos_str language) {
  printf("  reads %.*s in %.*s\n", FAKE_TEXT(text), FAKE_TEXT(language)), later(op, SHARED, NULL, NULL);
}
void mos_node_named(mos_node n, const void *instance) { MOS_UNUSED(n), MOS_UNUSED(instance); }
void mos_focus_to(mos_node inside, const void *instance, mos_str id) {
  MOS_UNUSED(instance);
  printf("  focus to %.*s in %u\n", FAKE_TEXT(id), inside);
}
void mos_focus_or(mos_node inside, const void *instance) { MOS_UNUSED(inside), MOS_UNUSED(instance); }
void mos_focus_back(mos_node inside) { MOS_UNUSED(inside), printf("  focus back\n"); }
void mos_focus_clear(void) { printf("  no focus\n"); }
mos_str mos_system_platform(void) { return mos_str_ascii("linux", 5); }
mos_str mos_system_language(void) { return mos_str_ascii("en-US", 5); }
bool mos_page_is_on_apple(void) { return false; }

bool mos_window_of_app(int32_t number) {
  (void)number;
  return false;
}
void mos_print(mos_str line) { printf("%.*s\n", FAKE_TEXT(line)); }
mos_strs mos_cli_given(void) { return (mos_strs)mos_list_new(0, sizeof(mos_str)); }
bool mos_cli_fact(uint8_t about) { return MOS_UNUSED(about), false; }
void mos_cli_put(mos_str text, bool is_complaint) { printf("  %s: %.*s", is_complaint ? "complains" : "writes", FAKE_TEXT(text)); }
void mos_cli_chunk(mos_op *op) { later(op, CLIPBOARD, NULL, NULL); }
void mos_cli_screen(mos_op *op) { later(op, YES, NULL, NULL); }
void mos_cli_leave(void) {}
void mos_cli_finish(int32_t code) { printf("  ends with %d\n", code); }
// What makes a picture the same as another one: where it is from, how wide it is, and its text or bytes.
typedef struct fake_image { struct mos_image_data shared; int32_t width; uint32_t count; bool is_values; uint8_t data[]; } fake_image;
static mos_image new_image(int32_t width, const void *data, uint32_t count) {
  fake_image *i = mos_alloc(sizeof *i + count);
  *i = (fake_image){{1}, width, count, false};
  if (count) memcpy(i->data, data, count);
  return &i->shared;
}
mos_image mos_image_url(mos_str address) { return new_image(-1, address->text, address->bytes); }
mos_image mos_image_bytes(mos_bytes data) { return new_image(-2, data->at, data->head.count); }
mos_image mos_image_pixels(mos_bytes data, int32_t width) { return new_image(width, data->at, data->head.count); }
mos_image mos_image_still(double width, double height) { return new_image(-1, "still", (uint32_t)(width * height > 0 ? 5 : 0)); }
mos_image mos_image_values(const mos_list *data, int32_t width) {
  mos_image image = new_image(width, (const char *)data + sizeof *data, data->count * (uint32_t)sizeof(float));
  ((fake_image *)image)->is_values = true;
  return image;
}
static float fake_first(mos_image image) {
  const fake_image *i = (const fake_image *)image;
  float first = 0;
  if (i->is_values && i->count >= sizeof first) memcpy(&first, i->data, sizeof first);
  return first;
}
bool mos_image_eq(mos_image a, mos_image b) {
  const fake_image *x = (const fake_image *)a, *y = (const fake_image *)b;
  return x->width == y->width && x->is_values == y->is_values && x->count == y->count && !memcmp(x->data, y->data, x->count);
}
uint32_t mos_image_hash(mos_image image) {
  const fake_image *i = (const fake_image *)image;
  uint32_t hash = (uint32_t)i->width;
  for (uint32_t k = 0; k < i->count; k++) hash = hash * 31 + i->data[k];
  return hash ? hash : 1;
}
void mos_image_free(mos_image image) { mos_free(image, sizeof(fake_image) + ((fake_image *)image)->count); }
void mos_http_send(mos_op *op, const mos_request *r) {
  static const char *const methods[] = {"GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS"};
  printf("  http: %s %.*s %.*s\n", methods[r->method], FAKE_TEXT(r->url), (int)r->body->head.count, (const char *)r->body->at);
  later(op, HTTP, NULL, NULL);
}
int32_t mos_http_line(void) { return 1; }
void mos_http_open(mos_op *op, int32_t line, const mos_request *r) { MOS_UNUSED(line), mos_http_send(op, r); }
bool mos_http_is_there(int32_t line) { MOS_UNUSED(line); return false; }
void mos_http_hear(mos_op *op, int32_t line, double timeout) { MOS_UNUSED(op), MOS_UNUSED(line), MOS_UNUSED(timeout); }
void mos_http_close(int32_t line) { MOS_UNUSED(line); }
int32_t mos_door_open(mos_str path, mos_str language, mos_str text) { return MOS_UNUSED(path), MOS_UNUSED(language), MOS_UNUSED(text), 0; }
void mos_door_hear(mos_op *op, int32_t port) { MOS_UNUSED(op), MOS_UNUSED(port); }
void mos_door_close(int32_t port) { MOS_UNUSED(port); }
void mos_location_allowed(mos_op *op, bool is_exact, mos_str reason) { MOS_UNUSED(op), MOS_UNUSED(is_exact), MOS_UNUSED(reason); }
void mos_location_measured(mos_op *op, bool is_exact, double since) { MOS_UNUSED(op), MOS_UNUSED(is_exact), MOS_UNUSED(since); }
int32_t mos_http_left(int32_t line) { MOS_UNUSED(line); return 0; }
void mos_secrets_get(mos_op *op, mos_str name) { MOS_UNUSED(op), MOS_UNUSED(name); }
void mos_secrets_set(mos_op *op, mos_str name, mos_str value) { MOS_UNUSED(op), MOS_UNUSED(name), MOS_UNUSED(value); }
void mos_secrets_remove(mos_op *op, mos_str name) { MOS_UNUSED(op), MOS_UNUSED(name); }
void mos_socket_open(mos_op *op, int32_t line, mos_str url, mos_strs protocols) { MOS_UNUSED(op), MOS_UNUSED(line), MOS_UNUSED(protocols), printf("  socket: %.*s\n", FAKE_TEXT(url)); }
void mos_socket_receive(mos_op *op, int32_t line) { MOS_UNUSED(op), MOS_UNUSED(line); }
void mos_socket_send(mos_op *op, int32_t line, mos_str text) { MOS_UNUSED(op), MOS_UNUSED(line), MOS_UNUSED(text); }
void mos_socket_send_bytes(mos_op *op, int32_t line, mos_bytes data) { MOS_UNUSED(op), MOS_UNUSED(line), MOS_UNUSED(data); }
void mos_socket_close(int32_t line) { MOS_UNUSED(line); }
void mos_socket_online(mos_op *op) { MOS_UNUSED(op); }
bool mos_tape_has_volume(void) { return true; }
void mos_tape_load(int32_t line, int32_t number, mos_str address, double place, bool runs) { MOS_UNUSED(place), printf("  tape %d: %d %.*s %d\n", (int)line, (int)number, FAKE_TEXT(address), runs); }
void mos_tape_follow(int32_t line, int32_t number, mos_str address) { MOS_UNUSED(line), MOS_UNUSED(number), MOS_UNUSED(address); }
void mos_tape_run(int32_t line, bool runs) { printf("  tape %d: %s\n", (int)line, runs ? "runs" : "waits"); }
void mos_tape_move(int32_t line, double place) { printf("  tape %d: at %g\n", (int)line, place); }
void mos_tape_adjust(int32_t line, double volume, double speed) { MOS_UNUSED(line), MOS_UNUSED(volume), MOS_UNUSED(speed); }
void mos_tape_close(int32_t line) { MOS_UNUSED(line); }
void mos_tape_next(mos_op *op, int32_t line) { MOS_UNUSED(op), MOS_UNUSED(line); }
void mos_tape_place(mos_op *op, int32_t line) { MOS_UNUSED(op), MOS_UNUSED(line); }
void mos_tape_begin(int32_t sound, mos_str address, double volume, double speed, double side, double moment) {
  MOS_UNUSED(volume), MOS_UNUSED(speed), MOS_UNUSED(side), MOS_UNUSED(moment), printf("  sound %d: %.*s\n", (int)sound, FAKE_TEXT(address));
}
void mos_tape_end(int32_t sound, double fade) { MOS_UNUSED(sound), MOS_UNUSED(fade); }
void mos_tape_loudness(double volume) { MOS_UNUSED(volume); }
void mos_tape_hold(mos_str address, mos_bytes data) { MOS_UNUSED(address), MOS_UNUSED(data); }
void mos_tape_show(int32_t line, mos_str title, mos_str by, mos_str album, mos_image cover, double length, double place, double speed, bool runs, bool has_next) {
  MOS_UNUSED(line), MOS_UNUSED(title), MOS_UNUSED(by), MOS_UNUSED(album), MOS_UNUSED(cover), MOS_UNUSED(length), MOS_UNUSED(place), MOS_UNUSED(speed), MOS_UNUSED(runs), MOS_UNUSED(has_next);
}
void mos_tape_show_nothing(int32_t line) { MOS_UNUSED(line); }
void mos_tape_films(void) {}
mos_image mos_tape_picture(int32_t line) { return MOS_UNUSED(line), mos_image_still(0, 0); }
void mos_camera_start(int32_t number, bool front, mos_str reason) { MOS_UNUSED(reason), printf("  camera %d: %s\n", (int)number, front ? "front" : "back"); }
void mos_camera_stop(int32_t number) { MOS_UNUSED(number); }
void mos_camera_news(mos_op *op, int32_t number) { MOS_UNUSED(op), MOS_UNUSED(number); }
mos_image mos_camera_sight(void) { return mos_image_still(0, 0); }
void mos_camera_shoot(mos_op *op, int32_t number) { MOS_UNUSED(op), MOS_UNUSED(number); }
void mos_microphone_open(int32_t number, double at_most, mos_str reason) { MOS_UNUSED(reason), printf("  microphone %d: %g ms\n", (int)number, at_most); }
void mos_microphone_close(int32_t number, bool keep) { MOS_UNUSED(number), MOS_UNUSED(keep); }
void mos_microphone_news(mos_op *op, int32_t number) { MOS_UNUSED(op), MOS_UNUSED(number); }
void mos_pad_next(mos_op *op) { MOS_UNUSED(op); }
void mos_pad_axes(int32_t pad, mos_pad_state *state) { MOS_UNUSED(pad), *state = (mos_pad_state){0}; }
void mos_pad_rumble(int32_t pad, double strong, double weak, double time) { MOS_UNUSED(pad), MOS_UNUSED(strong), MOS_UNUSED(weak), MOS_UNUSED(time); }
void mos_pad_type(mos_op *op, int32_t key, bool repeated) { MOS_UNUSED(op), MOS_UNUSED(repeated), printf("  pad key: %d\n", key); }
void mos_picture_decode(mos_op *op, mos_bytes file, int32_t max_side, int32_t max_pixels) { MOS_UNUSED(op), MOS_UNUSED(file), MOS_UNUSED(max_side), MOS_UNUSED(max_pixels); }
void mos_picture_encode(mos_op *op, mos_bytes pixels, int32_t width) { MOS_UNUSED(op), MOS_UNUSED(pixels), MOS_UNUSED(width); }
void mos_files_read(mos_op *op, mos_str path) { later(op, FILE_TEXT, path, NULL); }
void mos_files_read_bytes(mos_op *op, mos_str path) { later(op, FILE_BYTES, path, NULL); }
void mos_files_write(mos_op *op, mos_str path, mos_str text, bool overwrite) { dict(&files), later(op, overwrite || !mos_dict_get(files, path) ? FILE_WRITE : THERE, path, text); }
void mos_files_write_bytes(mos_op *op, mos_str path, mos_bytes data, bool overwrite) {
  mos_str text = mos_str_from_bytes(data);
  mos_files_write(op, path, text ? text : MOS_EMPTY, overwrite);
  mos_str_drop_some(text);
}
void mos_files_remove(mos_op *op, mos_str path) { later(op, FILE_REMOVE, path, NULL); }
void mos_files_part(mos_op *op, mos_str path, int64_t from, int64_t to, bool whole_lines) { MOS_UNUSED(from), MOS_UNUSED(to), MOS_UNUSED(whole_lines), later(op, FILE_BYTES, path, NULL); }
void mos_files_append(mos_op *op, mos_str path, mos_bytes data) { mos_files_write_bytes(op, path, data, true); }
void mos_files_entry(mos_op *op, mos_str path) { later(op, FILE_ENTRY, path, NULL); }
void mos_files_change(mos_op *op, int32_t what, mos_str from, mos_str to) { MOS_UNUSED(what), MOS_UNUSED(from), MOS_UNUSED(to), later(op, THERE, NULL, NULL); }
void mos_files_changed(mos_op *op, mos_str path, bool is_known, int64_t size, double time) { MOS_UNUSED(path), MOS_UNUSED(is_known), MOS_UNUSED(size), MOS_UNUSED(time), later(op, CHANGED, NULL, NULL); }
void mos_next_turn(mos_op *op) { later(op, CHANGED, NULL, NULL); }
void mos_storage_changed(mos_op *op, mos_str key) { MOS_UNUSED(key), later(op, CHANGED, NULL, NULL); }
void mos_files_entries(mos_op *op, mos_str folder) { later(op, FILE_ENTRIES, folder, NULL); }
void mos_files_pick(mos_op *op, mos_str name, bool is_folder) { MOS_UNUSED(name), MOS_UNUSED(is_folder), later(op, FILE_CHOOSE, NULL, NULL); }
void mos_files_choose(mos_op *op, mos_strs types, bool many) { MOS_UNUSED(types), MOS_UNUSED(many), later(op, FILE_CHOOSE, NULL, NULL); }
void mos_files_save_as(mos_op *op, mos_str name, mos_bytes data) { printf("  saves %.*s: %u bytes\n", FAKE_TEXT(name), data->head.count), later(op, YES, NULL, NULL); }
void mos_notifications_request(mos_op *op) { printf("  may it show notifications?\n"), later(op, YES, NULL, NULL); }
void mos_notifications_show(mos_op *op, mos_str title, mos_str text) { printf("  notification: %.*s: %.*s\n", FAKE_TEXT(title), FAKE_TEXT(text)), later(op, YES, NULL, NULL); }
void mos_notifications_schedule(mos_op *op, mos_str title, mos_str text, double at, mos_str id) { printf("  plans %.*s for %g: %.*s: %.*s\n", FAKE_TEXT(id), at, FAKE_TEXT(title), FAKE_TEXT(text)), later(op, SHARED, NULL, NULL); }
void mos_notifications_listen(void) { printf("  hears of messages\n"); }
void mos_notifications_show_place(mos_op *op, mos_str title, mos_str text, mos_str to) { printf("  notification: %.*s: %.*s, leads to %.*s\n", FAKE_TEXT(title), FAKE_TEXT(text), FAKE_TEXT(to)), later(op, YES, NULL, NULL); }
void mos_notifications_schedule_place(mos_op *op, mos_str title, mos_str text, double at, mos_str id, mos_str to) { printf("  plans %.*s for %g: %.*s: %.*s, leads to %.*s\n", FAKE_TEXT(id), at, FAKE_TEXT(title), FAKE_TEXT(text), FAKE_TEXT(to)), later(op, SHARED, NULL, NULL); }
void mos_notifications_question(mos_op *op, mos_str title, mos_str text, mos_strs buttons, mos_str to, mos_str id) { printf("  asks %.*s: %.*s: %.*s, %u buttons, leads to %.*s\n", FAKE_TEXT(id), FAKE_TEXT(title), FAKE_TEXT(text), buttons->head.count, FAKE_TEXT(to)), later(op, CHOSEN, NULL, NULL); }
void mos_notifications_withdraw(mos_str id) { printf("  takes back %.*s\n", FAKE_TEXT(id)); }
void mos_share_send(mos_op *op, mos_str text, mos_str title, mos_str url) { printf("  shares %.*s %.*s %.*s\n", FAKE_TEXT(title), FAKE_TEXT(text), FAKE_TEXT(url)), later(op, SHARED, NULL, NULL); }

// Unicode: enough for the texts that tests use. The library has the whole tables.
static mos_char cased(mos_char c, bool upper) {
  bool pairs = (c >= 0x100 && c < 0x130) || (c >= 0x14A && c < 0x178) || (c >= 0x460 && c < 0x482);
  if (c < 128) return upper ? c - 32 * (c >= 'a' && c <= 'z') : c + 32 * (c >= 'A' && c <= 'Z');
  if (upper) {
    if (c >= 0xE0 && c <= 0xFE && c != 0xF7) return c - 32;
    if (c == 0xFF) return 0x178;
    if (c == 0x3C2) return 0x3A3;
    if (c >= 0x3B1 && c <= 0x3C9) return c - 32;
    if (c >= 0x430 && c <= 0x44F) return c - 32;
    if (c >= 0x450 && c <= 0x45F) return c - 80;
    return pairs && (c & 1) ? c - 1 : c;
  }
  if (c >= 0xC0 && c <= 0xDE && c != 0xD7) return c + 32;
  if (c >= 0x391 && c <= 0x3A9 && c != 0x3A2) return c + 32;
  if (c >= 0x410 && c <= 0x42F) return c + 32;
  if (c >= 0x400 && c <= 0x40F) return c + 80;
  return pairs && !(c & 1) ? c + 1 : c;
}
// Signs within a word: ' . : ^ ` and accents.
static bool skipped(mos_char c) { return c == '\'' || c == '.' || c == ':' || c == '^' || c == '`' || c == 0xA8 || c == 0xAD || c == 0xAF || c == 0xB4 || c == 0xB7 || c == 0xB8 || (c >= 0x300 && c < 0x370) || c == 0x2019 || c == 0x200D || c == 0xFE0F || (c >= 0x1F3FB && c <= 0x1F3FF); }
static bool has_case(mos_char c) { return cased(c, true) != c || cased(c, false) != c || c == 0x3C2 || c == 0xDF; }
// Whether the next letter behind signs that count as no letter has two cases.
static bool case_follows(const char *p, const char *end) {
  while (p < end) {
    mos_char c = mos_char_next(&p);
    if (!skipped(c)) return has_case(c);
  }
  return false;
}
static mos_str map_case(mos_str s, bool upper) {
  mos_chars out = mos_chars_new(s->chars);
  bool in_word = false;
  for (const char *p = s->text, *end = p + s->bytes; p < end;) {
    mos_char c = mos_char_next(&p);
    bool sigma = !upper && c == 0x3A3 && in_word && !case_follows(p, end); // Σ at the end of a word
    if (!skipped(c)) in_word = has_case(c);
    if (sigma) c = 0x3C2;
    if (upper && c == 0xDF) mos_chars_push(&out, 'S'), c = 'S';
    if (!upper && c == 0x130) mos_chars_push(&out, 'i'), c = 0x307; // İ
    if (upper && c == 0xFB01) mos_chars_push(&out, 'F'), c = 'I';
    mos_chars_push(&out, cased(c, upper));
  }
  mos_str r = mos_str_from_chars(out);
  mos_chars_drop(out);
  return r;
}
mos_str mos_unicode_upper(mos_str s) { return map_case(s, true); }
mos_str mos_unicode_lower(mos_str s) { return map_case(s, false); }
bool mos_unicode_is_letter(mos_char c) { return c >= 0xC0 && c != 0xD7 && c != 0xF7 && (c < 0x300 || c >= 0x370) && (c < 0x2000 || (c >= 0x3041 && c < 0xA48D) || (c >= 0xAC00 && c < 0xD7A4) || c == 0xFB01 || c == 0x10000); }
int32_t mos_unicode_cells(mos_str s) { return (int32_t)s->chars; }
mos_strs mos_unicode_graphemes(mos_str s) {
  mos_strs out = mos_strs_new(0);
  const char *p = s->text, *end = p + s->bytes, *start = p;
  mos_char last = 0;
  uint32_t flags = 0;
  while (p < end) {
    const char *here = p;
    mos_char c = mos_char_next(&p);
    bool flag = c >= 0x1F1E6 && c <= 0x1F1FF, mark = (c >= 0x300 && c < 0x370) || c == 0x200D || c == 0xFE0F || (c >= 0x1F3FB && c <= 0x1F3FF);
    bool joined = mark || (last == 0x200D && c >= 0x2190) || (last == '\r' && c == '\n') || (flag && flags % 2 == 1);
    if (here > start && !joined) mos_strs_push(&out, mos_str_utf8(start, (size_t)(here - start))), start = here;
    flags = flag ? flags + 1 : 0;
    last = c;
  }
  if (end > start) mos_strs_push(&out, mos_str_utf8(start, (size_t)(end - start)));
  return out;
}

// Colors: not what the library computes.
static double part(mos_color c, int shift) { return (c >> shift & 255) / 255.0; }
mos_color mos_oklch(double l, double c, double h, double a) { return mos_color_from_channels(l, c, h / 360, a); }
double mos_color_lightness(mos_color c) { return part(c, 24); }
double mos_color_chroma(mos_color c) { return part(c, 16); }
double mos_color_hue(mos_color c) { return part(c, 8) * 360; }
mos_color mos_color_covered(mos_color c, mos_color top) { // this one is the same
  double a1 = part(top, 0), a2 = part(c, 0) * (1 - a1), alpha = a1 + a2;
  if (alpha == 0) return 0;
  mos_color out = (mos_color)floor(alpha * 255 + 0.5);
  for (int shift = 8; shift < 32; shift += 8) out |= (mos_color)floor(((top >> shift & 255) * a1 + (c >> shift & 255) * a2) / alpha + 0.5) << shift;
  return out;
}
mos_color mos_color_mix(mos_color c, mos_color o, double x) {
  double m[4];
  for (int i = 0; i < 4; i++) m[i] = part(c, 24 - 8 * i) * (1 - x) + part(o, 24 - 8 * i) * x;
  return mos_color_from_channels(m[0], m[1], m[2], m[3]);
}
double mos_color_contrast(mos_color c, mos_color o) { return fabs(part(c, 24) - part(o, 24)) * 20 + 1; }

void mos_warned(const char *code, const char *message, const char *file, uint32_t line) { printf("%s: %s, at %s:%u\n", code, message, file ? file : "?", line); }

void (*fake_stopping)(const char *code);
// A stop frees nothing, and `exit` looks for leaks: what it says must not look like one, whatever the compiler still keeps of it.
static const char *volatile last_message;
void mos_stopped(const char *code, const char *message, size_t bytes, const char *file, uint32_t line, uint32_t turn) {
  last_message = message;
  if (fake_stopping) fake_stopping(code);
  printf("stopped: %s: %.*s", code, (int)bytes, message);
  if (file) printf(", at %s:%u", file, line);
  printf(" in turn %u\n", turn);
  fflush(stdout);
  exit(0);
}

// Turns ---------------------------------------------------------------------------------------------------------------

static mos_surroundings around = {800, 600, false, false, false, 0, true, 0, MOS_NO_CASE, true, true, false, false};

// Everything is as large as it says, or as what it is in without its padding.
static double number_of_prop(mos_node n, uint32_t prop) {
  value spare;
  const value *v = find_value(n, prop, &spare);
  return v && v->what == NUMBER ? v->as.number : 0;
}
static double length_of(mos_node n, uint32_t prop) {
  if (!nodes[n].parent) return prop == MOS_P_WIDTH ? around.window_width : around.window_height;
  value spare;
  const value *v = find_value(n, prop, &spare);
  if (v && v->what == EXTENT && v->tag == MOS_EXTENT_LENGTH) return v->as.number;
  bool wide = prop == MOS_P_WIDTH;
  mos_node in = nodes[n].parent;
  return length_of(in, prop) - number_of_prop(in, wide ? MOS_P_PAD_START : MOS_P_PAD_TOP) - number_of_prop(in, wide ? MOS_P_PAD_END : MOS_P_PAD_BOTTOM);
}

typedef struct {
  mos_node node;
  uint32_t watcher;
} resized;
static resized *found;
static uint32_t found_count, found_room;
static bool found_later; // some have another size once more, which is for the next frame
static void find_resized(mos_node n) {
  node *x = &nodes[n];
  bool listens = false;
  for (uint32_t i = 0; i < x->listeners; i++)
    for (uint32_t j = 0; j < x->listens[i].count; j++) listens |= x->listens[i].handlers[j].event == MOS_ON_RESIZE;
  x->watcher[0].width = x->watcher[0].height = listens;
  for (uint32_t i = listens ? 0 : 1; i <= x->watching; i++) {
    watcher *w = &x->watcher[i];
    mos_size size = {length_of(n, MOS_P_WIDTH), length_of(n, MOS_P_HEIGHT)};
    bool other = !w->knows || (w->width && size.width != w->told.width) || (w->height && size.height != w->told.height);
    if (other && w->sized) found_later = true;
    if (other && !w->sized) {
      w->sized = w->knows, w->knows = true;
      w->told = size;
      if (found_count == found_room) found = more(found, (found_room = found_room ? found_room * 2 : 16) * sizeof *found);
      found[found_count++] = (resized){n, i};
    }
  }
  for (uint32_t c = x->first; c; c = nodes[c].after) find_resized(c);
}

static bool call_all(mos_node n, uint32_t event, const void *data) {
  bool used = false;
  uint32_t listeners = nodes[n].listeners;
  for (uint32_t i = 0; i < listeners; i++) {
    listener l = nodes[n].listens[i];
    for (uint32_t j = 0; j < l.count; j++)
      if (l.handlers[j].event == event) used |= l.handlers[j].call(l.cx, data);
  }
  return used;
}

void fake_states(mos_node n, uint32_t holds) {
  node *x = at(n);
  bool any = false;
  for (uint32_t i = 0; i < x->asking; i++) {
    asker *a = &x->asker[i];
    uint32_t now = holds & a->wants;
    if (now != a->holds) a->holds = now, mos_state_changed(a->cx, now), any = true;
  }
  if (any) mos_settle();
}

static void draw_frame(void) {
  for (uint32_t i = 1; i < node_count; i++)
    for (uint32_t w = 0; w <= nodes[i].watching; w++) nodes[i].watcher[w].sized = false;
  for (int round = 0;; round++) {
    if (round == 100) mos_stop_text("turn.endless", "each layout or `mount` makes more to lay out", 0);
    for (uint32_t i = 1; i < node_count; i++) {
      if (!nodes[i].alive || !nodes[i].items) continue;
      node *x = &nodes[i];
      mos_range ranges[FAKE_RANGES] = {{0, 20}};
      uint32_t count = x->range_count ? x->range_count : 1;
      if (x->range_count) memcpy(ranges, x->ranges, sizeof ranges);
      for (uint32_t r = 0; r < count; r++) {
        if (ranges[r].from > x->total) ranges[r].from = x->total;
        if (ranges[r].to > x->total) ranges[r].to = x->total;
      }
      x->items(x->lister, ranges, count);
      mos_settle();
    }
    found_count = 0, found_later = false;
    for (uint32_t i = 1; i < node_count; i++)
      if (nodes[i].alive && !nodes[i].parent) find_resized(i);
    if (found_count) {
      for (uint32_t i = 0; i < found_count; i++) {
        watcher *w = &nodes[found[i].node].watcher[found[i].watcher];
        if (w->cx) mos_resized(w->cx, w->told);
      }
      for (uint32_t i = 0; i < found_count; i++) {
        mos_size size = nodes[found[i].node].watcher[0].told;
        if (!found[i].watcher) call_all(found[i].node, MOS_ON_RESIZE, &size);
      }
      mos_settle();
    } else if (!mos_mounted()) {
      return;
    }
  }
}

void fake_layout(void) {
  int frames = 0;
  do {
    if (frames++ == 100) mos_stop_text("turn.endless", "each frame is the reason for another one", 0);
    draw_frame();
  } while (found_later);
}

bool fake_send(mos_node n, uint32_t event, const void *data) {
  while (n) {
    node *x = at(n);
    if (is_disabled(n) && event != MOS_ON_HOVER) return false;
    bool listens = false;
    uint32_t parent = x->parent;
    for (uint32_t i = 0; i < x->listeners; i++)
      for (uint32_t j = 0; j < x->listens[i].count; j++) listens |= x->listens[i].handlers[j].event == event;
    bool used = call_all(n, event, data);
    if (listens && ((event != MOS_ON_WHEEL && event != MOS_ON_KEY && event != MOS_ON_SHORTCUT) || used)) {
      mos_settle();
      fake_layout();
      return true;
    }
    n = parent;
  }
  return false;
}

void fake_send_all(mos_node n, uint32_t event, const void *data) {
  // Who gets it is decided before the first turn.
  mos_node path[64];
  uint32_t count = 0;
  for (; n && count < 64; n = nodes[n].parent) path[count++] = n;
  for (uint32_t i = 0; i < count; i++) {
    if (!nodes[path[i]].alive) continue;
    call_all(path[i], event, data);
    mos_settle();
    fake_layout();
  }
}

void fake_wait(double ms) {
  double until = fake_time + ms;
  for (int round = 0;; round++) {
    if (round == 100) mos_stop_text("turn.endless", "no time passes", 0);
    waiting **p = &pending;
    double next = mos_wake_at();
    for (; *p; p = &(*p)->next) {
      if ((*p)->what == FRAME && (*p)->since + FRAME_TIME > fake_time) next = fmin(next, (*p)->since + FRAME_TIME);
      else if ((*p)->what != HTTP) break;
    }
    if (*p) {
      finish_one(p);
      continue;
    }
    if (!(next <= until)) break;
    if (next > fake_time) fake_time = next, round = 0;
    mos_wake(fake_time);
    fake_layout();
  }
  fake_time = until;
}

// Scripts -------------------------------------------------------------------------------------------------------------

static mos_node look_in(mos_node n, const char *what, int *skip) {
  static const uint8_t texts[] = {MOS_P_TEXT, MOS_P_LABEL, MOS_P_PLACEHOLDER, MOS_P_VALUE};
  for (int i = 0; i < 4; i++) {
    const char *want = what + (what[0] == '#');
    mos_str text = fake_text(n, what[0] == '#' ? MOS_P_ID : texts[i]);
    if (text && text->bytes == strlen(want) && memcmp(text->text, want, text->bytes) == 0 && (*skip)-- == 0) return n;
    if (what[0] == '#') break;
  }
  for (uint32_t c = nodes[n].first; c; c = nodes[c].after) {
    mos_node found = look_in(c, what, skip);
    if (found) return found;
  }
  return 0;
}

// The next word of a line, or what is in quotes.
static char *word(char **line) {
  char *p = *line, end = ' ';
  while (*p == ' ') p++;
  if (*p == '"') end = '"', p++;
  char *start = p;
  while (*p && *p != end) p++;
  if (*p) *p++ = 0;
  *line = p;
  return start;
}

static uint32_t number_of(const char *const *names, const char *name) {
  for (uint32_t i = 0; names[i]; i++)
    if (strcmp(names[i], name) == 0) return i;
  printf("there is no \"%s\"\n", name);
  exit(1);
}

static void print_counts(void) {
  printf("%u nodes; made %u, set %u, set as before %u, moved %u, removed %u\n", fake_nodes, (unsigned)fake_made, (unsigned)fake_set, (unsigned)fake_same, (unsigned)fake_moved,
    (unsigned)fake_removed);
  fake_made = fake_set = fake_same = fake_moved = fake_removed = 0;
}

static mos_node root;
static struct mos_frame *window;

static mos_node chosen(char **line) {
  char *what = word(line);
  int skip = 0;
  if (*what >= '1' && *what <= '9' && what[1] == '.') skip = *what - '1', what += 2; // `2."Delete"` is the second
  if (*what == '"') what++, what[strcspn(what, "\"")] = 0;
  mos_node n = look_in(root, what, &skip);
  if (!n) {
    printf("nothing has \"%s\"\n", what);
    exit(1);
  }
  return n;
}

static const char help[] =
  "tree                    prints the nodes, their texts and what was set\n"
  "styles                  prints the nodes with everything\n"
  "log on|off              prints every operation, or no longer\n"
  "counts                  prints how much was done since the last time\n"
  "click WHERE             WHERE is #id, or a text, label or value, or 2.TEXT for the second one that has it\n"
  "send EVENT WHERE        another event without data\n"
  "hover WHERE on|off\n"
  "type WHERE TEXT         changes a text field\n"
  "key WHERE enter|escape|up|down|left|right|TEXT\n"
  "wait MS                 lets time pass\n"
  "answer STATUS TEXT      finishes the oldest http request\n"
  "offline                 the same with an error\n"
  "resize WIDTH HEIGHT, dark on|off, theme NUMBER\n"
  "draw                    draws every canvas and arranges every custom layout\n";

static bool run_line(char *line) {
  char *what = word(&line);
  bool on = strcmp(line, "off") != 0;
  if (!*what || *what == '/') return true;
  printf("> %s %s\n", what, line);
  if (!strcmp(what, "help")) {
    printf("%s", help);
  } else if (!strcmp(what, "tree") || !strcmp(what, "styles")) {
    fake_tree(root, *what == 's');
  } else if (!strcmp(what, "log")) {
    fake_log = on;
  } else if (!strcmp(what, "counts")) {
    print_counts();
  } else if (!strcmp(what, "click")) {
    mos_node n = chosen(&line);
    mos_pointer pointer = {.position = {1, 1}, .view_size = {100, 20}, .clicks = 1};
    if (!fake_send(n, MOS_ON_CLICK, &pointer)) printf("  nobody listens\n");
  } else if (!strcmp(what, "send")) {
    uint32_t event = number_of(on_names, word(&line));
    if (!fake_send(chosen(&line), event, NULL)) printf("  nobody listens\n");
  } else if (!strcmp(what, "hover")) {
    mos_node n = chosen(&line);
    on = strcmp(word(&line), "off") != 0;
    if (!fake_send(n, MOS_ON_HOVER, &on)) printf("  nobody listens\n");
  } else if (!strcmp(what, "type")) {
    mos_node n = chosen(&line);
    char *text = word(&line);
    mos_str s = mos_str_utf8(text, strlen(text));
    if (!fake_send(n, MOS_ON_CHANGE, &s)) printf("  nobody listens\n");
    mos_str_drop(s);
  } else if (!strcmp(what, "key")) {
    mos_node n = chosen(&line);
    char *name = word(&line);
    mos_key key = {.text = MOS_EMPTY};
    static const char *const names[] = {"", "enter", "tab", "space", "escape", "backspace", "delete", "up", "down", "left", "right"};
    for (uint8_t i = 1; i < 11; i++)
      if (!strcmp(names[i], name)) key.named = i;
    if (!key.named) key.text = mos_str_utf8(name, strlen(name));
    if (!fake_send(n, MOS_ON_KEY, &key)) printf("  nobody uses it\n");
    mos_str_drop(key.text);
  } else if (!strcmp(what, "wait")) {
    fake_wait(atof(line));
  } else if (!strcmp(what, "answer") || !strcmp(what, "offline")) {
    waiting **p = &pending;
    while (*p && (*p)->what != HTTP) p = &(*p)->next;
    if (!*p) return printf("nobody waits for an answer\n"), false;
    mos_http_result r = {.tag = 1};
    if (*what == 'a') {
      int status = atoi(word(&line));
      mos_str body = mos_str_utf8(line, strlen(line));
      r.tag = 0, r.as.ok = (mos_response){status, mos_dict_new(0), mos_str_to_bytes(body), MOS_EMPTY, 0};
      mos_str_drop(body);
    }
    finish(p, &r);
  } else if (!strcmp(what, "resize") || !strcmp(what, "dark") || !strcmp(what, "theme")) {
    if (*what == 'r') around.window_width = atof(word(&line)), around.window_height = atof(word(&line));
    if (*what == 'd') around.dark = on, around.theme = on ? mos_program->dark_theme : mos_program->light_theme;
    if (*what == 't') around.theme = (uint16_t)atoi(line);
    mos_surroundings_set(window, &around);
    mos_settle();
    fake_layout();
  } else if (!strcmp(what, "draw")) {
    for (uint32_t i = 1; i < node_count; i++) {
      if (!nodes[i].alive) continue;
      mos_canvas canvas = {0};
      if (nodes[i].paint) printf("  canvas %u\n", i), nodes[i].paint(nodes[i].painter, &canvas, (mos_size){100, 100});
      if (nodes[i].arrange) {
        mos_children children = mos_children_new(0);
        for (uint32_t c = nodes[i].first; c; c = nodes[c].after) mos_children_push(&children, c);
        printf("  layout %u\n", i);
        mos_size size = nodes[i].arrange(nodes[i].arranger, children, (mos_limits){400, INFINITY});
        printf("  size "), out_number(size.width), printf(" "), out_number(size.height), printf("\n");
        mos_children_drop(children);
      }
    }
  } else {
    printf("there is no command \"%s\"\n", what);
    return false;
  }
  return true;
}

int mos_main(const mos_app *app, int argc, char **argv) {
  MOS_UNUSED(argc), MOS_UNUSED(argv);
  char line[1024];
  bool ok = true, opened = false;
  mos_start(app);
  around.theme = app->light_theme;
  while (ok) {
    char *read = fgets(line, sizeof line, stdin);
    if (read) line[strcspn(line, "\r\n")] = 0;
    if (!opened && !(read && (!strncmp(line, "log", 3) || line[0] == '/'))) {
      root = fake_window();
      window = mos_window_open(0, root, &around);
      mos_settle();
      fake_layout();
      opened = true;
    }
    if (!read) break;
    ok = run_line(line);
  }
  printf("> end\n");
  mos_window_closed(window);
  mos_end();
  if (pending) printf("an operation was not dropped\n"), ok = false;
  if (storage) mos_dict_drop(storage);
  if (files) mos_dict_drop(files);
  mos_str_drop_some(clipboard);
  fake_reset();
#if defined(MOS_COUNT_BLOCKS)
  if (mos_blocks) printf("%d blocks were not freed\n", (int)mos_blocks), ok = false;
#endif
  return !ok;
}
