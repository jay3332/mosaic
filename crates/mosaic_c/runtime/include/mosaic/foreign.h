// What crosses the border to foreign libraries. See chapter 18 of the specification.
#ifndef MOSAIC_FOREIGN_H
#define MOSAIC_FOREIGN_H

#include "../mosaic.h"
#include "fn.h"
#include "list.h"
#include "task.h"

// A handle of a library, in a counted block. The library is asked to close it when its last owner is gone, or when the program ends.
// One that comes out of a call with others, as a statement comes from a database, keeps those open. They are above it. No two calls with
// handles that have the same one at the top run at the same time.
typedef struct mos_foreign_data {
  uint32_t owners;
  uint32_t below; // how many open handles keep this one
  uint64_t line; // of works that have it or one below it, or 0 if there was none yet. Only used at the top
  void *handle; // null when it is closed
  void (*close)(void *handle); // null when nothing has to be done
  void (*cancel)(void *handle); // makes a call that has it, or one below it, end soon, from another thread; or null
  struct mos_kept *kept; // what the library goes on using until it is closed
  struct mos_foreign_data *older, *newer;
  struct mos_foreign_data **above; // those that it keeps, and behind them those at the top
  uint32_t above_count, top_count, above_room;
  bool is_marked; // while one above it is closed
  struct mos_foreign_data *next; // the same
#if defined(MOS_THREADS)
  uint64_t maker; // the first line of the work that made it, or 0
#endif
} *mos_foreign;

mos_foreign mos_foreign_new(void *handle, void (*close)(void *handle)); // `handle` isn't null
// The same for one that comes out of a call with these handles, which can be null. If one of them is closed by now, the new one is, too.
mos_foreign mos_foreign_from(void *handle, void (*close)(void *handle), const mos_foreign *given, uint32_t count);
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

void *mos_foreign_get(mos_foreign f, mos_at at); // stops when it is closed, and waits until no other thread has it
// The same, for the function that closes it: from now on it is closed, and so are those below it, the newest first.
void *mos_foreign_take(mos_foreign f, mos_at at);
#if defined(MOS_THREADS)
// Works in the background on other threads. One that can call foreign functions has a line of its own, for the handles that it makes, and the lines at
// the top of those that it gets, so nobody else uses one of them until it has ended.
extern MOS_PER_THREAD uint64_t mos_work_line; // one of the work which runs on this thread, or 0
void mos_foreign_leave(uint64_t line); // closes what the work with this first line has made and nobody gets
uint64_t mos_foreign_new_line(void); // only on the thread of the program, as the next one
#endif
struct mos_pack;
void mos_foreign_lines(mos_foreign f, struct mos_pack *lines); // adds those at the top of a handle, and makes them if there are none yet
void mos_foreign_end(void); // at the end of the program: closes all that are open, the newest first
MOS_INLINE mos_foreign mos_foreign_with(mos_foreign f, void (*cancel)(void *handle)) {
  f->cancel = cancel;
  return f;
}

// C goes on using a value after a call: it gets one more owner, until the handle is closed. Nothing happens if one of the two is null.
void mos_foreign_hold_str(mos_foreign f, mos_str s);
void mos_foreign_hold_list(mos_foreign f, const void *list, uint32_t item_size); // of numbers
void mos_foreign_closed(mos_foreign f); // the function has run that closes it, which had it from `mos_foreign_take`
void mos_foreign_drop_left(void); // lets go what handles kept that a work has closed, on the thread of the program

const char *mos_foreign_text(mos_str s, mos_at at); // for C, with a zero at its end: stops when there is one in it
bool mos_foreign_char(uint32_t c); // whether it is a character
mos_str mos_foreign_string(const char *text); // with U+FFFD for what isn't UTF-8
mos_str mos_foreign_counted(const char *text, int64_t bytes); // the same without a zero at its end. The count isn't negative, here and below
mos_list *mos_foreign_list(const void *items, int64_t count, uint32_t item_size); // a copy
bool mos_foreign_is_text(const char *text); // whether it is one: not null, and UTF-8

