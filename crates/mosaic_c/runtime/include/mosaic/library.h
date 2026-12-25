// Components as a library for programs in other languages: `mosaic build --lib`. Needs MOS_LIBRARY.
//
// Such a program has a guest for each instance. It may be there before the instance, which needs values for the properties without a default. What the
// other program sets waits in the guest until something else happens, so that it is one cause however much it is.
#ifndef MOSAIC_LIBRARY_H_
#define MOSAIC_LIBRARY_H_

#include "../mosaic.h"
#include "foreign.h"
#include "inst.h"

typedef struct mos_guest mos_guest;
typedef struct mos_guest_kind {
  uint32_t size;  // of the whole block
  uint64_t needs; // the bits of the properties without a default
  mos_frame *(*make)(mos_guest *guest, mos_node root); // with the values that wait
  void (*update)(mos_guest *guest, uint64_t changed);  // gives those of these properties to the instance
  void (*drop)(mos_guest *guest, uint64_t waiting);    // releases them; null when they are plain
} mos_guest_kind;

// The library knows this struct too.
struct mos_guest {
  const mos_guest_kind *kind;
  mos_guest *next;
  mos_frame *frame;            // null without an instance
  uint64_t given, waiting;     // properties that have a value, and those whose value the instance doesn't have yet
  bool is_gone;                // freed, but not yet removed
  bool is_over;                // the program has ended
};

mos_guest *mos_guest_new(const mos_guest_kind *kind, const mos_app *app); // starts the program if it is the first one
void mos_guest_free(mos_guest *guest);
// A property has a value now, which is in the guest. Gives whether another one waited there, which the caller drops first.
MOS_INLINE bool mos_guest_waits(const mos_guest *guest, uint64_t property) { return (guest->waiting & property) != 0; }
void mos_guest_set(mos_guest *guest, uint64_t property);

// Around each call of a function of the other program: `mos_guest_calls++; call(…); mos_guest_calls--;`. It can call the library, but can't make it go on.
extern uint32_t mos_guest_calls;

// Around a function of the program that the other program calls: what waits comes before it, and what it does is a turn.
void mos_call_begin(const mos_app *app);
void mos_call_end(void);
// A text in the result of such a function: the core has it until the next of these calls begins. Takes the owner.
const char *mos_call_gives(mos_str text, mos_at at);
// "`twice` was called with null for `text`"
MOS_NORETURN MOS_COLD void mos_stop_argument(const char *function, const char *value, const char *name, mos_at at);

// For the library.
void mos_guests_do(void); // makes, changes and removes what the other program wants. Does nothing while a function of that program runs
void mos_guests_end(void); // the program has ended
mos_frame *mos_guest_show(mos_guest *guest, mos_node root, const mos_surroundings *around);

// The library has these.
void mos_library_begin(const mos_app *app); // does nothing when the program runs already
void mos_library_settle(void);              // ends a turn
void mos_guest_open(mos_guest *guest);      // calls mos_guest_show with the root of a new scene
void mos_guest_close(mos_guest *guest);     // it is about to be freed: closes its scene, if there is one, and forgets it

#endif
