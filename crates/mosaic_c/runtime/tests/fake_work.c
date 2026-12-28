// What `mos_work` needs, for fake_scene.c: real threads where there are pthreads, so that a sanitizer can watch them.
typedef struct fake_work {
  mos_op *op; // null when nobody waits
  mos_work *work;
  enum { WAITING, RUNNING, RAN } state;
  bool is_background; // of the program itself: only a few at once
  uint64_t ended; // rises with every one that has run
  struct fake_work *next;
} fake_work;
static fake_work *works; // in the order in which they were started
static uint64_t works_ended;

#if defined(__unix__) || defined(__APPLE__)
#include <pthread.h>
static pthread_mutex_t works_lock = PTHREAD_MUTEX_INITIALIZER;
static pthread_cond_t works_change = PTHREAD_COND_INITIALIZER;
static void lock_works(void) { pthread_mutex_lock(&works_lock); }
static void unlock_works(void) { pthread_mutex_unlock(&works_lock); }
static void await_works(void) { pthread_cond_wait(&works_change, &works_lock); }
static void tell_works(void) { pthread_cond_broadcast(&works_change); }
#else
static void lock_works(void) {}
static void unlock_works(void) {}
static void await_works(void) { wrong("a work that never ends", 0); }
static void tell_works(void) {}
#endif

static bool has_line(const fake_work *w, uint64_t line) {
  for (uint32_t i = 0; i < w->work->line_count; i++)
    if (w->work->lines[i] == line) return true;
  return false;
}
static bool must_wait(const fake_work *w) {
  int running = 0;
  for (const fake_work *other = works; other; other = other->next) running += other->is_background && other->state == RUNNING;
  if (w->is_background && running >= 4) return true;
  for (const fake_work *before = works; before != w; before = before->next)
    for (uint32_t i = 0; before->state != RAN && i < w->work->line_count; i++)
      if (has_line(before, w->work->lines[i])) return true;
  return false;
}

static void run_works(void);
#if defined(__unix__) || defined(__APPLE__)
static void *run_work(void *of) {
  fake_work *w = of;
  w->work->run(w->work);
  lock_works();
  w->state = RAN, w->ended = ++works_ended;
  run_works();
  tell_works();
  unlock_works();
  return NULL;
}
static void begin_work(fake_work *w) {
  pthread_t thread;
  if (pthread_create(&thread, NULL, run_work, w)) wrong("no thread", 0);
  pthread_detach(thread);
}
#else
static void begin_work(fake_work *w) { w->work->run(w->work), w->state = RAN, w->ended = ++works_ended; }
#endif
// Starts those that needn't wait. The lock is held.
static void run_works(void) {
  for (fake_work *w = works; w; w = w->next)
    if (w->state == WAITING && !must_wait(w)) w->state = RUNNING, begin_work(w);
}

static void add_work(mos_op *op, mos_work *work, bool has_run, bool is_background) {
  fake_work *w = more(NULL, sizeof *w);
  lock_works();
  *w = (fake_work){op, work, has_run ? RAN : WAITING, is_background, has_run ? ++works_ended : 0, NULL};
  fake_work **last = &works;
  while (*last) last = &(*last)->next;
  *last = w;
  run_works();
  tell_works();
  unlock_works();
}
void mos_work_start(mos_op *op, mos_work *work) { add_work(op, work, false, false); }
void mos_background_start(mos_op *op, mos_work *work) { add_work(op, work, false, true); }
void mos_work_post(mos_work *work) { add_work(NULL, work, true, false); }
void mos_work_wait(uint64_t line) {
  lock_works();
  for (fake_work *w = works; w; w = w->next)
    while (w->state != RAN && (has_line(w, line) || (!line && w->work->line_count))) await_works();
  unlock_works();
}
static bool drop_work(const mos_op *op) {
  bool found = false;
  lock_works();
  for (fake_work *w = works; w; w = w->next)
    if (w->op == op) {
      w->op = NULL, found = true;
      if (!w->work->cancel) continue;
      if (w->state == RUNNING) w->work->cancel(w->work);
      if (w->state == WAITING) w->state = RAN, w->ended = ++works_ended; // it never begins
    }
  run_works();
  tell_works();
  unlock_works();
  return found;
}

// Pieces of works: at most three more threads for each, and eight for all. Programs of tests have little room for stacks.
typedef struct fake_help {
  mos_help *help;
  int inside;
  struct fake_help *next;
} fake_help;
#if defined(__unix__) || defined(__APPLE__)
static fake_help *helps;
static int helpers;
static void *run_help(void *of) {
  fake_help *h = of;
  h->help->run(h->help);
  lock_works();
  h->inside--, helpers--;
  tell_works();
  unlock_works();
  return NULL;
}
void mos_help_start(mos_help *help, uint32_t most) {
  fake_help *h = more(NULL, sizeof *h);
  int count = most < 3 ? (int)most : 3;
  lock_works();
  if (count > 8 - helpers) count = 8 - helpers;
  helpers += count;
  *h = (fake_help){help, count, helps};
  helps = h;
  unlock_works();
  for (int i = 0; i < count; i++) {
    pthread_t thread;
    if (pthread_create(&thread, NULL, run_help, h) == 0) {
      pthread_detach(thread);
      continue;
    }
    lock_works(); // then there is less help
    h->inside--, helpers--;
    unlock_works();
  }
}
void mos_help_end(mos_help *help) {
  lock_works();
  fake_help **at = &helps;
  while ((*at)->help != help) at = &(*at)->next;
  fake_help *h = *at;
  while (h->inside) await_works();
  at = &helps; // others may have come and gone meanwhile
  while (*at != h) at = &(*at)->next;
  *at = h->next;
  unlock_works();
  free(h);
}
#include <time.h>
uint64_t mos_help_time(void) {
  struct timespec now;
  timespec_get(&now, TIME_UTC); // in C11, unlike others
  return (uint64_t)now.tv_sec * 1000000000 + (uint64_t)now.tv_nsec;
}
#else
void mos_help_start(mos_help *help, uint32_t most) { (void)help, (void)most; }
void mos_help_end(mos_help *help) { (void)help; }
uint64_t mos_help_time(void) { return 0; }
#endif
bool mos_help_stays(void) { return true; }

// Waits until a work has run, and gives the program its result: a turn. False when there is none.
bool fake_work_ends(void) {
  lock_works();
  while (works) {
    fake_work **first = NULL;
    for (fake_work **p = &works; *p; p = &(*p)->next)
      if ((*p)->state == RAN && (!first || (*p)->ended < (*first)->ended)) first = p;
    if (first) {
      fake_work *w = *first;
      *first = w->next;
      unlock_works();
      w->work->done(w->work, w->op);
      free(w);
      return true;
    }
    await_works();
  }
  unlock_works();
  return false;
}
