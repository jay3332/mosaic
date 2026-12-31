// Sizes and positions, in 1/64 px without `float`. The model is the one of `mosaic_layout`, with fewer cases: three passes over what changed.
//
// 1. measure: up the tree, how wide content is. 2. widen: down, every width, and on the way back how high the content is.
// 3. place: down, every height and position.
#include "scene.h"

#define EACH_CHILD(c, n) for (uint32_t c = (n)->first; c; c = mcu_node(c)->next) if (!mcu_is_apart(mcu_node(c)))

MOS_INLINE fx most(fx a, fx b) { return a > b ? a : b; }
MOS_INLINE fx least(fx a, fx b) { return a < b ? a : b; }
MOS_INLINE fx part(fx of, int32_t by) { return (fx)((int64_t)of * by >> 16); }
MOS_INLINE fx between(fx x, fx low, fx high) { return most(least(x, high), low); }
static fx edges_x(const look *l) { return l->pad[START] + l->pad[END] + l->border[START] + l->border[END]; }
static fx edges_y(const look *l) { return l->pad[TOP] + l->pad[BOTTOM] + l->border[TOP] + l->border[BOTTOM]; }

static bool is_line(const node *n) { return n->kind == MOS_NODE_ROW || n->kind == MOS_NODE_FLOW; }
static bool is_cell(const node *n) { return n->kind == MOS_NODE_BOX || n->kind == MOS_NODE_GRID; }

// Weight for sharing the width or the height that is left in the parent, or 0.
static int32_t share_x(const node *c, const node *parent) {
  if (c->look.fill && !(parent->kind == MOS_NODE_COLUMN || parent->kind == MOS_NODE_SCROLL)) return c->look.fill;
  if (c->look.width_is == MOS_EXTENT_WEIGHT) return c->look.width;
  return c->look.width_is == MOS_EXTENT_AUTO && c->flags & FILLS_X ? 65536 : 0;
}
static int32_t share_y(const node *c, const node *parent) {
  if (c->look.fill && !is_line(parent)) return c->look.fill;
  if (c->look.height_is == MOS_EXTENT_WEIGHT) return c->look.height;
  return c->look.height_is == MOS_EXTENT_AUTO && c->flags & FILLS_Y ? 65536 : 0;
}

// What `align` means sideways and up and down, as START, CENTER, END or STRETCH.
static uint8_t sideways(uint8_t align, const node *parent) {
  switch (align) {
    case MOS_ALIGN_CENTER: return parent->kind == MOS_NODE_GRID ? MOS_ALIGN_STRETCH : MOS_ALIGN_CENTER;
    case MOS_ALIGN_TOP: case MOS_ALIGN_BOTTOM: return MOS_ALIGN_CENTER;
    case MOS_ALIGN_END: return parent->kind == MOS_NODE_GRID ? MOS_ALIGN_STRETCH : MOS_ALIGN_END;
    case MOS_ALIGN_TOP_END: case MOS_ALIGN_BOTTOM_END: return MOS_ALIGN_END;
    case MOS_ALIGN_STRETCH: return MOS_ALIGN_STRETCH;
    case MOS_ALIGN_START: return parent->kind == MOS_NODE_GRID ? MOS_ALIGN_STRETCH : MOS_ALIGN_START;
    default: return MOS_ALIGN_START;
  }
}
static uint8_t up_and_down(uint8_t align, const node *parent) {
  switch (align) {
    case MOS_ALIGN_CENTER: return MOS_ALIGN_CENTER;
    case MOS_ALIGN_START: return parent->kind == MOS_NODE_BOX ? MOS_ALIGN_CENTER : MOS_ALIGN_START;
    case MOS_ALIGN_END: return parent->kind == MOS_NODE_BOX ? MOS_ALIGN_CENTER : MOS_ALIGN_END;
    case MOS_ALIGN_BOTTOM: case MOS_ALIGN_BOTTOM_START: case MOS_ALIGN_BOTTOM_END: return MOS_ALIGN_END;
    case MOS_ALIGN_STRETCH: return MOS_ALIGN_STRETCH;
    default: return MOS_ALIGN_START; // also for a baseline
  }
}
static uint8_t align_of(const node *c, const node *parent) {
  if (c->look.align_self != ANY) return c->look.align_self;
  if (parent->kind == MOS_NODE_SCROLL) return MOS_ALIGN_STRETCH;
  if (parent->look.align != ANY) return parent->look.align;
  return is_line(parent) ? MOS_ALIGN_CENTER : MOS_ALIGN_STRETCH;
}

