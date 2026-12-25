// What `test` blocks need of the core: the services that they give, and comparing.
#if defined(MOS_TESTS)
#include "mosaic/test.h"

#include "mosaic/list.h"
#include "mosaic/str.h"
#include "mosaic/task.h"

const mos_tests *mos_test_all;

// Services ------------------------------------------------------------------------------------------------------------

// What a `with` has around it: a window, or all of the test.
typedef struct level {
  mos_frame *main; // null for all of the test, and while the component of the window is made
  mos_inst *in;    // has the values
  const mos_test_level *of;
  mos_test_service *services;
  struct level *next;
} level;
static level whole;
static level *levels;
static level *opening;

typedef struct {
  mos_frame *main;
  uint32_t events;
} view;
static view *views;
static uint32_t view_count;

static level *level_of(mos_frame *f, uint32_t *pos) {
  while (f && f->up) *pos = f->pos, f = f->up;
  for (level *l = levels; f && l; l = l->next)
    if (l->main == f) return l;
  // Services have no node around them, so this is a window that is still being made.
  if (f && f->parent && opening && !opening->main) opening->main = f, opening->in = (mos_inst *)(void *)f;
  return f && opening && opening->main == f ? opening : &whole;
}

static mos_test_service *service_of(level *l, uint32_t number, bool usual) {
  for (mos_test_service *s = l->services; s; s = s->next)
    if (s->number == number && s->usual == usual) return s;
  mos_test_service *s = mos_alloc(sizeof *s);
  *s = (mos_test_service){.number = number, .usual = usual, .up = l->main, .next = l->services};
  return l->services = s;
}

static const mos_test_given *given_by(const level *l, uint32_t number) {
  for (uint32_t i = 0; l->of && i < l->of->count; i++)
    if (l->of->given[i].service == number) return &l->of->given[i];
  return NULL;
}

mos_test_service *mos_test_use(mos_frame *up, uint32_t pos, uint32_t number, const char *name, mos_at at) {
  level *l = level_of(up, &pos);
  // A service that is given sees all others of its level, but not itself.
  bool is_itself = pos == MOS_TEST_ITSELF + number;
  const mos_test_given *given = is_itself ? NULL : given_by(l, number);
  level *by = l;
  if (!given && l != &whole) given = given_by(&whole, number), by = &whole;
  mos_test_service *s = given ? service_of(by, number, false) : service_of(l, number, true);
  if (s->made) return s;
  if (s->starts) {
    mos_str text = MOS_EMPTY;
    mos_tell(&text, "the implementation of `"), mos_tell(&text, name);
    mos_tell(&text, "` needs itself to be made, through the services that it uses");
    mos_stop("service.cycle", text->text, text->bytes, at);
  }
  s->starts = true;
  if (given) mos_test_made(s, given->make(by->in));
  return s;
}

void mos_test_made(mos_test_service *service, mos_inst *made) {
  service->starts = false, service->made = made;
  if (service->usual) mos_test_own(made);
}

mos_inst *mos_test_own(mos_inst *service) {
  // Its place is after those that it uses, before every window. What it calls still finds the services around it.
  if (service->frame.pos < MOS_TEST_ITSELF) service->frame.pos = UINT16_MAX;
  mos_global_add(service, NULL);
  return service;
}

static const mos_inst *clock_in(const level *l) {
  const uint32_t number = mos_test_all->clock;
  const level *by = given_by(l, number) ? l : given_by(&whole, number) ? &whole : NULL;
  for (const mos_test_service *s = (by ? by : l)->services; s; s = s->next)
    if (s->number == number && s->usual == !by && s->made && s->made->frame.kind == mos_test_all->test_clock) return s->made;
  return NULL;
}

const mos_inst *mos_test_clock_of(const mos_frame *window) {
  const level *l = &whole;
  for (const level *k = levels; k; k = k->next)
    if (k->main == window) l = k;
  return clock_in(l);
}

// The clock around something, made now if nobody needed it yet.
static const mos_inst *clock_around(mos_frame *f) {
  const uint32_t number = mos_test_all->clock;
  uint32_t pos = 0;
  const level *l = level_of(f, &pos);
  // One that nobody gives is made by generated code, and `motion: true` and works that take time need one that is given.
  if (given_by(l, number) || given_by(&whole, number)) mos_test_use(f, 0, number, "clock", 0);
  return clock_in(l);
}
const mos_inst *mos_test_clock_for(mos_frame *window) { return clock_around(window); }

// Work in the background ----------------------------------------------------------------------------------------------

// Those that wait for no time, in their order, linked by `ready_next`.
static mos_task *works;

static void work_dropped(mos_task *t) {
  *t->ready_from = t->ready_next;
  if (t->ready_next) t->ready_next->ready_from = t->ready_from;
}

