// Part of base.c with MOS_THREADS: what a work makes, so that it can be left in the middle.
//
// Being left is a `longjmp` to the beginning of the work, as a stop is. Nobody knows then who had what, so everything that the work has made goes at
// once. That needs no list of all blocks. The small ones come from the pool of the thread, which is empty when a work begins: it is enough to know
// which chunks and batches it got since then. Only the large ones, which `malloc` gives, are noted one by one.
//
// Blocks that a work was given are marked, and the function value of the work holds them until it has ended. So the work needn't count their owners at
// once. It adds up how many there will be more, and tells the blocks when it has run. If it is left, there is nothing to take back.
//
// Threads that help a work have an `mos_own` for themselves, which joins that of the work when they have ended. For them, all that they were given is
// marked too, for as long as they help.

#if !defined(MOS_COUNT_BLOCKS) && !defined(MOS_PLAIN_MALLOC)
#define HAS_POOLS
#endif

typedef struct words {
  uintptr_t *at;
  size_t count, room;
} words;
static void add_word(words *to, uintptr_t word) {
  if (MOS_UNLIKELY(to->count == to->room)) {
    size_t room = to->room ? to->room * 2 : 64;
    uintptr_t *at = realloc(to->at, room * sizeof *at);
    if (!at) mos_stop_memory();
    to->at = at, to->room = room;
  }
  to->at[to->count++] = word;
}
#if defined(HAS_POOLS)
static void add_words(words *to, words *from) {
  if (!to->count) {
    words empty = *to;
    *to = *from, *from = empty;
  }
  for (size_t i = 0; i < from->count; i++) add_word(to, from->at[i]);
  from->count = 0;
}
#endif

// How many owners more the blocks of one page have, with a number for each place where a block can begin. Blocks that belong together are mostly close to
// each other, and so are their numbers.
enum { CELL = 2 * sizeof(void *), PAGE = 4096, FIRST_PAGES = 16 };
typedef struct page {
  uintptr_t at; // the address of the page / PAGE, or 0
  uint32_t *more;
} page;
struct mos_own {
  struct mos_own *before; // of this thread
  struct mos_own *work;   // of the work itself
  struct mos_own *next;   // of those that have helped
  page *pages;            // a table of 2^(64 - shift) places, at most half full
  size_t page_count;
  int shift;
  page first[FIRST_PAGES]; // the table, as long as it is small
  struct mos_own *joined; // threads that have helped, until what they counted is added
  words marked;           // its own blocks that helpers know
  words large;            // heads of blocks from `malloc`
#if defined(HAS_POOLS)
  words chunks;  // from where to where
  words batches; // the size and the count of each, and then its blocks
  pool outer;    // what the thread had before
  // Free blocks that its threads have for each other. Only used with the store, and only of the work itself.
  batch *store[LARGEST / STEP + 1];
  rest *rests;
#endif
};

#if defined(HAS_POOLS)
static batch **work_store(void) { return mos_mine->work->store; }
static rest **work_rests(void) { return &mos_mine->work->rests; }
static void got_batch(size_t of, spare *all) {
  words *to = &mos_mine->batches;
  add_word(to, of);
  size_t at = to->count;
  add_word(to, 0);
  for (spare *s = all; s; s = s->next) add_word(to, (uintptr_t)s);
  to->at[at] = to->count - at - 1;
}
static void got_chunk(void) { add_word(&mos_mine->chunks, (uintptr_t)chunk), add_word(&mos_mine->chunks, (uintptr_t)chunk_end); }
#endif

// Large blocks ----------------------------------------------------------------------------------------------------------

static void note_large(head *h) {
  if (!mos_mine) return;
  h->place = mos_mine->large.count;
  add_word(&mos_mine->large, (uintptr_t)h);
}
// False if this work hasn't made it.
static bool forget_large(head *h) {
  if (!mos_mine) return true;
  words *all = &mos_mine->large;
  if (h->place >= all->count || all->at[h->place] != (uintptr_t)h) return false;
  uintptr_t last = all->at[--all->count];
  all->at[h->place] = last;
  ((head *)last)->place = h->place;
  return true;
}

// Owners of what was lent ----------------------------------------------------------------------------------------------------

static page *place_of(const mos_own *own, uintptr_t at) { return &own->pages[(uint64_t)at * UINT64_C(0x9E3779B97F4A7C15) >> own->shift]; }
static page *find_page(const mos_own *own, uintptr_t at) {
  page *p = place_of(own, at);
  while (p->at && p->at != at) p = p + 1 == own->pages + ((size_t)1 << (64 - own->shift)) ? own->pages : p + 1;
  return p;
}
static MOS_NOINLINE page *page_for(mos_own *own, uintptr_t at) {
  page *p = find_page(own, at);
  if (p->at) return p;
  size_t room = (size_t)1 << (64 - own->shift);
  if (++own->page_count * 2 > room) {
    page *old = own->pages;
    own->pages = calloc(room * 2, sizeof *old), own->shift--;
    if (!own->pages) mos_stop_memory();
    for (size_t i = 0; i < room; i++) {
      if (old[i].at) *find_page(own, old[i].at) = old[i];
    }
    if (old != own->first) free(old);
    p = find_page(own, at);
  }
  uint32_t *more = calloc(PAGE / CELL, sizeof *more);
  if (!more) mos_stop_memory();
  *p = (page){at, more};
  return p;
}
static inline void count_lent(mos_own *own, uint32_t *block, uint32_t by) {
  uintptr_t at = (uintptr_t)block;
  page *p = place_of(own, at / PAGE);
  if (MOS_UNLIKELY(p->at != at / PAGE)) p = page_for(own, at / PAGE);
  p->more[at % PAGE / CELL] += by; // fewer owners are a number from 2^31 on
}
// For all blocks whose number isn't 0.
#define EACH_LENT(own, owners, by) \
  for (page *p = (own)->pages, *last = p + ((size_t)1 << (64 - (own)->shift)); p < last; p++) \
    for (size_t cell = 0; p->at && cell < PAGE / CELL; cell++) \
      for (uint32_t by = p->more[cell], *owners = (uint32_t *)(p->at * PAGE + cell * CELL); by; by = 0)

