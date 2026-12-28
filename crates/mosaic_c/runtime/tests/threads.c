// Values that several threads own. Without MOS_THREADS the same is done by one thread after the other, and has to give the same.
#include "test.h"

#if defined(MOS_THREADS)
#include <pthread.h>
#include <sched.h>
#endif

enum { THREADS = 4, ROUNDS = 3000, MADE = 500 };

static mos_strs words;    // which all of them read
static mos_strs contested; // a new one in each round, with an owner for each thread
static mos_strs handed[THREADS];
static mos_strs waste[THREADS];
static uint64_t sums[THREADS];

static void mark(mos_strs xs) {
#if defined(MOS_THREADS)
  if (mos_mark(xs)) MOS_EACH(mos_str, s, xs) mos_str_mark(*s);
#else
  MOS_UNUSED(xs);
#endif
}

static mos_str word(uint32_t i) {
  char text[40];
  return mos_str_utf8(text, (size_t)snprintf(text, sizeof text, "%s %u", i % 3 ? "word" : "w\xC3\xB6rter, some that are longer", i));
}

static mos_strs some_words(uint32_t from, uint32_t count) {
  mos_strs xs = (mos_strs)&mos_no_items;
  for (uint32_t i = 0; i < count; i++) mos_strs_push(&xs, word(from + i));
  return xs;
}

static uint64_t bytes_of(mos_strs xs) {
  uint64_t sum = 0;
  MOS_EACH(mos_str, s, xs) sum = sum * 31 + (*s)->bytes + (uint8_t)(*s)->text[(*s)->bytes - 1];
  return sum;
}

// What one thread does, in steps. All threads end a step before the next begins.
static void prepare(uint32_t round) {
  contested = some_words(round, 5);
  mark(contested);
  for (int i = 1; i < THREADS; i++) mos_strs_keep(contested);
}

static void change(uint32_t me, uint32_t round) {
  // All threads copy the same list at once, and give up their owner. The last one has to free it.
  mos_strs mine = contested;
  mos_strs_push(&mine, word(me));
  mos_str_set(mos_strs_change(&mine, (int32_t)(round % 5), 0), mos_str_keep(words->at[(round + me) % words->head.count]));
  sums[me] += bytes_of(mine);
  mos_strs all = mos_strs_concat(mos_strs_keep(words), mine);
  all = mos_strs_slice(all, (int32_t)me, (int32_t)me + 40);
  sums[me] += bytes_of(all);
  mos_str joined = mos_strs_join(all, words->at[me]);
  sums[me] += joined->bytes;
  mos_str_drop(joined), mos_strs_drop(all), mos_strs_drop(mine);
}

static void make(uint32_t me) {
  handed[me] = some_words(me * 1000, MADE);
  mark(handed[me]);
}

static void take(uint32_t me) {
  // The blocks go to the pools of another thread than the one that made them.
  mos_strs theirs = handed[(me + 1) % THREADS];
  sums[me] += bytes_of(theirs);
  mos_strs_drop(theirs);
}

enum { STEPS = 5 };
static void step(int which, uint32_t me, uint32_t round) {
  if (which == 0 && me == 0) prepare(round);
  if (which == 1) change(me, round);
  if (which == 2 && round % 20 == 0) make(me);
  if (which == 3 && round % 20 == 0) take(me);
  if (which == 4 && round == ROUNDS - 1) waste[me] = some_words(me, 10);
}

#if defined(MOS_THREADS)
static uint32_t arrived;
static void together(void) {
  uint32_t mine = __atomic_add_fetch(&arrived, 1, __ATOMIC_ACQ_REL), end = (mine + THREADS - 1) / THREADS * THREADS;
  while (__atomic_load_n(&arrived, __ATOMIC_ACQUIRE) < end) sched_yield();
}
static void *run(void *of) {
  uint32_t me = (uint32_t)(uintptr_t)of;
  for (uint32_t round = 0; round < ROUNDS; round++)
    for (int which = 0; which < STEPS; which++) together(), step(which, me, round);
  mos_thread_ends();
  return NULL;
}
static void run_all(void) {
  pthread_t threads[THREADS];
  for (uintptr_t i = 0; i < THREADS; i++) CHECK(!pthread_create(&threads[i], NULL, run, (void *)i), "no thread");
  for (int i = 0; i < THREADS; i++) CHECK(!pthread_join(threads[i], NULL), "a thread didn't end");
}
#else
static void run_all(void) {
  for (uint32_t round = 0; round < ROUNDS; round++)
    for (int which = 0; which < STEPS; which++)
      for (uint32_t me = 0; me < THREADS; me++) step(which, me, round);
}
#endif

int main(void) {
  words = some_words(0, 60);
  mark(words);
  run_all();
  for (int i = 0; i < THREADS; i++) {
    see_number(sums[i]), see_number(bytes_of(waste[i]));
    mos_strs_drop(waste[i]);
  }
  report("lists and texts");
  // Nobody else has them any more, and they are still right.
  see_number(bytes_of(words));
  mos_str one = mos_str_slice(words->at[1], 0, 1);
  see_text(one);
  report("what is left");
  mos_strs_drop(words);
  NO_BLOCKS_LEFT();
  return 0;
}
