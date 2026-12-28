// ===== program.c
// Made by the Mosaic compiler. Changes are lost.
#include "mosaic/program.h"
#include "mosaic/lanes.h"

MOS_LIST(List_Share, uint8_t, mos_plain1)

List_Share f_shares(void) {
  static MOS_LIST_LITERAL(t1, uint8_t, 3) = MOS_ITEMS(3, 20, 30, 50);
  return MOS_LIST_OF(List_Share, t1);
}

mos_bytes f_bytes_2(void) {
  static MOS_LIST_LITERAL(t1, uint8_t, 3) = MOS_ITEMS(3, 1, 2, 250);
  return MOS_LIST_OF(mos_bytes, t1);
}

static uint8_t f_brighter_reference(uint8_t a, uint8_t by) {
  return mos_clamped_u8((int32_t)a + (int32_t)by);
}

#if defined(MOS_WIDE)
MOS_WIDE mos_lanes32_u8 f_brighter_simd_wide(mos_lanes32_u8 a, mos_lanes32_u8 by) {
  return mos_lanes32_saturating_add_u8(a, by);
}
#endif

MOS_LANES mos_lanes16_u8 f_brighter_simd(mos_lanes16_u8 a, mos_lanes16_u8 by) {
  return mos_lanes16_saturating_add_u8(a, by);
}

MOS_LOCAL void f_brighter_over_each(uint8_t *out, const uint8_t *x0, const uint8_t *x1, uint32_t count) {
  for (uint32_t i = 0; i < count; i++) out[i] = f_brighter_reference(x0[i], x1[i]);
}
#if defined(MOS_WIDE)
MOS_LANES_LOOP void f_brighter_over_lanes_wide(uint8_t *out, const uint8_t *x0, const uint8_t *x1, uint32_t count) {
  uint32_t i = 0;
  for (; count - i >= mos_lanes32_count; i += mos_lanes32_count) mos_lanes32_store_u8(out + i, f_brighter_simd_wide(mos_lanes32_load_u8(x0 + i), mos_lanes32_load_u8(x1 + i)));
  if (i == count) return;
  size_t left = count - i;
  uint8_t rest0[mos_lanes32_count] = {0};
  memcpy(rest0, x0 + i, left * sizeof(rest0[0]));
  uint8_t rest1[mos_lanes32_count] = {0};
  memcpy(rest1, x1 + i, left * sizeof(rest1[0]));
  uint8_t rest[mos_lanes32_count];
  mos_lanes32_store_u8(rest, f_brighter_simd_wide(mos_lanes32_load_u8(rest0), mos_lanes32_load_u8(rest1)));
  memcpy(out + i, rest, left * sizeof(rest[0]));
}
#endif
MOS_LANES_LOOP void f_brighter_over_lanes(uint8_t *out, const uint8_t *x0, const uint8_t *x1, uint32_t count) {
  uint32_t i = 0;
  for (; count - i >= mos_lanes16_count; i += mos_lanes16_count) mos_lanes16_store_u8(out + i, f_brighter_simd(mos_lanes16_load_u8(x0 + i), mos_lanes16_load_u8(x1 + i)));
  if (i == count) return;
  size_t left = count - i;
  uint8_t rest0[mos_lanes16_count] = {0};
  memcpy(rest0, x0 + i, left * sizeof(rest0[0]));
  uint8_t rest1[mos_lanes16_count] = {0};
  memcpy(rest1, x1 + i, left * sizeof(rest1[0]));
  uint8_t rest[mos_lanes16_count];
  mos_lanes16_store_u8(rest, f_brighter_simd(mos_lanes16_load_u8(rest0), mos_lanes16_load_u8(rest1)));
  memcpy(out + i, rest, left * sizeof(rest[0]));
}
static mos_bytes f_brighter_over(mos_bytes x0, List_Share x1, mos_at at) {
  uint32_t count = x0->head.count;
  if (MOS_UNLIKELY(x1->head.count != count)) mos_stop_counts(count, x1->head.count, at);
  mos_bytes out = mos_bytes_new(count);
  if (count == 0) return out;
  out->head.count = count;
#if defined(MOS_WIDE)
  if (mos_has_avx2()) {
    f_brighter_over_lanes_wide(out->at, x0->at, x1->at, count);
    return out;
  }
#endif
  f_brighter_over_lanes(out->at, x0->at, x1->at, count);
  return out;
}

