// Random async functions, timers, tasks that are values, and cancelling, against a model that looks through all calls each time. Both write down what
// they do, and that must be the same.
#include "test.h"
#include "mosaic/work.h"

// Functions -----------------------------------------------------------------------------------------------------------

typedef struct { uint8_t what, count, of[3]; } op;
enum { SAY, SLEEP, CALL, DEFER, RETURN, SPAWN, JOIN, OPS };
enum { FUNCTIONS = 12, LONGEST = 6 };
typedef struct { op ops[LONGEST]; uint32_t count; bool rests; } function;
static function functions[FUNCTIONS];

static void new_functions(void) {
  for (uint32_t i = 0; i < FUNCTIONS; i++) {
    function *f = &functions[i];
    f->count = below(LONGEST + 1);
    f->rests = false;
    for (uint32_t j = 0; j < f->count; j++) {
      op *o = &f->ops[j];
      o->what = (uint8_t)below(OPS);
      if (o->what == RETURN && below(2)) o->what = SLEEP;
      if (i == 0 && (o->what == CALL || o->what == SPAWN)) o->what = SLEEP; // functions call earlier ones, so all of them end
      o->count = (uint8_t)(1 + below(3));
      for (int k = 0; k < 3; k++) o->of[k] = (uint8_t)below(i ? i : 1);
    }
  }
  for (uint32_t i = FUNCTIONS - 3; i < FUNCTIONS; i++) functions[i].rests = true;
}

// What happened -------------------------------------------------------------------------------------------------------

typedef struct { char *at; uint32_t used, room; } history;
static history real, model;
static void note(history *h, const char *what, uint32_t id, uint32_t more) {
  if (h->used + 80 > h->room) h->at = realloc(h->at, h->room = h->room * 2 + 4096);
  h->used += (uint32_t)snprintf(h->at + h->used, 80, "%d: %s %u %u\n", (int)fake_time, what, id, more);
}

// With the runtime ----------------------------------------------------------------------------------------------------

typedef struct { mos_inst inst; mos_run run; mos_handle handles[4]; uint32_t number; } owner;
typedef struct {
  mos_task task;
  mos_str result;
  owner *self;
  const function *f;
  uint32_t id, pc, defers;
  mos_str kept, parts[3]; // `kept` is alive from the start to the end, `parts` are the results of an `await`
} frame;
static uint32_t real_id;

static bool frame_run(mos_task *task);
static void frame_cancel(mos_task *task);
static void drop_result(void *result) { mos_str_drop(*(mos_str *)result); }
static void drop_results(void *items, uint32_t count) {
  for (uint32_t i = 0; i < count; i++) mos_str_drop(((mos_str *)items)[i]);
}
static void keep_result(const void *items, uint32_t count) {
  for (uint32_t i = 0; i < count; i++) mos_keep(((const mos_str *)items)[i]);
}
static const mos_type result_type = {sizeof(mos_str), keep_result, drop_results};
static const mos_task_kind frame_kind = {sizeof(frame), offsetof(frame, result), sizeof(mos_str), frame_run, frame_cancel, drop_result};

static mos_task *start(owner *self, uint32_t number, mos_str *out) {
  frame f = {.task = {.kind = &frame_kind}, .self = self, .f = &functions[number], .id = real_id++};
  f.kept = mos_str_of_i64(real_id);
  mos_task *call = mos_task_go(&f.task);
  if (!call) *out = f.result;
  return call;
}

