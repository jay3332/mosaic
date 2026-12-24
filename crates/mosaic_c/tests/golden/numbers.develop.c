// ===== numbers_26.c
// Made by the Mosaic compiler. Changes are lost.
#include "mosaic/program.h"

MOS_LIST(List_int, int32_t, mos_plain4)

int32_t f_sum(List_int xs) {
#line 3 "numbers.mos"
  int32_t total = 0;
  MOS_EACH(int32_t, x, xs) total = mos_add_i32(total, *x, MOS_AT(26, 4));
  return total;
}

#line 14 "numbers_26.c"
MOS_LIST(List_float, double, mos_plain8)
int32_t f_min_int(int32_t a, int32_t b);

double f_dot(List_float a, List_float b) {
#line 8 "numbers.mos"
  double total = 0.0;
  for (int32_t i = 0, t1 = f_min_int((int32_t)a->head.count, (int32_t)b->head.count); i < t1; i++) total += a->at[i] * b->at[i];
  return total;
}

#line 25 "numbers_26.c"
MOS_LIST(List_bool, bool, mos_plain1)

int32_t f_sieve(int32_t n) {
#line 13 "numbers.mos"
  bool t1 = true;
#line 13 "numbers.mos"
  List_bool is_prime = (List_bool)mos_list_repeat(&t1, mos_add_i32(n, 1, MOS_AT(26, 13)), &mos_plain1);
  int32_t count = 0;
  bool *is_prime_at = List_bool_own(&is_prime);
#line 15 "numbers.mos"
  for (int32_t i = 2; i <= n; i++) {
#line 15 "numbers.mos"
    if (is_prime_at[i]) {
#line 17 "numbers.mos"
      count = mos_add_i32(count, 1, MOS_AT(26, 17));
      int32_t j = mos_mul_i32(i, 2, MOS_AT(26, 18));
      while (j <= n) {
#line 19 "numbers.mos"
        is_prime_at[j] = false;
#line 19 "numbers.mos"
        j = mos_add_i32(j, i, MOS_AT(26, 19));
      }
    }
  }
#line 22 "numbers.mos"
  List_bool_drop(is_prime);
#line 22 "numbers.mos"
  return count;
}


// ===== numbers_6.c
// Made by the Mosaic compiler. Changes are lost.
#include "mosaic/program.h"

enum { ORDER_LESS, ORDER_EQUAL, ORDER_GREATER };

uint8_t f_int_compare(int32_t self, int32_t other) {
#line 166 "std/core/numbers.mos"
  if (self < other) return ORDER_LESS;
#line 166 "std/core/numbers.mos"
  return self > other ? ORDER_GREATER : ORDER_EQUAL;
}


// ===== types_12.c
// Made by the Mosaic compiler. Changes are lost.
#include "mosaic/program.h"

uint8_t f_int_compare(int32_t self, int32_t other);
enum { ORDER_LESS, ORDER_EQUAL, ORDER_GREATER };

int32_t f_min_int(int32_t a, int32_t b) {
#line 140 "std/core/types.mos"
  uint8_t t1 = f_int_compare(b, a);
#line 140 "std/core/types.mos"
  if (t1 == ORDER_LESS) return b;
#line 140 "std/core/types.mos"
  return a;
}


