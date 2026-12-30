// A heap in one block: a list of free pieces in order of their addresses, the first that fits. The C core has pools for small blocks on top of it.
// Only with MCU_ALONE: the projects of most boards have a heap already.
#ifdef MCU_ALONE
#include <errno.h>
#include <stdlib.h>
#include <string.h>

#include "board.h"

typedef struct piece {
  size_t size; // with this head
  struct piece *next;
} piece;
enum { HEAD = 8 }; // a block begins behind its size, at a multiple of 8

static piece *holes;
static size_t used, most;

void mcu_memory(void *start, size_t bytes) {
  uintptr_t at = ((uintptr_t)start + 7) & ~(uintptr_t)7;
  holes = (piece *)at;
  holes->size = (bytes - (at - (uintptr_t)start)) & ~(size_t)7, holes->next = NULL;
}
size_t mcu_memory_used(void) { return used; }
size_t mcu_memory_most(void) { return most; }

void *malloc(size_t bytes) {
  size_t size = (bytes + HEAD + 7) & ~(size_t)7;
  if (size < 16) size = 16;
  for (piece **at = &holes, *p; (p = *at); at = &p->next) {
    if (p->size < size) continue;
    if (p->size - size >= 16) {
      piece *rest = (piece *)((char *)p + size);
      rest->size = p->size - size, rest->next = p->next, *at = rest;
      p->size = size;
    } else {
      *at = p->next;
    }
    used += p->size;
    if (used > most) most = used;
    return (char *)p + HEAD;
  }
  return NULL;
}

void free(void *block) {
  if (!block) return;
  piece *p = (piece *)((char *)block - HEAD), **at = &holes, *before = NULL;
  used -= p->size;
  while (*at && *at < p) before = *at, at = &before->next;
  p->next = *at, *at = p;
  if (p->next && (char *)p + p->size == (char *)p->next) p->size += p->next->size, p->next = p->next->next;
  if (before && (char *)before + before->size == (char *)p) before->size += p->size, before->next = p->next;
}

void *calloc(size_t count, size_t size) {
  void *block = malloc(count * size);
  return block ? memset(block, 0, count * size) : NULL;
}

void *realloc(void *block, size_t bytes) {
  if (!block) return malloc(bytes);
  size_t has = ((piece *)((char *)block - HEAD))->size - HEAD;
  if (has >= bytes) return block;
  void *to = malloc(bytes);
  if (to) memcpy(to, block, has), free(block);
  return to;
}
#endif