// What a limit comes to. `whole` is what it can be a part of: below 0 or LIMITLESS if that isn't known, and then such a limit is `none`.
static fx length_of(fx limit, fx whole, fx content, fx none) {
  if (limit >= 0) return limit;
  if (limit == HUG) return content;
  return limit == NONE || whole < 0 || whole >= LIMITLESS ? none : part(whole, -1 - limit);
}
static fx limit_x(const node *c, fx w, fx whole) {
  const look *l = &c->look;
  // Most views have no limit, and most texts have room.
  if (l->min_width == NONE && l->max_width == NONE && (c->kind != MOS_NODE_TEXT || whole < 0 || w <= whole)) return w;
  fx content = least(c->natural, most(whole, c->least));
  // A word that is longer than its place breaks.
  bool keeps = c->kind == MOS_NODE_TEXT && whole >= 0 && l->width_is != MOS_EXTENT_LENGTH && l->width_is != MOS_EXTENT_PART;
  return between(w, length_of(l->min_width, whole, content, 0), length_of(l->max_width, whole, content, keeps ? whole : LIMITLESS));
}
// As narrow as it can get in a line. A least width takes the place of that of the content.
static fx narrowest(const node *c, fx whole) { return limit_x(c, c->look.min_width == NONE ? c->least : 0, whole); }
static fx limit_y(const node *c, fx h, fx whole) {
  if (c->look.min_height == NONE && c->look.max_height == NONE) return h;
  return between(h, length_of(c->look.min_height, whole, c->high, 0), length_of(c->look.max_height, whole, c->high, LIMITLESS));
}

static int count_columns(const look *l, fx inner) {
  if (!l->column_min) return l->columns > 0 ? l->columns : 1;
  int n = (inner + l->gap) / (l->column_min + l->gap);
  return n > 0 ? n : 1;
}

// A layout of the program -----------------------------------------------------------------------------------------------

static fx widen(uint32_t number, fx w);
static void give(node *n, bool given) {
  given |= n->look.height_is == MOS_EXTENT_LENGTH;
  n->flags = (uint16_t)((n->flags & ~GIVEN) | (given ? GIVEN : 0));
}

static const double UNLIMITED = 1e9; // the generated code compares with this number
typedef struct { mos_list head; mos_child at[]; } child_list;

static mos_size arrange(node *n, fx width) {
  uint32_t count = 0;
  EACH_CHILD(c, n) count++;
  child_list *list = (child_list *)mos_list_new(count, sizeof(mos_child));
  EACH_CHILD(c, n) list->at[list->head.count++] = c;
  mos_size size = n->arranger->arrange(n->arranger->cx, (mos_children)list, (mos_limits){width >= LIMITLESS ? UNLIMITED : width / 64.0, UNLIMITED});
  if (mos_left(list)) mos_list_free(&list->head, &mos_plain4);
  return size;
}
static fx from_program(double x) { return x > 100000 ? LIMITLESS : x < -100000 ? -LIMITLESS : (fx)(x * 64 + (x < 0 ? -0.5 : 0.5)); }

