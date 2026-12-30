// Works that are cancelled at any moment, with the pools of blocks: nobody gets a block twice, none is lost, and what the works were given has its owners
// again. Without MOS_THREADS works run in place, and there is nothing to leave.
#include "test.h"

#if defined(MOS_THREADS)
#include <sys/resource.h>
#include <sys/select.h>

bool fake_work_ends(void); // in fake_work.c

enum { WORKS = 3000, BLOCKS = 60, WORDS = 200 };

// Blocks with a pattern. If two have the same one, or a free list goes through it, the pattern breaks.
typedef struct {
  uint32_t *at;
  uint32_t count, sign;
} block;
static void check_block(const block *b) {
  for (uint32_t i = 0; i < b->count; i++) CHECK(b->at[i] == b->sign + i, "a block has something else in it");
}
static void drop_block(block *b) {
  if (!b->at) return;
  check_block(b);
  mos_free(b->at, b->count * sizeof *b->at);
  b->at = NULL;
}
static void make_block(block *b, uint32_t chance) {
  *b = (block){NULL, 4 + chance % (chance % 7 ? 60 : 3000), chance};
  b->at = mos_alloc(b->count * sizeof *b->at);
  for (uint32_t i = 0; i < b->count; i++) b->at[i] = b->sign + i;
}

static mos_str word(uint32_t i) {
  char text[40];
  return mos_str_utf8(text, (size_t)snprintf(text, sizeof text, "the word with the number %u", i));
}

// `() => …` with a list of texts in it.
typedef struct {
  mos_fn head;
  mos_strs words;
  uint32_t chance, steps; // it stops after so many if the number is odd, and otherwise gives a list
} job;
static void drop_job(void *fn) { mos_strs_drop(((job *)fn)->words); }
static void mark_words(const void *block) { MOS_EACH(mos_str, s, (mos_strs)(uintptr_t)block) mos_mark_text(*s); }
static bool mark_job(const void *fn) {
  mos_mark_all(((const job *)fn)->words, mark_words);
  return true;
}
static const mos_fn_kind job_kind = {sizeof(job), drop_job, NULL, mark_job};

// Of every item, a new text and the old one.
static mos_list *do_part(mos_fn *fn, int32_t first, int32_t last) {
  mos_strs words = ((job *)(void *)fn)->words, made = (mos_strs)&mos_no_items;
  for (int32_t i = first; i <= last; i++) {
    MOS_LOOK();
    mos_strs_push(&made, word((uint32_t)i)), mos_strs_push(&made, mos_str_keep(words->at[i]));
  }
  return &made->head;
}

static void run_job(mos_fn *work, void *result) {
  const job *j = (const job *)(void *)work;
  block blocks[BLOCKS] = {{NULL, 0, 0}};
  mos_strs made = mos_strs_keep(j->words);
  static mos_pieces pieces = {do_part, mark_job, &mos_strings, 0, 0};
  uint32_t chance = j->chance;
  for (uint32_t step = 0; step < j->steps; step++) {
    MOS_LOOK();
    chance = mos_hash_u32(chance);
    block *b = &blocks[chance % BLOCKS];
    drop_block(b), make_block(b, chance >> 8);
    if (chance % 3 == 0) mos_strs_push(&made, mos_str_keep(j->words->at[chance % j->words->head.count]));
    if (chance % 5 == 0) mos_strs_push(&made, word(chance));
    if (made->head.count > 2 * WORDS) made = mos_strs_slice(made, WORDS, 2 * WORDS);
    if (chance % 400 == 0) {
      job *inner = mos_alloc(sizeof *inner);
      *inner = (job){{1, &job_kind}, mos_strs_keep(made), 0, 0};
      mos_strs more = (mos_strs)(void *)mos_in_pieces(&pieces, 0, (int64_t)made->head.count - 1, &inner->head);
      made = mos_strs_concat(made, more);
      mos_strs_drop(more);
    }
  }
  if (j->steps % 2) mos_stop_text("program.panic", "nobody waits for this", 0);
  for (int i = 0; i < BLOCKS; i++) drop_block(&blocks[i]);
  *(mos_strs *)result = made;
}
static void drop_result(void *result) { mos_strs_drop(*(mos_strs *)result); }
static const mos_work_kind kind = MOS_WORK_KIND(mos_strs, drop_result, run_job);

