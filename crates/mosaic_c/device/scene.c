// Nodes, what their styles come to, events, and the loop of the program.
#include "scene.h"

#include "mosaic/list.h"

static node **nodes;
static uint32_t node_count, node_room, spare; // `spare` is the first number that is free, and `next` of its place the one after it
static uint32_t root, pressed, dragged, moved;
uint32_t mcu_focus;
bool mcu_is_by_key;
static uint32_t wanted; // gets the focus before the next frame
static uint32_t in_front, before; // the last layer, and what had the focus before there was one
static struct mos_frame *window;
static mos_surroundings around;
box mcu_window;

node *mcu_node(uint32_t n) { return nodes[n]; }

void mcu_mark(uint32_t n, uint32_t flag, uint32_t below) {
  nodes[n]->flags |= flag;
  while ((n = nodes[n]->parent) && !(nodes[n]->flags & below)) nodes[n]->flags |= below;
}
void mcu_mark_all(uint32_t n) {
  mcu_mark(n, LOOK | SIZE, LOOK_BELOW | SIZE_BELOW);
  for (uint32_t c = nodes[n]->first; c; c = nodes[c]->next) mcu_mark_all(c);
}
bool mcu_is_apart(const node *n) { return n->kind == MOS_NODE_LAYER; }

uint32_t mcu_hash(const char *text, size_t bytes) { // FNV-1a
  uint32_t h = 2166136261u;
  while (bytes--) h = (h ^ (uint8_t)*text++) * 16777619u;
  return h;
}

// Styles --------------------------------------------------------------------------------------------------------------

static fx fixed(double x) { return x >= 100000 ? LIMITLESS : (fx)(x * 64 + (x < 0 ? -0.5 : 0.5)); }
static fx fixed_f32(float x) { return x >= 100000 ? LIMITLESS : (fx)(x * 64 + (x < 0 ? -0.5f : 0.5f)); }

// A limit that isn't a length is NaN, and the property that comes after it says what it is.
static fx limit(float x) { return x != x ? NONE : x > 0 ? fixed_f32(x) : 0; }
static void other_limit(fx *limit, value v) {
  if (v.tag == MOS_EXTENT_HUG) *limit = HUG;
  if (v.tag == MOS_EXTENT_PART) *limit = -1 - (fx)(v.as.f32 * 65536);
}

// A font in 32 bits: 6 for its place in mcu_fonts, 14 for the height of a line and 12 for the space between letters, both in 1/64 px.
static uint32_t pack_font(const mos_font *f) {
  const mcu_font *font = mcu_font_of(f);
  return (uint32_t)(font - mcu_fonts) << 26 | ((uint32_t)fixed(f->line) & 0x3FFF) << 12 | ((uint32_t)fixed(f->tracking) & 0xFFF);
}
static uint32_t pack_icon(const mos_icon *i) { return mcu_hash(i->path->text, i->path->bytes); }
static mos_color flat(const mos_paint *p) { // of a gradient only the first color
  if (p->tag == MOS_PAINT_SOLID) return p->as.solid;
  if (p->tag == MOS_PAINT_LINEAR) return ((mos_stop_at *)(void *)((mos_list *)p->as.linear.stops + 1))->color;
  return 0;
}

