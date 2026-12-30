// A stand-in for the runtime library: it implements mosaic.h by keeping nodes in memory and writing down everything that is done with them.
#ifndef FAKE_SCENE_H
#define FAKE_SCENE_H

#include <stdio.h>

#include "mosaic.h"

extern bool fake_log;        // print every operation
extern double fake_time;     // what mos_time gives
extern void (*fake_stopping)(const char *code); // called instead of ending, when it is set and doesn't return
extern uint32_t fake_nodes;  // how many there are
extern uint64_t fake_made, fake_set, fake_same, fake_moved, fake_removed; // operations so far; `same` are sets that changed nothing

mos_node fake_window(void);  // a root node for a window
void fake_reset(void);       // removes every node and forgets all else
mos_str fake_text(mos_node node, uint32_t prop); // the value of a text property, borrowed, or null
#define FAKE_TEXT(s) (int)(s)->bytes, (s)->text // for `%.*s`: strings have no 0 at the end
mos_node fake_child(mos_node parent, uint32_t index); // or 0
void fake_tree(mos_node root, bool styles);           // prints what is in it
void fake_layout(void);      // what comes after each turn: sizes and mounts
bool fake_send(mos_node node, uint32_t event, const void *data); // an event at a node, which goes up until a handler takes it, and the rest of the turn
void fake_send_all(mos_node node, uint32_t event, const void *data); // to the node and all around it that listen, each in a turn of its own
void fake_states(mos_node node, uint32_t holds); // the pointer, a press or the focus came to it or left it: a bit `1 << MOS_IS_…` for each that holds
void fake_wait(double ms);   // lets time pass
enum { FAKE_RANGES = 4 };
void fake_ranges(mos_node node, const mos_range *ranges, uint32_t count); // which items of a lazy container the next layout wants
uint32_t fake_total(mos_node node); // how many items a lazy container has

#endif