static fx wanted(const node *c, fx width) { // when the program says nothing
  const look *l = &c->look;
  return limit_x(c, l->width_is == MOS_EXTENT_LENGTH ? l->width : least(c->natural, width), LIMITLESS);
}
double mos_child_natural_width(mos_child c) { return wanted(mcu_node(c), LIMITLESS) / 64.0; }
mos_size mos_child_measure(mos_child child, mos_opt_f64 width) {
  node *c = mcu_node(child);
  fx w = width.has ? limit_x(c, from_program(width.value), LIMITLESS) : wanted(c, LIMITLESS);
  fx h = widen(child, w);
  return (mos_size){w / 64.0, h / 64.0};
}
void mos_child_place(mos_child child, double x, double y, mos_opt_f64 width, mos_opt_f64 height) {
  node *c = mcu_node(child), *p = mcu_node(c->parent);
  fx h = widen(child, width.has ? limit_x(c, from_program(width.value), LIMITLESS) : wanted(c, LIMITLESS));
  c->x = from_program(x) + p->look.pad[START] + p->look.border[START], c->y = from_program(y) + p->look.pad[TOP] + p->look.border[TOP];
  c->h = height.has ? limit_y(c, from_program(height.value), -1) : h, give(c, height.has);
}
mos_size mos_child_size(mos_child child) { return (mos_size){mcu_node(child)->w / 64.0, mcu_node(child)->h / 64.0}; }

// Passes --------------------------------------------------------------------------------------------------------------

static void measure(uint32_t number) {
  node *n = mcu_node(number);
  const look *l = &n->look;
  EACH_CHILD(c, n) {
    if (mcu_node(c)->flags & (SIZE | SIZE_BELOW)) measure(c);
  }
  fx natural = 0, narrow = 0;
  bool fills_x = false, fills_y = false, others_x = false, others_y = false, gives = n->kind == MOS_NODE_SCROLL;
  uint32_t count = 0;
  if (n->kind == MOS_NODE_TEXT) {
    if (l->text) {
      const char *p = l->text->text, *end = p + l->text->bytes;
      while (p < end) {
        const char *line = p;
        while (p < end && *p != '\n') p++;
        natural = most(natural, mcu_text_width(l, line, p));
        if (p < end) p++;
      }
      if (l->overflow != MOS_OVERFLOW_WRAP) {
        narrow = 0;
      } else {
        for (p = l->text->text; p < end;) {
          const char *word = p;
          while (p < end && *p != ' ' && *p != '\n') p++;
          narrow = most(narrow, mcu_text_width(l, word, p));
          if (p < end) p++;
        }
      }
    }
  } else if (n->kind == MOS_NODE_TEXT_INPUT) {
    natural = FX(160);
  } else if (n->kind == MOS_NODE_CUSTOM && n->arranger) {
    natural = from_program(arrange(n, LIMITLESS).width);
    EACH_CHILD(c, n) narrow = most(narrow, mcu_node(c)->least);
    narrow = least(narrow, natural);
  } else {
    bool is_sum = is_line(n);
    EACH_CHILD(c, n) {
      const node *k = mcu_node(c);
      const look *of = &k->look;
      fx wide = k->natural, thin = k->least;
      if (of->width_is == MOS_EXTENT_LENGTH) wide = thin = of->width;
      if (of->width_is == MOS_EXTENT_PART) thin = 0;
      if (n->kind == MOS_NODE_BOX && (l->clip || (of->min_width != NONE && of->width_is != MOS_EXTENT_LENGTH))) thin = 0;
      wide = limit_x(k, wide, LIMITLESS), thin = limit_x(k, thin, -1);
      bool fills = share_x(k, n) != 0;
      if (is_cell(n) && !fills) {
        if (!others_x) natural = narrow = 0; // what fills is as large as the others make the box
        others_x = true;
      }
      if (!(is_cell(n) && fills && others_x)) {
        natural = is_sum ? natural + wide : most(natural, wide);
        narrow = n->kind == MOS_NODE_ROW ? narrow + thin : most(narrow, thin);
      }
      fills_x |= fills;
      if (share_y(k, n)) fills_y = true;
      else others_y = true;
      if (k->flags & GIVES) gives = true;
      count++;
    }
    if (is_cell(n)) fills_x &= !others_x, fills_y &= !others_y;
    if (is_sum && count) natural += l->gap * (fx)(count - 1), narrow += n->kind == MOS_NODE_ROW ? l->gap * (fx)(count - 1) : 0;
    if (n->kind == MOS_NODE_GRID) {
      int columns = count_columns(l, LIMITLESS);
      if (!l->column_min) natural = natural * columns + l->gap * (columns - 1), narrow = narrow * columns + l->gap * (columns - 1);
    }
    if (n->kind == MOS_NODE_SCROLL) fills_y = false;
  }
  n->flags = (uint16_t)((n->flags & ~(FILLS_X | FILLS_Y | GIVES)) | (fills_x ? FILLS_X : 0) | (fills_y ? FILLS_Y : 0) | (gives ? GIVES : 0));
  n->natural = natural + edges_x(l), n->least = narrow + edges_x(l);
}