static void apply(look *l, uint32_t prop, value v) {
  bool is_large = false;
  if (v.from == MOS_TOKEN) {
    const mos_prop *token = &mos_program->themes[around.theme].tokens[v.as.u32];
    v.from = token->from, v.as.u32 = token->as.u32;
  }
  if (v.from == UNSET) return;
  if (v.from == MOS_LARGE) v.as.large = (void *)mos_program->constants[v.as.u32], is_large = true;
  switch (prop) {
#define EXTENT(of) l->of##_is = v.tag, l->of = v.tag == MOS_EXTENT_LENGTH ? fixed_f32(v.as.f32) : (fx)(v.as.f32 * 65536)
    case MOS_P_WIDTH: EXTENT(width); break;
    case MOS_P_HEIGHT: EXTENT(height); break;
    case MOS_P_MIN_WIDTH: l->min_width = limit(v.as.f32); break;
    case MOS_P_MAX_WIDTH: l->max_width = limit(v.as.f32); break;
    case MOS_P_MIN_HEIGHT: l->min_height = limit(v.as.f32); break;
    case MOS_P_MAX_HEIGHT: l->max_height = limit(v.as.f32); break;
    case MOS_P_MIN_WIDTH_SIZE: other_limit(&l->min_width, v); break;
    case MOS_P_MAX_WIDTH_SIZE: other_limit(&l->max_width, v); break;
    case MOS_P_MIN_HEIGHT_SIZE: other_limit(&l->min_height, v); break;
    case MOS_P_MAX_HEIGHT_SIZE: other_limit(&l->max_height, v); break;
    case MOS_P_FILL: l->fill = (int32_t)(v.as.f32 * 65536); break;
    case MOS_P_ALIGN_SELF: l->align_self = (uint8_t)v.as.u32; break;
    case MOS_P_OFFSET_X: l->x = fixed_f32(v.as.f32); break;
    case MOS_P_OFFSET_Y: l->y = fixed_f32(v.as.f32); break;
    case MOS_P_PAD_TOP: case MOS_P_PAD_END: case MOS_P_PAD_BOTTOM: case MOS_P_PAD_START:
      l->pad[prop - MOS_P_PAD_TOP] = (int16_t)fixed_f32(v.as.f32); break;
    case MOS_P_BORDER_TOP: case MOS_P_BORDER_END: case MOS_P_BORDER_BOTTOM: case MOS_P_BORDER_START:
      l->border[prop - MOS_P_BORDER_TOP] = (int16_t)fixed_f32(v.as.f32); break;
    case MOS_P_GAP: l->gap = (int16_t)fixed_f32(v.as.f32); break;
    case MOS_P_LINE_GAP: l->line_gap = (int16_t)fixed_f32(v.as.f32); break;
    case MOS_P_ALIGN: l->align = (uint8_t)v.as.u32; break;
    case MOS_P_JUSTIFY: l->justify = (uint8_t)v.as.u32; break;
    case MOS_P_AXIS: l->axis = (uint8_t)v.as.u32; break;
    case MOS_P_CLIP: l->clip = (uint8_t)v.as.u32; break;
    case MOS_P_OVERFLOW: l->overflow = (uint8_t)v.as.u32; break;
    case MOS_P_MAX_LINES: l->max_lines = (uint16_t)v.as.i32; break;
    case MOS_P_ANCHOR: l->anchor = (uint8_t)v.as.u32; break;
    case MOS_P_COLUMNS:
      if (v.tag == MOS_TRACKS_COUNT) l->columns = (int16_t)v.as.i32;
      else l->column_min = (int16_t)fixed_f32(v.as.f32);
      break;
    case MOS_P_VALUE: if (v.as.text && v.as.text->bytes) l->text = v.as.text, l->paint.has_value = true; break;
    case MOS_P_PLACEHOLDER: if (!l->text) l->text = v.as.text; break; // stands before `value`, which has a color of its own
    case MOS_P_TEXT: l->text = v.as.text; break;
    case MOS_P_FONT: {
      uint32_t font = is_large ? pack_font(v.as.large) : v.as.u32;
      l->font = &mcu_fonts[font >> 26], l->line = font >> 12 & 0x3FFF, l->tracking = (int16_t)((int32_t)(font << 20) >> 20);
      break;
    }
    case MOS_P_DATA: l->icon = is_large ? pack_icon(v.as.large) : v.as.u32; break;
    case MOS_P_BACKGROUND: l->paint.background = is_large ? flat(v.as.large) : v.as.u32; break;
    case MOS_P_BORDER_TOP_COLOR: l->paint.border[TOP] = v.as.u32; break;
    case MOS_P_BORDER_END_COLOR: l->paint.border[END] = v.as.u32; break;
    case MOS_P_BORDER_BOTTOM_COLOR: l->paint.border[BOTTOM] = v.as.u32; break;
    case MOS_P_BORDER_START_COLOR: l->paint.border[START] = v.as.u32; break;
    case MOS_P_RADIUS_TOP_START: case MOS_P_RADIUS_TOP_END: case MOS_P_RADIUS_BOTTOM_END: case MOS_P_RADIUS_BOTTOM_START:
      l->paint.radius[prop - MOS_P_RADIUS_TOP_START] = v.as.f32 > 255 ? 255 : (uint8_t)(v.as.f32 + 0.5f); break;
    case MOS_P_SHADOW: l->paint.shadow = v.as.large; break;
    case MOS_P_OPACITY: l->paint.opacity = (uint8_t)(v.as.f32 * 255 + 0.5f); break;
    case MOS_P_COLOR: l->paint.color = v.as.u32; break;
    case MOS_P_SCRIM: l->paint.scrim = is_large ? flat(v.as.large) : v.as.u32; break;
    case MOS_P_TEXT_ALIGN: l->paint.text_align = (uint8_t)v.as.u32; break;
    case MOS_P_DISABLED: l->paint.disabled |= v.as.u32 != 0; break;
    case MOS_P_CHECKED: l->paint.checked = v.as.u32 == MOS_TRISTATE_ON; break;
    case MOS_P_SELECTED: l->paint.selected = v.as.u32 != 0; break;
    case MOS_P_FOCUSABLE: l->paint.focusable = v.as.u32 != 0; break;
    case MOS_P_FOCUS_RING: l->paint.ring = v.as.u32 & 255 ? v.as.u32 : UNSEEN; break;
    case MOS_P_READ_ONLY: l->paint.read_only = v.as.u32 != 0; break;
    case MOS_P_MODAL: l->paint.modal = v.as.u32 != 0; break;
    case MOS_P_MULTILINE: l->paint.multiline = v.as.u32 != 0; break;
    default: break;
  }
}

static void apply_all(look *l, const layer *of, const mos_prop *p, uint32_t count) {
  for (; count--; p++) {
    if (p->from == MOS_SLOT) apply(l, p->prop, of->slots[p->as.u32]);
    else apply(l, p->prop, (value){p->from, p->tag, {.u32 = p->as.u32}});
  }
}

static bool is_within(uint32_t n, uint32_t outer) {
  for (; n; n = nodes[n]->parent) {
    if (n == outer) return true;
  }
  return false;
}
// Whether something has the focus, or a view in it does.
static bool holds_focus(uint32_t n) { return is_within(mcu_focus, n); }

