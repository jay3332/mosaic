// Paints what changed, a few lines at a time, in 16 bits for each pixel: 5 of red, 6 of green, 5 of blue.
#include "scene.h"

// The pixels that are being made.
static uint16_t pixels[MCU_WIDTH * MCU_LINES];
static box band; // what they show. It is as wide as what has to be painted

enum { PARTS = 4, RING = 4 }; // RING: 2 px of it, and as many between it and the view
static box damaged[PARTS];
static int damaged_count;

static bool is_empty(box b) { return b.x0 >= b.x1 || b.y0 >= b.y1; }
static box cut(box a, box b) {
  if (b.x0 > a.x0) a.x0 = b.x0;
  if (b.y0 > a.y0) a.y0 = b.y0;
  if (b.x1 < a.x1) a.x1 = b.x1;
  if (b.y1 < a.y1) a.y1 = b.y1;
  return a;
}
static box both(box a, box b) {
  if (b.x0 < a.x0) a.x0 = b.x0;
  if (b.y0 < a.y0) a.y0 = b.y0;
  if (b.x1 > a.x1) a.x1 = b.x1;
  if (b.y1 > a.y1) a.y1 = b.y1;
  return a;
}
static int area(box b) { return (b.x1 - b.x0) * (b.y1 - b.y0); }

void mcu_damage(box b) {
  if (is_empty(b)) return;
  b.x0 -= RING, b.y0 -= RING, b.x1 += RING, b.y1 += RING; // small shadows and rings around it
  b = cut(b, mcu_window);
  if (is_empty(b)) return;
  // Joins what costs little to paint together, and otherwise the two that cost least when there is no place left.
  for (int i = 0; i < damaged_count; i++) {
    box joined = both(damaged[i], b);
    if (area(joined) <= area(damaged[i]) + area(b) + 256 || damaged_count == PARTS) {
      damaged[i] = damaged[--damaged_count];
      b = joined, i = -1;
    }
  }
  damaged[damaged_count++] = b;
}

// Pixels --------------------------------------------------------------------------------------------------------------

typedef struct ink { uint16_t color; uint8_t alpha; } ink; // `alpha` from 0 to 32

static ink ink_of(mos_color c, uint32_t opacity) { // 0 to 255
  uint32_t alpha = ((c & 255) * opacity * 32 + 32512) / 65025;
  // The nearest color that 16 bits have: cutting off the lower bits would make everything darker, and gray a little blue.
  uint32_t red = ((c >> 24) * 249 + 1014) >> 11, green = ((c >> 16 & 255) * 253 + 505) >> 10, blue = ((c >> 8 & 255) * 249 + 1014) >> 11;
  return (ink){(uint16_t)(red << 11 | green << 5 | blue), (uint8_t)alpha};
}
MOS_INLINE void blend(uint16_t *at, uint32_t color, uint32_t alpha) {
  uint32_t under = *at, over = (color | color << 16) & 0x07E0F81F;
  under = (under | under << 16) & 0x07E0F81F;
  under = (under + (((over - under) * alpha + 0x02008010) >> 5)) & 0x07E0F81F; // to the nearest value
  *at = (uint16_t)(under | under >> 16);
}

// Pixels from x0 up to x1 of a line, all of which are in the clip.
static void fill(uint16_t *line, int x0, int x1, ink i) {
  if (x0 >= x1 || !i.alpha) return;
  uint16_t *at = line + x0, *end = line + x1;
  if (i.alpha < 32) {
    for (; at < end; at++) blend(at, i.color, i.alpha);
    return;
  }
  typedef uint32_t MOS_ALIASES pair;
  if ((uintptr_t)at & 2) *at++ = i.color;
  uint32_t two = i.color | (uint32_t)i.color << 16;
  for (; end - at >= 16; at += 16) {
    pair *p = (pair *)(void *)at;
    p[0] = two, p[1] = two, p[2] = two, p[3] = two, p[4] = two, p[5] = two, p[6] = two, p[7] = two;
  }
  for (; end - at >= 2; at += 2) *(pair *)(void *)at = two;
  if (at < end) *at = i.color;
}

static uint32_t root_of(uint32_t x) {
  uint32_t r = 0;
  for (uint32_t bit = 1u << 20; bit; bit >>= 2) { // up to 21 bits
    if (x >= r + bit) x -= r + bit, r = (r >> 1) + bit;
    else r >>= 1;
  }
  return r;
}

