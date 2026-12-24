// Runs each part of examples/compute.mos with larger input, and prints its result and the best time of a few runs. With the name of a part,
// runs only that, once, to count instructions.
#include <math.h>
#include <stdio.h>
#include <string.h>
#include <time.h>

static const char *only;

static double now_ms(void) { return (double)clock() * 1e3 / CLOCKS_PER_SEC; } // of this process, so that others matter less
#define PHASE(name, format, code) \
  if (!only || !strcmp(only, name)) { \
    double best = 1e9; \
    for (int run = 0; run < (only ? 1 : 25); run++) { \
      double start = now_ms(); \
      result = code; \
      double took = now_ms() - start; \
      if (took < best) best = took; \
    } \
    printf("%s " format " %.2f\n", name, result, best); \
  }
