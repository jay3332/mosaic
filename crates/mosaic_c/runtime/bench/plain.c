// The same as examples/compute.mos in ordinary C: strings end with 0, nothing is counted or checked.
#include <stdbool.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

#include "phases.h"

static int next(int state) { return state * 2141 % 1000003; }

static char *make_text(int count) {
  static const char *const syllables[] = {"ka", "to", "mi", "re", "su", "n\303\251", "lo", "vi"};
  size_t length = 0, room = 16;
  char *out = malloc(room);
  int seed = 7;
  for (int i = 0; i < count; i++) {
    seed = next(seed);
    int parts = seed % 3 + 1;
    if (length + 14 > room) out = realloc(out, room *= 2);
    if (i > 0) out[length++] = ' ';
    for (int k = 0; k < parts; k++) {
      seed = next(seed);
      const char *s = syllables[seed % 8];
      size_t n = strlen(s);
      memcpy(out + length, s, n);
      length += n;
    }
  }
  out[length] = 0;
  return out;
}

typedef struct {
  char *text;
  uint32_t hash;
  int count;
} word;
static int by_count(const void *a, const void *b) {
  const word *x = a, *y = b;
  return x->count != y->count ? y->count - x->count : strcmp(x->text, y->text);
}
static double words(void) {
  char *text = make_text(200000);
  size_t count = 0, room = 16;
  char **list = malloc(room * sizeof *list);
  for (char *p = text;;) {
    char *end = strchr(p, ' ');
    size_t n = end ? (size_t)(end - p) : strlen(p);
    char *s = malloc(n + 1);
    memcpy(s, p, n), s[n] = 0;
    if (count == room) list = realloc(list, (room *= 2) * sizeof *list);
    list[count++] = s;
    if (!end) break;
    p = end + 1;
  }
  uint32_t mask = 1023, used = 0, entries = 512;
  word *found = malloc(entries * sizeof *found);
  uint32_t *table = calloc(mask + 1, sizeof *table);
  for (size_t i = 0; i < count; i++) {
    uint32_t hash = 2166136261u, at;
    for (const char *p = list[i]; *p; p++) hash = (hash ^ (uint8_t)*p) * 16777619u;
    for (at = hash & mask; table[at]; at = (at + 1) & mask)
      if (found[table[at] - 1].hash == hash && !strcmp(found[table[at] - 1].text, list[i])) break;
    if (table[at]) {
      found[table[at] - 1].count++;
      continue;
    }
    if (used == entries) {
      found = realloc(found, (entries *= 2) * sizeof *found);
      free(table);
      mask = mask * 2 + 1;
      table = calloc(mask + 1, sizeof *table);
      for (uint32_t k = 0; k < used; k++) {
        for (at = found[k].hash & mask; table[at]; at = (at + 1) & mask) {}
        table[at] = k + 1;
      }
      for (at = hash & mask; table[at]; at = (at + 1) & mask) {}
    }
    found[used] = (word){strcpy(malloc(strlen(list[i]) + 1), list[i]), hash, 1};
    table[at] = ++used;
  }
  qsort(found, used, sizeof *found, by_count);
  double r = found[0].count + (double)used;
  for (uint32_t i = 0; i < used; i++) free(found[i].text);
  for (size_t i = 0; i < count; i++) free(list[i]);
  free(found), free(table), free(list), free(text);
  return r;
}
static double text(void) {
  char *t = make_text(200000);
  int n = 0;
  for (char *p = t; *p; p++) n += ((uint8_t)*p & 0xC0) != 0x80;
  free(t);
  return n;
}

static double primes(int limit) {
  bool *crossed = calloc((size_t)limit + 1, 1);
  int found = 0;
  for (int i = 2; i <= limit; i++) {
    if (crossed[i]) continue;
    found++;
    for (int k = i + i; k <= limit; k += i) crossed[k] = true;
  }
  free(crossed);
  return found;
}