static void frame_defers(frame *f) {
  while (f->defers) note(&real, "defer", f->id, --f->defers);
}
static bool frame_run(mos_task *task) {
  frame *f = (frame *)task;
  switch (task->state) {
    case 0:
      note(&real, "start", f->id, 0);
      for (; f->pc < f->f->count; f->pc++) {
        const op *o = &f->f->ops[f->pc];
        if (o->what == SAY) {
          note(&real, "say", f->id, f->pc);
        } else if (o->what == DEFER) {
          f->defers++;
        } else if (o->what == RETURN) {
          break;
        } else if (o->what == SPAWN) {
          mos_str result = NULL;
          mos_task *call = start(f->self, o->of[0], &result);
          mos_handle h = mos_handle_new(&f->self->inst, call, &result, &result_type), *slot = &f->self->handles[o->of[1] % 4], old = *slot;
          *slot = h;
          if (old) mos_handle_drop(old);
        } else if (o->what == SLEEP) {
          mos_wait_start(task, 1);
          mos_wait_for(task, 0, 0, mos_sleep(o->of[0] % 5));
          if (task->waiting) return false;
          MOS_FALLTHROUGH;
          case 1:
            note(&real, "woke", f->id, f->pc);
        } else if (o->what == JOIN) {
          if (!f->self->handles[o->of[1] % 4]) continue;
          mos_wait_start(task, 2);
          mos_wait_for(task, 0, offsetof(frame, parts), mos_handle_wait(f->self->handles[o->of[1] % 4], &f->parts[0]));
          if (task->waiting) return false;
          MOS_FALLTHROUGH;
          case 2:
            note(&real, "joined", f->id, mos_i32_parse(f->parts[0]).value);
            mos_str_drop(f->parts[0]);
        } else {
          mos_wait_start(task, 3);
          for (uint32_t i = 0; i < o->count; i++) mos_wait_for(task, i, offsetof(frame, parts) + i * sizeof(mos_str), start(f->self, o->of[i], &f->parts[i]));
          if (task->waiting) return false;
          MOS_FALLTHROUGH;
          case 3:
            for (uint32_t i = 0; i < f->f->ops[f->pc].count; i++) note(&real, "got", f->id, mos_i32_parse(f->parts[i]).value), mos_str_drop(f->parts[i]);
        }
      }
      if (f->f->rests && f->defers) {
        note(&real, "rests", f->id, 0);
        return mos_rest(task, 4);
      }
      frame_defers(f);
      note(&real, "end", f->id, 0);
      f->result = f->kept;
  }
  return true;
}
static void frame_cancel(mos_task *task) {
  frame *f = (frame *)task;
  if (task->state == 2 || task->state == 3)
    for (int i = 0; i < 3; i++)
      if (task->got >> i & 1) mos_str_drop(f->parts[i]);
  note(&real, "cancelled", f->id, 0);
  frame_defers(f);
  mos_str_drop(f->kept);
}

static void owner_drop(mos_frame *f) {
  for (int i = 0; i < 4; i++)
    if (((owner *)f)->handles[i]) mos_handle_drop(((owner *)f)->handles[i]);
}
static const mos_kind owner_kind = {.name = "Owner", .size = sizeof(owner), .drop = owner_drop};
static void told(mos_run *run, void *result) {
  owner *self = (owner *)(void *)((char *)run - offsetof(owner, run));
  mos_str s = *(mos_str *)result;
  note(&real, "told", self->number, mos_i32_parse(s).value);
  mos_str_drop(s);
}

// The model -----------------------------------------------------------------------------------------------------------

enum { CALLS = 4000, OWNERS = 3 };
enum { RUNNING, WAITING, READY, RESTING, DONE };
typedef struct {
  const function *f;
  uint32_t id, pc, defers, status, owner;
  int parent;         // the call that awaits it, or -1
  int waits;          // how many it waits for
  int calls[3];       // which
  double due;         // when it sleeps
  uint32_t order;     // of its sleep, or since when it is ready
  int joins;          // the call whose end it waits for
  bool is_run;
  uint32_t rested;    // when it came to its end, for one that rests
} call;
static call calls[CALLS];
static int call_count, model_handles[OWNERS][4], model_runs[OWNERS];
static uint32_t orders;

