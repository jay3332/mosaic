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
  const mos_test_level *of;
  mos_view shown;
} view;
static view *views;
static uint32_t view_count;

static level *level_of(mos_frame *f, uint32_t *pos) {
  while (f && f->up) *pos = f->pos, f = f->up;
  for (level *l = levels; f && l; l = l->next)
    if (l->main == f) return l;
  // Services have no node around them, so this is a window that is still being made.
  if (f && f->parent && !(f->flags & MOS_FRAME_REMOVED) && opening && !opening->main) opening->main = f, opening->in = (mos_inst *)(void *)f;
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

// Which instances use which services.
typedef struct {
  const mos_inst *service;
  mos_frame *user;
} use;
static use *uses;
static uint32_t use_count, use_room;

void *mos_test_keep(mos_inst *service, mos_inst *user) {
  if (use_count == use_room) {
    uint32_t stay = 0;
    for (uint32_t i = 0; i < use_count; i++) {
      if (uses[i].user->flags & MOS_FRAME_REMOVED) mos_frame_drop(uses[i].user);
      else uses[stay++] = uses[i];
    }
    use_count = stay;
    if (use_count >= use_room / 2) {
      size_t size = use_room * sizeof *uses;
      use_room = use_room ? use_room * 2 : 16;
      uses = uses ? mos_realloc(uses, size, use_room * sizeof *uses) : mos_alloc(use_room * sizeof *uses);
    }
  }
  uses[use_count++] = (use){service, mos_frame_keep(&user->frame)};
  return mos_frame_keep(&service->frame);
}

static bool is_used(const mos_inst *service) {
  for (uint32_t i = 0; i < use_count; i++)
    if (uses[i].service == service && !(uses[i].user->flags & MOS_FRAME_REMOVED)) return true;
  return false;
}

static const mos_inst *clock_in(level *l) {
  const uint32_t number = mos_test_all->clock;
  level *by = given_by(l, number) ? l : given_by(&whole, number) ? &whole : NULL;
  if (by && by->in) {
    // The window goes by a clock that the test has made, also if nothing in it has asked for the time.
    const mos_test_given *given = given_by(by, number);
    mos_test_service *s = given->is_there ? service_of(by, number, false) : NULL;
    if (s && !s->made) mos_test_made(s, given->make(by->in));
  }
  for (const mos_test_service *s = (by ? by : l)->services; s; s = s->next)
    if (s->number == number && s->usual == !by && s->made && s->made->frame.kind == mos_test_all->test_clock) return s->made;
  return NULL;
}

const mos_inst *mos_test_clock_of(const mos_frame *window) {
  level *l = &whole;
  for (level *k = levels; k; k = k->next)
    if (k->main == window) l = k;
  return clock_in(l);
}

// The clock around something, made now if nobody needed it yet.
static const mos_inst *clock_around(mos_frame *f) {
  const uint32_t number = mos_test_all->clock;
  uint32_t pos = 0;
  level *l = level_of(f, &pos);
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

// Shows it in a window, which has `opening` for itself if that is there.
static mos_frame *show(mos_view shown, mos_node root, const mos_surroundings *around) {
  mos_frame *main = mos_window_show(shown, root, around);
  if (opening) {
    opening->main = main, opening->in = (mos_inst *)(void *)main;
    opening->next = levels, levels = opening, opening = NULL;
  }
  // The list of its events can be looked at after it has closed.
  return mos_frame_keep(main);
}

mos_frame *mos_test_make(mos_view shown, const mos_test_level *of, mos_node root, const mos_surroundings *around) {
  if (of->is_own) {
    opening = mos_alloc(sizeof *opening);
    *opening = (level){.of = of};
  }
  mos_frame *main = show(shown, root, around);
  size_t size = view_count * sizeof *views;
  views = views ? mos_realloc(views, size, size + sizeof *views) : mos_alloc(sizeof *views);
  views[view_count++] = (view){main, of, shown};
  return main;
}

// The place in the list of the level that a window has for itself, or that of the end.
static level **own_level(const mos_frame *main) {
  level **at = &levels;
  while (*at && (*at)->main != main) at = &(*at)->next;
  return at;
}

void mos_test_end_services(mos_test_view of) {
  level *l = *own_level(views[of].main);
  if (!l) l = &whole;
  for (uint32_t end = UINT32_MAX;;) {
    mos_test_service **last = NULL;
    for (mos_test_service **at = &l->services; *at; at = &(*at)->next) {
      const mos_test_service *s = *at;
      const mos_kind *kind = s->usual && s->made ? s->made->frame.kind : NULL;
      if (kind && kind != mos_test_all->test_clock && kind != mos_test_all->test_random && s->made->frame.index < end
          && (!last || s->made->frame.index > (*last)->made->frame.index))
        last = at;
    }
    if (!last) return;
    mos_test_service *s = *last;
    end = s->made->frame.index;
    if (is_used(s->made)) continue;
    *last = s->next;
    mos_global_end(s->made);
    mos_free(s, sizeof *s);
    mos_settle();
  }
}

mos_frame *mos_test_open_again(mos_test_view of, mos_node root, const mos_surroundings *around) {
  mos_frame *old = views[of].main;
  level **at = own_level(old), *l = *at;
  if (l) *at = l->next, l->main = NULL, opening = l;
  mos_frame *main = show(views[of].shown, root, around);
  views[of].main = main;
  // What the test has given is around this window now.
  for (mos_test_service *s = l ? l->services : NULL; s; s = s->next) {
    if (s->up == old) s->up = main;
    if (s->made && s->made->frame.up == old) s->made->frame.up = main;
  }
  mos_frame_drop(old);
  return main;
}

const void *mos_test_events(mos_test_view of) {
  static const mos_list *const none = &mos_no_items;
  mos_test_follow();
  uint32_t events = views[of].of->events;
  return events ? (const void *)((const char *)views[of].main + events) : (const void *)&none;
}

mos_str mos_test_title(mos_test_view of, mos_at at) {
  MOS_UNUSED(at);
  mos_test_follow();
  return mos_title_in(views[of].main);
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
  mos_end_removed();
  for (uint32_t i = 0; i < view_count; i++) mos_frame_drop(views[i].main), mos_view_drop(views[i].shown);
  if (views) mos_free(views, view_count * sizeof *views);
  views = NULL, view_count = 0;
  for (uint32_t i = 0; i < use_count; i++) mos_frame_drop(uses[i].user);
  if (uses) mos_free(uses, use_room * sizeof *uses);
  uses = NULL, use_count = use_room = 0;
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
