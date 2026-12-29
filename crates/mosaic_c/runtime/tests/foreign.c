// What C goes on using after a call, functions of the program that it calls, and calls that are cancelled. The library is below, and what stands
// between the two is what the compiler makes for one.
#include "test.h"
#if defined(__unix__) || defined(__APPLE__)
#include <pthread.h>
#include <sched.h>
#endif

bool fake_work_ends(void); // in fake_work.c

// The library ---------------------------------------------------------------------------------------------------------

typedef struct store {
  const char *text;
  const int32_t *numbers;
  void (*changed)(void *with, int32_t n, const char *text, struct store *store);
  void *with;
  int32_t stops, is_closed;
} store;
static int32_t stores_open;

static store *store_open(const char *text) {
  store *s = calloc(1, sizeof *s);
  if (!s) abort();
  s->text = text;
  stores_open++;
  return s;
}
static void store_close(store *s) {
  if (s->text) printf("closed with \"%s\"\n", s->text); // it is still there
  if (s->numbers) printf("closed with %d\n", (int)s->numbers[1]);
  stores_open--;
  free(s);
}
static void store_change(store *s, int32_t n) { if (s->changed) s->changed(s->with, n, n ? "change" : NULL, s); }
static int32_t store_wait(store *s) {
#if defined(__unix__) || defined(__APPLE__)
  while (!__atomic_load_n(&s->stops, __ATOMIC_ACQUIRE)) sched_yield();
#endif
  return s->stops;
}
static void store_stop(store *s) { __atomic_store_n(&s->stops, 1, __ATOMIC_RELEASE); }

static int32_t sum(int32_t n, int32_t (*f)(int32_t i, void *with), void *with) {
  int32_t all = 0;
  for (int32_t i = 0; i < n; i++) all += f(i, with);
  return all;
}
static void close_store(void *handle) { store_close(handle); }

static store *find(store *(*f)(void *with), void *with) { return f(with); }
static void (*late)(void *with, int32_t n, const char *text, store *store);
static void *late_with;

// Function values of the program ----------------------------------------------------------------------------------------

MOS_FN(Changed, void, int32_t, mos_str, mos_foreign)
MOS_FN(Number, int32_t, int32_t)
MOS_FN0(Found, mos_foreign)
typedef struct { struct Changed_data fn; mos_str more; } changed_data;
static void changed_drop(void *fn) { mos_str_drop(((changed_data *)fn)->more); }
static const mos_fn_kind changed_kind = {sizeof(changed_data), changed_drop, NULL MOS_FN_MARK(NULL)};
static uint32_t in_store;
static bool is_quiet;
static int32_t quiet_sum;
static void changed_call(const struct Changed_data *fn, int32_t n, mos_str text, mos_foreign s) {
  const changed_data *data = (const changed_data *)(const void *)fn;
  in_store = mos_owners(s);
  if (is_quiet) quiet_sum = quiet_sum * 10 + n;
  else printf("changed %d %.*s %.*s\n", (int)n, text ? (int)text->bytes : 1, text ? text->text : "-", (int)data->more->bytes, data->more->text);
}
static Changed changed_new(const char *more) {
  changed_data *data = mos_alloc(sizeof *data);
  *data = (changed_data){{MOS_FN_OWNED(&changed_kind), changed_call}, mos_foreign_string(more)};
  return (Changed)(void *)data;
}
static void changed_called(mos_callback *callback, const uint8_t *args, size_t count, mos_pack *result) {
  Changed fn = (Changed)(void *)callback->fn;
  mos_at at = callback->at;
  mos_unpack all = {args, args + count, NULL, callback->number != 0}, *u = &all;
  MOS_UNUSED(result);
  int32_t n;
  bool has;
  mos_str text = NULL;
  mos_foreign s;
  if (!MOS_UNPACK(u, n) || !MOS_UNPACK(u, has) || (has && !mos_unpack_str(u, &text))) mos_stop_result(callback->name, "a value", "string?", at);
  if (!mos_unpack_handle(u, &s, close_store)) mos_stop_result(callback->name, "a value", "Store", at);
  fn->call(fn, n, text, s);
  mos_foreign_drop(s);
  mos_str_drop_some(text);
}
static void changed_from_c(void *with, int32_t n, const char *text, store *s) {
  const mos_from_c args[] = {{&n, 0, sizeof n, MOS_FROM_PLAIN, false}, {text, 0, 1, MOS_FROM_TEXT, true}, {s, 0, 0, MOS_FROM_HANDLE, false}};
  mos_callback_from_c(with, "changed", "on_change", 0, args, 3, NULL, 0);
}

