// Part of base.c, unless MOS_PLAIN_MALLOC is defined: blocks of up to 256 bytes come from lists of free blocks, one list for each multiple of 16 bytes.
// Sizes are known when freeing, and blocks are never given back to the system, which makes this a few instructions.
//
// With MOS_THREADS each thread has its own lists, so there is nothing to wait for. A thread that only frees what others make would hoard, so it
// keeps at most two batches of each size, and the others go to a common store. Whoever finds the store busy goes on without it.

// What is asked of the system at once: twice as much each time, or always the same on a chip, where MOS_CHUNK says how much.
#if defined(MOS_CHUNK)
enum { STEP = 16, LARGEST = 256, FIRST_CHUNK = MOS_CHUNK, LARGEST_CHUNK = MOS_CHUNK };
#else
enum { STEP = 16, LARGEST = 256, FIRST_CHUNK = 16 * 1024, LARGEST_CHUNK = 1024 * 1024 };
#endif
// Written into blocks that held something else, which compilers must not reorder with what was done there before.
typedef struct MOS_ALIASES spare {
  struct spare *next;
} spare;
static MOS_PER_THREAD spare *spares[LARGEST / STEP + 1];
static MOS_PER_THREAD char *chunk, *chunk_end;
static MOS_PER_THREAD size_t chunk_size = FIRST_CHUNK;

#if defined(MOS_THREADS)
enum { BATCH = 64 };
// The first block of a batch, or what is left of a chunk. Every block has room for two pointers.
typedef struct MOS_ALIASES batch {
  spare *next;
  struct batch *other;
} batch;
typedef struct MOS_ALIASES rest {
  struct rest *other;
  char *end;
} rest;
// All that a thread has.
typedef struct pool {
  spare *spares[LARGEST / STEP + 1], *full[LARGEST / STEP + 1];
  uint32_t counts[LARGEST / STEP + 1];
  char *chunk, *end;
} pool;
_Static_assert(sizeof(batch) <= STEP && sizeof(rest) <= STEP, "blocks are too small");
static MOS_PER_THREAD uint32_t spare_count[LARGEST / STEP + 1]; // about: never less than there are
static MOS_PER_THREAD spare *full[LARGEST / STEP + 1];         // a second batch, so that a thread at the border doesn't go to the store each time
static batch *store[LARGEST / STEP + 1];
static rest *rests;
static bool store_is_busy;

static bool try_store(void) { return !__atomic_test_and_set(&store_is_busy, __ATOMIC_ACQUIRE); }
static void leave_store(void) { __atomic_clear(&store_is_busy, __ATOMIC_RELEASE); }

// These need the store. It is that of all threads, or that of a work.
static void give_batch(batch **to, size_t of, spare *all) {
  if (!all) return;
  batch *b = (batch *)(void *)all;
  b->other = to[of];
  __atomic_store_n(&to[of], b, __ATOMIC_RELAXED); // others look at it without the store
}
static void give_rest(rest **to, batch **small_to, char *from, char *end) {
  size_t size = (size_t)(end - from);
  if (size > LARGEST) {
    rest *r = (rest *)(void *)from;
    r->other = *to, r->end = end, *to = r;
  } else if (size) { // it would stand in the way of larger ones
    spare *s = (spare *)(void *)from;
    s->next = NULL;
    give_batch(small_to, size / STEP, s);
  }
}
static batch **work_store(void);
static rest **work_rests(void);
static void got_batch(size_t of, spare *all);
static void got_chunk(void);

static MOS_COLD void batch_is_full(size_t of) {
  if (full[of]) {
    if (!try_store()) return; // with the next block that is freed
    give_batch(mos_mine ? work_store() : store, of, full[of]);
    leave_store();
  }
  full[of] = spares[of], spares[of] = NULL, spare_count[of] = 0;
}

static spare *take_batch(batch **from, size_t of) {
  if (!__atomic_load_n(&from[of], __ATOMIC_RELAXED) || !try_store()) return NULL;
  batch *b = from[of];
  if (b) __atomic_store_n(&from[of], b->other, __ATOMIC_RELAXED);
  leave_store();
  return (spare *)(void *)b;
}
// More free blocks of a size, or null.
static spare *another_batch(size_t of) {
  spare *s = full[of];
  full[of] = NULL;
  if (!s && mos_mine) s = take_batch(work_store(), of);
  if (!s) {
    s = take_batch(store, of);
    if (s && mos_mine) got_batch(of, s);
  }
  spare_count[of] = s ? BATCH : 0;
  return s;
}

