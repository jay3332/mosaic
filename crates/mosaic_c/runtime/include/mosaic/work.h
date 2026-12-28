// Work in the background. So far it runs in place: in a turn of its own, as a part of the task that waits for it.
#ifndef MOSAIC_WORK_H
#define MOSAIC_WORK_H

#include "inst.h"

// `in_background(work)`: `kind` is that of the result, and `run` calls the function value.
typedef struct mos_work_kind {
  mos_task_kind task;
  void (*run)(mos_fn *work, void *result);
} mos_work_kind;
typedef struct mos_work_task {
  mos_task task;
  mos_fn *work;
} mos_work_task; // the result follows
bool mos_work_run(mos_task *task);
void mos_work_cancel(mos_task *task);
#define MOS_WORK_KIND(T, drop_result, run) \
  { {sizeof(mos_work_task) + sizeof(T), sizeof(mos_work_task), sizeof(T), mos_work_run, mos_work_cancel, drop_result}, run }
#define MOS_WORK_KIND_VOID(run) \
  { {sizeof(mos_work_task), 0, 0, mos_work_run, mos_work_cancel, NULL}, run }

// Gives what every async function gives. The function value is taken over, and has everything that it reads. What it prints and its stop belong to the
// turn in which it arrives, and of one that is cancelled before, nothing has happened.
mos_task *mos_background(const mos_work_kind *kind, mos_fn *given);

// `until(holds)` of `std.tasks`, when it doesn't hold yet. `kind` calls the function value, which gives a `bool` and is taken over. Of several that
// wait, only one goes on at a time, the one that has waited longest, once no other task is ready.
mos_task *mos_until(const mos_work_kind *kind, mos_fn *given);

// An `async computed` that only computes: a run that is outdated may still arrive, but only for a while.
typedef struct mos_late {
  mos_run run; // the time that it has
  mos_inst *owner;
  bool is_over;
} mos_late;
// Its inputs have changed. Whether `run`, which is on its way, goes on: for `ms` from the first time that this says so.
bool mos_may_go_on(mos_late *late, mos_inst *owner, const mos_run *run, double ms);
// The run isn't outdated, or there is none any more.
void mos_is_current(mos_late *late);

#endif
