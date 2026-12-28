// Components of a Mosaic library in a program of another language.
//
// All calls come from one thread: the one that made the first instance. What a program sets waits until one of the functions below is called, so that
// it happens at once however much it is. A function that a library calls, such as the one for an event, can call everything too: what it wants happens
// after it has returned.
//
// Text is UTF-8 and ends with a zero. Whoever gets it copies what is needed for longer than the call.
#ifndef MOSAIC_VIEW_H
#define MOSAIC_VIEW_H

#include <stdbool.h>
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
// "notify" with a title and a text in two lines, and "share".
void mosaic_on_ask(void (*call)(void *context, const char *what, const char *text), void *context);
// What a text field takes when somebody pastes, and what the program reads.
void mosaic_set_clipboard(const char *text);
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
// `key` is a character or one of enter, tab, space, escape, backspace, delete, up, down, left, right, home, end, page_up, page_down. The modifiers can
// stand before it, as in "control+shift+z". It goes down and up. A key that nothing used doesn't type its character: that is what mosaic_type is for.
bool mosaic_key(mosaic_view *view, const char *key);
bool mosaic_type(mosaic_view *view, const char *text);
void mosaic_focus(mosaic_view *view, bool has_focus); // the window around it has got or lost the focus: `window.active`
void mosaic_visible(mosaic_view *view, bool is_visible); // it can be seen again, or not, as in a window that is minimized: `window.visible`. Both are true at first

// Lays out and paints, and says whether the picture is another one than before.
bool mosaic_frame(mosaic_view *view);
// The ms until the next picture is wanted: 0 for at once, INFINITY for not before something happens.
double mosaic_next_frame(mosaic_view *view);
// The last picture: 4 bytes for each pixel, red, green, blue and alpha, with the colors multiplied by alpha. It is there until the next call of
// mosaic_frame. Null when there is none.
const uint8_t *mosaic_pixels(mosaic_view *view, uint32_t *width, uint32_t *height);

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