// Shares `free` among the children from `from` up to `to` that grow, or takes it from those that can give way. Their widths come into `x`,
// because one has its `w` only once everything in it does.
static void share_widths(node *n, uint32_t from, uint32_t to, fx inner) {
  fx used = 0;
  int64_t weights = 0;
  bool is_first = true;
  for (uint32_t c = from; c != to; c = mcu_node(c)->next) {
    node *k = mcu_node(c);
    if (mcu_is_apart(k)) continue;
    const look *l = &k->look;
    int32_t weight = share_x(k, n);
    if (weight) k->x = narrowest(k, inner), weights += weight;
    else k->x = limit_x(k, l->width_is == MOS_EXTENT_LENGTH ? l->width : l->width_is == MOS_EXTENT_PART ? part(inner, l->width) : k->natural, inner);
    used += k->x + (is_first ? 0 : n->look.gap), is_first = false;
  }
  fx left = inner - used;
  if (weights && left > 0) {
    // What grows shares the whole room, but nothing gets less than it needs or more than it may have: those keep that, and the others share again.
    for (uint32_t c = from; c != to; c = mcu_node(c)->next) {
      if (!mcu_is_apart(mcu_node(c)) && share_x(mcu_node(c), n)) left += mcu_node(c)->x;
    }
    for (bool again = true; again;) {
      again = false;
      for (uint32_t c = from; c != to; c = mcu_node(c)->next) {
        node *k = mcu_node(c);
        int32_t weight = mcu_is_apart(k) || k->flags & SHARED ? 0 : share_x(k, n);
        if (!weight) continue;
        fx gets = (fx)((int64_t)left * weight / weights), low = narrowest(k, inner), high = most(limit_x(k, LIMITLESS, inner), low);
        if (gets >= low && gets <= high) {
          k->x = gets;
          continue;
        }
        k->x = gets < low ? low : high, left -= k->x, weights -= weight, k->flags |= SHARED; // for this function: has its width
        again = weights > 0;
        break;
      }
    }
    for (uint32_t c = from; c != to; c = mcu_node(c)->next) mcu_node(c)->flags &= (uint16_t)~SHARED;
  } else if (left < 0) {
    int64_t can = 0;
    for (int pass = 0; pass < 2; pass++) {
      for (uint32_t c = from; c != to; c = mcu_node(c)->next) {
        node *k = mcu_node(c);
        if (mcu_is_apart(k) || share_x(k, n) || k->look.width_is == MOS_EXTENT_LENGTH) continue;
        fx gives = k->x - narrowest(k, inner);
        if (gives <= 0) continue;
        if (!pass) can += gives;
        else k->x -= least(gives, (fx)((int64_t)-left * gives / can));
      }
      if (!can) break;
    }
  }
}

// The width that a child has where each has the whole width.
static fx across(const node *c, const node *parent, fx inner) {
  const look *l = &c->look;
  fx w = l->width_is == MOS_EXTENT_LENGTH ? l->width : l->width_is == MOS_EXTENT_PART ? part(inner, l->width)
       : share_x(c, parent) || (l->width_is == MOS_EXTENT_AUTO && sideways(align_of(c, parent), parent) == MOS_ALIGN_STRETCH) ? inner
       : least(c->natural, most(inner, c->least));
  return limit_x(c, w, inner);
}