// How far line `y` of a corner with this radius is from the side, for four lines in it, in 1/16 px.
typedef struct curve { uint16_t in[4]; } curve;
static curve curve_of(int radius, int y) {
  curve c = {{0, 0, 0, 0}};
  if (y >= radius) return c;
  if (radius <= MCU_CORNERS) {
    const uint8_t *in = &mcu_corners[(radius * (radius - 1) / 2 + y) * 4];
    return (curve){{in[0], in[1], in[2], in[3]}};
  }
  for (int i = 0; i < 4; i++) {
    int down = 8 * radius - (8 * y + 2 * i + 1);
    c.in[i] = (uint16_t)(16 * radius - (int)root_of((uint32_t)(64 * radius * radius - down * down) * 4));
  }
  return c;
}
static uint32_t covered(const curve *c, int x) { // of pixel `x` from the side, 0 to 32
  uint32_t sum = 0;
  for (int i = 0; i < 4; i++) {
    int in = (x + 1) * 16 - c->in[i];
    sum += in <= 0 ? 0 : in >= 16 ? 16u : (uint32_t)in;
  }
  return sum >> 1;
}

typedef struct shape { int x0, y0, x1, y1; uint8_t radius[4]; } shape; // the radii from the top left corner on, clockwise

// One side of line y: the curve of its corner, and how many pixels it takes.
static int side(const shape *s, int y, bool is_end, curve *c) {
  int from_top = y - s->y0, from_bottom = s->y1 - 1 - y;
  bool is_top = from_top < from_bottom;
  int radius = s->radius[is_top ? is_end : 3 - is_end];
  *c = curve_of(radius, is_top ? from_top : from_bottom);
  return (is_top ? from_top : from_bottom) < radius ? radius : 0;
}

// The area between two shapes, or all of the outer one if there is no inner one.
static __attribute__((noinline)) void fill_shape(const shape *s, const shape *hole, ink i, box clip) {
  if (!i.alpha) return;
  int from = s->y0 > clip.y0 ? s->y0 : clip.y0, to = s->y1 < clip.y1 ? s->y1 : clip.y1;
  for (int y = from; y < to; y++) {
    uint16_t *line = pixels + (y - band.y0) * (band.x1 - band.x0) - band.x0;
    bool has_hole = hole && y >= hole->y0 && y < hole->y1;
    int last = s->x1; // where the end begins
    if (has_hole && y - hole->y0 >= hole->radius[0] && y - hole->y0 >= hole->radius[1] && hole->y1 - y > hole->radius[2] && hole->y1 - y > hole->radius[3] &&
        y - s->y0 >= s->radius[0] && y - s->y0 >= s->radius[1] && s->y1 - y > s->radius[2] && s->y1 - y > s->radius[3]) { // only two straight sides
      fill(line, s->x0 > clip.x0 ? s->x0 : clip.x0, hole->x0 < clip.x1 ? hole->x0 : clip.x1, i);
      fill(line, hole->x1 > clip.x0 ? hole->x1 : clip.x0, s->x1 < clip.x1 ? s->x1 : clip.x1, i);
      continue;
    }
    for (int is_end = 0; is_end < 2; is_end++) {
      curve outer, inner = {{0, 0, 0, 0}};
      int n = side(s, y, is_end, &outer), edge = 0;
      if (has_hole) {
        edge = is_end ? s->x1 - hole->x1 : hole->x0 - s->x0;
        int m = side(hole, y, is_end, &inner) + edge;
        if (m > n) n = m;
      }
      if (is_end) {
        if (s->x1 - n < last) n = s->x1 - last;
      } else {
        if (n > s->x1 - s->x0) n = s->x1 - s->x0;
        last = s->x0 + n;
      }
      for (int k = 0; k < n; k++) {
        int x = is_end ? s->x1 - 1 - k : s->x0 + k;
        if (x < clip.x0 || x >= clip.x1) continue;
        uint32_t c = covered(&outer, k);
        if (has_hole && k >= edge) c -= (covered(&inner, k - edge) < c ? covered(&inner, k - edge) : c);
        if (c) blend(line + x, i.color, c * i.alpha >> 5);
      }
      if (is_end && !has_hole) {
        int x0 = last > clip.x0 ? last : clip.x0, x1 = s->x1 - n < clip.x1 ? s->x1 - n : clip.x1;
        fill(line, x0, x1, i);
      }
    }
  }
}