// Whether a condition holds, and the place after it.
static const mos_cond *holds(const mos_cond *c, const layer *of, const node *n, uint32_t number, const look *l, bool *is) {
  const mos_cond *next = c + 1;
  switch (c->what) {
    case MOS_WHEN_INTERACTION:
      *is = c->which == MOS_IS_PRESSED ? (n->flags & PRESSED) != 0 : c->which == MOS_IS_FOCUSED ? holds_focus(number)
          : c->which == MOS_IS_FOCUS_VISIBLE ? mcu_focus == number && (mcu_is_by_key || n->kind == MOS_NODE_TEXT_INPUT)
          : c->which == MOS_IS_DISABLED ? l->paint.disabled : c->which == MOS_IS_CHECKED ? l->paint.checked
          : c->which == MOS_IS_SELECTED ? l->paint.selected : false; // nothing hovers under a finger
      break;
    case MOS_WHEN_DARK: *is = around.dark; break;
    case MOS_WHEN_REDUCED_MOTION: *is = true; break;
    case MOS_WHEN_SELF_WIDTH: *is = n->w >= fixed_f32(c->from) && n->w < fixed_f32(c->below); break;
    case MOS_WHEN_WINDOW_WIDTH: *is = mcu_window.x1 >= c->from && mcu_window.x1 < c->below; break;
    case MOS_WHEN_SLOT: *is = of->slots[c->which].from == MOS_CONST && of->slots[c->which].as.u32; break;
    case MOS_WHEN_NOT: next = holds(next, of, n, number, l, is), *is = !*is; break;
    case MOS_WHEN_ALL: case MOS_WHEN_ANY: {
      bool all = c->what == MOS_WHEN_ALL, so_far = all;
      for (uint32_t i = c->which; i--;) {
        bool one;
        next = holds(next, of, n, number, l, &one);
        so_far = all ? so_far && one : so_far || one;
      }
      *is = so_far;
      break;
    }
    default: *is = false; break;
  }
  return next;
}

// What children have from their parent.
static void inherit(look *l, const look *from) {
  l->font = from->font, l->line = from->line, l->tracking = from->tracking;
  l->paint.color = from->paint.color, l->paint.text_align = from->paint.text_align, l->paint.disabled = from->paint.disabled;
}
static bool inherits_same(const look *a, const look *b) {
  return a->font == b->font && a->line == b->line && a->tracking == b->tracking && a->paint.color == b->paint.color &&
         a->paint.text_align == b->paint.text_align && a->paint.disabled == b->paint.disabled;
}

static void find_look(uint32_t number) {
  node *n = nodes[number];
  look l;
  memset(&l, 0, sizeof l); // also what is between the fields, because looks are compared as bytes
  l.min_width = l.max_width = l.min_height = l.max_height = NONE, l.align = l.align_self = ANY, l.columns = 1, l.paint.opacity = 255;
  if (n->parent) {
    inherit(&l, &nodes[n->parent]->look);
  } else {
    if (mos_program->font_token) apply(&l, MOS_P_FONT, (value){MOS_TOKEN, 0, {.u32 = mos_program->font_token - 1u}});
    if (mos_program->color_token) apply(&l, MOS_P_COLOR, (value){MOS_TOKEN, 0, {.u32 = mos_program->color_token - 1u}});
    if (mos_program->focus_token) apply(&l, MOS_P_FOCUS_RING, (value){MOS_TOKEN, 0, {.u32 = mos_program->focus_token - 1u}});
  }
  // Conditions may ask for these, also for ones that a later layer sets.
  for (const layer *a = n->layers; a; a = a->next) {
    for (uint32_t i = 0; i < a->style->prop_count; i++) {
      const mos_prop *p = &a->style->props[i];
      if (p->prop == MOS_P_DISABLED || p->prop == MOS_P_CHECKED || p->prop == MOS_P_SELECTED) apply_all(&l, a, p, 1);
    }
  }
  for (const layer *a = n->layers; a; a = a->next) {
    apply_all(&l, a, a->style->props, a->style->prop_count);
    for (uint32_t i = 0; i < a->style->rule_count; i++) {
      const mos_rule *rule = &a->style->rules[i];
      bool is;
      holds(rule->cond, a, n, number, &l, &is);
      if (is) apply_all(&l, a, rule->props, rule->count);
    }
  }
  if (memcmp(&n->look, &l, offsetof(look, paint))) mcu_mark(number, SIZE, SIZE_BELOW);
  if (memcmp(&n->look, &l, sizeof l)) n->flags |= REPAINT;
  bool same = inherits_same(&n->look, &l);
  n->look = l;
  if (!same) {
    for (uint32_t c = n->first; c; c = nodes[c]->next) nodes[c]->flags |= LOOK;
    n->flags |= LOOK_BELOW;
  }
}
static void find_looks(uint32_t number) {
  node *n = nodes[number];
  if (n->flags & LOOK) find_look(number);
  if (n->flags & LOOK_BELOW) {
    for (uint32_t c = n->first; c; c = nodes[c]->next) find_looks(c);
  }
  n->flags &= (uint16_t)~(LOOK | LOOK_BELOW);
}

// Nodes ---------------------------------------------------------------------------------------------------------------

static const mos_type shadow_layer = {sizeof(mos_shadow_layer), NULL, NULL};
static void drop_value(value *v) {
  if (v->from == TEXT) mos_str_drop(v->as.text);
  if (v->from == COPY) {
    mos_list *layers = (mos_list *)((mos_shadow *)v->as.large)->layers;
    if (layers && mos_left(layers)) mos_list_free(layers, &shadow_layer);
    mos_free(v->as.large, sizeof(mos_shadow));
  }
}

static uint32_t new_node(uint32_t kind) {
  uint32_t n = spare;
  if (n) {
    spare = nodes[n]->next;
    memset(nodes[n], 0, sizeof(node));
  } else {
    if (node_count == node_room) {
      uint32_t room = node_room ? node_room + node_room / 2 : 16;
      nodes = nodes ? mos_realloc(nodes, node_room * sizeof *nodes, room * sizeof *nodes) : mos_alloc(room * sizeof *nodes);
      node_room = room;
    }
    if (!node_count) nodes[node_count++] = NULL; // 0 is none
    n = node_count++;
    nodes[n] = memset(mos_alloc(sizeof(node)), 0, sizeof(node));
  }
  nodes[n]->kind = (uint8_t)kind;
  return n;
}