// "the foreign function `open` gave null, which isn't a `Database`"
MOS_NORETURN MOS_COLD void mos_stop_result(const char *function, const char *value, const char *type, mos_at at);
// The same for a message that has several parts.
MOS_NORETURN MOS_COLD void mos_stop_parts(const char *code, const char *const *parts, size_t count, mos_at at);

// Rust, Swift and JavaScript ------------------------------------------------------------------------------------------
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
//   function         mos_callback *

typedef struct mos_pack {
  uint8_t *at;
  size_t count, room;
  struct mos_foreign_call *call; // an async one that gets the handles, or null
  struct mos_pack *above; // where the handles are noted, for those that the call gives, or null
  union {
    uint8_t first[256]; // most calls need no block
    uint64_t aligned;
  };
} mos_pack;

MOS_INLINE void mos_pack_start(mos_pack *p) {
  p->at = p->first;
  p->count = 0;
  p->room = sizeof p->first;
  p->call = NULL;
  p->above = NULL;
}
void mos_pack_bytes(mos_pack *p, const void *from, size_t bytes);
#define MOS_PACK(p, x) mos_pack_bytes(p, &(x), sizeof(x))
void mos_pack_count(mos_pack *p, uint32_t count);
void mos_pack_bool(mos_pack *p, bool x);
void mos_pack_str(mos_pack *p, mos_str s);
void mos_pack_handle(mos_pack *p, void *handle);
void mos_pack_foreign(mos_pack *p, mos_foreign f, mos_at at); // stops when it is closed
void mos_pack_end(mos_pack *p);