static bool go(int c);
static int begin_call(uint32_t o, uint32_t number, int parent) {
  int c = call_count++;
  CHECK(c < CALLS, "too many calls");
  calls[c] = (call){.f = &functions[number], .id = (uint32_t)c, .status = RUNNING, .owner = o, .parent = parent, .due = -1, .joins = -1};
  note(&model, "start", calls[c].id, 0);
  go(c);
  return c;
}
static void model_defers(int c) {
  while (calls[c].defers) note(&model, "defer", calls[c].id, --calls[c].defers);
}
static bool go(int c) {
  for (; calls[c].pc < calls[c].f->count; calls[c].pc++) {
    const op *o = &calls[c].f->ops[calls[c].pc];
    if (calls[c].status == READY) { // the wait here is over
      calls[c].status = RUNNING;
      if (o->what == SLEEP) note(&model, "woke", calls[c].id, calls[c].pc);
      if (o->what == JOIN) note(&model, "joined", calls[c].id, calls[calls[c].joins].id + 1);
      if (o->what == CALL)
        for (int i = 0; i < o->count; i++) note(&model, "got", calls[c].id, calls[calls[c].calls[i]].id + 1);
      continue;
    }
    if (o->what == SAY) note(&model, "say", calls[c].id, calls[c].pc);
    if (o->what == DEFER) calls[c].defers++;
    if (o->what == RETURN) break;
    if (o->what == SPAWN) {
      int task = begin_call(calls[c].owner, o->of[0], -1);
      model_handles[calls[c].owner][o->of[1] % 4] = task;
    }
    if (o->what == SLEEP) calls[c].due = fake_time + o->of[0] % 5, calls[c].order = orders++, calls[c].waits = 1, calls[c].status = WAITING;
    if (o->what == JOIN) {
      int other = model_handles[calls[c].owner][o->of[1] % 4];
      if (other < 0) continue;
      calls[c].joins = other;
      if (calls[other].status == DONE) note(&model, "joined", calls[c].id, calls[other].id + 1);
      else calls[c].waits = 1, calls[c].status = WAITING, calls[c].order = orders++;
    }
    if (o->what == CALL) {
      int waits = 0;
      for (int i = 0; i < o->count; i++) {
        int child = begin_call(calls[c].owner, o->of[i], c);
        calls[c].calls[i] = child;
        waits += calls[child].status != DONE;
      }
      if (waits) calls[c].waits = waits, calls[c].status = WAITING;
      else
        for (int i = 0; i < o->count; i++) note(&model, "got", calls[c].id, calls[calls[c].calls[i]].id + 1);
    }
    if (calls[c].status == WAITING) return false;
  }
  if (calls[c].f->rests && calls[c].defers) {
    note(&model, "rests", calls[c].id, 0);
    calls[c].status = RESTING, calls[c].rested = orders++;
    return false;
  }
  model_defers(c);
  note(&model, "end", calls[c].id, 0);
  calls[c].status = DONE;
  return true;
}
static void arrived(int c) {
  if (--calls[c].waits == 0) calls[c].status = READY, calls[c].order = orders++;
}
static void model_settle(void) {
  for (;;) {
    int next = -1;
    for (int i = 0; i < call_count; i++)
      if (calls[i].status == READY && (next < 0 || calls[i].order < calls[next].order)) next = i;
    if (next < 0) return;
    if (!go(next)) continue;
    if (calls[next].is_run) note(&model, "told", calls[next].owner, calls[next].id + 1), model_runs[calls[next].owner] = -1;
    if (calls[next].parent >= 0) arrived(calls[next].parent);
    for (;;) { // those that wait for the task, in the order in which they began to
      int first = -1;
      for (int i = 0; i < call_count; i++)
        if (calls[i].status == WAITING && calls[i].joins == next && calls[i].waits && (first < 0 || calls[i].order < calls[first].order)) first = i;
      if (first < 0) break;
      arrived(first);
    }
  }
}
static void model_cancel(int c) {
  if (calls[c].status == DONE) return;
  const op *o = calls[c].pc < calls[c].f->count ? &calls[c].f->ops[calls[c].pc] : NULL;
  if (calls[c].status == WAITING && o && o->what == CALL)
    for (int i = o->count; i-- > 0;) model_cancel(calls[c].calls[i]);
  note(&model, "cancelled", calls[c].id, 0);
  model_defers(c);
  calls[c].status = DONE;
}

// Programs ------------------------------------------------------------------------------------------------------------

static void compare(int step) {
  if (real.used == model.used && (!real.used || memcmp(real.at, model.at, real.used) == 0)) return;
  uint32_t i = 0, line = 0;
  while (i < real.used && i < model.used && real.at[i] == model.at[i]) {
    if (real.at[i] == '\n') line = i + 1;
    i++;
  }
  uint32_t shown = line > 400 ? line - 400 : 0;
  printf("%.*s", (int)(line - shown), real.at + shown);
  printf("step %d; the runtime goes on with\n%.*s\nand the model with\n%.*s\n", step, (int)(real.used - line > 300 ? 300 : real.used - line), real.at + line,
    (int)(model.used - line > 300 ? 300 : model.used - line), model.at + line);
  fflush(stdout);
  exit(1);
}