static void take_out(uint32_t n) {
  node *x = nodes[n], *p = nodes[x->parent];
  if (x->prev) nodes[x->prev]->next = x->next;
  else p->first = x->next;
  if (x->next) nodes[x->next]->prev = x->prev;
  else p->last = x->prev;
}
static void put_in(uint32_t n, uint32_t parent, uint32_t before) {
  node *x = nodes[n], *p = nodes[parent];
  x->parent = (uint16_t)parent, x->next = (uint16_t)before, x->prev = before ? nodes[before]->prev : p->last;
  if (x->prev) nodes[x->prev]->next = (uint16_t)n;
  else p->first = (uint16_t)n;
  if (before) nodes[before]->prev = (uint16_t)n;
  else p->last = (uint16_t)n;
  mcu_mark(n, LOOK | SIZE, LOOK_BELOW | SIZE_BELOW);
}

uint32_t mos_node_layer(mos_node n, mos_style *style) {
  layer *a = mos_alloc(sizeof *a + style->slot_count * sizeof(value)), **at = &nodes[n]->layers;
  a->style = style, a->next = NULL;
  for (uint32_t i = 0; i < style->slot_count; i++) a->slots[i] = (value){UNSET, 0, {0}};
  uint32_t number = 0;
  for (; *at; at = &(*at)->next) number++;
  *at = a;
  mcu_mark(n, LOOK, LOOK_BELOW);
  return number;
}
mos_node mos_node_new(mos_node parent, mos_node before, uint32_t kind, mos_style *style) {
  uint32_t n = new_node(kind);
  if (style) mos_node_layer(n, style);
  put_in(n, parent, before);
  return n;
}
void mos_node_move(mos_node n, mos_node before) {
  uint32_t parent = nodes[n]->parent;
  take_out(n), put_in(n, parent, before);
}

typedef struct watcher {
  struct watcher *next;
  uint32_t node;
  void *cx; // or null for the `resize` handlers of the node
  bool width, height;
  fx w, h;
} watcher;
static watcher *watchers;

typedef struct asker { // for `self.pressed` and the like
  struct asker *next;
  uint32_t node;
  void *cx;
  uint32_t wants, holds;
} asker;
static asker *askers;

// What looks otherwise with the focus: this, and everything around it.
static void mark_focus(uint32_t n) {
  if (n) mcu_mark(n, REPAINT, 0);
  for (; n; n = nodes[n]->parent) mcu_mark(n, LOOK, LOOK_BELOW);
}

static void forget(uint32_t n) {
  node *x = nodes[n];
  for (uint32_t c = x->first, next; c; c = next) next = nodes[c]->next, forget(c);
  mcu_damage(x->shown);
  for (layer *a = x->layers, *next; a; a = next) {
    next = a->next;
    for (uint32_t i = 0; i < a->style->slot_count; i++) drop_value(&a->slots[i]);
    mos_free(a, sizeof *a + a->style->slot_count * sizeof(value));
  }
  for (ears *e = x->ears, *next; e; e = next) next = e->next, mos_free(e, sizeof *e);
  if (x->arranger) mos_free(x->arranger, sizeof(arranger));
  for (watcher **at = &watchers, *w; (w = *at);) {
    if (w->node == n) *at = w->next, mos_free(w, sizeof *w);
    else at = &w->next;
  }
  for (asker **at = &askers, *a; (a = *at);) {
    if (a->node == n) *at = a->next, mos_free(a, sizeof *a);
    else at = &a->next;
  }
  if (mcu_focus == n) {
    mark_focus(n);
    mcu_focus = 0;
  }
  if (wanted == n) wanted = 0;
  if (before == n) before = 0;
  if (pressed == n) pressed = 0;
  if (dragged == n) dragged = 0;
  if (moved == n) moved = 0;
  x->ears = NULL, x->next = (uint16_t)spare, spare = n;
}
void mos_node_remove(mos_node n) {
  mcu_mark(n, 0, SIZE_BELOW);
  nodes[nodes[n]->parent]->flags |= SIZE;
  take_out(n), forget(n);
}