// Ends a line of a Flow before the first child that has no room. Gives that child, or 0.
static uint32_t end_of_line(const node *n, uint32_t from, fx inner) {
  fx used = 0;
  bool is_first = true;
  for (uint32_t c = from; c; c = mcu_node(c)->next) {
    const node *k = mcu_node(c);
    if (mcu_is_apart(k)) continue;
    fx w = limit_x(k, k->look.width_is == MOS_EXTENT_LENGTH ? k->look.width : share_x(k, n) ? k->least : k->natural, inner);
    if (!is_first && used + n->look.gap + w > inner) return c;
    used += w + (is_first ? 0 : n->look.gap), is_first = false;
  }
  return 0;
}

// Gives a node its width, and everything in it. Returns the height that it asks for.
static fx widen(uint32_t number, fx w) {
  node *n = mcu_node(number);
  const look *l = &n->look;
  if (n->w == w && !(n->flags & (SIZE | SIZE_BELOW))) return n->high;
  n->w = w;
  fx inner = most(w - edges_x(l), 0), high = 0;
  switch (n->kind) {
    case MOS_NODE_TEXT: high = l->line * mcu_lines(l, inner); break;
    case MOS_NODE_TEXT_INPUT: high = l->line; break;
    case MOS_NODE_CUSTOM: if (n->arranger) high = from_program(arrange(n, inner).height); break;
    case MOS_NODE_ROW: case MOS_NODE_FLOW:
      for (uint32_t from = n->first, to; from; from = to) {
        to = n->kind == MOS_NODE_FLOW ? end_of_line(n, from, inner) : 0;
        share_widths(n, from, to, inner);
        fx line = 0;
        for (uint32_t c = from; c != to; c = mcu_node(c)->next) {
          node *k = mcu_node(c);
          if (mcu_is_apart(k)) continue;
          line = most(line, widen(c, k->x));
        }
        high += line + (to ? n->look.line_gap : 0);
      }
      break;
    case MOS_NODE_GRID: {
      int columns = count_columns(l, inner), at = 0;
      fx cell = (inner - l->gap * (columns - 1)) / columns, line = 0;
      EACH_CHILD(c, n) {
        if (at == columns) high += line + l->gap, line = 0, at = 0;
        line = most(line, widen(c, across(mcu_node(c), n, cell))), at++;
      }
      high += line;
      break;
    }
    default: {
      bool is_sum = n->kind != MOS_NODE_BOX, is_first = true;
      EACH_CHILD(c, n) {
        node *k = mcu_node(c);
        fx h = widen(c, across(k, n, inner));
        high = is_sum ? high + h + (is_first || n->kind == MOS_NODE_LAYER ? 0 : l->gap) : most(high, h);
        is_first = false;
      }
    }
  }
  if (n->kind == MOS_NODE_SCROLL) n->content = high + edges_y(l);
  high += edges_y(l);
  n->high = high; // `.hug` asks for it
  return n->high = limit_y(n, l->height_is == MOS_EXTENT_LENGTH ? l->height : high, -1);
}

// The height of a view that takes nothing of what is left. `whole` is what percentages are a part of, or -1.
static fx own_height(const node *c, fx whole) {
  return limit_y(c, c->look.height_is == MOS_EXTENT_PART && whole >= 0 ? part(whole, c->look.height) : c->high, whole);
}
static void place_height(node *c, const node *parent, fx room, fx whole, bool stretches) {
  bool is_part = c->look.height_is == MOS_EXTENT_PART && whole >= 0;
  bool takes = !is_part && (share_y(c, parent) || (stretches && c->look.height_is == MOS_EXTENT_AUTO));
  c->h = takes ? limit_y(c, room, whole) : own_height(c, whole), give(c, takes || is_part);
}

static fx offset(uint8_t place, fx free) { return place == MOS_ALIGN_CENTER ? free / 2 : place == MOS_ALIGN_END ? free : 0; }

// Where a line begins when `free` is left, and what it adds to each gap.
static fx spread(uint8_t justify, fx free, int gaps, fx *more) {
  *more = 0;
  if (free <= 0) return 0;
  switch (justify) {
    case MOS_JUSTIFY_CENTER: return free / 2;
    case MOS_JUSTIFY_END: return free;
    case MOS_JUSTIFY_BETWEEN: *more = gaps ? free / gaps : 0; return 0;
    case MOS_JUSTIFY_AROUND: *more = free / (gaps + 1); return *more / 2;
    case MOS_JUSTIFY_EVENLY: *more = free / (gaps + 2); return *more;
    default: return 0;
  }
}