static int32_t by_three(const struct Number_data *fn, int32_t n) {
  MOS_UNUSED(fn);
  return n * 3;
}
static const struct Number_data by_three_fn = {MOS_FN_STATIC, by_three};
static void number_called(mos_callback *callback, const uint8_t *args, size_t count, mos_pack *result) {
  Number fn = (Number)(void *)callback->fn;
  mos_unpack all = {args, args + count, NULL, callback->number != 0}, *u = &all;
  int32_t n;
  if (!MOS_UNPACK(u, n)) mos_stop_result(callback->name, "a value", "int", 0);
  int32_t given = fn->call(fn, n);
  if (result) MOS_PACK(result, given);
}
static int32_t number_from_c(int32_t i, void *with) {
  const mos_from_c args[] = {{&i, 0, sizeof i, MOS_FROM_PLAIN, false}};
  int32_t given;
  mos_callback_from_c(with, "f", "sum", 0, args, 1, &given, sizeof given);
  return given;
}

static bool finds;
static mos_foreign found_call(const struct Found_data *fn) {
  MOS_UNUSED(fn);
  return finds ? mos_foreign_new(store_open(NULL), close_store) : NULL;
}
static const struct Found_data found_fn = {MOS_FN_STATIC, found_call};
static void found_called(mos_callback *callback, const uint8_t *args, size_t count, mos_pack *result) {
  Found fn = (Found)(void *)callback->fn;
  MOS_UNUSED(args), MOS_UNUSED(count);
  mos_foreign given = fn->call(fn);
  if (result) {
    mos_pack_bool(result, given != NULL);
    if (given) mos_pack_foreign(result, given, 0);
  }
  mos_callback_lend(callback, given);
  mos_foreign_drop_some(given);
}
static store *found_from_c(void *with) {
  void *given;
  mos_callback_from_c(with, "f", "find", 0, NULL, 0, &given, sizeof given);
  return given;
}

// The calls -----------------------------------------------------------------------------------------------------------

static mos_foreign open_with(const char *text) { // `func open(keep text: string) -> Store`
  mos_str s = mos_foreign_string(text);
  mos_foreign result = mos_foreign_new(store_open(mos_foreign_text(s, 0)), close_store);
  mos_foreign_hold_str(result, s);
  CHECK(mos_owners(s) == 2, "nobody holds the text");
  mos_str_drop(s);
  return result;
}
static void hold_numbers(mos_foreign f) { // `func hold(s: Store, keep numbers: List<int>)`
  mos_list *xs = mos_foreign_list((const int32_t[]){1, 2, 3}, 3, sizeof(int32_t));
  ((store *)mos_foreign_get(f, 0))->numbers = (const int32_t *)(const void *)(xs + 1);
  mos_foreign_hold_list(f, xs, sizeof(int32_t));
  if (mos_left(xs)) CHECK(false, "nobody holds the list");
}
static void on_change(mos_foreign f, const char *more) { // `func on_change(s: Store, keep changed: …)`
  Changed fn = changed_new(more);
  store *s = mos_foreign_get(f, 0);
  mos_callback *c = mos_callback_for_c(&fn->head, changed_called, false, true, "on_change", 0);
  s->changed = changed_from_c;
  s->with = mos_callback_number(c);
  store_change(s, 1); // at once
  mos_foreign_hold_callback(f, c);
  mos_callback_over(c);
  Changed_drop(fn);
}

static void what_c_keeps(void) {
  mos_foreign f = open_with("kept");
  hold_numbers(f);
  on_change(f, "a");
  store *s = f->handle;
  store_change(s, 2), store_change(s, 0);
  printf("later\n");
  while (fake_work_ends()) {}
  CHECK(in_store == 2, "the function got another handle than the program has");
  late = s->changed, late_with = s->with;
  store_change(s, 3);
  mos_foreign_drop(f); // before the call arrives
  while (fake_work_ends()) {}
  late(late_with, 4, "gone", (store *)late_with); // the handle isn't looked at
  CHECK(!fake_work_ends(), "a function was called whose handle is closed");
  f = open_with("taken");
  store_close(mos_foreign_take(f, 0));
  mos_foreign_closed(f);
  mos_foreign_drop(f);
}

static void results(void) {
  mos_callback *c = mos_callback_for_c((mos_fn *)(uintptr_t)&by_three_fn.head, number_called, true, false, "sum", 0);
  printf("sum %d\n", (int)sum(4, number_from_c, mos_callback_number(c)));
  mos_callback_over(c);
  for (int i = 0; i < 2; i++) {
    finds = i;
    c = mos_callback_for_c((mos_fn *)(uintptr_t)&found_fn.head, found_called, true, false, "find", 0);
    store *s = find(found_from_c, mos_callback_number(c));
    printf("found %d, %d open\n", s != NULL, (int)stores_open);
    mos_callback_over(c);
    CHECK(stores_open == 0, "the handle that C got isn't closed");
  }
}

// One that isn't kept is called after its call.
static void too_late(void) {
  Changed fn = changed_new("b");
  mos_callback *c = mos_callback_for_c(&fn->head, changed_called, false, false, "on_change", 0);
  void *with = mos_callback_number(c);
  mos_callback_over(c);
  Changed_drop(fn);
  volatile bool goes_on = false;
#if !defined(__wasm__)
  MOS_ATTEMPT_BEGIN
  changed_from_c(with, 1, "late", NULL);
  goes_on = true;
  MOS_ATTEMPT_END
#endif
  MOS_UNUSED(with);
  CHECK(!goes_on, "a function was called too late");
}