static void text(const look *l, const char *p, const char *end, fx pen, int baseline, ink i, box clip) {
  while (p < end) {
    const mcu_glyph *g = mcu_glyph_of(l->font, &p);
    int left = FX_ROUND(pen) + g->x, top = baseline + g->y;
    pen += g->advance + l->tracking;
    if (left >= clip.x1) return;
    int from = clip.y0 > top ? clip.y0 - top : 0, to = clip.y1 - top < g->height ? clip.y1 - top : g->height;
    int x0 = clip.x0 > left ? clip.x0 - left : 0, x1 = clip.x1 - left < g->width ? clip.x1 - left : g->width;
    const uint8_t *row = l->font->bits + g->at * 4 + from * ((g->width + 1) / 2);
    for (int y = from; y < to; y++, row += (g->width + 1) / 2) {
      uint16_t *at = pixels + (top + y - band.y0) * (band.x1 - band.x0) + (left - band.x0);
      for (int x = x0; x < x1; x++) {
        uint32_t a = x & 1 ? row[x >> 1] & 15u : row[x >> 1] >> 4;
        if (a == 15 && i.alpha == 32) at[x] = i.color;
        else if (a) blend(at + x, i.color, a * i.alpha * 17 >> 8);
      }
    }
  }
}

static void icon(const node *n, ink i, box clip) {
  int size = n->shown.x1 - n->shown.x0;
  const mcu_icon *best = NULL;
  for (int k = 0; k < mcu_icon_count; k++) {
    const mcu_icon *one = &mcu_icons[k];
    if (one->path == n->look.icon && (!best || abs(one->size - size) < abs(best->size - size))) best = one;
  }
  if (!best) return;
  int wide = best->size, left = n->shown.x0 + (size - wide) / 2, top = (n->shown.y0 + n->shown.y1 - wide) / 2;
  for (int y = 0; y < wide; y++) {
    if (top + y < clip.y0 || top + y >= clip.y1) continue;
    const uint8_t *row = best->bits + y * ((wide + 1) / 2);
    uint16_t *at = pixels + (top + y - band.y0) * (band.x1 - band.x0) - band.x0;
    for (int x = 0; x < wide; x++) {
      uint32_t a = x & 1 ? row[x >> 1] & 15u : row[x >> 1] >> 4;
      if (a && left + x >= clip.x0 && left + x < clip.x1) blend(at + left + x, i.color, a * i.alpha * 17 >> 8);
    }
  }
}

// Views ---------------------------------------------------------------------------------------------------------------

// `hides` is true when nothing of it can be seen through the view.
static void shadow(const shape *s, const mos_shadow *shadow, uint32_t opacity, bool hides, box clip) {
  const mos_list *list = (const mos_list *)shadow->layers;
  const mos_shadow_layer *layers = (const mos_shadow_layer *)(const void *)(list + 1);
  for (uint32_t i = 0; i < list->count; i++) {
    const mos_shadow_layer *one = &layers[i];
    if (one->inset) continue;
    // A blur is a few shapes on top of each other, each a little larger. Very faint ones would only change green, which has a bit more.
    int faint = ink_of(one->color, opacity).alpha / 2;
    int blur = (int)one->blur, steps = blur < faint ? blur : faint > 6 ? 6 : faint, down = (int)one->y, spread = (int)one->spread;
    if (steps < 1) steps = 1;
    ink color = ink_of(one->color, opacity / (uint32_t)steps);
    for (int k = 0; k < steps; k++) {
      int by = spread + (blur ? (2 * k + 1 - steps) * blur / (2 * steps) + (k == steps - 1) : 0);
      shape around = {s->x0 - by, s->y0 - by + down, s->x1 + by, s->y1 + by + down, {0}};
      for (int c = 0; c < 4; c++) around.radius[c] = (uint8_t)(s->radius[c] + by > 0 ? s->radius[c] + by : 0);
      // Nor is it painted where the view comes on top of it. At its corners a little of it shows.
      bool is_around = hides && around.x0 <= s->x0 && around.x1 >= s->x1;
      fill_shape(&around, is_around ? s : NULL, color, clip);
    }
  }
}

