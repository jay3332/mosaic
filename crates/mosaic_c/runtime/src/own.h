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
static void add_words(words *to, words *from) {
  if (!to->count) {
    words empty = *to;
    *to = *from, *from = empty;
  }
  for (size_t i = 0; i < from->count; i++) add_word(to, from->at[i]);
  from->count = 0;
}

typedef struct lent {
  uint32_t *block;
  int64_t by; // so many owners more
} lent;
enum { SLOTS = 512, SUMMED = 1 << 20 };
struct mos_own {
  struct mos_own *before; // of this thread
  struct mos_own *work;   // of the work itself
  struct mos_own *next;   // of those that have helped
  lent slots[SLOTS];      // the blocks that were counted last
  words lent;             // and the others
  size_t most;            // how long `lent` gets before the same blocks in it are added up
  words of_helpers;       // the same, from threads that have helped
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

// Small numbers stand in the last bits of the address. If there is 0, the number is the next word.
enum { CODES = _Alignof(lent *) };
static void add_lent(words *to, lent one) {
  bool is_small = one.by >= -CODES / 2 && one.by < CODES / 2;
  add_word(to, (uintptr_t)one.block | (is_small ? (uintptr_t)one.by & (CODES - 1) : 0));
  if (!is_small) add_word(to, (uintptr_t)(intptr_t)one.by);
}
static lent next_lent(const words *from, size_t *i) {
  uintptr_t word = from->at[(*i)++], code = word & (CODES - 1);
  int64_t by = code ? (int64_t)code - (code >= CODES / 2 ? CODES : 0) : (int64_t)(intptr_t)from->at[(*i)++];
  return (lent){(uint32_t *)(word - code), by};
}

static size_t part_of(const uint32_t *block) { return mos_hash_u64((uintptr_t)block) >> 24; }
// Adds up what `lent` says about the same blocks. First it is sorted into parts, so that a small table is enough.
static MOS_COLD void sum_up(mos_own *own) {
  enum { PARTS = 256 };
  words *all = &own->lent, sorted = {malloc(all->count * sizeof(uintptr_t)), all->count, all->count};
  size_t ends[PARTS] = {0}, largest = 0, sum = 0;
  if (!sorted.at) mos_stop_memory();
  for (size_t i = 0; i < all->count;) {
    size_t from = i, part = part_of(next_lent(all, &i).block);
    ends[part] += i - from;
  }
  for (size_t part = 0; part < PARTS; part++) {
    size_t count = ends[part];
    if (count > largest) largest = count;
    ends[part] = sum, sum += count; // where it begins, until it is filled
  }
  for (size_t i = 0; i < all->count;) {
    size_t from = i, part = part_of(next_lent(all, &i).block);
    while (from < i) sorted.at[ends[part]++] = all->at[from++];
  }
  size_t room = 16;
  while (room < largest * 2) room *= 2;
  lent *table = calloc(room, sizeof *table);
  if (!table) mos_stop_memory();
  all->count = 0;
  for (size_t part = 0, i = 0; part < PARTS; part++) {
    while (i < ends[part]) {
      lent one = next_lent(&sorted, &i);
      size_t at = mos_hash_u64((uintptr_t)one.block) & (room - 1);
      while (table[at].block && table[at].block != one.block) at = (at + 1) & (room - 1);
      table[at].block = one.block, table[at].by += one.by;
    }
    for (size_t at = 0; at < room; at++) {
      if (table[at].by) add_lent(all, table[at]);
      table[at] = (lent){NULL, 0};
    }
  }
  free(table), free(sorted.at);
  if (all->count > own->most / 2) own->most *= 4;
}

static MOS_NOINLINE void take_slot(mos_own *own, lent *slot, uint32_t *block) {
  if (slot->by) {
    add_lent(&own->lent, *slot);
    if (MOS_UNLIKELY(own->lent.count >= own->most)) sum_up(own);
  }
  *slot = (lent){block, 0};
}
static inline void count_lent(mos_own *own, uint32_t *block, int64_t by) {
  uintptr_t at = (uintptr_t)block;
  lent *slot = &own->slots[(at >> 4 ^ at >> 13) % SLOTS];
  if (MOS_UNLIKELY(slot->block != block)) take_slot(own, slot, block);
  slot->by += by;
}
static void empty_slots(mos_own *own) {
  for (size_t i = 0; i < SLOTS; i++) take_slot(own, &own->slots[i], NULL);
}

void mos_own_marked(const void *block) { add_word(&mos_mine->marked, (uintptr_t)block); }

void mos_own_unmark(void) {
  mos_own *own = mos_mine;
  for (size_t i = 0; i < own->marked.count; i++) {
    uint32_t *owners = (uint32_t *)own->marked.at[i];
    __atomic_store_n(owners, mos_owners(owners) & ~MOS_MARKED, __ATOMIC_RELAXED);
  }
  own->marked.count = 0;
  for (size_t i = 0; i < own->of_helpers.count;) {
    lent one = next_lent(&own->of_helpers, &i);
    uint32_t n = mos_owners(one.block);
    if (n < MOS_MARKED) __atomic_store_n(one.block, n + (uint32_t)one.by, __ATOMIC_RELAXED);
    else count_lent(own, one.block, one.by);
  }
  own->of_helpers.count = 0;
}

// Beginning and ending ----------------------------------------------------------------------------------------------------

mos_own *mos_own_begin(mos_own *helps) {
  mos_own *own = calloc(1, sizeof *own);
  if (!own) mos_stop_memory();
  own->before = mos_mine, own->work = helps ? helps->work : own, own->most = SUMMED;
#if defined(HAS_POOLS)
  own->outer = put_aside();
#endif
  return mos_mine = own;
}

void mos_own_rest(void) {
  mos_own *own = mos_mine;
  empty_slots(own);
#if defined(HAS_POOLS)
  give_pool(own->work->store, &own->work->rests);
  put_back(&own->outer);
#endif
  mos_mine = own->before;
}

static void free_own(mos_own *own) {
  free(own->lent.at), free(own->of_helpers.at), free(own->marked.at), free(own->large.at);
#if defined(HAS_POOLS)
  free(own->chunks.at), free(own->batches.at);
#endif
  free(own);
}

void mos_own_join(mos_own **helped) {
  mos_own *own = mos_mine;
  while (*helped) {
    mos_own *one = *helped;
    *helped = one->next;
    add_words(&own->of_helpers, &one->lent);
    for (size_t i = 0; i < one->large.count; i++) note_large((head *)one->large.at[i]);
#if defined(HAS_POOLS)
    add_words(&own->chunks, &one->chunks), add_words(&own->batches, &one->batches);
#endif
    free_own(one);
  }
}
void mos_own_helped(mos_own *own, mos_own **helped) {
  own->next = __atomic_load_n(helped, __ATOMIC_RELAXED);
  while (!__atomic_compare_exchange_n(helped, &own->next, own, true, __ATOMIC_RELEASE, __ATOMIC_RELAXED)) {}
}

void mos_own_keep(mos_own *own) {
  // First what gets more owners: until then, a block could seem to have none.
  for (int less = 0; less < 2; less++) {
    for (size_t i = 0; i < own->lent.count;) {
      lent one = next_lent(&own->lent, &i);
      if ((one.by < 0) == less) __atomic_fetch_add(one.block, (uint32_t)one.by, __ATOMIC_RELAXED);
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
  while (!try_store()) {}
  for (size_t i = 0; i < own->batches.count;) {
    size_t of = own->batches.at[i++], count = own->batches.at[i++];
    spare *all = NULL;
    while (count--) {
      spare *s = (spare *)own->batches.at[i++];
      s->next = all, all = s;
    }
    give_batch(store, of, all);
  }
  for (size_t i = 0; i < own->chunks.count; i += 2) {
    char *from = (char *)own->chunks.at[i], *end = (char *)own->chunks.at[i + 1];
    size_t size = (size_t)(end - from);
    if (size > LARGEST) {
      give_rest(&rests, from, end);
    } else { // a small one could stand in the way of larger ones
      ((spare *)(void *)from)->next = NULL;
      give_batch(store, size / STEP, (spare *)(void *)from);
    }
  }
  leave_store();
#endif
  free_own(own);
}