static uint32_t arrived;
static void told(mos_run *run, void *result) {
  MOS_UNUSED(run);
  mos_strs all = *(mos_strs *)result;
  MOS_EACH(mos_str, s, all) CHECK((*s)->bytes > 24 && !memcmp((*s)->text, "the word", 8), "a text is broken");
  mos_strs_drop(all);
  arrived++;
}

static long most_memory(void) {
  struct rusage used;
  getrusage(RUSAGE_SELF, &used);
  return used.ru_maxrss;
}

static void leave_works(void) {
  static mos_inst owner;
  static block ours[200];
  mos_strs words = (mos_strs)&mos_no_items;
  for (uint32_t i = 0; i < WORDS; i++) mos_strs_push(&words, word(i));
  long early = 0;
#if defined(MOS_COUNT_BLOCKS)
  int64_t left = 0;
#endif
  for (uint32_t n = 0; n < WORKS; n++) {
    if (n == WORKS / 3) {
      early = most_memory();
#if defined(MOS_COUNT_BLOCKS)
      left = mos_blocks;
#endif
    }
    mos_run runs[3] = {{NULL, told}, {NULL, told}, {NULL, told}};
    for (int i = 0; i < 3; i++) {
      job *j = mos_alloc(sizeof *j);
      uint32_t steps = below(4) ? UINT32_MAX - 1 : below(3000);
      *j = (job){{1, &job_kind}, mos_strs_keep(words), (uint32_t)random_u64(), steps};
      mos_run_go(&runs[i], &owner, mos_background_apart(&kind, &j->head, mark_job), NULL);
    }
    for (int i = 0; i < 20; i++) {
      block *b = &ours[below(200)];
      drop_block(b), make_block(b, (uint32_t)random_u64() >> 4);
    }
    select(0, NULL, NULL, NULL, &(struct timeval){0, (long)below(400)});
    for (int i = 0; i < 3; i++) mos_run_stop(&runs[i]);
    // One that arrives now and then.
    if (n % 16 == 0) {
      job *j = mos_alloc(sizeof *j);
      *j = (job){{1, &job_kind}, mos_strs_keep(words), n, 2 * below(1000)};
      mos_run_go(&runs[0], &owner, mos_background_apart(&kind, &j->head, mark_job), NULL);
    }
    while (fake_work_ends()) {}
    // The first owner is `words`. That of the list is the only one, too.
    CHECK((mos_owners(words) & ~MOS_MARKED) == 1, "the list has %u owners", (unsigned)(mos_owners(words) & ~MOS_MARKED));
    MOS_EACH(mos_str, s, words) CHECK((mos_owners(*s) & ~MOS_MARKED) == 1, "a text has %u owners", (unsigned)(mos_owners(*s) & ~MOS_MARKED));
  }
  CHECK(arrived == (WORKS + 15) / 16, "%u works have arrived", (unsigned)arrived);
#if defined(MOS_COUNT_BLOCKS)
  CHECK(mos_blocks == left, "%d blocks were not freed", (int)(mos_blocks - left)); // the window keeps one for marking
#endif
  long late = most_memory();
#if defined(__linux__)
  CHECK(late < early + early / 4 + 4000, "it grows: %ld kB, and then %ld", early, late);
#else
  MOS_UNUSED(early), MOS_UNUSED(late);
#endif
  for (int i = 0; i < 200; i++) drop_block(&ours[i]);
  mos_strs_drop(words);
}
#else
static void leave_works(void) {}
#endif

int main(void) {
  static const mos_app app = {.interface = MOS_INTERFACE};
  mos_start(&app);
  leave_works();
  mos_end();
  printf("nothing is left of works that were left\n");
  return 0;
}