static void set(uint32_t n, uint32_t slot, value v) {
  layer *a = nodes[n]->layers;
  for (uint32_t i = slot >> 8; i--;) a = a->next;
  value *at = &a->slots[slot & 255];
  bool same = at->from == v.from && at->tag == v.tag;
  if (v.from == TEXT) same = same && mos_str_eq(at->as.text, v.as.text);
  else if (v.from == COPY) same = same && ((mos_shadow *)at->as.large)->layers == ((mos_shadow *)v.as.large)->layers;
  else same = same && at->as.u32 == v.as.u32;
  if (same) {
    drop_value(&v);
    return;
  }
  drop_value(at);
  *at = v;
  // A text or a copy can lie where another one was, for example after two changes before a frame.
  mcu_mark(n, v.from == COPY || v.from == TEXT ? LOOK | REPAINT : LOOK, LOOK_BELOW);
  if (v.from == TEXT) mcu_mark(n, SIZE, SIZE_BELOW);
}
void mos_set_f32(mos_node n, uint32_t slot, double x) { set(n, slot, (value){MOS_CONST, 0, {.f32 = (float)x}}); }
void mos_set_i32(mos_node n, uint32_t slot, int32_t x) { set(n, slot, (value){MOS_CONST, 0, {.i32 = x}}); }
void mos_set_bool(mos_node n, uint32_t slot, bool x) { set(n, slot, (value){MOS_CONST, 0, {.u32 = x}}); }
void mos_set_enum(mos_node n, uint32_t slot, uint32_t x) { set(n, slot, (value){MOS_CONST, 0, {.u32 = x}}); }
void mos_set_color(mos_node n, uint32_t slot, mos_color x) { set(n, slot, (value){MOS_CONST, 0, {.u32 = x}}); }
void mos_set_token(mos_node n, uint32_t slot, uint32_t x) { set(n, slot, (value){MOS_TOKEN, MOS_EXTENT_LENGTH, {.u32 = x}}); }
void mos_set_unset(mos_node n, uint32_t slot) { set(n, slot, (value){UNSET, 0, {0}}); }
void mos_set_extent(mos_node n, uint32_t slot, mos_extent x) { set(n, slot, (value){MOS_CONST, x.tag, {.f32 = x.tag >= MOS_EXTENT_WEIGHT ? (float)x.value : 0}}); }
void mos_set_str(mos_node n, uint32_t slot, mos_str x) { set(n, slot, x ? (value){TEXT, 0, {.text = x}} : (value){UNSET, 0, {0}}); }
void mos_set_font(mos_node n, uint32_t slot, const mos_font *x) { set(n, slot, (value){MOS_CONST, 0, {.u32 = pack_font(x)}}); }
void mos_set_icon(mos_node n, uint32_t slot, const mos_icon *x) { set(n, slot, (value){MOS_CONST, 0, {.u32 = pack_icon(x)}}); }
void mos_set_paint(mos_node n, uint32_t slot, const mos_paint *x) { set(n, slot, (value){MOS_CONST, 0, {.u32 = flat(x)}}); }
void mos_set_tracks(mos_node n, uint32_t slot, const mos_tracks *x) {
  if (x->tag == MOS_TRACKS_COUNT) set(n, slot, (value){MOS_CONST, x->tag, {.i32 = x->as.count}});
  else if (x->tag != MOS_TRACKS_LIST) set(n, slot, (value){MOS_CONST, x->tag, {.f32 = (float)x->as.fit.min}});
}
void mos_set_shadow(mos_node n, uint32_t slot, const mos_shadow *x) {
  mos_shadow *copy = mos_alloc(sizeof *copy);
  *copy = *x;
  if (x->layers) mos_keep(x->layers);
  set(n, slot, (value){COPY, 0, {.large = copy}});
}
// Nothing moves by itself here: what is animated is at its end at once.
void mos_set_motion(mos_node n, uint32_t slot, const mos_motion *x) { MOS_UNUSED(n), MOS_UNUSED(slot), MOS_UNUSED(x); }
void mos_set_motions(mos_node n, uint32_t slot, const mos_motions *x) { MOS_UNUSED(n), MOS_UNUSED(slot), MOS_UNUSED(x); }
void mos_set_transition(mos_node n, uint32_t slot, const mos_transition *x) { MOS_UNUSED(n), MOS_UNUSED(slot), MOS_UNUSED(x); }

static void watch(uint32_t n, void *cx, bool width, bool height) {
  watcher *w = mos_alloc(sizeof *w), **at = &watchers;
  while (*at) at = &(*at)->next;
  *w = (watcher){NULL, n, cx, width, height, -1, -1}, *at = w;
}
void mos_node_on(mos_node n, const mos_handler *handlers, uint32_t count, void *cx) {
  ears *e = mos_alloc(sizeof *e), **at = &nodes[n]->ears;
  while (*at) at = &(*at)->next;
  *e = (ears){NULL, handlers, count, cx}, *at = e;
  for (uint32_t i = 0; i < count; i++) {
    if (handlers[i].event == MOS_ON_RESIZE) watch(n, NULL, true, true);
  }
}
void mos_node_gesture(mos_node n, const mos_handler *handlers, uint32_t count, void *cx) { mos_node_on(n, handlers, count, cx); }
void mos_node_watch_size(mos_node n, void *cx, bool width, bool height, const mos_size *knows) { MOS_UNUSED(knows), watch(n, cx, width, height); }
void mos_node_watch_state(mos_node n, void *cx, uint32_t wants, uint32_t holds) {
  asker *a = mos_alloc(sizeof *a), **at = &askers;
  while (*at) at = &(*at)->next;
  *a = (asker){NULL, n, cx, wants, holds}, *at = a;
}
void mos_node_arrange(mos_node n, mos_size (*arrange)(void *cx, mos_children children, mos_limits limits), void *cx) {
  if (!nodes[n]->arranger) nodes[n]->arranger = mos_alloc(sizeof(arranger));
  *nodes[n]->arranger = (arranger){arrange, cx};
}
void mos_node_rearrange(mos_node n) { mcu_mark(n, SIZE, SIZE_BELOW); }
void mos_node_theme(mos_node n, uint32_t theme) { MOS_UNUSED(n), MOS_UNUSED(theme); } // one theme for everything

// Events --------------------------------------------------------------------------------------------------------------

static bool hears(uint32_t n, uint32_t event) {
  for (const ears *e = nodes[n]->ears; e; e = e->next) {
    for (uint32_t i = 0; i < e->count; i++) {
      if (e->on[i].event == event) return true;
    }
  }
  return false;
}
// All handlers of a node, in one turn.
static void send(uint32_t n, uint32_t event, const void *data) {
  if (!hears(n, event)) return;
  mos_handles();
  for (const ears *e = nodes[n]->ears; e; e = e->next) {
    for (uint32_t i = 0; i < e->count; i++) {
      if (e->on[i].event == event) e->on[i].call(e->cx, data);
    }
  }
  mos_settle();
}

// Tells the components that ask for it what is done in their root views now, in one turn. Nothing hovers under a finger.
static bool tell_states(void) {
  bool any = false;
  for (asker *a = askers; a; a = a->next) {
    uint32_t holds = (uint32_t)is_within(pressed, a->node) << MOS_IS_PRESSED | (uint32_t)holds_focus(a->node) << MOS_IS_FOCUSED;
    holds &= a->wants;
    if (holds == a->holds) continue;
    a->holds = holds, any = true;
    mos_state_changed(a->cx, holds);
  }
  if (any) mos_settle();
  return any;
}