static owner *owners[OWNERS];
static void new_owner(uint32_t i) {
  owners[i] = mos_frame_new(&owner_kind, MOS_FRAME_INST, NULL, 0, 0);
  owners[i]->number = i;
  owners[i]->run.told = told;
  for (int h = 0; h < 4; h++) model_handles[i][h] = -1;
  model_runs[i] = -1;
}
static void remove_owner(uint32_t i) {
  mos_frame_remove(&owners[i]->inst.frame, false);
  mos_end_removed();
  for (int resting = 0; resting < 2; resting++)
    for (;;) {
      int newest = -1;
      for (int c = 0; c < call_count; c++)
        if (calls[c].owner == i && calls[c].parent < 0 && calls[c].status == (resting ? RESTING : WAITING) && (newest < 0 || !resting || calls[c].rested > calls[newest].rested)) newest = c;
      if (newest < 0) break;
      model_cancel(newest);
    }
  for (int c = 0; c < call_count; c++) calls[c].owner = calls[c].owner == i ? OWNERS : calls[c].owner;
}

static void program(void) {
  new_functions();
  fake_time = 0, real_id = 0, call_count = 0, orders = 0;
  real.used = model.used = 0;
  for (uint32_t i = 0; i < OWNERS; i++) new_owner(i);
  for (int step = 0; step < 40; step++) {
    uint32_t i = below(OWNERS), number = below(FUNCTIONS), what = below(10);
    if (what < 4) { // a handler starts a task
      mos_str result;
      mos_task *call = start(owners[i], number, &result);
      if (call) mos_task_own(&owners[i]->inst, call);
      else mos_str_drop(result);
      mos_settle();
      begin_call(i, number, -1);
      model_settle();
    } else if (what < 6) { // an async computed starts again
      mos_str result;
      number = below(FUNCTIONS - 3);
      mos_run_stop(&owners[i]->run);
      mos_task *call = start(owners[i], number, &result);
      mos_run_go(&owners[i]->run, &owners[i]->inst, call, &result);
      mos_settle();
      if (model_runs[i] >= 0) model_cancel(model_runs[i]);
      int c = begin_call(i, number, -1);
      calls[c].is_run = true, model_runs[i] = c;
      if (calls[c].status == DONE) note(&model, "told", i, calls[c].id + 1), model_runs[i] = -1;
      model_settle();
    } else if (what < 9) { // time passes
      double until = fake_time + below(4), from = fake_time;
      fake_wait(until - from);
      fake_time = from;
      for (;;) {
        int next = -1;
        for (int c = 0; c < call_count; c++)
          if (calls[c].status == WAITING && calls[c].due >= 0 && calls[c].due <= until &&
              (next < 0 || calls[c].due < calls[next].due || (calls[c].due <= calls[next].due && calls[c].order < calls[next].order)))
            next = c;
        if (next < 0) break;
        if (calls[next].due > fake_time) fake_time = calls[next].due;
        calls[next].due = -1;
        arrived(next);
        model_settle();
      }
      fake_time = until;
    } else {
      remove_owner(i);
      new_owner(i);
    }
    compare(step);
  }
  for (uint32_t i = 0; i < OWNERS; i++) remove_owner(i);
  compare(99);
  for (int c = 0; c < call_count; c++) CHECK(calls[c].status == DONE, "a call goes on after everything was removed");
  see(real.at, real.used);
  mos_end();
  NO_BLOCKS_LEFT();
}

// items.map_async(change, at_once: n) ---------------------------------------------------------------------------------

typedef struct { uint8_t sleeps, id; } job; // 255: doesn't wait
MOS_LIST(jobs, job, mos_plain2)
typedef struct { mos_task task; mos_str result; job item; mos_str kept; } job_frame;
typedef struct { mos_fn head; mos_str kept; } job_fn; // `change`, which has captured something
typedef struct { mos_task task; mos_list *results; } all_frame;