static void words(const node *n, ink i, box clip) {
  const look *l = &n->look;
  if (!l->text) return;
  const char *p = l->text->text, *end = p + l->text->bytes, *stop;
  fx left = l->pad[START] + l->border[START], inner = n->w - left - l->pad[END] - l->border[END];
  fx top = FX(n->shown.y0) + (n->kind == MOS_NODE_TEXT_INPUT ? (n->h - l->line) / 2 : l->pad[TOP] + l->border[TOP]);
  bool is_one = n->kind == MOS_NODE_TEXT_INPUT || (l->overflow != MOS_OVERFLOW_WRAP && l->max_lines <= 1);
  for (int line = 1; p; line++, top += l->line) {
    const char *next = NULL;
    if (is_one) stop = end;
    else next = mcu_line(l, p, end, inner, &stop);
    if (FX(clip.y1) > top - FX(4) && FX(clip.y0) < top + l->line + FX(4)) {
      fx width = mcu_text_width(l, p, stop), pen = FX(n->shown.x0) + left;
      bool is_cut = is_one ? width > inner + 1 : next && line == l->max_lines;
      if (l->paint.text_align == MOS_TEXT_ALIGN_CENTER && !is_cut) pen += (inner - width) / 2;
      if (l->paint.text_align == MOS_TEXT_ALIGN_END && !is_cut) pen += inner - width;
      int baseline = FX_ROUND(top + (l->line - l->font->ascent - l->font->descent) / 2 + l->font->ascent);
      if (is_cut && l->overflow == MOS_OVERFLOW_ELLIPSIS) {
        static const char dots[] = "\xE2\x80\xA6";
        fx room = inner - mcu_text_width(l, dots, dots + 3), used = 0;
        const char *q = p, *cut_at = p;
        while (q < stop && (used += mcu_glyph_of(l->font, &q)->advance + l->tracking) <= room) cut_at = q;
        text(l, p, cut_at, pen, baseline, i, clip);
        text(l, dots, dots + 3, pen + mcu_text_width(l, p, cut_at), baseline, i, clip);
      } else {
        text(l, p, stop, pen, baseline, i, clip);
      }
    }
    if (is_one || line == l->max_lines) return;
    p = next;
  }
}

// Where the next letter comes, at the end of a text field that has the focus.
static void caret(const node *n, box clip) {
  const look *l = &n->look;
  fx left = l->pad[START] + l->border[START], inner = n->w - left - l->pad[END] - l->border[END];
  fx width = l->paint.has_value ? mcu_text_width(l, l->text->text, l->text->text + l->text->bytes) : 0;
  int x = FX_ROUND(FX(n->shown.x0) + left + (width < inner ? width : inner)), y = (n->shown.y0 + n->shown.y1 - FX_ROUND(l->line)) / 2;
  shape s = {x, y, x + 1, y + FX_ROUND(l->line), {0}};
  fill_shape(&s, NULL, ink_of(l->paint.color, 255), clip);
}

// The ring around what has the focus, if that is in this layer or in the root. It comes after everything else there.
static void ring(uint32_t within, box clip) {
  if (!mcu_focus || !mcu_is_by_key) return;
  const node *n = mcu_node(mcu_focus);
  mos_color color = n->look.paint.ring;
  for (uint32_t p = mcu_focus; p != within; p = mcu_node(p)->parent) {
    const node *of = mcu_node(p);
    if (mcu_is_apart(of) || !of->parent) return;
    const node *around = mcu_node(of->parent);
    if (around->kind == MOS_NODE_SCROLL || around->look.clip) clip = cut(clip, around->shown);
  }
  // What is around a layer says the color for it too.
  for (uint32_t p = n->parent; p && !color; p = mcu_node(p)->parent) color = mcu_node(p)->look.paint.ring == UNSEEN ? 0 : mcu_node(p)->look.paint.ring;
  if (!(color & 255) || is_empty(clip)) return;
  box b = n->shown;
  shape out = {b.x0 - RING, b.y0 - RING, b.x1 + RING, b.y1 + RING, {0}}, in = {b.x0 - 2, b.y0 - 2, b.x1 + 2, b.y1 + 2, {0}};
  int most = (b.x1 - b.x0 < b.y1 - b.y0 ? b.x1 - b.x0 : b.y1 - b.y0) / 2;
  for (int i = 0; i < 4; i++) {
    int radius = n->look.paint.radius[i] > most ? most : n->look.paint.radius[i];
    if (radius) out.radius[i] = (uint8_t)(radius + RING), in.radius[i] = (uint8_t)(radius + 2);
  }
  fill_shape(&out, &in, ink_of(color, 255), clip);
}