static mos_task *wait_for_clock(const mos_inst *clock, double ms) {
  static const mos_task_kind kind = MOS_OP_KIND_VOID;
  mos_task *t = mos_op_new(&kind);
  mos_test_clock_sleep(t, clock, ms);
  return t;
}
mos_task *mos_test_wait(mos_inst *owner, double ms) {
  static const mos_task_kind never = {sizeof(mos_task), 0, 0, NULL, NULL, NULL};
  const mos_inst *clock = clock_around(&owner->frame);
  return clock ? wait_for_clock(clock, ms) : mos_op_new(&never);
}

mos_task *mos_test_work_wait(mos_inst *owner) {
  static const mos_task_kind kind = {sizeof(mos_task), 0, 0, NULL, work_dropped, NULL};
  const mos_inst *clock = clock_around(&owner->frame);
  double takes = clock ? mos_test_all->clock_works(clock) : 0;
  if (takes > 0) return wait_for_clock(clock, takes);
  mos_task *t = mos_op_new(&kind), **last = &works;
  while (*last) last = &(*last)->ready_next;
  *last = t, t->ready_from = last;
  return t;
}

bool mos_test_work_on(void) {
  mos_task *t = works;
  if (!t) return false;
  work_dropped(t);
  mos_finished(t, NULL);
  return true;
}

// Windows -------------------------------------------------------------------------------------------------------------

mos_frame *mos_test_open(mos_view shown, const mos_test_level *of, mos_node root, const mos_surroundings *around) {
  if (of->is_own) {
    opening = mos_alloc(sizeof *opening);
    *opening = (level){.of = of};
  }
  mos_frame *main = mos_window_show(shown, root, around);
  mos_view_drop(shown);
  if (opening) {
    opening->main = main, opening->in = (mos_inst *)(void *)main;
    opening->next = levels, levels = opening, opening = NULL;
  }
  size_t size = view_count * sizeof *views;
  views = views ? mos_realloc(views, size, size + sizeof *views) : mos_alloc(sizeof *views);
  // The list of its events can be looked at after it has closed.
  views[view_count++] = (view){mos_frame_keep(main), of->events};
  return main;
}

const void *mos_test_events(mos_test_view of) {
  static const mos_list *const none = &mos_no_items;
  mos_test_follow();
  return views[of].events ? (const void *)((const char *)views[of].main + views[of].events) : (const void *)&none;
}

// The start and the end -----------------------------------------------------------------------------------------------

void mos_test_around(mos_inst *in, const mos_test_level *of, mos_test_look look) {
  whole.in = in, whole.of = of;
  mos_test_look_set(look);
}

const void *mos_test_provided(uint32_t id) {
  mos_frame *f = whole.in ? &whole.in->frame : NULL;
  return f && f->kind->provided ? f->kind->provided(f, UINT32_MAX, id) : NULL; // after everything that it gives
}

static mos_inst *tasks;

mos_inst *mos_test_tasks(void) {
  static const mos_kind kind = {.name = "test", .size = sizeof(mos_inst)};
  if (!tasks) tasks = mos_frame_new(&kind, MOS_FRAME_INST, NULL, 0, 0);
  return tasks;
}

void mos_test_leave(void) {
  while (tasks && tasks->tasks) {
    mos_task_cancel(tasks->tasks);
    mos_settle();
  }
}

static void services_free(mos_test_service *s) {
  while (s) {
    mos_test_service *next = s->next;
    mos_free(s, sizeof *s);
    s = next;
  }
}

void mos_test_end(void) {
  if (whole.in) mos_frame_remove(&whole.in->frame, false);
  if (tasks) mos_frame_remove(&tasks->frame, false), tasks = NULL;
  for (uint32_t i = 0; i < view_count; i++) mos_frame_drop(views[i].main);
  if (views) mos_free(views, view_count * sizeof *views);
  views = NULL, view_count = 0;
  services_free(whole.services);
  while (levels) {
    level *next = levels->next;
    services_free(levels->services);
    mos_free(levels, sizeof *levels);
    levels = next;
  }
  whole = (level){0};
}

// `expect` ------------------------------------------------------------------------------------------------------------

void mos_test_wrong(mos_at at) { mos_stop_text("test.expect", "this isn't true", at); }

void mos_test_differs(mos_str left, mos_str right, mos_at at) {
  mos_str text = MOS_EMPTY;
  mos_tell(&text, "this isn't true: the left side is "), mos_tell_text(&text, left);
  mos_tell(&text, ", the right side is "), mos_tell_text(&text, right);
  mos_stop("test.expect", text->text, text->bytes, at);
}
#else
typedef int mos_no_tests; // a file can't be empty
#endif