static bool job_run(mos_task *task) {
  job_frame *f = (job_frame *)task;
  switch (task->state) {
    case 0:
      note(&real, "start", f->item.id, 0);
      mos_wait_start(task, 1);
      if (f->item.sleeps != 255) mos_wait_for(task, 0, 0, mos_sleep(f->item.sleeps));
      if (task->waiting) return false;
      MOS_FALLTHROUGH;
    case 1:
      note(&real, "end", f->item.id, 0);
      f->result = f->kept;
  }
  return true;
}
static void job_cancel(mos_task *task) {
  note(&real, "cancelled", ((job_frame *)task)->item.id, 0);
  mos_str_drop(((job_frame *)task)->kept);
}
static mos_task *job_call(mos_fn *change, const void *item, void *result) {
  static const mos_task_kind kind = {sizeof(job_frame), offsetof(job_frame, result), sizeof(mos_str), job_run, job_cancel, drop_result};
  job_frame f = {.task = {.kind = &kind}, .item = *(const job *)item};
  f.kept = MOS_FORMAT(MOS_S(((job_fn *)change)->kept), MOS_I(f.item.id));
  mos_task *call = mos_task_go(&f.task);
  if (!call) *(mos_str *)result = f.result;
  return call;
}
static void job_fn_drop(void *fn) { mos_str_drop(((job_fn *)fn)->kept); }

static bool all_run(mos_task *task) {
  static const mos_map_kind kind = {&mos_plain2, &result_type, job_call};
  static const mos_fn_kind fn_kind = {sizeof(job_fn), job_fn_drop, NULL MOS_FN_MARK(NULL)};
  static MOS_LITERAL(s_job, 11, 11, "the job no ");
  all_frame *f = (all_frame *)task;
  switch (task->state) {
    case 0: {
      jobs items = jobs_new(0);
      for (uint32_t i = below(20); i > 0; i--) jobs_push(&items, (job){(uint8_t)(below(3) ? below(6) : 255), (uint8_t)items->head.count});
      model_handles[0][1] = (int)below(6);
      call_count = (int)items->head.count;
      for (uint32_t i = 0; i < items->head.count; i++) calls[i] = (call){.id = i, .due = items->at[i].sleeps == 255 ? -1 : items->at[i].sleeps};
      job_fn change = {MOS_FN_OWNED(&fn_kind), mos_str_keep(MOS_STR(s_job))};
      mos_wait_start(task, 1);
      mos_wait_for(task, 0, offsetof(all_frame, results), mos_map_async(&kind, &items->head, mos_fn_new(&change.head), model_handles[0][1], &f->results));
      if (task->waiting) return false;
      MOS_FALLTHROUGH;
    }
    case 1:
      for (uint32_t i = 0; i < f->results->count; i++) {
        mos_str s = ((mos_str *)(void *)((char *)f->results + sizeof(mos_list)))[i];
        CHECK(s->bytes > 11, "a result is missing");
        mos_str number = mos_str_slice(s, 11, (int32_t)s->chars);
        note(&real, "result", (uint32_t)mos_i32_parse(number).value, i);
        mos_str_drop(number);
      }
      if (mos_left(f->results)) mos_list_free(f->results, &result_type);
  }
  return true;
}

static void map_program(void) {
  static const mos_task_kind all_kind = {sizeof(all_frame), 0, 0, all_run, NULL, NULL};
  fake_time = 0, real.used = model.used = 0;
  new_owner(0);
  all_frame f = {.task = {.kind = &all_kind}};
  mos_task_own(&owners[0]->inst, mos_task_go(&f.task));
  double until = below(4) ? 200 : below(30);
  fake_wait(until);
  mos_frame_remove(&owners[0]->inst.frame, false);
  mos_end_removed();

  // Each of the tasks takes the next item when it is done with one.
  int count = call_count, next = 0, busy[20], most = model_handles[0][1] < 1 ? 1 : model_handles[0][1];
  uint32_t order = 0;
  if (most > count) most = count;
  double now = 0;
  fake_time = 0;
  for (int t = 0, done = -1;;) {
    if (done >= 0) note(&model, "end", (uint32_t)busy[done], 0), t = done;
    busy[t] = -1;
    while (next < count) {
      busy[t] = next++;
      note(&model, "start", (uint32_t)busy[t], 0);
      if (calls[busy[t]].due >= 0) {
        calls[busy[t]].due += now, calls[busy[t]].order = order++;
        break;
      }
      note(&model, "end", (uint32_t)busy[t], 0);
      busy[t] = -1;
    }
    if (done < 0 && ++t < most) continue;
    done = -1;
    for (int k = 0; k < most; k++)
      if (busy[k] >= 0 && (done < 0 || calls[busy[k]].due < calls[busy[done]].due || (calls[busy[k]].due <= calls[busy[done]].due && calls[busy[k]].order < calls[busy[done]].order))) done = k;
    if (done < 0) {
      for (uint32_t i = 0; (int)i < count; i++) note(&model, "result", i, i);
      break;
    }
    if (calls[busy[done]].due > until) {
      fake_time = until;
      for (int k = most; k-- > 0;)
        if (busy[k] >= 0) note(&model, "cancelled", (uint32_t)busy[k], 0);
      break;
    }
    fake_time = now = calls[busy[done]].due;
  }
  compare(0);
  see(real.at, real.used);
  mos_end();
  NO_BLOCKS_LEFT();
}