static uint32_t *characters(const char *s, int *count) {
  uint32_t *out = malloc((strlen(s) + 1) * sizeof *out);
  int n = 0;
  for (const uint8_t *p = (const uint8_t *)s; *p;) {
    if (*p < 0x80) out[n++] = *p++;
    else out[n++] = (p[0] & 31u) << 6 | (p[1] & 63u), p += 2;
  }
  *count = n;
  return out;
}
static double distance(void) {
  char *a = make_text(500), *b = make_text(507);
  int from_count, to_count;
  uint32_t *from = characters(a, &from_count), *to = characters(b, &to_count);
  int *row = malloc((size_t)(to_count + 1) * sizeof *row);
  for (int i = 0; i <= to_count; i++) row[i] = i;
  for (int i = 0; i < from_count; i++) {
    int corner = row[0];
    row[0] = i + 1;
    for (int j = 0; j < to_count; j++) {
      int change = corner + (from[i] != to[j]);
      corner = row[j + 1];
      int other = (corner < row[j] ? corner : row[j]) + 1;
      row[j + 1] = change < other ? change : other;
    }
  }
  int r = row[to_count];
  free(row), free(to), free(from), free(b), free(a);
  return r;
}

typedef struct {
  double x, y, vx, vy, mass;
} body;
static double energy(int count, int steps) {
  body *b = malloc((size_t)count * sizeof *b);
  for (int i = 0; i < count; i++) b[i] = (body){i * 7 % 11, i * 5 % 13, 0, 0, 1.0 + i % 3};
  for (int step = 0; step < steps; step++) {
    for (int i = 0; i < count; i++) {
      for (int j = 0; j < count; j++) {
        if (i == j) continue;
        double dx = b[j].x - b[i].x, dy = b[j].y - b[i].y;
        double square = dx * dx + dy * dy + 0.01;
        double pull = b[j].mass / (square * sqrt(square));
        b[i].vx += dx * pull * 0.01;
        b[i].vy += dy * pull * 0.01;
      }
    }
    for (int i = 0; i < count; i++) {
      b[i].x += b[i].vx * 0.01;
      b[i].y += b[i].vy * 0.01;
    }
  }
  double sum = 0;
  for (int i = 0; i < count; i++) sum = sum + 0.5 * b[i].mass * (b[i].vx * b[i].vx + b[i].vy * b[i].vy);
  free(b);
  return sum;
}

typedef struct expr {
  int tag, number;
  struct expr *left, *right;
} expr;
static expr *make_tree(int depth, int seed) {
  expr *e = malloc(sizeof *e);
  if (depth == 0) {
    *e = (expr){0, seed % 10, NULL, NULL};
    return e;
  }
  e->tag = seed % 2 == 0 ? 1 : 2;
  e->left = make_tree(depth - 1, next(seed));
  e->right = make_tree(depth - 1, next(seed + depth));
  return e;
}
static int value_of(const expr *e) {
  if (e->tag == 0) return e->number;
  int a = value_of(e->left), b = value_of(e->right);
  return e->tag == 1 ? (a + b) % 10007 : a * b % 10007;
}
static void free_tree(expr *e) {
  if (e->tag) free_tree(e->right), free_tree(e->left);
  free(e);
}
static double tree(void) {
  expr *e = make_tree(16, 5);
  int r = value_of(e);
  free_tree(e);
  return r;
}

typedef struct {
  int (*call)(void *cx, int x);
  void *cx;
} function;
static int step(void *cx, int x) { return (x * 31 + *(int *)cx) % 1000003; }
static double functions(void) {
  function *fs = malloc(1000 * sizeof *fs);
  for (int i = 0; i < 1000; i++) {
    int *cx = malloc(sizeof *cx);
    *cx = i + 1;
    fs[i] = (function){step, cx};
  }
  int x = 1;
  for (int i = 0; i < 10000; i++)
    for (int k = 0; k < 1000; k++) x = fs[k].call(fs[k].cx, x);
  for (int i = 0; i < 1000; i++) free(fs[i].cx);
  free(fs);
  return x;
}

int main(int argc, char **argv) {
  double result;
  if (argc > 1) only = argv[1];
  PHASE("text", "%.0f", text())
  PHASE("words", "%.0f", words())
  PHASE("primes", "%.0f", primes(5000000))
  PHASE("distance", "%.0f", distance())
  PHASE("energy", "%.9f", energy(100, 200))
  PHASE("tree", "%.0f", tree())
  PHASE("functions", "%.0f", functions())
  return 0;
}