static void free_own(mos_own *own) {
  size_t room = (size_t)1 << (64 - own->shift);
  for (size_t i = 0; i < room; i++) free(own->pages[i].more);
  if (own->pages != own->first) free(own->pages);
  while (own->joined) { // it was left before they were added
    mos_own *one = own->joined;
    own->joined = one->next;
    free_own(one);
  }
  free(own->marked.at), free(own->large.at);
#if defined(HAS_POOLS)
  free(own->chunks.at), free(own->batches.at);
#endif
  free(own);
}

void mos_own_marked(const void *block) { add_word(&mos_mine->marked, (uintptr_t)block); }

void mos_own_unmark(void) {
  mos_own *own = mos_mine;
  for (size_t i = 0; i < own->marked.count; i++) {
    uint32_t *owners = (uint32_t *)own->marked.at[i];
    __atomic_store_n(owners, mos_owners(owners) & ~MOS_MARKED, __ATOMIC_RELAXED);
  }
  own->marked.count = 0;
  while (own->joined) {
    mos_own *one = own->joined;
    own->joined = one->next;
    EACH_LENT(one, owners, by) {
      uint32_t n = mos_owners(owners);
      if (n < MOS_MARKED) __atomic_store_n(owners, n + by, __ATOMIC_RELAXED);
      else count_lent(own, owners, by);
    }
    free_own(one);
  }
}

// Beginning and ending ----------------------------------------------------------------------------------------------------

mos_own *mos_own_begin(mos_own *helps) {
  mos_own *own = calloc(1, sizeof *own);
  if (!own) mos_stop_memory();
  own->before = mos_mine, own->work = helps ? helps->work : own, own->pages = own->first, own->shift = 64 - 4;
  _Static_assert(FIRST_PAGES == 1 << 4, "the shift is wrong");
#if defined(HAS_POOLS)
  own->outer = put_aside();
#endif
  return mos_mine = own;
}

void mos_own_rest(void) {
  mos_own *own = mos_mine;
#if defined(HAS_POOLS)
  give_pool(own->work->store, &own->work->rests);
  put_back(&own->outer);
#endif
  mos_mine = own->before;
}

void mos_own_join(mos_own **helped) {
  mos_own *own = mos_mine;
  while (*helped) {
    mos_own *one = *helped;
    *helped = one->next;
    for (size_t i = 0; i < one->large.count; i++) note_large((head *)one->large.at[i]);
#if defined(HAS_POOLS)
    add_words(&own->chunks, &one->chunks), add_words(&own->batches, &one->batches);
#endif
    one->next = own->joined, own->joined = one;
  }
}
void mos_own_helped(mos_own *own, mos_own **helped) {
  own->next = __atomic_load_n(helped, __ATOMIC_RELAXED);
  while (!__atomic_compare_exchange_n(helped, &own->next, own, true, __ATOMIC_RELEASE, __ATOMIC_RELAXED)) {}
}

void mos_own_keep(mos_own *own) {
  // First what gets more owners: until then, a block could seem to have none.
  for (int less = 0; less < 2; less++) {
    EACH_LENT(own, owners, by) {
      if (by >> 31 == (uint32_t)less) __atomic_fetch_add(owners, by, __ATOMIC_RELAXED);
    }
  }
#if defined(HAS_POOLS)
  while (!try_store()) {}
  for (size_t of = 1; of <= LARGEST / STEP; of++) {
    while (own->store[of]) {
      batch *b = own->store[of];
      own->store[of] = b->other;
      give_batch(store, of, (spare *)(void *)b);
    }
  }
  while (own->rests) {
    rest *r = own->rests;
    own->rests = r->other;
    r->other = rests, rests = r;
  }
  leave_store();
#endif
  free_own(own);
}

void mos_own_drop(mos_own *own) {
  for (size_t i = 0; i < own->large.count; i++) free_head((head *)own->large.at[i]);
#if defined(HAS_POOLS)
  words *all = &own->batches;
  for (size_t i = 0; i < all->count;) { // before anybody has to wait for the store
    size_t count = all->at[i + 1];
    for (size_t n = 1; n <= count; n++) ((spare *)all->at[i + 1 + n])->next = n < count ? (spare *)all->at[i + 2 + n] : NULL;
    i += 2 + count;
  }
  while (!try_store()) {}
  for (size_t i = 0; i < all->count; i += 2 + all->at[i + 1]) give_batch(store, all->at[i], (spare *)all->at[i + 2]);
  for (size_t i = 0; i < own->chunks.count; i += 2) give_rest(&rests, store, (char *)own->chunks.at[i], (char *)own->chunks.at[i + 1]);
  leave_store();
#endif
  free_own(own);
}
