// ===== program.c
// Made by the Mosaic compiler. Changes are lost.
#include "mosaic/program.h"

MOS_LIST(List_int, int32_t, mos_plain4)

int32_t f_sum_2(List_int xs) {
  int32_t total = 0;
  MOS_EACH(int32_t, x, xs) total = mos_add_i32(total, *x, MOS_AT(0, 3));
  return total;
}

MOS_LIST(List_float, double, mos_plain8)

double f_dot(List_float a, List_float b) {
  double total = 0.0;
  int32_t a_2 = (int32_t)a->head.count;
  int32_t b_2 = (int32_t)b->head.count;
  for (int32_t i = 0, t1 = b_2 < a_2 ? b_2 : a_2; i < t1; i++) total += a->at[i] * b->at[i];
  return total;
}

MOS_LIST(List_bool, bool, mos_plain1)

int32_t f_sieve(int32_t n) {
  bool t1 = true;
  List_bool is_prime = (List_bool)mos_list_repeat(&t1, mos_add_i32(n, 1, MOS_AT(0, 12)), &mos_plain1);
  int32_t count = 0;
  bool *is_prime_at = List_bool_own(&is_prime);
  for (int32_t i = 2; i <= n; i++) {
    if (is_prime_at[i]) {
      count = mos_add_i32(count, 1, MOS_AT(0, 16));
      int32_t j = mos_mul_i32(i, 2, MOS_AT(0, 17));
      while (j <= n) {
        is_prime_at[j] = false;
        j = mos_add_i32(j, i, MOS_AT(0, 18));
      }
    }
  }
  List_bool_drop(is_prime);
  return count;
}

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


