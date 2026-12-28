// Work in the background.
#include "mosaic/work.h"
#if defined(MOS_TESTS)
#include "mosaic/test.h"
#endif

bool mos_work_run(mos_task *task) {
  mos_work_task *t = (mos_work_task *)task;
  ((const mos_work_kind *)(const void *)task->kind)->run(t->work, t + 1);
  if (mos_left(t->work)) mos_fn_free(t->work);
  return true;
}
void mos_work_cancel(mos_task *task) {
  mos_fn *work = ((mos_work_task *)task)->work;
  if (mos_left(work)) mos_fn_free(work);
}

static mos_task *start(const mos_work_kind *kind, mos_fn *given, mos_task *until) {
  mos_work_task *t = (mos_work_task *)mos_op_new(&kind->task);
  t->work = given;
  mos_wait_start(&t->task, 1);
  mos_wait_for(&t->task, 0, 0, until);
  return &t->task;
}
// A timer is always a turn of its own, and those that are due at the same time go on in their order.
mos_task *mos_background(const mos_work_kind *kind, mos_fn *given) { return start(kind, given, mos_sleep(0)); }
#if defined(MOS_TESTS)
mos_task *mos_test_work(mos_inst *owner, const mos_work_kind *kind, mos_fn *given) {
  return start(kind, given, mos_test_work_wait(owner));
}
#endif

// `async computed` ----------------------------------------------------------------------------------------------------

static void time_is_over(mos_run *run, void *result) {
  MOS_UNUSED(result);
  mos_late *late = (mos_late *)(void *)run;
  late->is_over = true;
  mos_changed(late->owner, 0, 0);
}
bool mos_may_go_on(mos_late *late, mos_inst *owner, const mos_run *run, double ms) {
  if (!run->task || late->is_over) return false;
  if (!late->run.task) {
    late->owner = owner;
    late->run.told = time_is_over;
#if defined(MOS_TESTS)
    mos_run_go(&late->run, owner, mos_test_wait(owner, ms), NULL);
#else
    mos_run_go(&late->run, owner, mos_sleep(ms), NULL);
#endif
  }
  return true;
}
void mos_is_current(mos_late *late) {
  mos_run_stop(&late->run);
  late->is_over = false;
}
