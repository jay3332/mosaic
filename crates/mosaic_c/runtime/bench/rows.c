// What the operations of js-framework-benchmark cost in the program itself, without a scene: the best of many runs, in microseconds.
#define main program_main
#include "../examples/rows.c"
#undef main
#line 6 "bench/rows.c"
#include <stdio.h>
#include <stdlib.h>
#include <time.h>

#include "null_scene.h"

static App *self;
static double now_us(void) {
  struct timespec t;
  timespec_get(&t, TIME_UTC);
  return (double)t.tv_sec * 1e6 + (double)t.tv_nsec / 1e3;
}
static void measure(const char *name, int32_t before, void (*run)(void)) {
  double best = 1e12;
  uint64_t done = 0;
  for (int i = 0; i < 40; i++) {
    App_create(self, 0), mos_settle();
    if (before) App_create(self, before), mos_settle();
    done = operations;
    double start = now_us();
    run();
    mos_settle();
    double took = now_us() - start;
    done = operations - done;
    if (took < best) best = took;
  }
  printf("%-28s %9.1f us %7u operations\n", name, best, (unsigned)done);
}
static void create(void) { App_create(self, 1000); }
static void create_many(void) { App_create(self, 10000); }
static void change(void) { App_change(self); }
static void swap(void) { App_swap(self); }
static void select_one(void) {
  self->selected = (mos_opt_i32){self->rows->at[500].id, true};
  mos_changed(&self->inst, APP_SELECTED, 0);
}
static void remove_one(void) { App_63_click(self->for_59.items[500], NULL); }
static void clear(void) { App_create(self, 0); }
static void append(void) { App_add_click(self); }

int main(void) {
  static const mos_surroundings around = {.window_width = 800, .window_height = 600, .can_hover = true, .visible = true, .active = true};
  mos_start(&app);
  self = (App *)mos_window_open(0, 1, &around);
  mos_settle();
  measure("create 1,000", 0, create);
  measure("replace 1,000", 1000, create);
  measure("update every 10th of 1,000", 1000, change);
  measure("select 1 of 1,000", 1000, select_one);
  measure("swap 2 of 1,000", 1000, swap);
  measure("remove 1 of 1,000", 1000, remove_one);
  measure("create 10,000", 0, create_many);
  measure("append 1,000 to 10,000", 10000, append);
  measure("update every 10th of 10,000", 10000, change);
  measure("clear 10,000", 10000, clear);
  mos_window_closed(&self->inst.frame);
  mos_end();
  return 0;
}