static void damage_node(node *n, box to) {
  if (memcmp(&n->shown, &to, sizeof to)) mcu_damage(n->shown), n->shown = to, mcu_damage(to);
  else if (n->flags & REPAINT) mcu_damage(to);
}

// Everything in a node, whose own box is known. `ax` and `ay` are its place on the display.
static void place(uint32_t number, fx ax, fx ay) {
  node *n = mcu_node(number);
  const look *l = &n->look;
  fx left = l->pad[START] + l->border[START], top = l->pad[TOP] + l->border[TOP];
  fx inner = most(n->w - edges_x(l), 0), room = most(n->h - edges_y(l), 0);
  fx whole = n->flags & GIVEN || n->kind == MOS_NODE_SCROLL ? room : -1;
  if (n->kind == MOS_NODE_ROW || n->kind == MOS_NODE_FLOW) {
    fx y = top;
    for (uint32_t from = n->first, to; from; from = to) {
      to = n->kind == MOS_NODE_FLOW ? end_of_line(n, from, inner) : 0;
      fx used = 0, line = 0, more;
      int count = 0;
      for (uint32_t c = from; c != to; c = mcu_node(c)->next) {
        if (mcu_is_apart(mcu_node(c))) continue;
        used += mcu_node(c)->w + (count++ ? l->gap : 0), line = most(line, mcu_node(c)->high);
      }
      if (n->kind == MOS_NODE_ROW) line = room;
      fx x = left + spread(l->justify, inner - used, count - 1, &more);
      for (uint32_t c = from; c != to; c = mcu_node(c)->next) {
        node *k = mcu_node(c);
        if (mcu_is_apart(k)) continue;
        uint8_t at = up_and_down(align_of(k, n), n);
        place_height(k, n, line, whole, at == MOS_ALIGN_STRETCH);
        k->x = x, k->y = y + offset(at, line - k->h);
        x += k->w + l->gap + more;
      }
      y += line + l->line_gap;
    }
  } else if (n->kind == MOS_NODE_GRID) {
    int columns = count_columns(l, inner), at = 0;
    fx cell = (inner - l->gap * (columns - 1)) / columns, line = 0, y = top;
    EACH_CHILD(c, n) {
      node *k = mcu_node(c);
      if (at == columns) y += line + l->gap, line = 0, at = 0;
      k->h = k->high, line = most(line, k->h), give(k, false);
      k->x = left + at++ * (cell + l->gap) + offset(sideways(align_of(k, n), n), cell - k->w), k->y = y;
    }
  } else if (n->kind == MOS_NODE_BOX) {
    EACH_CHILD(c, n) {
      node *k = mcu_node(c);
      uint8_t align = align_of(k, n), at = up_and_down(align, n);
      place_height(k, n, room, room, at == MOS_ALIGN_STRETCH);
      k->x = left + offset(sideways(align, n), inner - k->w), k->y = top + offset(at, room - k->h);
    }
  } else if (n->kind != MOS_NODE_CUSTOM) {
    fx used = 0, more, gap = n->kind == MOS_NODE_LAYER ? 0 : l->gap;
    int64_t weights = 0;
    int count = 0;
    bool scrolls = n->kind == MOS_NODE_SCROLL;
    EACH_CHILD(c, n) {
      const node *k = mcu_node(c);
      int32_t weight = scrolls ? 0 : share_y(k, n);
      weights += weight, used += (weight && k->kind == MOS_NODE_SCROLL ? 0 : own_height(k, whole)) + (count++ ? gap : 0);
    }
    fx free = most(room - used, 0);
    fx y = top + spread(scrolls || weights ? MOS_JUSTIFY_START : l->justify, free, count - 1, &more);
    EACH_CHILD(c, n) {
      node *k = mcu_node(c);
      int32_t weight = scrolls ? 0 : share_y(k, n);
      k->h = weight && k->kind == MOS_NODE_SCROLL ? 0 : own_height(k, whole);
      if (used > room && !scrolls && k->flags & GIVES) k->h = most(k->h - (used - room), 0);
      else if (weight) k->h = limit_y(k, k->h + (fx)((int64_t)free * weight / weights), whole);
      give(k, whole >= 0);
      k->x = left + offset(sideways(align_of(k, n), n), inner - k->w), k->y = y;
      y += k->h + gap + more;
    }
  }
  if (n->kind == MOS_NODE_SCROLL) n->scrolled = between(n->scrolled, 0, most(n->content - n->h, 0));

  box to = {(int16_t)FX_ROUND(ax), (int16_t)FX_ROUND(ay), (int16_t)FX_ROUND(ax + n->w), (int16_t)FX_ROUND(ay + n->h)};
  damage_node(n, to);
  int reach = 0; // of shadows
  if (l->paint.shadow && l->paint.shadow->layers) {
    const mos_list *list = (const mos_list *)l->paint.shadow->layers;
    const mos_shadow_layer *s = (const mos_shadow_layer *)(const void *)(list + 1);
    for (uint32_t i = 0; i < list->count; i++) {
      int far = (int)(s[i].blur + s[i].spread + (s[i].y < 0 ? -s[i].y : s[i].y));
      if (far > reach) reach = far;
    }
  }
  n->top = (int16_t)(to.y0 - reach), n->bottom = (int16_t)(to.y1 + reach);
  EACH_CHILD(c, n) {
    node *k = mcu_node(c);
    place(c, ax + k->x + k->look.x, ay + k->y + k->look.y - n->scrolled);
    if (k->top < n->top) n->top = k->top;
    if (k->bottom > n->bottom) n->bottom = k->bottom;
  }
  if (n->kind == MOS_NODE_SCROLL || l->clip) n->top = to.y0, n->bottom = to.y1;
  n->flags = (uint16_t)((n->flags & ~(SIZE | SIZE_BELOW | REPAINT)) | PLACED);
}

