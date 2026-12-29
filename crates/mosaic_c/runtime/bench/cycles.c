// Whether memory grows while rows come and go: 60,000 random operations of examples/rows.mos, and after each a component that nothing but its own
// function keeps, with a task that waits. Each 10,000 operations it prints what the program has from the system. Linux with glibc.
//
//   cc -O2 -std=gnu11 -ffp-contract=off -Iinclude -Iexamples bench/cycles.c src/*.c -lm -o cycles && ./cycles
#include <malloc.h>
#include <stdio.h>
#include <stdlib.h>
#include <unistd.h>

#define main program_main
#include "../examples/rows.c"
#undef main
#include "null_scene.h"
void mos_focus_to(mos_node n, const void *instance, mos_str id) { MOS_UNUSED(n), MOS_UNUSED(instance), MOS_UNUSED(id); }
void mos_focus_or(mos_node n, const void *instance) { MOS_UNUSED(n), MOS_UNUSED(instance); }
void mos_node_claim(mos_node n, const void *gesture) { MOS_UNUSED(n), MOS_UNUSED(gesture); }

MOS_FN0(Fn_void, void)
typedef struct Holder {
  mos_inst inst;
  Fn_void undo;
} Holder;
typedef struct {
  struct Fn_void_data fn;
  Holder *of;
} Holder_undo;
static void Holder_drop(mos_frame *f) {
  if (((Holder *)f)->undo) Fn_void_drop(((Holder *)f)->undo);
}
static void Holder_visit(const void *f, mos_visitor *v) { mos_see_fn(v, &((const Holder *)f)->undo->head); }
static void undo_drop(void *fn) { mos_frame_drop(&((Holder_undo *)fn)->of->inst.frame); }
static void undo_visit(const void *fn, mos_visitor *v) { mos_see(v, ((const Holder_undo *)fn)->of, mos_frame_visit); }
static void undo_call(const struct Fn_void_data *fn) { MOS_UNUSED(fn); }
static bool nap_run(mos_task *task) {
  if (task->state) return true;
  mos_wait_start(task, 1);
  mos_wait_for(task, 0, 0, mos_sleep(1000));
  return false;
}
static void circle(void) {
  static const mos_kind kind = {.name = "Holder", .size = sizeof(Holder), .drop = Holder_drop, .visit = Holder_visit};
  static const mos_fn_kind undo_kind = {sizeof(Holder_undo), undo_drop, undo_visit MOS_FN_MARK(NULL)};
  static const mos_task_kind nap_kind = {sizeof(mos_task), 0, 0, nap_run, NULL, NULL};
  Holder *h = mos_frame_new(&kind, MOS_FRAME_INST, NULL, 0, 0);
  h->undo = mos_fn_new(&(Holder_undo){{MOS_FN_OWNED(&undo_kind), undo_call}, mos_frame_keep(&h->inst.frame)}.fn.head);
  mos_task nap = {.kind = &nap_kind};
  mos_task_own(&h->inst, mos_task_go(&nap));
  mos_frame_remove(&h->inst.frame, false);
}

static void report(int done) {
  long all, resident = 0;
  FILE *f = fopen("/proc/self/statm", "r");
  if (f) {
    if (fscanf(f, "%ld %ld", &all, &resident) != 2) resident = 0;
    fclose(f);
  }
  struct mallinfo2 m = mallinfo2();
  printf("%6d operations: %ld KB resident, %zu KB from malloc\n", done, resident * (sysconf(_SC_PAGESIZE) / 1024), (m.uordblks + m.hblkhd) / 1024);
}

static uint32_t below(uint32_t n) {
  static uint64_t x = 1;
  x = x * UINT64_C(6364136223846793005) + 1442695040888963407;
  return (uint32_t)((x >> 32) * n >> 32);
}

int main(void) {
  static const mos_surroundings around = {.window_width = 800, .window_height = 600, .visible = true, .active = true};
  mos_start(&app);
  App *self = (App *)mos_window_open(0, 1, &around);
  mos_settle();
  for (int i = 0; i <= 60000; i++) {
    switch (below(6)) {
      case 0: App_create(self, (int32_t)below(300)); break;
      case 1: App_add_click(self); break;
      case 2: App_change(self); break;
      case 3: App_swap(self); break;
      case 4: if (self->for_59.count) App_63_click(self->for_59.items[below(self->for_59.count)], NULL); break;
      case 5: App_create(self, 0); break;
    }
    circle();
    mos_settle();
    if (i % 10000 == 0) App_create(self, 0), mos_settle(), report(i);
  }
  mos_window_closed(&self->inst.frame);
  mos_end();
#if defined(MOS_COUNT_BLOCKS)
  if (mos_blocks) return printf("%d blocks were not freed\n", (int)mos_blocks), 1;
#endif
  return 0;
}
