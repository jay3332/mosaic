// ===== program.c
// Made by the Mosaic compiler. Changes are lost.
#include "mosaic/program.h"

typedef struct Point_2 {
  int32_t x;
  int32_t y;
} Point_2;

int32_t f_squared(Point_2 p) {
  return mos_add_i32(mos_mul_i32(p.x, p.x, MOS_AT(0, 4)), mos_mul_i32(p.y, p.y, MOS_AT(0, 4)), MOS_AT(0, 4));
}

static const mos_type Point_2_type = {sizeof(Point_2), NULL, NULL};
MOS_LIST(List_Point_2, Point_2, Point_2_type)
MOS_OPTIONAL(Opt_Point_2, Point_2);

Opt_Point_2 f_nearest(List_Point_2 points, int32_t limit) {
  Opt_Point_2 found = {.has = false};
  int32_t least = limit;
  MOS_EACH(Point_2, p, points) {
    int32_t size = mos_add_i32(mos_mul_i32(p->x, p->x, MOS_AT(0, 4)), mos_mul_i32(p->y, p->y, MOS_AT(0, 4)), MOS_AT(0, 4));
    if (size < least) {
      least = size;
      found = (Opt_Point_2){.value = *p, .has = true};
    }
  }
  return found;
}


