// Everything that stops a program, each in a process of its own: `stops 0`, `stops 1`, … print why; `stops N` prints "end" when there are no more.
#include "mosaic/json.h"
#include "test.h"

MOS_LIST(ints, int32_t, mos_plain4)
MOS_FN0(fn_int, int32_t)

static volatile int32_t zero = 0;
static volatile double not_a_number = 0;
#define HERE MOS_AT(1, __LINE__)

static ints three(void) {
  ints xs = ints_new(0);
  for (int32_t i = 0; i < 3; i++) ints_push(&xs, i);
  return xs;
}
static int32_t deep(int32_t n) {
  volatile char room[64];
  MOS_CHECK_DEPTH(MOS_AT(1, 77));
  room[0] = (char)n;
  if (n < 0) return 0;
  return deep(n + 1) + room[0];
}
static int runs;
static bool always(mos_inst *i) {
  mos_due(MOS_AT(1, 77));
  runs++;
  return mos_changed(i, 1, 0), true;
}
static bool loads(mos_inst *i) {
  mos_due_load(MOS_AT(1, 78));
  return mos_changed(i, 1, 0), true;
}
static bool often(mos_inst *i) { // without mos_due, and 100 times
  return MOS_UNUSED(i), ++runs <= 100;
}
static void no_update(mos_frame *f, uint32_t dirty) { MOS_UNUSED(f), MOS_UNUSED(dirty); }
static bool sleepy(mos_inst *i) { // makes a task ready in each round
  if (++runs <= 100) mos_changed(i, 0, 0);
  return runs <= 100;
}
static void missing(mos_inst *i, void *now) { MOS_UNUSED(i), MOS_UNUSED(now), (void)mos_index(3, (uint32_t)zero + 2, MOS_AT(1, 79)); }
static bool misses(mos_inst *i) { // what it looks at has no value, in each round
  if (mos_has_value(i, missing, NULL)) return true;
  return mos_put_off(i, missing), false;
}
static void settle(const mos_kind *kind, uint32_t cells) {
  mos_inst *i = mos_frame_new(kind, MOS_FRAME_INST, NULL, 0, 0);
  mos_changed(i, cells, 0);
  mos_settle();
  printf("%d runs\n", runs);
}

static void stop_with(int number) {
  int32_t most = INT32_MAX - zero, least = INT32_MIN + zero;
#line 100
  switch (number) {
    case 0: mos_add_i32(most, 1, HERE); break;
    case 1: mos_sub_i32(least, 1, HERE); break;
    case 2: mos_mul_i32(most, 2, HERE); break;
    case 3: mos_neg_i32(least, HERE); break;
    case 4: mos_div_i32(least, zero - 1, HERE); break;
    case 5: mos_div_i32(1, zero, HERE); break;
    case 6: mos_rem_i32(1, zero, HERE); break;
    case 7: mos_add_i8((int8_t)(zero + 127), 1, HERE); break;
    case 8: mos_sub_u8((uint8_t)zero, 1, HERE); break;
    case 9: mos_mul_u16((uint16_t)(zero + 65535), 2, HERE); break;
    case 10: mos_add_i64(INT64_MAX - zero, 1, HERE); break;
    case 11: mos_sub_i64(INT64_MIN + zero, 1, HERE); break;
    case 12: mos_mul_i64(INT64_MAX - zero, 3, HERE); break;
    case 13: mos_mul_i64(INT64_MIN + zero, -1, HERE); break;
    case 14: mos_add_u64(UINT64_MAX - (uint64_t)zero, 1, HERE); break;
    case 15: mos_sub_u64((uint64_t)zero, 1, HERE); break;
    case 16: mos_mul_u64(UINT64_MAX - (uint64_t)zero, 2, HERE); break;
    case 17: mos_neg_u32((uint32_t)zero + 1, HERE); break;
    case 18: mos_div_i64(INT64_MIN + zero, -1, HERE); break;
    case 19: mos_div_u64(1, (uint64_t)zero, HERE); break;
    case 20: mos_shl_i32(1, zero + 32, HERE); break;
    case 21: mos_shr_i32(1, zero - 1, HERE); break;
    case 22: mos_shl_u8(1, zero + 8, HERE); break;
    case 23: mos_truncate(2147483648.0 + zero, HERE); break;
    case 24: mos_round(2147483647.5 + zero, HERE); break;
    case 25: mos_floor_i32(-2147483648.5 + zero, HERE); break;
    case 26: mos_ceil(not_a_number / not_a_number, HERE); break;
    case 27: mos_truncate(1 / not_a_number, HERE); break;
    case 28: mos_str_fixed(1.5, zero + 101, HERE); break;
    case 29: mos_str_fixed(1.5, zero - 1, HERE); break;
    case 30: ints_at(three(), zero + 3, HERE); break;
    case 31: ints_at(three(), zero - 1, HERE); break;
    case 32: {
      ints xs = three();
      *ints_change(&xs, zero + 5, HERE) = 1;
      break;
    }
    case 33: {
      ints xs = three();
      ints_insert(&xs, 1, zero + 4, HERE);
      break;
    }
    case 34: mos_stop_text("program.panic", "the program says so", HERE); break;
    case 35:
      mos_stack_end = (const char *)__builtin_frame_address(0) - 100000;
      deep(0);
      break;
    case 36: mos_free(mos_alloc(SIZE_MAX / 4 * 3 + (size_t)zero), 1); break;
    case 37: mos_list_new(UINT32_MAX, 4); break;
    case 38: {
      static const mos_kind kind = {.size = sizeof(mos_inst), .watch = always};
      settle(&kind, 1);
      break;
    }
    case 39: { // no `watch` starts in round 101, but a view is out of date
      static const mos_kind kind = {.size = sizeof(mos_inst), .watch = often, .update = no_update};
      settle(&kind, 1);
      break;
    }
    case 40: { // nothing is left after round 100
      static const mos_kind kind = {.size = sizeof(mos_inst), .watch = sleepy, .update = no_update};
      settle(&kind, 0);
      exit(0);
    }
    case 41:
    case 42: {
      mos_writer w;
      mos_json_begin(&w, false);
      for (int i = 0; i < 959 + number; i++) mos_json_open(&w, '[');
      for (int i = 0; i < 959 + number; i++) mos_json_close(&w, ']');
      mos_str s = mos_json_text(&w);
      printf("%d brackets\n", (int)s->bytes);
      if (number == 41) exit(0);
      break;
    }
    case 43: {
      static const mos_kind kind = {.size = sizeof(mos_inst), .watch = often, .fetch = loads};
      settle(&kind, 1);
      break;
    }
    case 44: {
      static const mos_kind kind = {.size = sizeof(mos_inst), .watch = misses};
      settle(&kind, 1);
      break;
    }
    default: printf("end\n"); exit(0);
  }
  printf("case %d goes on\n", number);
}

int main(int argc, char **argv) {
  static const char *const files[] = {"other.mos", "stops.mos"};
  static const mos_app app = {.interface = MOS_INTERFACE, .files = files};
  mos_start(&app);
  stop_with(argc > 1 ? atoi(argv[1]) : 0);
  return 1;
}