static bool is_in(box b, int x, int y) { return x >= b.x0 && x < b.x1 && y >= b.y0 && y < b.y1; }
static uint32_t deepest(uint32_t n, int x, int y) {
  const node *of = nodes[n];
  if ((of->kind == MOS_NODE_SCROLL || of->look.clip) && !is_in(of->shown, x, y)) return 0;
  for (uint32_t c = of->last; c; c = nodes[c]->prev) {
    if (mcu_is_apart(nodes[c])) continue;
    uint32_t found = deepest(c, x, y);
    if (found) return found;
  }
  return is_in(of->shown, x, y) ? n : 0;
}

static uint16_t layers[8]; // the ones that are open, the last on top
static int layer_count;

// Views around it hear of it too, but not if the focus only moves inside of them.
static void move_focus(uint32_t to) {
  uint32_t from = mcu_focus, left[24], entered[24], left_count = 0, entered_count = 0;
  if (to == from) return;
  for (uint32_t n = to; n && entered_count < 24; n = nodes[n]->parent) {
    if (!holds_focus(n)) entered[entered_count++] = n;
  }
  mcu_focus = to;
  for (uint32_t n = from; n && left_count < 24; n = nodes[n]->parent) {
    if (!holds_focus(n)) left[left_count++] = n;
  }
  mark_focus(from), mark_focus(to);
  tell_states();
  for (uint32_t i = 0; i < left_count; i++) send(left[i], MOS_ON_BLUR, NULL);
  for (uint32_t i = 0; i < entered_count && mcu_focus == to; i++) send(entered[i], MOS_ON_FOCUS, NULL);
}

static void release(void) {
  if (pressed) nodes[pressed]->flags &= (uint16_t)~PRESSED, mcu_mark(pressed, LOOK, LOOK_BELOW);
  pressed = 0;
}
static void drag(uint8_t phase, board_touch t, board_touch from, board_touch before) {
  const node *n = nodes[dragged];
  mos_drag d = {.phase = phase, .start = {from.x - n->shown.x0, from.y - n->shown.y0}, .position = {t.x - n->shown.x0, t.y - n->shown.y0},
                .offset = {t.x - from.x, t.y - from.y}, .delta = {t.x - before.x, t.y - before.y},
                .size = {n->shown.x1 - n->shown.x0, n->shown.y1 - n->shown.y0}};
  send(dragged, MOS_ON_DRAG, &d);
}
static void scroll(uint32_t n, int by) {
  node *x = nodes[n];
  fx to = x->scrolled - FX(by), last = x->content - x->h;
  if (to > last) to = last;
  if (to < 0) to = 0;
  if (to == x->scrolled) return;
  x->scrolled = to, x->flags |= REPAINT;
}

static void touched(board_touch t) {
  static board_touch first, before;
  static bool is_scrolling;
  mos_pointer pointer = {.position = {t.x, t.y}, .window_position = {t.x, t.y}, .kind = 1, .clicks = 1};
  if (t.what == MCU_DOWN) {
    if (mcu_is_by_key) mark_focus(mcu_focus);
    mcu_is_by_key = false;
    first = before = t, is_scrolling = false, moved = dragged = 0;
    uint32_t n = 0;
    if (layer_count) {
      n = deepest(layers[layer_count - 1], t.x, t.y);
      if (!n && hears(layers[layer_count - 1], MOS_ON_DISMISS)) {
        send(layers[layer_count - 1], MOS_ON_DISMISS, NULL);
        return;
      }
    }
    if (!n) n = deepest(root, t.x, t.y);
    uint32_t input = 0, path[32], depth = 0;
    for (; n && depth < 32; n = nodes[n]->parent) path[depth++] = n;
    for (uint32_t i = 0; i < depth; i++) {
      node *x = nodes[path[i]];
      if (x->kind == MOS_NODE_TEXT_INPUT) input = path[i];
      if (x->kind == MOS_NODE_SCROLL && !moved) moved = path[i];
      if (x->look.paint.disabled) continue;
      if (!pressed && hears(path[i], MOS_ON_CLICK)) pressed = path[i];
      if (!dragged && hears(path[i], MOS_ON_DRAG)) dragged = path[i];
    }
    if (pressed) nodes[pressed]->flags |= PRESSED, mcu_mark(pressed, LOOK, LOOK_BELOW);
    if (!input) move_focus(0);
    else move_focus(input);
    tell_states();
    for (uint32_t i = 0; i < depth; i++) send(path[i], MOS_ON_POINTER_DOWN, &pointer);
    if (dragged) drag(0, t, first, before);
  } else if (t.what == MCU_MOVE) {
    if (dragged) {
      drag(1, t, first, before);
    } else if (moved) {
      if (!is_scrolling && abs(t.y - first.y) >= 8) is_scrolling = true, release(), tell_states();
      if (is_scrolling) scroll(moved, t.y - before.y);
    }
    before = t;
  } else {
    uint32_t n = pressed;
    release();
    tell_states();
    if (dragged) drag(2, t, first, before), dragged = 0;
    if (n) send(n, MOS_ON_POINTER_UP, &pointer);
    if (n && nodes[n]->flags & PLACED && is_in(nodes[n]->shown, t.x, t.y)) send(n, MOS_ON_CLICK, &pointer);
  }
}

// Keys ----------------------------------------------------------------------------------------------------------------

