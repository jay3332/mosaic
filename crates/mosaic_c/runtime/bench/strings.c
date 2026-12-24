// What a counted string costs compared with `char *` and `malloc`. Times are for one million of the operation.
#include "mosaic.h"
#include <stdio.h>
#include <stdlib.h>
#include <time.h>
#include "null_scene.h"

enum { N = 1000, ROUNDS = 1000 };
static mos_str counted[N], counted_to[N];
static char *plain[N], *plain_to[N];
static volatile size_t sink;

static double now_us(void) { return (double)clock() * 1e6 / CLOCKS_PER_SEC; }
#define BEST(result, code) \
  double result = 1e18; \
  for (int run = 0; run < 15; run++) { \
    double start = now_us(); \
    for (int round = 0; round < ROUNDS; round++) { \
      __asm__ volatile("" : : : "memory"); \
      for (int i = 0; i < N; i++) { code; } \
    } \
    double took = now_us() - start; \
    if (took < result) result = took; \
  }
#define COMPARE(name, a, b) \
  do { \
    BEST(x, a) \
    BEST(y, b) \
    printf("%-46s %8.0f us %8.0f us\n", name, x, y); \
  } while (0)

static char *copy_of(const char *s) {
  size_t size = strlen(s) + 1;
  return memcpy(malloc(size), s, size);
}
static MOS_LITERAL(s_item, 5, 5, "Item ");

static mos_str all = MOS_EMPTY;
static void append_counted(int i) {
  if (i == 0) mos_str_set(&all, MOS_EMPTY);
  mos_str_append(&all, counted[i]);
}
static char *buffer;
static size_t room, used;
static void append_plain(int i) {
  if (i == 0) free(buffer), buffer = malloc(room = 16), used = 0;
  size_t more = strlen(plain[i]);
  if (used + more + 1 > room) buffer = realloc(buffer, room = (room + more) * 2);
  memcpy(buffer + used, plain[i], more + 1);
  used += more;
}

int main(void) {
  for (int i = 0; i < N; i++) {
    counted[i] = MOS_FORMAT(MOS_S(MOS_STR(s_item)), MOS_I(i * 7919));
    counted_to[i] = MOS_EMPTY;
    char text[32];
    snprintf(text, sizeof text, "Item %d", i * 7919);
    plain[i] = copy_of(text), plain_to[i] = copy_of("");
  }
  printf("%-46s %11s %11s\n", "", "counted", "char *");
  COMPARE("store in another place (char *: borrowed)", mos_str_set(&counted_to[i], mos_str_keep(counted[i])), plain_to[i] = plain[i]);
  for (int i = 0; i < N; i++) plain_to[i] = copy_of("");
  COMPARE("store in another place (char *: own copy)", mos_str_set(&counted_to[i], mos_str_keep(counted[i])), free(plain_to[i]); plain_to[i] = copy_of(plain[i]));
  COMPARE("length", sink = counted[i]->bytes, sink = strlen(plain[i]));
  COMPARE("compare with another of the same length", sink = mos_str_eq(counted[i], counted[N - 1 - i]), sink = !strcmp(plain[i], plain[N - 1 - i]));
  COMPARE("\"Item $i\"", mos_str_set(&counted_to[i], MOS_FORMAT(MOS_S(MOS_STR(s_item)), MOS_I(i))), char text[32]; snprintf(text, sizeof text, "Item %d", i); free(plain_to[i]); plain_to[i] = copy_of(text));
  COMPARE("append about 10 bytes (char *: doubling buffer)", append_counted(i), append_plain(i));
  return 0;
}
