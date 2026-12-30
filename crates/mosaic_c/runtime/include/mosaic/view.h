// Components of a Mosaic library in a program of another language.
//
// All calls come from one thread: the one that made the first instance. What a program sets waits until one of the functions below is called, so that
// it happens at once however much it is. A function that a library calls, such as the one for an event, can set and give input too: that happens after
// it has returned, in the same order, and until then input counts as used. In there, mosaic_update and mosaic_frame do nothing and give 0 and false, and
// mosaic_end does nothing.
//
// Text is UTF-8 and ends with a zero. Whoever gets it copies what is needed for longer than the call.
#ifndef MOSAIC_VIEW_H
#define MOSAIC_VIEW_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

// An instance of any component, as `track_row_view(row)` gives it.
typedef struct mosaic_view mosaic_view;

// The program -----------------------------------------------------------------------------------------------------------------------------------

// Does what waits: everything that was set, timers whose time has come, and answers of files and servers. Gives the ms until it has to be called
// again, which is 0 for at once and INFINITY for not before something happens.
double mosaic_update(void);
// `call` is called when mosaic_update has something to do earlier than it said, also from other threads. It only wakes the thread that calls the
// functions here, such as with a message to its loop, and calls none of them itself.
void mosaic_on_wake(void (*call)(void *context), void *context);
// From the first call on, the clock of the program is what the caller says, in ms, instead of that of the system. It never goes back.
void mosaic_set_time(double ms);
// What people want from all programs. `language` is one such as "pt-BR". It has to be set before the first instance, or null leaves that of the system.
void mosaic_set_appearance(bool dark, bool reduced_motion, bool right_to_left);
void mosaic_set_can_hover(bool can_hover); // false if people use fingers; true at first, except on phones
void mosaic_set_language(const char *language);
// `call` gets what the program wants from the system while it isn't in a window: "open" with an address, "copy" with a text, "title", "close",
// "notify" with a title and a text in two lines, "share", and "tap" with what a tap of the device says: "selection", "impact", "success", "warning" or
// "error".
void mosaic_on_ask(void (*call)(void *context, const char *what, const char *text), void *context);
// What a text field takes when somebody pastes, and what the program reads.
void mosaic_set_clipboard(const char *text);
// `call` hears that the library can't go on: a rule of the language was broken, such as an index outside of a list, or there is no memory. `code` is
// one such as "list.index", and `message` says all that is known, which is on stderr already. When it returns, the process ends with the code 70. So it
// can save what would be lost, and it calls nothing of the library.
void mosaic_on_stop(void (*call)(void *context, const char *code, const char *message), void *context);
// Removes everything. Afterwards the functions that free an instance are the only ones that can be called with an old one.
void mosaic_end(void);

// Driving an instance by hand -------------------------------------------------------------------------------------------------------------------

// Positions and sizes are in px, which are `scale` pixels long, from the top left corner. Until this is called an instance has 800 by 600.
void mosaic_resize(mosaic_view *view, float width, float height, float scale);

enum { MOSAIC_MOVE, MOSAIC_DOWN, MOSAIC_UP, MOSAIC_LEAVE, MOSAIC_CANCEL };         // what a pointer does
enum { MOSAIC_MOUSE, MOSAIC_TOUCH, MOSAIC_PEN };                                   // what is pointing
enum { MOSAIC_PRIMARY, MOSAIC_SECONDARY, MOSAIC_MIDDLE };                          // its button
enum { MOSAIC_SHIFT = 1, MOSAIC_CONTROL = 2, MOSAIC_ALT = 4, MOSAIC_META = 8 };    // keys that are held down
// Each of these says whether something in the instance had a use for it. `id` tells fingers apart.
bool mosaic_pointer(mosaic_view *view, int action, float x, float y, int kind, int id, int button, int modifiers);
bool mosaic_scroll(mosaic_view *view, float x, float y, float right, float down, int modifiers);
// `key` is a character or one of enter, tab, space, escape, backspace, delete, up, down, left, right, home, end, page_up, page_down, insert,
// menu, and f1 to f12. The modifiers shift, control, alt and meta can stand before it, as in "control+shift+z". Another name is no key: this gives false,
// and says so on stderr. A key goes down and up. One that nothing used doesn't type its character: that is what mosaic_type is for.
// Tab behind the last view that can have the focus, or before the first one with shift, isn't used: then nothing in the instance has the focus, and it
// is the turn of what is around it. The next Tab comes in at the first one, and with shift at the last one.
bool mosaic_key(mosaic_view *view, const char *key);
bool mosaic_type(mosaic_view *view, const char *text);
void mosaic_focus(mosaic_view *view, bool has_focus); // the window around it has got or lost the focus: `window.active`
// Nothing in the instance has the focus any more, and Tab comes in at an end again. For when somebody goes on in another part of the window: without
// this, the view that had the focus has it again when the instance gets the keyboard back.
void mosaic_blur(mosaic_view *view);
void mosaic_visible(mosaic_view *view, bool is_visible); // it can be seen again, or not, as in a window that is minimized: `window.visible`. Both are true at first

// The pointer that a mouse should have over it now: a name such as "arrow", "pointer", "text" or "grab", as for `cursor` in Mosaic. Ask after
// mosaic_pointer and mosaic_frame. The text is there until the next call of any function.
const char *mosaic_cursor(mosaic_view *view);