static bool can_focus(uint32_t n) {
  const node *x = nodes[n];
  return x->flags & PLACED && !x->look.paint.disabled && (x->kind == MOS_NODE_TEXT_INPUT || x->look.paint.focusable || hears(n, MOS_ON_CLICK));
}
typedef struct stops { uint32_t first, last, before, after; bool is_past; } stops; // `before` and `after` what has the focus
static void find_stops(uint32_t n, stops *s) {
  if (n == mcu_focus) {
    s->is_past = true;
  } else if (can_focus(n)) {
    if (!s->first) s->first = n;
    if (!s->is_past) s->before = n;
    else if (!s->after) s->after = n;
    s->last = n;
  }
  for (uint32_t c = nodes[n]->first; c; c = nodes[c]->next) {
    if (!mcu_is_apart(nodes[c])) find_stops(c, s);
  }
}
// Scrolls until it can be seen.
static void uncover(uint32_t n) {
  int y0 = nodes[n]->shown.y0 - 6, y1 = nodes[n]->shown.y1 + 6;
  for (uint32_t p = nodes[n]->parent; p; p = nodes[p]->parent) {
    if (nodes[p]->kind != MOS_NODE_SCROLL) continue;
    box in = nodes[p]->shown;
    fx before = nodes[p]->scrolled;
    if (y0 < in.y0) scroll(p, in.y0 - y0);
    else if (y1 > in.y1) scroll(p, y1 - y0 > in.y1 - in.y0 ? in.y0 - y0 : in.y1 - y1);
    int by = FX_ROUND(before - nodes[p]->scrolled);
    y0 += by, y1 += by;
  }
}
static uint32_t scroll_in(uint32_t n) {
  if (nodes[n]->kind == MOS_NODE_SCROLL && nodes[n]->content > nodes[n]->h) return n;
  for (uint32_t c = nodes[n]->first; c; c = nodes[c]->next) {
    uint32_t found = mcu_is_apart(nodes[c]) ? 0 : scroll_in(c);
    if (found) return found;
  }
  return 0;
}

// Tells a text field that it has one letter more, or without `c` one less. The cursor is always at its end.
static void edit(uint32_t n, mos_char c) {
  const look *l = &nodes[n]->look;
  const char *old = l->paint.has_value ? l->text->text : "";
  uint32_t bytes = l->paint.has_value ? l->text->bytes : 0;
  if (l->paint.read_only || (!c && !bytes)) return;
  mos_str more = c ? mos_str_of_char(c) : NULL;
  if (!c) do bytes--; while (bytes && ((uint8_t)old[bytes] & 0xC0) == 0x80);
  uint32_t added = c ? more->bytes : 0;
  char *text = mos_alloc(bytes + added + 1);
  memcpy(text, old, bytes);
  if (c) memcpy(text + bytes, more->text, added), mos_str_drop(more);
  mos_str new = mos_str_utf8(text, bytes + added);
  mos_free(text, bytes + added + 1);
  send(n, MOS_ON_CHANGE, &new);
  mos_str_drop(new);
}

// First for the views around the focus, from the inside out, until one uses the key.
static bool offer(uint32_t from, uint32_t code) {
  uint8_t named = code == MCU_ENTER ? MOS_KEY_ENTER : code == MCU_NEXT || code == MCU_BEFORE ? MOS_KEY_TAB : code == MCU_ESCAPE ? MOS_KEY_ESCAPE
      : code == MCU_BACKSPACE ? MOS_KEY_BACKSPACE : code == MCU_DELETE ? MOS_KEY_DELETE : code == ' ' ? MOS_KEY_SPACE
      : code >= MCU_KEY_UP && code <= MCU_KEY_RIGHT ? (uint8_t)(MOS_KEY_UP + code - MCU_KEY_UP) : MOS_KEY_CHARACTER;
  bool types = named == MOS_KEY_CHARACTER || named == MOS_KEY_SPACE, is_used = false;
  mos_str text = types ? mos_str_of_char(code) : mos_str_ascii("", 0);
  mos_key key = {.named = named, .text = text, .modifiers = {.shift = code == MCU_BEFORE}, .base = text};
  while (from && !hears(from, MOS_ON_KEY)) from = nodes[from]->parent;
  if (from && !nodes[from]->look.paint.disabled) {
    mos_handles();
    for (uint32_t n = from; n && !is_used; n = nodes[n]->parent) {
      for (const ears *e = nodes[n]->ears; e && !is_used; e = e->next) {
        for (uint32_t i = 0; i < e->count && !is_used; i++) is_used = e->on[i].event == MOS_ON_KEY && e->on[i].call(e->cx, &key);
      }
    }
    mos_settle();
  }
  mos_str_drop(text);
  return is_used;
}

static void typed(uint32_t code) {
  uint32_t within = layer_count ? layers[layer_count - 1] : root;
  // Without a focus, keys are for the outermost view of the program.
  if (offer(mcu_focus ? mcu_focus : within == root && nodes[root]->first ? nodes[root]->first : within, code)) return;
  uint32_t n = mcu_focus;
  const node *x = n ? nodes[n] : NULL;
  bool is_field = x && x->kind == MOS_NODE_TEXT_INPUT;
  if (code == MCU_NEXT || code == MCU_BEFORE) {
    stops s = {0, 0, 0, 0, false};
    find_stops(within, &s);
    uint32_t to = code == MCU_NEXT ? s.after ? s.after : s.first : s.is_past && s.before ? s.before : s.last;
    mcu_is_by_key = true;
    mark_focus(n);
    if (to) uncover(to), move_focus(to);
  } else if (code == MCU_ESCAPE) {
    send(within, MOS_ON_DISMISS, NULL);
  } else if (is_field && code == MCU_ENTER && !x->look.paint.multiline) {
    send(n, MOS_ON_SUBMIT, NULL);
  } else if (is_field && ((code >= ' ' && code != MCU_DELETE) || code == MCU_ENTER || code == MCU_BACKSPACE)) {
    edit(n, code == MCU_BACKSPACE ? 0 : code == MCU_ENTER ? '\n' : code);
  } else if (n && (code == MCU_ENTER || code == ' ') && !x->look.paint.disabled) {
    mos_point middle = {(x->shown.x0 + x->shown.x1) / 2, (x->shown.y0 + x->shown.y1) / 2};
    mos_pointer pointer = {.position = middle, .window_position = middle, .clicks = 1};
    send(n, MOS_ON_CLICK, &pointer);
  } else if (code == MCU_KEY_UP || code == MCU_KEY_DOWN) {
    while (n && nodes[n]->kind != MOS_NODE_SCROLL) n = nodes[n]->parent;
    if (n || (n = scroll_in(within))) scroll(n, code == MCU_KEY_UP ? 40 : -40);
  }
}