static void paint(uint32_t number, box clip, uint32_t opacity) {
  const node *n = mcu_node(number);
  if (n->top >= clip.y1 || n->bottom <= clip.y0) return;
  const look *l = &n->look;
  opacity = opacity * l->paint.opacity / 255; // of each view by itself, not of all in it together
  if (!opacity) return;
  shape s = {n->shown.x0, n->shown.y0, n->shown.x1, n->shown.y1, {0}};
  int most = (s.x1 - s.x0 < s.y1 - s.y0 ? s.x1 - s.x0 : s.y1 - s.y0) / 2;
  for (int i = 0; i < 4; i++) s.radius[i] = (uint8_t)(l->paint.radius[i] > most ? most : l->paint.radius[i]);
  if (!is_empty(n->shown)) {
    if (l->paint.shadow && l->paint.shadow->layers) shadow(&s, l->paint.shadow, opacity, (l->paint.background & 255) == 255 && opacity == 255, clip);
    if (l->paint.background & 255) fill_shape(&s, NULL, ink_of(l->paint.background, opacity), clip);
    const int16_t *b = l->border;
    if (b[TOP] | b[END] | b[BOTTOM] | b[START]) {
      shape in = {s.x0 + FX_ROUND(b[START]), s.y0 + FX_ROUND(b[TOP]), s.x1 - FX_ROUND(b[END]), s.y1 - FX_ROUND(b[BOTTOM]), {0}};
      int thick = FX_ROUND(b[TOP] ? b[TOP] : b[START]);
      for (int i = 0; i < 4; i++) in.radius[i] = (uint8_t)(s.radius[i] > thick ? s.radius[i] - thick : 0);
      mos_color color = b[TOP] ? l->paint.border[TOP] : b[BOTTOM] ? l->paint.border[BOTTOM] : l->paint.border[START]; // one for all sides
      fill_shape(&s, &in, ink_of(color, opacity), clip);
    }
  }
  if (n->kind == MOS_NODE_TEXT || n->kind == MOS_NODE_TEXT_INPUT) words(n, ink_of(l->paint.color, opacity), clip);
  if (n->kind == MOS_NODE_TEXT_INPUT && number == mcu_focus) caret(n, clip);
  if (n->kind == MOS_NODE_ICON) icon(n, ink_of(l->paint.color, opacity), clip);
  if (n->kind == MOS_NODE_SCROLL || l->clip) {
    clip = cut(clip, n->shown);
    if (is_empty(clip)) return;
  }
  for (uint32_t c = n->first; c; c = mcu_node(c)->next) {
    if (!mcu_is_apart(mcu_node(c))) paint(c, clip, opacity);
  }
}

void mcu_paint(uint32_t root, const uint16_t *layers, int layer_count, mos_color behind) {
  for (int i = 0; i < damaged_count; i++) {
    box part = damaged[i];
    int width = part.x1 - part.x0, lines = MCU_WIDTH * MCU_LINES / width;
    for (band = part; band.y0 < part.y1; band.y0 = band.y1) {
      band.y1 = (int16_t)(part.y1 - band.y0 < lines ? part.y1 : band.y0 + lines);
      fill(pixels, 0, width * (band.y1 - band.y0), ink_of(behind, 255));
      paint(root, band, 255), ring(root, band);
      for (int k = 0; k < layer_count; k++) {
        const node *n = mcu_node(layers[k]);
        if (n->look.paint.scrim & 255) fill(pixels, 0, width * (band.y1 - band.y0), ink_of(n->look.paint.scrim, 255));
        paint(layers[k], band, 255), ring(layers[k], band);
      }
      board_lines(band.x0, band.y0, width, band.y1 - band.y0, pixels);
    }
  }
  damaged_count = 0;
}