// first(a, b) ---------------------------------------------------------------------------------------------------------

typedef struct { uint8_t count; bool is_first; job jobs[3]; } work; // a job, or a `first` of some
static work works[5];
static uint32_t work_count;
typedef struct { mos_fn head; mos_str kept; uint8_t work; int8_t job; } work_fn; // starts like job_fn
typedef struct { mos_task task; mos_str result; } first_frame;

static mos_task *work_call(mos_fn *fn, void *result);
static void drop_works(void *items, uint32_t count) {
  for (uint32_t i = 0; i < count; i++)
    if (mos_left(((mos_fn **)items)[i])) mos_fn_free(((mos_fn **)items)[i]);
}
static const mos_type work_type = {.size = sizeof(mos_fn *), .drop = drop_works};
static const mos_first_kind first_kind = {&work_type, &result_type, work_call};

// The works, or the jobs of one of them.
static mos_list *new_works(int of) {
  static const mos_fn_kind fn_kind = {sizeof(work_fn), job_fn_drop, NULL MOS_FN_MARK(NULL)};
  static MOS_LITERAL(s_job, 11, 11, "the job no ");
  uint32_t count = of < 0 ? work_count : works[of].count;
  mos_list *list = mos_list_new(count, sizeof(mos_fn *));
  for (uint32_t i = 0; i < count; i++) {
    work_fn fn = {MOS_FN_OWNED(&fn_kind), mos_str_keep(MOS_STR(s_job)), (uint8_t)(of < 0 ? (int)i : of), (int8_t)(of < 0 ? -1 : (int)i)};
    ((mos_fn **)(void *)((char *)list + sizeof(mos_list)))[i] = mos_fn_new(&fn.head);
  }
  list->count = count;
  return list;
}
static mos_task *work_call(mos_fn *fn, void *result) {
  work_fn *f = (work_fn *)fn;
  if (f->job < 0 && works[f->work].is_first) return mos_first(&first_kind, new_works(f->work), result);
  return job_call(fn, &works[f->work].jobs[f->job < 0 ? 0 : f->job], result);
}
static bool first_run(mos_task *task) {
  first_frame *f = (first_frame *)task;
  if (task->state == 0) {
    mos_wait_start(task, 1);
    mos_wait_for(task, 0, offsetof(first_frame, result), mos_first(&first_kind, new_works(-1), &f->result));
    if (task->waiting) return false;
  }
  mos_str number = mos_str_slice(f->result, 11, (int32_t)f->result->chars);
  note(&real, "result", (uint32_t)mos_i32_parse(number).value, 0);
  mos_str_drop(number);
  mos_str_drop(f->result);
  return true;
}

