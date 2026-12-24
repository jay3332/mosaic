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

// Rust and JavaScript -------------------------------------------------------------------------------------------------
// Arguments and results cross the border packed: one after the other in a block of bytes, without gaps, in the byte order of the processor.
//
//   numbers, bool    as they are in C
//   char, Color      uint32_t
//   text             uint32_t with the count of bytes, and the bytes
//   list, set        uint32_t with the count, and the items
//   map              the same with key and value in turn
//   struct, tuple    the parts
//   optional         bool, and the value if there is one
//   enum             uint32_t with the number of the case
//   handle           void *

typedef struct mos_pack {
  uint8_t *at;
  size_t count, room;
  uint8_t first[256]; // most calls need no block
} mos_pack;

MOS_INLINE void mos_pack_start(mos_pack *p) {
  p->at = p->first;
  p->count = 0;
  p->room = sizeof p->first;
}
void mos_pack_bytes(mos_pack *p, const void *from, size_t bytes);
#define MOS_PACK(p, x) mos_pack_bytes(p, &(x), sizeof(x))
void mos_pack_count(mos_pack *p, uint32_t count);
void mos_pack_bool(mos_pack *p, bool x);
void mos_pack_str(mos_pack *p, mos_str s);
void mos_pack_handle(mos_pack *p, void *handle);
void mos_pack_end(mos_pack *p);

typedef struct mos_unpack {
  const uint8_t *at, *end;
} mos_unpack;

// Each says whether there was such a value.
bool mos_unpack_bytes(mos_unpack *u, void *to, size_t bytes);
#define MOS_UNPACK(u, x) mos_unpack_bytes(u, &(x), sizeof(x))
bool mos_unpack_char(mos_unpack *u, uint32_t *to);
bool mos_unpack_str(mos_unpack *u, mos_str *to);
bool mos_unpack_handle(mos_unpack *u, mos_foreign *to, void (*close)(void *handle));

enum { MOS_GIVEN, MOS_FAILED, MOS_OTHER };

// What a function gives.
typedef struct mos_answer {
  const uint8_t *at; // the packed result; for MOS_FAILED the message, and for MOS_OTHER how a value of a wrong type is written, both in UTF-8
  size_t count;
  size_t room; // for `free`
  void (*free)(struct mos_answer *answer); // null when nothing has to be done
  uint32_t state;
} mos_answer;

// Stops unless there is a result.
mos_unpack mos_answer_given(const mos_answer *answer, const char *function, const char *type, mos_at at);
mos_str mos_answer_message(const mos_answer *answer); // of MOS_FAILED
MOS_INLINE void mos_answer_end(mos_answer *answer) {
  if (answer->free) answer->free(answer);
}

// A function of a package for JavaScript. Whoever has an engine provides the two functions below; the library for programs without
// JavaScript has no use for them.
typedef struct mos_js_function {
  const char *package; // as in `extern js "marked"`
  const char *version; // null for a file
  const char *expression; // gives the function: every export of the package is known by its name in it, and the package as `module`
  // The types of the arguments, `=`, and that of the result, `v` for none:
  //   b bool   c C int8 uint8   s S int16 uint16   i I int uint32   l L int64 uint64   f float32   d float   h char   k Color   t string
  //   n int64 that is a plain number in JavaScript: a size in bytes
  //   [x list, and [C is a Uint8Array   #x set   %kv map   (xy) tuple   {name:x,name:y} struct   <a,b> enum by the names of its cases
  //   ?x optional   * handle
  const char *signature;
} mos_js_function;
void mos_js_call(const mos_js_function *function, const uint8_t *args, size_t count, mos_answer *answer);
void mos_js_release(void *handle); // nobody has it any more

#endif
