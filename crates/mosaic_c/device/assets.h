// Letters and icons that tools/assets.py has drawn: 4 bits for each pixel, the left one in the upper half, each row from a new byte on.
#ifndef MCU_ASSETS_H
#define MCU_ASSETS_H

#include <stdint.h>

typedef struct mcu_glyph {
  uint16_t at;     // its first byte in `bits`
  int16_t advance; // in 1/64 px
  int8_t x, y;     // of its first pixel, from the pen and down from the baseline
  uint8_t width, height;
} mcu_glyph;
typedef struct mcu_font {
  uint8_t size;
  uint16_t weight, count;
  int16_t ascent, descent; // in 1/64 px
  const uint16_t *codes;   // in order, one for each glyph
  const mcu_glyph *glyphs;
  const uint8_t *bits;
} mcu_font;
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