void mcu_layout(uint32_t root, fx width, fx height) {
  measure(root);
  widen(root, width);
  mcu_node(root)->h = height, give(mcu_node(root), true);
}
void mcu_place(uint32_t number) { place(number, mcu_node(number)->x, mcu_node(number)->y); }

void mcu_place_layer(uint32_t number, box parent) {
  node *n = mcu_node(number);
  const look *l = &n->look;
  int width = mcu_window.x1, height = mcu_window.y1, gap = FX_ROUND(l->gap);
  fx widest = FX(width - 2 * gap), highest = FX(height - 2 * gap);
  measure(number);
  fx w = l->width_is == MOS_EXTENT_LENGTH ? l->width : l->width_is == MOS_EXTENT_PART ? part(FX(width), l->width)
       : share_x(n, n) ? widest : n->natural;
  widen(number, least(limit_x(n, w, FX(width)), widest));
  n->h = least(own_height(n, FX(height)), highest), give(n, l->height_is > MOS_EXTENT_HUG || l->fill);
  int wide = FX_ROUND(n->w), high = FX_ROUND(n->h), x = (width - wide) / 2, y = (height - high) / 2;
  switch (l->anchor) {
    case MOS_ANCHOR_WINDOW_TOP: y = gap; break;
    case MOS_ANCHOR_WINDOW_BOTTOM: y = height - high - gap; break;
    case MOS_ANCHOR_BELOW: case MOS_ANCHOR_BELOW_END: case MOS_ANCHOR_BELOW_CENTER:
      x = l->anchor == MOS_ANCHOR_BELOW ? parent.x0 : l->anchor == MOS_ANCHOR_BELOW_END ? parent.x1 - wide : (parent.x0 + parent.x1 - wide) / 2;
      y = parent.y1 + gap;
      if (y + high > height && parent.y0 > height - parent.y1) y = parent.y0 - gap - high;
      break;
    case MOS_ANCHOR_ABOVE: case MOS_ANCHOR_ABOVE_CENTER:
      x = l->anchor == MOS_ANCHOR_ABOVE ? parent.x0 : (parent.x0 + parent.x1 - wide) / 2, y = parent.y0 - gap - high;
      break;
    default: break;
  }
  x = between(x, 0, most(width - wide, 0)), y = between(y, 0, most(height - high, 0));
  n->x = FX(x), n->y = FX(y);
  place(number, n->x, n->y);
}

