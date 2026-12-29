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
_Static_assert(sizeof(batch) <= STEP && sizeof(rest) <= STEP, "blocks are too small");
static MOS_PER_THREAD uint32_t spare_count[LARGEST / STEP + 1]; // about: never less than there are
static MOS_PER_THREAD spare *full[LARGEST / STEP + 1];         // a second batch, so that a thread at the border doesn't go to the store each time
static batch *store[LARGEST / STEP + 1];
static rest *rests;
static bool store_is_busy;

static bool try_store(void) { return !__atomic_test_and_set(&store_is_busy, __ATOMIC_ACQUIRE); }
static void leave_store(void) { __atomic_clear(&store_is_busy, __ATOMIC_RELEASE); }

static MOS_COLD void batch_is_full(size_t of) {
  if (full[of]) {
    if (!try_store()) return; // with the next block that is freed
    batch *b = (batch *)(void *)full[of];
    b->other = store[of];
    __atomic_store_n(&store[of], b, __ATOMIC_RELAXED); // others look at it without the store
    leave_store();
  }
  full[of] = spares[of], spares[of] = NULL, spare_count[of] = 0;
}

// More free blocks of a size, or null.
static spare *another_batch(size_t of) {
  spare *s = full[of];
  full[of] = NULL;
  if (!s && __atomic_load_n(&store[of], __ATOMIC_RELAXED) && try_store()) {
    batch *b = store[of];
    if (b) __atomic_store_n(&store[of], b->other, __ATOMIC_RELAXED);
    leave_store();
    s = (spare *)(void *)b;
  }
  spare_count[of] = s ? BATCH : 0;
  return s;
}

void mos_thread_ends(void) {
  while (!try_store()) {} // nobody has it for longer than a few instructions
  for (size_t of = 1; of <= LARGEST / STEP; of++) {
    spare *mine[2] = {spares[of], full[of]};
    for (int i = 0; i < 2; i++) {
      batch *b = (batch *)(void *)mine[i];
      if (!b) continue;
      b->other = store[of];
      __atomic_store_n(&store[of], b, __ATOMIC_RELAXED);
    }
    spares[of] = full[of] = NULL, spare_count[of] = 0;
  }
  if (chunk != chunk_end) {
    rest *r = (rest *)(void *)chunk;
    r->other = rests, r->end = chunk_end, rests = r;
  }
  chunk = chunk_end = NULL;
  leave_store();
}

static bool take_rest(size_t size) {
  if (!try_store()) return false;
  rest *r = rests;
  bool fits = r && (size_t)(r->end - (char *)r) >= size;
  if (fits) rests = r->other, chunk = (char *)r, chunk_end = r->end;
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
    if (!take_rest(size))
#endif
    {
      chunk = malloc(chunk_size);
      if (!chunk) mos_stop_memory();
      chunk_end = chunk + chunk_size;
      if (chunk_size < LARGEST_CHUNK) chunk_size *= 2;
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
  void *block = malloc(size);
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
    free(block);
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
  block = realloc(block, size);
  if (MOS_UNLIKELY(!block)) mos_stop_memory();
  return block;
}