static bool goes[5][3]; // which jobs wait, in the model
static void stop_work(uint32_t w) {
  for (uint32_t j = works[w].count; j-- > 0;)
    if (goes[w][j]) goes[w][j] = false, note(&model, "cancelled", works[w].jobs[j].id, 0);
}
static void stop_works(uint32_t count) {
  while (count-- > 0) stop_work(count);
}
// The job that ends at once, or -1.
static int start_works(void) {
  for (uint32_t w = 0; w < work_count; w++)
    for (uint32_t j = 0; j < works[w].count; j++) {
      job it = works[w].jobs[j];
      note(&model, "start", it.id, 0);
      if (it.sleeps == 255) {
        note(&model, "end", it.id, 0);
        stop_works(w + 1);
        return it.id;
      }
      goes[w][j] = true;
    }
  return -1;
}
static void first_program(void) {
  static const mos_task_kind kind = {sizeof(first_frame), 0, 0, first_run, NULL, NULL};
  fake_time = 0, real.used = model.used = 0;
  uint8_t id = 0;
  work_count = 1 + below(5);
  bool some_end = below(2);
  for (uint32_t w = 0; w < work_count; w++) {
    works[w] = (work){.is_first = below(2)};
    works[w].count = (uint8_t)(works[w].is_first ? 1 + below(3) : 1);
    for (uint32_t j = 0; j < works[w].count; j++) works[w].jobs[j] = (job){(uint8_t)(some_end && !below(6) ? 255 : below(20)), id++};
  }
  memset(goes, 0, sizeof goes);
  new_owner(0);
  first_frame f = {.task = {.kind = &kind}};
  mos_task_own(&owners[0]->inst, mos_task_go(&f.task));
  double until = below(4) ? 200 : below(20);
  fake_wait(until);
  mos_frame_remove(&owners[0]->inst.frame, false);
  mos_end_removed();

  fake_time = 0;
  int won = start_works();
  if (won < 0) {
    int at_w = -1, at_j = 0;
    for (int w = 0; w < (int)work_count; w++)
      for (int j = 0; j < works[w].count; j++)
        if (at_w < 0 || works[w].jobs[j].sleeps < works[at_w].jobs[at_j].sleeps) at_w = w, at_j = j;
    job first = works[at_w].jobs[at_j];
    if (first.sleeps > until) {
      fake_time = until;
      stop_works(work_count);
    } else {
      fake_time = first.sleeps;
      note(&model, "end", first.id, 0);
      goes[at_w][at_j] = false;
      stop_work((uint32_t)at_w); // those beside it end first
      stop_works(work_count);
      won = first.id;
    }
  }
  if (won >= 0) note(&model, "result", (uint32_t)won, 0);
  compare(0);
  see(real.at, real.used);
  mos_end();
  NO_BLOCKS_LEFT();
}

// until(holds) --------------------------------------------------------------------------------------------------------

typedef struct { uint8_t asks, than, adds, sleeps; } step; // waits until something holds, adds to `count`, and sleeps, with the lock if it asked for that
enum { FREE, ABOVE, MULTIPLE, ASKS };
static step steps[6][4];
static uint32_t step_count[6];
typedef struct { int32_t count; bool is_taken; } shared;
static shared real_shared, model_shared;
static bool asks(const step *s, const shared *of) {
  return s->asks == FREE ? !of->is_taken : s->asks == ABOVE ? of->count >= s->than : of->count % (1 + s->than % 3) == 0;
}
static void takes(const step *s, shared *of) { of->count += s->adds, of->is_taken |= s->asks == FREE; }
static void gives(const step *s, shared *of) { of->is_taken &= s->asks != FREE; }

typedef struct { mos_fn head; mos_str kept; const step *of; } holds_fn;
static void holds_drop(void *fn) { mos_str_drop(((holds_fn *)fn)->kept); }
static void holds_run(mos_fn *fn, void *result) { *(bool *)result = asks(((holds_fn *)fn)->of, &real_shared); }
static const mos_work_kind holds_kind = MOS_WORK_KIND(bool, NULL, holds_run);
typedef struct { mos_task task; uint8_t id, at; } worker;

static bool worker_run(mos_task *task) {
  static const mos_fn_kind fn_kind = {sizeof(holds_fn), holds_drop, NULL MOS_FN_MARK(NULL)};
  worker *w = (worker *)task;
  switch (task->state) {
    case 0:
      for (; w->at < step_count[w->id]; w->at++) {
        if (!asks(&steps[w->id][w->at], &real_shared)) {
          holds_fn fn = {MOS_FN_OWNED(&fn_kind), mos_str_of_i64(1234567890123), &steps[w->id][w->at]};
          mos_wait_start(task, 1);
          mos_wait_for(task, 0, 0, mos_until(&holds_kind, mos_fn_new(&fn.head)));
          return false;
          case 1:
            // It holds here, whatever others have done.
            note(&real, asks(&steps[w->id][w->at], &real_shared) ? "waited" : "waited for nothing", w->id, w->at);
        }
        takes(&steps[w->id][w->at], &real_shared);
        note(&real, "goes", w->id, (uint32_t)real_shared.count);
        if (steps[w->id][w->at].sleeps) {
          mos_wait_start(task, 2);
          mos_wait_for(task, 0, 0, mos_sleep(steps[w->id][w->at].sleeps));
          return false;
          case 2:;
        }
        gives(&steps[w->id][w->at], &real_shared);
      }
      note(&real, "end", w->id, 0);
  }
  return true;
}
static void worker_cancel(mos_task *task) { note(&real, "cancelled", ((worker *)task)->id, task->state); }

