// Part of base.c, unless MOS_PLAIN_MALLOC is defined: blocks of up to 256 bytes come from lists of free blocks, one list for each multiple of 16 bytes.
// There is one thread, sizes are known when freeing, and blocks are never given back to the system, which makes this a few instructions.

enum { STEP = 16, LARGEST = 256, FIRST_CHUNK = 16 * 1024, LARGEST_CHUNK = 1024 * 1024 };
// Written into blocks that held something else, which compilers must not reorder with what was done there before.
typedef struct MOS_ALIASES spare {
  struct spare *next;
} spare;
static spare *spares[LARGEST / STEP + 1];
static char *chunk, *chunk_end;
static size_t chunk_size = FIRST_CHUNK;

static MOS_COLD void *from_chunk(size_t size) {
  if ((size_t)(chunk_end - chunk) < size) {
    // What is left becomes a block of its own.
    size_t left = (size_t)(chunk_end - chunk);
    if (left) {
      spare *s = (spare *)(void *)chunk;
      s->next = spares[left / STEP], spares[left / STEP] = s;
    }
    chunk = malloc(chunk_size);
    if (!chunk) mos_stop_memory();
    chunk_end = chunk + chunk_size;
    if (chunk_size < LARGEST_CHUNK) chunk_size *= 2;
  }
  void *block = chunk;
  chunk += size;
  return block;
}

void *mos_alloc(size_t size) {
  if (MOS_LIKELY(size - 1 < LARGEST)) {
    spare **list = &spares[(size + STEP - 1) / STEP], *s = *list;
    if (MOS_UNLIKELY(!s)) return from_chunk((size + STEP - 1) & ~(size_t)(STEP - 1));
    *list = s->next;
    return s;
  }
  void *block = malloc(size);
  if (MOS_UNLIKELY(!block)) mos_stop_memory();
  return block;
}

void mos_free(void *block, size_t size) {
  if (MOS_LIKELY(size - 1 < LARGEST)) {
    spare **list = &spares[(size + STEP - 1) / STEP], *s = block;
    s->next = *list, *list = s;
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