// The text field with the focus as of the last mosaic_frame, for input methods and the keyboards of phones. Places in the text count characters, which are code points.
typedef struct {
  float x, y, width, height; // the caret, in px
  const char *kind;          // what is typed, such as "text", "email" or "number", as for `input` in Mosaic
  const char *text;          // what is in it, without what is being composed. Empty if the field hides its characters
  uint32_t from, to;         // where the selection starts, and where the caret is
  bool multiline;
  bool enter_submits;        // of a field with many lines: phones write "Send" on Enter
} mosaic_field;
// False if no text field has the focus: a phone hides its keyboard. The texts are there until the next call of any function.
bool mosaic_text_field(mosaic_view *view, mosaic_field *field);
// What an input method is still composing, with the part of it that is selected. An empty text ends that. What it becomes comes with mosaic_type.
bool mosaic_compose(mosaic_view *view, const char *text, uint32_t from, uint32_t to);
// Puts a text in the place of a part of the text in the field, such as a correction, or selects a part.
bool mosaic_replace(mosaic_view *view, uint32_t from, uint32_t to, const char *text);
bool mosaic_select(mosaic_view *view, uint32_t from, uint32_t to);

// The size that the content would like, in px, as of the last mosaic_frame: as wide as it is when no line wraps, and as high as it is at the width of
// the last mosaic_resize. Both are 0 before the first picture.
void mosaic_natural(mosaic_view *view, float *width, float *height);

// Lays out and paints, and says whether the picture is another one than before.
bool mosaic_frame(mosaic_view *view);
// The ms until the next picture is wanted: 0 for at once, INFINITY for not before something happens.
double mosaic_next_frame(mosaic_view *view);
// The last picture: 4 bytes for each pixel, red, green, blue and alpha, with the colors multiplied by alpha. It is there until the next call of
// mosaic_frame. Null when there is none.
const uint8_t *mosaic_pixels(mosaic_view *view, uint32_t *width, uint32_t *height);

// Accessibility ---------------------------------------------------------------------------------------------------------------------------------

// What can be done to an item.
enum {
  MOSAIC_PRESS = 1,
  MOSAIC_FOCUS = 2,
  MOSAIC_INCREMENT = 4,
  MOSAIC_DECREMENT = 8,
  MOSAIC_SET_TEXT = 16,
  MOSAIC_SHOW = 32,    // scroll until it can be seen
  MOSAIC_PICK_UP = 64, // to carry it with the arrow keys, and to put it down
};

// A view as assistive technology knows it. Texts are never null, and an item that isn't there is 0.
typedef struct {
  uint64_t id, parent;       // an item keeps its id. Only the first one has no parent
  const char *role;          // such as "button" or "list_item", as for `role` in Mosaic. "generic" for the first one, if it is nothing else
  const char *label;         // its name
  const char *value;         // what a control is set to, or the text of a text field
  const char *hint;          // more about it
  const char *placeholder;   // what an empty text field shows
  const char *tag;           // its `id` in Mosaic
  const char *kind;          // of a text field, as in mosaic_field
  float x, y, width, height; // the part that can be seen, in px
  float now, min, max;       // of a slider or progress bar, if has_range
  uint64_t labelled_by, described_by;
  uint64_t controls, active; // the list that it chooses from, and the item in there that Enter would choose
  int32_t from, to;          // the selection in the characters of its text, or -1
  int32_t level;             // of a heading or an item of a tree, from 1, or 0
  int32_t position, count;   // which one it is, from 1, and of how many, or how many are in it. 0 if that isn't known
  int32_t checked, expanded; // -1 if it can't be, 0 for no, 1 for yes, 2 for some of what is in it
  int32_t live;              // changes are read out: 0 for no, 1 when there is time, 2 at once
  int32_t actions;           // what can be done to it, added up
  bool has_range, several, selected, disabled, modal;
  bool multiline, secure, read_only; // of a text field
} mosaic_item;

typedef struct {
  const mosaic_item *items; // each before those in it, and those in one item in the order that they are read in
  size_t count;
  uint64_t focus;   // the item with the focus, or the first one
  const char *said; // something to read out now, or null
  const char *aside; // something to read out as soon as there is time, or null
} mosaic_tree;
// Gives the tree as of the last mosaic_frame, and says whether something in it is different from the last call. It is there until the next call for
// this instance. The first call makes the instance note what changes, which costs a little, until `tree` is null.
bool mosaic_access(mosaic_view *view, mosaic_tree *tree);
// Does one of the actions to an item. `text` is only for MOSAIC_SET_TEXT. False if the item is gone or that isn't possible now.
bool mosaic_assist(mosaic_view *view, uint64_t item, int action, const char *text);

//:windows
// Windows ---------------------------------------------------------------------------------------------------------------------------------------

// Gives an instance a window of its own, as soon as mosaic_run runs. A width or height of 0 is the usual one.
void mosaic_open_window(mosaic_view *view, const char *title, float width, float height);
void mosaic_close_window(mosaic_view *view);
// Shows the windows, and returns when the last one is closed: 0, or 1 if there can be no windows here. The instances stay.
int mosaic_run(void);
//:end

#ifdef __cplusplus
}
#endif
#endif