typedef struct { uint8_t at, state; double due; uint32_t order; } model_worker; // `state` as above, 3 at the end; `order` of its last wait
static model_worker workers[6];
static uint32_t waits;
static void model_run(uint32_t id) {
  model_worker *w = &workers[id];
  for (; w->at < step_count[id]; w->at++, w->state = 0) {
    const step *s = &steps[id][w->at];
    if (w->state == 0 && !asks(s, &model_shared)) {
      w->state = 1, w->order = waits++;
      return;
    }
    if (w->state == 1) note(&model, "waited", id, w->at);
    if (w->state != 2) {
      takes(s, &model_shared);
      note(&model, "goes", id, (uint32_t)model_shared.count);
      if (s->sleeps) {
        w->state = 2, w->order = waits++, w->due = fake_time + s->sleeps;
        return;
      }
    }
    gives(s, &model_shared);
  }
  w->state = 3;
  note(&model, "end", id, 0);
}
static void model_let_go(uint32_t count) {
  for (;;) {
    int next = -1;
    for (int i = 0; i < (int)count; i++)
      if (workers[i].state == 1 && asks(&steps[i][workers[i].at], &model_shared) && (next < 0 || workers[i].order < workers[next].order)) next = i;
    if (next < 0) return;
    model_run((uint32_t)next);
  }
}
static void until_program(void) {
  static const mos_task_kind kind = {sizeof(worker), 0, 0, worker_run, worker_cancel, NULL};
  fake_time = 0, real.used = model.used = 0, waits = 0;
  real_shared = model_shared = (shared){0, false};
  uint32_t count = 1 + below(6);
  memset(workers, 0, sizeof workers);
  for (uint32_t i = 0; i < count; i++) {
    step_count[i] = below(5);
    for (uint32_t j = 0; j < step_count[i]; j++) steps[i][j] = (step){(uint8_t)below(ASKS), (uint8_t)below(9), (uint8_t)below(3), (uint8_t)below(4)};
  }
  new_owner(0);
  for (uint32_t i = 0; i < count; i++) {
    worker w = {.task = {.kind = &kind}, .id = (uint8_t)i};
    mos_task_own(&owners[0]->inst, mos_task_go(&w.task));
  }
  mos_tasks_run();
  double last = below(4) ? 100 : below(8);
  fake_wait(last);
  fake_time = last;
  mos_frame_remove(&owners[0]->inst.frame, false);
  mos_end_removed();

  fake_time = 0;
  for (uint32_t i = 0; i < count; i++) model_run(i);
  model_let_go(count);
  for (;;) {
    int next = -1;
    for (int i = 0; i < (int)count; i++)
      if (workers[i].state == 2 && workers[i].due <= last &&
          (next < 0 || workers[i].due < workers[next].due || (workers[i].due == workers[next].due && workers[i].order < workers[next].order)))
        next = i;
    if (next < 0) break;
    fake_time = workers[next].due;
    model_run((uint32_t)next);
    model_let_go(count);
  }
  fake_time = last;
  for (uint32_t i = count; i-- > 0;)
    if (workers[i].state != 3) note(&model, "cancelled", i, workers[i].state);
  compare(0);
  see(real.at, real.used);
  mos_end();
  NO_BLOCKS_LEFT();
}

int main(void) {
  static const mos_app app = {.interface = MOS_INTERFACE};
  mos_start(&app);
  for (int i = 0; i < 4000; i++) program();
  report("tasks");
  for (int i = 0; i < 4000; i++) map_program();
  report("map_async");
  for (int i = 0; i < 4000; i++) first_program();
  report("first");
  for (int i = 0; i < 4000; i++) until_program();
  report("until");
  free(real.at), free(model.at);
  return 0;
}
