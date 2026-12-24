// What crosses the border to foreign libraries. See chapter 18 of the specification.
#ifndef MOSAIC_FOREIGN_H
#define MOSAIC_FOREIGN_H

#include "str.h"

// A handle of a library, in a counted block. The library is asked to close it when its last owner is gone, or when the program ends.
typedef struct mos_foreign_data {
  uint32_t owners;
  void *handle; // null when it is closed
  void (*close)(void *handle); // null when nothing has to be done
  struct mos_foreign_data *older, *newer;
} *mos_foreign;

mos_foreign mos_foreign_new(void *handle, void (*close)(void *handle)); // `handle` isn't null
void mos_foreign_free(mos_foreign f);
MOS_INLINE mos_foreign mos_foreign_keep(mos_foreign f) {
  mos_keep(f);
  return f;
}
MOS_INLINE void mos_foreign_drop(mos_foreign f) {
  if (mos_left(f)) mos_foreign_free(f);
}
MOS_SOME(mos_foreign)
MOS_INLINE void mos_foreign_set(mos_foreign *slot, mos_foreign value) {
  mos_foreign old = *slot;
  *slot = value;
  mos_foreign_drop(old);
}

void *mos_foreign_get(mos_foreign f, mos_at at); // stops when it is closed
void *mos_foreign_take(mos_foreign f, mos_at at); // the same, for the function that closes it: from now on it is closed
void mos_foreign_end(void); // at the end of the program: closes all that are open, the newest first

const char *mos_foreign_text(mos_str s, mos_at at); // for C: stops when there is a zero in it
bool mos_foreign_char(uint32_t c); // whether it is a character
mos_str mos_foreign_string(const char *text); // null when it isn't UTF-8

// "the foreign function `open` gave null, which isn't a `Database`"
MOS_NORETURN MOS_COLD void mos_stop_result(const char *function, const char *value, const char *type, mos_at at);

#endif