static void give_pool(batch **to, rest **rests_to) {
  while (!try_store()) {} // nobody has it for longer than a few instructions
  for (size_t of = 1; of <= LARGEST / STEP; of++) {
    give_batch(to, of, spares[of]), give_batch(to, of, full[of]);
    spares[of] = full[of] = NULL, spare_count[of] = 0;
  }
  give_rest(rests_to, to, chunk, chunk_end);
  chunk = chunk_end = NULL;
  leave_store();
}
void mos_thread_ends(void) { give_pool(store, &rests); }

static pool put_aside(void) {
  pool p = {.chunk = chunk, .end = chunk_end};
  memcpy(p.spares, spares, sizeof spares), memcpy(p.full, full, sizeof full), memcpy(p.counts, spare_count, sizeof spare_count);
  memset(spares, 0, sizeof spares), memset(full, 0, sizeof full), memset(spare_count, 0, sizeof spare_count);
  chunk = chunk_end = NULL;
  return p;
}
static void put_back(const pool *p) {
  memcpy(spares, p->spares, sizeof spares), memcpy(full, p->full, sizeof full), memcpy(spare_count, p->counts, sizeof spare_count);
  chunk = p->chunk, chunk_end = p->end;
}

// A work waits for the store: otherwise there would be a new chunk each time that another one has it. The window never does.
static bool take_rest(rest **from, size_t size) {
  while (!try_store()) {
    if (!mos_mine) return false;
  }
  rest *r = *from;
  bool fits = r && (size_t)(r->end - (char *)r) >= size;
  if (fits) *from = r->other, chunk = (char *)r, chunk_end = r->end;
  leave_store();
  return fits;
}
#endif

static MOS_COLD void *from_chunk(size_t size) {
#if defined(MOS_THREADS)
  spare *s = another_batch(size / STEP);
  if (s) {
    spares[size / STEP] = s->next, spare_count[size / STEP]--;
    return s;
  }
#endif
  if ((size_t)(chunk_end - chunk) < size) {
    // What is left becomes a block of its own.
    size_t left = (size_t)(chunk_end - chunk);
    if (left) {
      spare *s = (spare *)(void *)chunk;
      s->next = spares[left / STEP], spares[left / STEP] = s;
#if defined(MOS_THREADS)
      spare_count[left / STEP]++;
#endif
    }
#if defined(MOS_THREADS)
    chunk = chunk_end = NULL;
    if (!(mos_mine && take_rest(work_rests(), size)))
#endif
    {
#if defined(MOS_THREADS)
      if (!take_rest(&rests, size))
#endif
      {
        chunk = malloc(chunk_size);
        if (!chunk) mos_stop_memory();
        chunk_end = chunk + chunk_size;
        if (chunk_size < LARGEST_CHUNK) chunk_size *= 2;
      }
#if defined(MOS_THREADS)
      if (mos_mine) got_chunk();
#endif
    }
  }
  void *block = chunk;
  chunk += size;
  return block;
}

void *mos_alloc(size_t size) {
  if (MOS_LIKELY(size - 1 < LARGEST)) {
    size_t of = (size + STEP - 1) / STEP;
    spare **list = &spares[of], *s = *list;
    if (MOS_UNLIKELY(!s)) return from_chunk(of * STEP);
    *list = s->next;
#if defined(MOS_THREADS)
    spare_count[of]--;
#endif
    return s;
  }
  void *block = large_malloc(size);
  if (MOS_UNLIKELY(!block)) mos_stop_memory();
  return block;
}

void mos_free(void *block, size_t size) {
  if (MOS_LIKELY(size - 1 < LARGEST)) {
    size_t of = (size + STEP - 1) / STEP;
    spare **list = &spares[of], *s = block;
    s->next = *list, *list = s;
#if defined(MOS_THREADS)
    if (MOS_UNLIKELY(++spare_count[of] >= BATCH)) batch_is_full(of);
#endif
  } else {
    large_free(block);
  }
}

void *mos_realloc(void *block, size_t old_size, size_t size) {
  if (old_size <= LARGEST || size <= LARGEST) {
    if (size <= LARGEST && (old_size + STEP - 1) / STEP == (size + STEP - 1) / STEP) return block;
    void *to = mos_alloc(size);
    memcpy(to, block, old_size < size ? old_size : size);
    mos_free(block, old_size);
    return to;
  }
  block = large_realloc(block, size);
  if (MOS_UNLIKELY(!block)) mos_stop_memory();
  return block;
}