// Text ----------------------------------------------------------------------------------------------------------------

const mcu_font *mcu_font_of(const mos_font *font) { // the nearest that was drawn
  const mcu_font *best = mcu_fonts;
  int size = from_program(font->size), weight = font->weight;
  uint8_t style = mcu_style(font->italic, font->tabular, mcu_hash(font->family->text, font->family->bytes));
  int32_t distance = INT32_MAX;
  for (int i = 0; i < mcu_font_count; i++) {
    int32_t d = abs(mcu_fonts[i].size - size) * 16 + abs(mcu_fonts[i].weight - weight) + (mcu_fonts[i].style != style ? 1 << 20 : 0);
    if (d < distance) distance = d, best = &mcu_fonts[i];
  }
  return best;
}

const mcu_glyph *mcu_glyph_of(const mcu_font *font, const char **text) {
  const uint8_t *p = (const uint8_t *)*text;
  uint32_t c = *p++;
  if (c >= 0xF0) c = (c & 7) << 18 | (p[0] & 63u) << 12 | (p[1] & 63u) << 6 | (p[2] & 63u), p += 3;
  else if (c >= 0xE0) c = (c & 15) << 12 | (p[0] & 63u) << 6 | (p[1] & 63u), p += 2;
  else if (c >= 0xC0) c = (c & 31) << 6 | (p[0] & 63u), p += 1;
  *text = (const char *)p;
  if (c - 31 < font->count && font->codes[c - 31] == c) return &font->glyphs[c - 31]; // fonts with all of ASCII, after the box
  uint32_t low = 0, high = font->count;
  while (low < high) {
    uint32_t middle = (low + high) / 2;
    if (font->codes[middle] < c) low = middle + 1;
    else high = middle;
  }
  return low < font->count && font->codes[low] == c ? &font->glyphs[low] : &font->glyphs[0]; // the first one is the box for what isn't there
}

fx mcu_text_width(const look *l, const char *text, const char *end) {
  fx w = 0;
  while (text < end) w += mcu_glyph_of(l->font, &text)->advance + l->tracking;
  return w;
}

const char *mcu_line(const look *l, const char *text, const char *end, fx width, const char **line_end) {
  fx w = 0;
  const char *space = NULL, *p = text;
  while (p < end) {
    const char *at = p;
    if (*p == '\n') return *line_end = p, p + 1;
    if (*p == ' ') space = p;
    w += mcu_glyph_of(l->font, &p)->advance + l->tracking;
    if (w > width + 1 && *at != ' ' && at > text) {
      if (space) return *line_end = space, space + 1;
      return *line_end = at, at;
    }
  }
  *line_end = end;
  return NULL;
}

int mcu_lines(const look *l, fx width) {
  if (!l->text) return 0;
  if (l->overflow != MOS_OVERFLOW_WRAP && l->max_lines <= 1) return 1;
  const char *p = l->text->text, *end = p + l->text->bytes, *stop;
  int lines = 0;
  do lines++, p = mcu_line(l, p, end, width, &stop);
  while (p && !(l->max_lines && lines == l->max_lines));
  return lines;
}

void mos_text_measure(mos_str text, const mos_font *font, mos_opt_f64 width, int32_t max_lines, mos_text_size *size) {
  look l = {.text = text, .max_lines = (uint16_t)max_lines, .line = from_program(font->line), .tracking = (int16_t)from_program(font->tracking)};
  l.font = mcu_font_of(font);
  int lines = mcu_lines(&l, width.has ? from_program(width.value) : LIMITLESS);
  *size = (mos_text_size){.width = mcu_text_width(&l, text->text, text->text + text->bytes) / 64.0, .height = l.line / 64.0 * lines, .lines = lines};
}
