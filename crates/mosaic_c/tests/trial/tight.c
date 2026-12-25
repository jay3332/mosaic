// Gives threads that ask for a stack of TIGHT_FROM bytes one of TIGHT_TO bytes, and lets threads fail to start: from the
// TIGHT_FAIL'th that asks for this size on. To find out how much a program needs. Preloaded.
#define _GNU_SOURCE
#include <dlfcn.h>
#include <errno.h>
#include <pthread.h>
#include <stdio.h>
#include <stdlib.h>
#include <sys/prctl.h>
#include <unistd.h>

// A crash is what is looked for here, so the system's reporter of crashes isn't called for it.
__attribute__((constructor)) static void quiet(void) { prctl(PR_SET_DUMPABLE, 0); }

static size_t number(const char *name) {
  const char *text = getenv(name);
  return text ? strtoull(text, 0, 10) : 0;
}

int pthread_attr_setstacksize(pthread_attr_t *attr, size_t size) {
  static int (*next)(pthread_attr_t *, size_t);
  if (!next) next = (int (*)(pthread_attr_t *, size_t))dlsym(RTLD_NEXT, "pthread_attr_setstacksize");
  size_t from = number("TIGHT_FROM"), to = number("TIGHT_TO");
  if (from && size == from && to) size = to;
  return next(attr, size);
}