// `focus.to` finds the first text field here, whatever its `id` is.
static uint32_t field_in(uint32_t n) {
  if (nodes[n]->kind == MOS_NODE_TEXT_INPUT) return n;
  for (uint32_t c = nodes[n]->first; c; c = nodes[c]->next) {
    uint32_t found = field_in(c);
    if (found) return found;
  }
  return 0;
}
void mos_focus_to(mos_node inside, const void *instance, mos_str id) {
  MOS_UNUSED(instance), MOS_UNUSED(id);
  uint32_t n = field_in(inside ? inside : root);
  if (n) wanted = n;
}
void mos_focus_or(mos_node inside, const void *instance) { MOS_UNUSED(inside), MOS_UNUSED(instance); }
void mos_focus_back(mos_node inside) { MOS_UNUSED(inside); }
void mos_focus_clear(void) {
  mark_focus(mcu_focus);
  mcu_focus = wanted = 0;
}
void mos_node_named(mos_node n, const void *instance) { MOS_UNUSED(n), MOS_UNUSED(instance); }

// The loop ------------------------------------------------------------------------------------------------------------

static void find_layers(uint32_t n) {
  if (mcu_is_apart(nodes[n]) && layer_count < 8) layers[layer_count++] = (uint16_t)n;
  for (uint32_t c = nodes[n]->first; c; c = nodes[c]->next) find_layers(c);
}

// A modal layer takes the focus when it opens, and gives it back.
static void follow_layers(void) {
  uint32_t now = layer_count ? layers[layer_count - 1] : 0;
  if (now == in_front) return;
  if (now && nodes[now]->look.paint.modal) {
    stops s = {0, 0, 0, 0, false};
    find_stops(now, &s);
    if (!in_front) before = mcu_focus;
    if (!s.is_past) wanted = s.first;
  } else if (!now) {
    if (!mcu_focus) wanted = before;
    before = 0;
  }
  in_front = now;
}

static bool tell_sizes(void) {
  bool any = false;
  for (watcher *w = watchers; w; w = w->next) {
    const node *n = nodes[w->node];
    if (!((w->width && n->w != w->w) || (w->height && n->h != w->h))) continue;
    w->w = n->w, w->h = n->h, any = true;
    mos_size size = {n->w / 64.0, n->h / 64.0};
    if (w->cx) {
      mos_resized(w->cx, size);
    } else {
      for (const ears *e = n->ears; e; e = e->next) {
        for (uint32_t i = 0; i < e->count; i++) {
          if (e->on[i].event == MOS_ON_RESIZE) e->on[i].call(e->cx, &size);
        }
      }
    }
  }
  if (any) mos_settle();
  return any;
}

static void frame(void) {
  static int dimmed;
  for (int i = 0; i < 8; i++) { // sizes that lead to other sizes for ever end here
    find_looks(root);
    if (nodes[root]->flags & (SIZE | SIZE_BELOW)) {
      mcu_layout(root, FX(mcu_window.x1), FX(mcu_window.y1)), mcu_place(root);
      layer_count = 0;
      find_layers(root);
      for (int k = 0; k < layer_count; k++) mcu_place_layer(layers[k], nodes[nodes[layers[k]]->parent]->shown);
      if (tell_sizes()) continue;
    } else {
      mcu_place(root); // colors, or something that was scrolled
      for (int k = 0; k < layer_count; k++) mcu_place(layers[k]);
    }
    if (!mos_mounted() && !tell_states()) break; // what had the focus or a press can be gone
  }
  follow_layers();
  int dims = 0;
  for (int k = 0; k < layer_count; k++) dims += (nodes[layers[k]]->look.paint.scrim & 255) != 0;
  if (dims != dimmed) dimmed = dims, mcu_damage(mcu_window);
  mos_color behind = 0xFFFFFFFF;
  if (mos_program->surface_token) behind = mos_program->themes[around.theme].tokens[mos_program->surface_token - 1].as.u32;
  mcu_paint(root, layers, layer_count, behind);
}

int mos_main(const mos_app *app, int argc, char **argv) {
  mcu_window = (box){0, 0, (int16_t)argc, (int16_t)(intptr_t)argv}; // the size of the display, from the start of the board
  around = (mos_surroundings){.window_width = mcu_window.x1, .window_height = mcu_window.y1, .theme = app->light_theme, .reduced_motion = true,
                              .storage_problem = MOS_NO_CASE, .visible = true, .active = true};
  mos_start(app);
  root = new_node(MOS_NODE_COLUMN); // that fills the display, as in every window
  nodes[root]->flags = LOOK | SIZE;
  window = mos_window_open(0, root, &around);
  mos_settle();
  for (;;) {
    for (int i = 0; i < 4 && (!i || wanted); i++) {
      uint32_t to = wanted;
      wanted = 0;
      if (to) move_focus(to);
      frame();
    }
    double wake = mos_wake_at();
    board_touch t;
    if (!board_wait(&t, isinf(wake) ? UINT32_MAX : (uint32_t)wake)) mos_wake(board_ms());
    else if (t.what == MCU_KEY) typed(t.key);
    else touched(t);
  }
}
