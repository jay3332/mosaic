// ===== program.c
// Made by the Mosaic compiler. Changes are lost.
#include "mosaic/program.h"

MOS_LIST(List_float, double, mos_plain8)
static double f_weighed(const double *xs_at, uint32_t xs_count, double by);

static double f_weighed(const double *xs_at, uint32_t xs_count, double by) {
  MOS_CHECK_DEPTH(MOS_AT(0, 7));
  double sum = 0.0;
  MOS_EACH_OF(double, x, xs_at, xs_count) sum += *x * by;
  const double *t1 = (uint32_t)0 < xs_count ? &xs_at[(uint32_t)0] : NULL;
  if (t1 != NULL) sum -= *t1;
  for (int32_t i = 1; i < (int32_t)xs_count; i++) sum += xs_at[i] * xs_at[i - 1];
  double t4;
  if (sum > 100.0) {
    mos_cut t3 = mos_cut_of(xs_count, 1, 2147483647);
    t4 = f_weighed(xs_at + t3.from, t3.count, by / 2.0);
  }
  else t4 = sum;
  return t4;
}

double f_total(List_float xs) {
  double t2 = f_weighed(xs->at, xs->head.count, 1.0);
  mos_cut t1 = mos_cut_of(xs->head.count, 1, 3);
  return t2 + f_weighed(xs->at + t1.from, t1.count, 2.0);
}

static void f_blend(List_float *into, const double *up_at, uint32_t up_count, const double *row_at, uint32_t row_count, int32_t at) {
  for (int32_t x = 0; x < (int32_t)row_count; x++) {
    if (x > 0 && x < (int32_t)up_count) {
      int32_t t2 = mos_add_i32(at, x, MOS_AT(0, 24));
      double t3 = (up_at[x] + row_at[x] + row_at[x - 1] + f_weighed(up_at, up_count, 0.5)) / 4.0;
      *List_float_change(into, t2, MOS_AT(0, 24)) = t3;
    }
  }
}

List_float f_soften(List_float rows, int32_t width) {
  List_float out = List_float_keep(rows);
  for (int32_t y = 1, t1 = mos_div_i32((int32_t)rows->head.count, width, MOS_AT(0, 18)); y < t1; y++) {
    mos_cut t2 = mos_cut_of(out->head.count, mos_sub_i32(mos_mul_i32(y, width, MOS_AT(0, 18)), width, MOS_AT(0, 18)), mos_mul_i32(y, width, MOS_AT(0, 18)));
    List_float t3 = List_float_new(t2.count);
    for (uint32_t i = 0; i < t2.count; i++) t3->at[i] = (out->at + t2.from)[i];
    if (t2.count > 0) t3->head.count = t2.count;
    List_float t4 = t3;
    mos_cut t5 = mos_cut_of(out->head.count, mos_mul_i32(y, width, MOS_AT(0, 18)), mos_add_i32(mos_mul_i32(y, width, MOS_AT(0, 18)), width, MOS_AT(0, 18)));
    List_float t6 = List_float_new(t5.count);
    for (uint32_t i = 0; i < t5.count; i++) t6->at[i] = (out->at + t5.from)[i];
    if (t5.count > 0) t6->head.count = t5.count;
    List_float t7 = t6;
    f_blend(&out, t4->at, t2.count, t7->at, t5.count, mos_mul_i32(y, width, MOS_AT(0, 18)));
    List_float_drop(t7);
    List_float_drop(t4);
  }
  return out;
}

static mos_strs f_again(mos_strs names, int32_t count);

static mos_strs f_again(mos_strs names, int32_t count) {
  MOS_CHECK_DEPTH(MOS_AT(0, 31));
  if (count > 5) return f_again(names, count - 5);
  mos_strs out = mos_strs_keep(names);
  mos_cut t1 = mos_cut_of(names->head.count, count < 0 ? 0 : count, 2147483647);
  MOS_EACH_OF(mos_str, name, names->at + t1.from, t1.count) mos_strs_push(&out, mos_str_keep(*name));
  mos_strs t2 = out;
  mos_strs_drop(names);
  return t2;
}

mos_strs f_kept(mos_strs names) {
  return f_again(mos_strs_slice(mos_strs_keep(names), 0, 2), (int32_t)names->head.count);
}


