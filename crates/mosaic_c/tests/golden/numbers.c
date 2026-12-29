// ===== program.c
// Made by the Mosaic compiler. Changes are lost.
#include "mosaic/program.h"

MOS_LIST(List_int, int32_t, mos_plain4)

int32_t f_rows(List_int cells, int32_t width, int32_t height) {
  int32_t sum = 0;
  uint32_t cells_count = cells->head.count;
  mos_span t3 = mos_span_range(mos_span_of(0), mos_span_of(height), true);
  mos_span t4 = mos_span_range(mos_span_of(0), mos_span_of(width), true);
  if (mos_span_within(mos_span_add(mos_span_mul(t3, mos_span_of(width)), t4), cells_count)) {
    for (int32_t y = 0; y < height; y++) {
      for (int32_t x = 0; x < width; x++) {
        sum = mos_wrapping_add_i32(sum, cells->at[mos_sure_index(mos_sure_add_i32(mos_sure_mul_i32(y, width, MOS_AT(0, 28)), x, MOS_AT(0, 28)), cells_count, MOS_AT(0, 28))]);
      }
    }
  }
  else {
    for (int32_t y = 0; y < height; y++) {
      for (int32_t x = 0; x < width; x++) {
        sum = mos_wrapping_add_i32(sum, cells->at[mos_index(mos_add_i32(mos_mul_i32(y, width, MOS_AT(0, 28)), x, MOS_AT(0, 28)), cells_count, MOS_AT(0, 28))]);
      }
    }
  }
  return sum;
}