mos_bytes f_lit(void) {
  static MOS_LIST_LITERAL(t1, uint8_t, 3) = MOS_ITEMS(3, 1, 2, 250);
  static MOS_LIST_LITERAL(t2, uint8_t, 3) = MOS_ITEMS(3, 20, 30, 50);
  return f_brighter_over(MOS_LIST_OF(mos_bytes, t1), MOS_LIST_OF(List_Share, t2), MOS_AT(0, 13));
}

MOS_LOCAL void f_brighter_over_1_each(uint8_t *out, const uint8_t *x0, uint8_t x1, uint32_t count) {
  for (uint32_t i = 0; i < count; i++) out[i] = f_brighter_reference(x0[i], x1);
}
#if defined(MOS_WIDE)
MOS_LANES_LOOP void f_brighter_over_1_lanes_wide(uint8_t *out, const uint8_t *x0, uint8_t x1, uint32_t count) {
  uint32_t i = 0;
  mos_lanes32_u8 all1 = mos_lanes32_all_u8(x1);
  for (; count - i >= mos_lanes32_count; i += mos_lanes32_count) mos_lanes32_store_u8(out + i, f_brighter_simd_wide(mos_lanes32_load_u8(x0 + i), all1));
  if (i == count) return;
  size_t left = count - i;
  uint8_t rest0[mos_lanes32_count] = {0};
  memcpy(rest0, x0 + i, left * sizeof(rest0[0]));
  uint8_t rest[mos_lanes32_count];
  mos_lanes32_store_u8(rest, f_brighter_simd_wide(mos_lanes32_load_u8(rest0), all1));
  memcpy(out + i, rest, left * sizeof(rest[0]));
}
#endif
MOS_LANES_LOOP void f_brighter_over_1_lanes(uint8_t *out, const uint8_t *x0, uint8_t x1, uint32_t count) {
  uint32_t i = 0;
  mos_lanes16_u8 all1 = mos_lanes16_all_u8(x1);
  for (; count - i >= mos_lanes16_count; i += mos_lanes16_count) mos_lanes16_store_u8(out + i, f_brighter_simd(mos_lanes16_load_u8(x0 + i), all1));
  if (i == count) return;
  size_t left = count - i;
  uint8_t rest0[mos_lanes16_count] = {0};
  memcpy(rest0, x0 + i, left * sizeof(rest0[0]));
  uint8_t rest[mos_lanes16_count];
  mos_lanes16_store_u8(rest, f_brighter_simd(mos_lanes16_load_u8(rest0), all1));
  memcpy(out + i, rest, left * sizeof(rest[0]));
}
static mos_bytes f_brighter_over_1(mos_bytes x0, uint8_t x1, mos_at at) {
  uint32_t count = x0->head.count;
  MOS_UNUSED(at);
  mos_bytes out = mos_bytes_new(count);
  if (count == 0) return out;
  out->head.count = count;
#if defined(MOS_WIDE)
  if (mos_has_avx2()) {
    f_brighter_over_1_lanes_wide(out->at, x0->at, x1, count);
    return out;
  }
#endif
  f_brighter_over_1_lanes(out->at, x0->at, x1, count);
  return out;
}

mos_bytes f_all_lit(uint8_t by) {
  static MOS_LIST_LITERAL(t1, uint8_t, 3) = MOS_ITEMS(3, 1, 2, 250);
  return f_brighter_over_1(MOS_LIST_OF(mos_bytes, t1), by, MOS_AT(0, 14));
}


