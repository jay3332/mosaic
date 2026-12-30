// The scene of a chip: what `mosaic.h` asks of a runtime, without a system, threads and `double`.
//
// scene.c   nodes, their styles and values, events, the loop
// layout.c  sizes and positions, in 1/64 px without `float`
// paint.c   lines of 16-bit pixels
// system.c  what a chip has no answer for, or a short one
#ifndef MCU_SCENE_H
#define MCU_SCENE_H

#include <math.h>
#include <stdlib.h>

#include "assets.h"
#include "board.h"
#include "mosaic/inst.h"
#include "mosaic/list.h"

typedef int32_t fx; // 1/64 px. Weights and parts of something are in 1/65536
#define FX(px) ((fx)(px) * 64)
#define FX_ROUND(x) (((x) + 32) >> 6)
enum { LIMITLESS = FX(100000) };
// `min_width` and so on are one number too: a length, or one of these, or a part of the room that there is, as -1 - part.
enum { NONE = INT32_MIN, HUG };

enum { TOP, END, BOTTOM, START };
enum { ANY = 255 }; // `align` that nobody has set

// What the styles of a node come to. The first part decides about sizes, the second only about colors.
typedef struct look {
  fx width, height, min_width, max_width, min_height, max_height;
  int32_t fill;
  fx x, y; // `offset`
  int16_t pad[4], border[4], gap, line_gap, tracking;
  int16_t columns, column_min; // `column_min` is for as many as fit
  uint8_t width_is, height_is, align, align_self, justify, axis, clip, overflow, anchor;
  uint16_t max_lines;
  fx line;
  const mcu_font *font;
  mos_str text;
  uint32_t icon;
  struct {
    mos_color background, border[4], color, scrim;
    const mos_shadow *shadow;
    mos_color ring; // around it while keys have brought the focus. 0 is that of the parent, and UNSEEN is none
    uint8_t radius[4], opacity, text_align;
    bool disabled, checked, selected, focusable, read_only, multiline, modal;
    bool has_value; // of a text field: `text` isn't the placeholder
  } paint;
} look;

typedef struct value {
  uint8_t from, tag; // MOS_CONST, …
  union { float f32; int32_t i32; uint32_t u32; mos_str text; void *large; } as;
} value;
enum { UNSET = 16, TEXT, COPY }; // more places that a value can come from

typedef struct layer {
  mos_style *style;
  struct layer *next;
  value slots[];
} layer;
typedef struct ears {
  struct ears *next;
  const mos_handler *on;
  uint32_t count;
  void *cx;
} ears;
typedef struct arranger {
  mos_size (*arrange)(void *cx, mos_children children, mos_limits limits);
  void *cx;
} arranger;
typedef struct box { int16_t x0, y0, x1, y1; } box; // in pixels, without x1 and y1

typedef struct node {
  uint16_t parent, first, last, next, prev;
  uint8_t kind;
  uint16_t flags;
  layer *layers;
  ears *ears;
  arranger *arranger;
  look look;
  fx natural, least;    // widths of the content with its edges: in one line, and as narrow as it can be
  fx x, y, w, h, high;  // inside the parent; `high` is the height that the content asks for
  fx scrolled, content; // of a Scroll
  box shown;            // where it was painted
  int16_t top, bottom;  // everything in it, on the display
} node;
enum { // flags
  LOOK = 1, LOOK_BELOW = 2, SIZE = 4, SIZE_BELOW = 8, REPAINT = 16, FILLS_X = 32, FILLS_Y = 64, PRESSED = 128, PLACED = 256,
  GIVES = 512,   // a Scroll, or something that holds one: is less high where there is no room
  SHARED = 1024, // only in layout.c
  GIVEN = 2048,  // its height doesn't come from what is in it, so percentages of it have a meaning
};

enum { UNSEEN = 0x100 }; // a color without any alpha that isn't 0

extern box mcu_window;
extern uint32_t mcu_focus;    // or 0
extern bool mcu_is_by_key;    // keys have brought it
node *mcu_node(uint32_t n);
void mcu_mark(uint32_t n, uint32_t flag, uint32_t below);
void mcu_mark_all(uint32_t n);
MOS_INLINE const look *mcu_look(uint32_t n) { return &mcu_node(n)->look; }
bool mcu_is_apart(const node *n); // a layer, which its parent doesn't place
uint32_t mcu_hash(const char *text, size_t bytes);

// layout.c
void mcu_layout(uint32_t root, fx width, fx height);
void mcu_place(uint32_t root); // also finds what has to be painted again
void mcu_place_layer(uint32_t layer, box parent);

// Text
const mcu_font *mcu_font_of(const mos_font *font);
const mcu_glyph *mcu_glyph_of(const mcu_font *font, const char **text);
fx mcu_text_width(const look *l, const char *text, const char *end);
// Finds the end of the line that begins at `text`, and gives the start of the next one, or null.
const char *mcu_line(const look *l, const char *text, const char *end, fx width, const char **line_end);
int mcu_lines(const look *l, fx width);

// paint.c
void mcu_damage(box b);
void mcu_paint(uint32_t root, const uint16_t *layers, int layer_count, mos_color behind);

#endif