#if defined(__unix__) || defined(__APPLE__)
static store own; // the library doesn't give it to the program, only to its functions
static void *call_far(void *with) {
  for (int32_t i = 1; i <= 3; i++) changed_from_c(with, i, "far", &own);
  return NULL;
}
#endif
// `func each(f: …)`, which calls it from a thread of its own.
static void from_another_thread(void) {
#if defined(__unix__) || defined(__APPLE__)
  Changed fn = changed_new("c");
  mos_callback *c = mos_callback_for_c(&fn->head, changed_called, false, false, "each", 0);
  void *with = mos_callback_number(c);
  pthread_t thread;
  if (pthread_create(&thread, NULL, call_far, with)) CHECK(false, "no thread");
  pthread_join(thread, NULL);
  mos_callback_over(c);
  Changed_drop(fn);
  is_quiet = true;
  int news = 0;
  while (fake_work_ends()) news++;
  is_quiet = false;
  CHECK(news == 4 && quiet_sum == 123, "%d news, and the numbers were %d", news, (int)quiet_sum); // the last one is that the call is over
#endif
}

// Calls that are cancelled --------------------------------------------------------------------------------------------

typedef struct {
  mos_foreign_call call;
  mos_foreign s;
  void *s_c;
  int32_t given;
} wait_call;
static int32_t waits_done, waits_begun;
static void wait_run(mos_work *work) {
  wait_call *c = (wait_call *)(void *)work;
  c->given = store_wait(c->s_c);
}
static void wait_done(mos_work *work, mos_op *op) {
  wait_call *c = (wait_call *)(void *)work;
  waits_done++, waits_begun += c->given;
  CHECK(!op, "somebody waits for a call that was cancelled");
  mos_foreign_drop(c->s);
  mos_foreign_call_free(&c->call);
}
static mos_task *wait_on(mos_foreign s) {
  static const mos_task_kind kind = MOS_OP_KIND(int32_t, NULL);
  wait_call *c = (wait_call *)(void *)mos_foreign_call_new(sizeof *c, wait_run, wait_done, 0);
  c->s = mos_foreign_keep(s);
  c->s_c = mos_foreign_lend(s, &c->call, 0);
  c->given = 0;
  return mos_foreign_call_start(&c->call, &kind);
}
static void stop_store(void *handle) { store_stop(handle); }

// Two calls with a handle below the one that has the function for it: the second one never begins.
static void cancelled(void) {
#if defined(__unix__) || defined(__APPLE__)
  static mos_inst owner;
  mos_foreign top = mos_foreign_with(mos_foreign_new(store_open(NULL), close_store), stop_store);
  store *s = top->handle;
  mos_foreign below_it = mos_foreign_from(s, NULL, &top, 1); // it waits for the same thing
  mos_run runs[2] = {{NULL, NULL}, {NULL, NULL}};
  mos_run_go(&runs[0], &owner, wait_on(below_it), NULL);
  mos_run_go(&runs[1], &owner, wait_on(below_it), NULL);
  mos_run_stop(&runs[1]);
  CHECK(!s->stops, "the wrong call was ended");
  mos_run_stop(&runs[0]);
  while (fake_work_ends()) {}
  CHECK(waits_done == 2 && waits_begun == 1, "%d calls have ended, and %d of them had begun", (int)waits_done, (int)waits_begun);
  mos_foreign_drop(below_it), mos_foreign_drop(top);
#endif
  CHECK(stores_open == 0, "%d stores are open", (int)stores_open);
}

// What a handle kept is counted by the thread of the program, also if a work on another one closes it.
#if defined(MOS_THREADS)
static void *drop_there(void *f) {
  mos_foreign_drop(f);
  mos_thread_ends();
  return NULL;
}
static void closed_by_a_work(void) {
  mos_str text = mos_foreign_string("held");
  store *s = store_open(mos_foreign_text(text, 0));
  mos_foreign f = mos_foreign_new(s, close_store);
  mos_foreign_hold_str(f, text);
  is_quiet = true;
  on_change(f, "there");
  pthread_t thread;
  if (pthread_create(&thread, NULL, drop_there, f)) CHECK(false, "no thread");
  for (int i = 0; i < 1000; i++) mos_keep(text), mos_str_drop(text);
  pthread_join(thread, NULL);
  CHECK(stores_open == 0, "%d stores are open", (int)stores_open);
  CHECK(mos_owners(text) == 2, "the other thread has let the text go");
  mos_foreign_drop_left();
  CHECK(mos_owners(text) == 1, "nobody has let the text go");
  mos_str_drop(text);
}
#else
static void closed_by_a_work(void) { printf("closed with \"held\"\n"); }
#endif

int main(void) {
  static const mos_app app = {.interface = MOS_INTERFACE};
  mos_start(&app);
  what_c_keeps();
  results();
  too_late();
  from_another_thread();
  cancelled();
  closed_by_a_work();
  mos_end();
  NO_BLOCKS_LEFT();
  return 0;
}