typedef struct mos_unpack {
  const uint8_t *at, *end;
  const mos_pack *above; // what the handles in it keep open, or null
  bool is_lent; // the library goes on having the handles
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

// A function in Swift that can't go on, as after an index out of range, ends the program with a signal. These make a stop of it.
void mos_swift_calls(const char *function, mos_at at); // this thread calls it from now on, or none if it is null
void mos_swift_waits(int32_t more); // so many more async ones run, on threads that nobody knows

// Async functions ------------------------------------------------------------------------------------------------------
// Those of C and Rust run on another thread, and one waits for those of Swift. Each call has a block of its own, which starts with a mos_foreign_call, with what the function
// needs and what it gives. It is one more owner of the counted values among the arguments, so nobody changes them meanwhile.
//
//   take_call *c = (take_call *)mos_foreign_call_new(sizeof *c, take_run, take_done, at);
//   c->box = mos_foreign_keep(box);
//   c->box_c = mos_foreign_lend(box, &c->call, at);
//   return mos_foreign_call_start(&c->call, &int_op_kind);
typedef struct mos_foreign_call {
  mos_work work;
  uint32_t size;
  mos_at at;
  mos_pack lines; // of its handles
  mos_pack cancels; // how each of them, and each above it, makes the call end
} mos_foreign_call;
mos_foreign_call *mos_foreign_call_new(uint32_t size, void (*run)(mos_work *work), void (*done)(mos_work *work, mos_op *op), mos_at at);
void *mos_foreign_lend(mos_foreign f, mos_foreign_call *call, mos_at at); // stops when it is closed. The call begins when no other has it any more
mos_task *mos_foreign_call_start(mos_foreign_call *call, const mos_task_kind *kind);
void mos_foreign_call_free(mos_foreign_call *call);
const char *mos_foreign_copy(const char *text); // on every thread: a copy, or null for null
const void *mos_foreign_copy_counted(const void *items, int64_t count, uint32_t item_size); // null for a negative count, too
void mos_foreign_uncopy(const void *copy);

// Function values ------------------------------------------------------------------------------------------------------
// What foreign code gets in the place of one. It can keep it, and call and end it on every thread.
typedef struct mos_callback mos_callback;
struct mos_callback {
  uint32_t owners; // only one, unless C keeps it
  mos_fn *fn;
  void (*run)(mos_callback *callback, const uint8_t *args, size_t count, mos_pack *result); // calls `fn` with packed arguments
  const char *name; // of the foreign function
  mos_at at;
  bool has_result;
  bool during; // the call that it was given to goes on
  bool ended;  // there is nobody who has it, but `during` is still true
  uint32_t coming; // calls from this thread that run later
  // Only for C:
  bool is_kept; // until handles are closed
  uint32_t far_calls; // from other threads, before it was given
  uint64_t number; // stands for it in C, or 0
  struct mos_kept *given; // handles that C got from it, until the call is over
};
// Keeps `fn`. `run` packs the result, which nobody wants when `result` is null.
mos_callback *mos_callback_new(mos_fn *fn, void (*run)(mos_callback *callback, const uint8_t *args, size_t count, mos_pack *result), bool has_result, const char *name, mos_at at);
void mos_callback_left(mos_callback *callback); // the call that it was given to is over

// For foreign code. `is_here` says whether this is the thread of the program. During the call that it was given to and on this thread, it runs
// at once, and gives its packed result. Otherwise it runs later, in a turn of its own, and gives nothing.
void mos_callback_call(mos_callback *callback, bool is_here, const uint8_t *args, size_t count, mos_answer *answer);
// Here `is_here` also says that no other thread ever called it.
void mos_callback_end(mos_callback *callback, bool is_here);

// C gets a function with the right parameters, which is made next to the call, and a number in the place of the `void *`. So one that is called too
// late is always found. That function only calls `mos_callback_from_c`, from any thread.
//
//   mos_callback *f = mos_callback_for_c(&fn->head, T_called, false, true, "on_change", at);
//   on_change(db, mos_callback_number(f));
//   mos_foreign_hold_callback(db_0, f);
//   mos_callback_over(f);
mos_callback *mos_callback_for_c(mos_fn *fn, void (*run)(mos_callback *callback, const uint8_t *args, size_t count, mos_pack *result), bool has_result, bool is_kept, const char *name, mos_at at);
void *mos_callback_number(const mos_callback *callback);
void mos_foreign_hold_callback(mos_foreign f, mos_callback *callback); // as `mos_foreign_hold_str`
void mos_callback_over(mos_callback *callback); // the call that it was given to is over
void mos_callback_lend(mos_callback *callback, mos_foreign f); // `f`, or null, is what it gives C

enum { MOS_FROM_PLAIN, MOS_FROM_TEXT, MOS_FROM_ITEMS, MOS_FROM_HANDLE, MOS_FROM_CASE };
// An argument from C.
typedef struct mos_from_c {
  const void *at; // for MOS_FROM_PLAIN and MOS_FROM_CASE the value, and otherwise the value is an address, which is this one
  int64_t count; // of MOS_FROM_ITEMS
  uint32_t size; // of the value or an item
  uint8_t what;
  bool is_optional;
} mos_from_c;
// `name` is the parameter of `function` that the function was given to. `result` gets zeros when there is none.
void mos_callback_from_c(void *number, const char *name, const char *function, mos_at at, const mos_from_c *args, uint32_t count, void *result, size_t size);

// A function of a package for JavaScript. Whoever has an engine provides the three functions below; the library for programs without
// JavaScript has no use for them.
typedef struct mos_js_function {
  const char *package; // as in `extern js "marked"`
  const char *version; // null for a file
  const char *expression; // gives the function: every export of the package is known by its name in it, and the package as `module`
  // The types of the arguments, `=`, and that of the result, `v` for none:
  //   b bool   c C int8 uint8   s S int16 uint16   i I int uint32   l L int64 uint64   f float32   d float   h char   k Color   t string
  //   n int64 that is a plain number in JavaScript: a size in bytes
  //   [x list, and [C is a Uint8Array   #x set   %kv map   (xy) tuple   {name:x,name:y} struct   <a,b> enum by the names of its cases
  //   ?x optional   * handle   &(xy)z function with the types of its parameters, and that of its result, `v` for none
  const char *signature;
} mos_js_function;
void mos_js_call(const mos_js_function *function, const uint8_t *args, size_t count, mos_answer *answer);
// For one that gives a promise, or is async. Later, and never before this returns, the result is put into `answer`, and `work->done` is called.
void mos_js_start(const mos_js_function *function, const uint8_t *args, size_t count, mos_op *op, mos_work *work, mos_answer *answer);
void mos_js_release(void *handle); // nobody has it any more

#endif
