// Components as a library for programs in other languages: `mosaic build --lib`. Needs MOS_LIBRARY.
//
// Such a program has an item for each instance. It may be there before the instance, which needs values for the properties without a default. What the
// other program sets waits in the item until something else happens, so that it is one cause however much it is.
#ifndef MOSAIC_LIBRARY_H_
#define MOSAIC_LIBRARY_H_

#include "../mosaic.h"
#include "inst.h"

typedef struct mos_item mos_item;
typedef struct mos_item_kind {
  uint32_t size;  // of the whole block
  uint32_t needs; // the bits of the properties without a default
  mos_frame *(*make)(mos_item *item, mos_node root); // with the values that wait
  void (*update)(mos_item *item, uint32_t changed);  // gives those of these properties to the instance
  void (*drop)(mos_item *item, uint32_t waiting);    // releases them; null when they are plain
} mos_item_kind;

// The library knows this struct too.
struct mos_item {
  const mos_item_kind *kind;
  mos_item *next;
  mos_frame *frame;            // null without an instance
  uint32_t given, waiting;     // properties that have a value, and those whose value the instance doesn't have yet
  uint32_t window;             // its place in the list of the library, while there is an instance
  float width, height, scale;  // 0 until somebody says it
  bool is_gone;                // freed, but not yet removed
};

mos_item *mos_item_new(const mos_item_kind *kind, const mos_app *app); // starts the program if it is the first one
void mos_item_free(mos_item *item);
// A property has a value now, which is in the item. Gives whether another one waited there, which the caller drops first.
MOS_INLINE bool mos_item_waits(const mos_item *item, uint32_t property) { return item->waiting & property; }
void mos_item_set(mos_item *item, uint32_t property);

// Around each call of a function of the other program, which can call the library, but can't make it go on.
extern uint32_t mos_item_calls;

// For the library.
void mos_items_do(void); // makes, changes and removes what the other program wants. Does nothing while a function of that program runs
void mos_items_end(void); // the program has ended
mos_frame *mos_item_show(mos_item *item, mos_node root, const mos_surroundings *around);

// The library has these.
void mos_library_begin(const mos_app *app); // does nothing when the program runs already
void mos_library_settle(void);              // ends a turn
void mos_item_open(mos_item *item);         // opens a window that nobody sees yet, with mos_item_show
void mos_item_close(uint32_t window);

#endif
