// Letters and icons, which are drawn when a program is built: 4 bits for each pixel, the left one in the upper half, each row from a new byte on.
#ifndef MCU_ASSETS_H
#define MCU_ASSETS_H

#include <stdint.h>

typedef struct mcu_glyph {
  uint16_t at;     // its first byte in `bits`, divided by 4
  int16_t advance; // in 1/64 px
  int8_t x, y;     // of its first pixel, from the pen and down from the baseline
  uint8_t width, height;
} mcu_glyph;
typedef struct mcu_font {
  uint16_t size; // in 1/64 px
  uint16_t weight, count;
  uint8_t style; // mcu_style
  int16_t ascent, descent; // in 1/64 px
  const uint16_t *codes;   // in order, one for each glyph
  const mcu_glyph *glyphs;
  const uint8_t *bits;
} mcu_font;
// The lowest bit is for slanted letters, the next one for digits of equal width, and the others are of the mcu_hash of the family.
#define mcu_style(italic, tabular, hash) ((uint8_t)((italic) | (tabular) << 1 | (hash) << 2))
typedef struct mcu_icon {
  uint32_t path; // mcu_hash of its path
  uint8_t size;
  const uint8_t *bits;
} mcu_icon;

extern const mcu_font mcu_fonts[];
extern const mcu_icon mcu_icons[];
extern const uint16_t mcu_font_count, mcu_icon_count;
// How far each line of a corner is from the side, for four lines in it, in 1/16 px: for a radius of 1, then of 2, up to this one.
#define MCU_CORNERS 16
extern const uint8_t mcu_corners[];

#endif
