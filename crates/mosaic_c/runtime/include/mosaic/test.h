// `test` blocks. Only programs that are built for their tests have any of this: MOS_TESTS is defined for them and for the core.
//
// Each test runs in a process of its own. Its body is a task that runs outside of turns: everything that it does with a view or a clock is one or
// more turns, and then the program runs until nothing is left to do, as docs/design/runtime.md says.
#ifndef MOSAIC_TEST_H
#define MOSAIC_TEST_H

#include "inst.h"
#include "work.h"

typedef mos_inst *mos_service;  // a service as a value. It lives until the test ends, so nobody counts its owners
typedef uint32_t mos_test_view; // the number of a window
typedef uint32_t mos_found;     // a number of the library for a window and a node in it

// Facts about a window after `with`. Those that nobody gives are -1.
typedef struct mos_test_look {
  int8_t dark, reduced_motion, right_to_left, can_hover;
  int8_t motion; // motion takes time, by the clock that the test moves
  int16_t theme;
} mos_test_look;

// Everything after `with`: a level around what is rendered, or around all that a test does. The services of a level see each other, and one that
// nobody gives is made once for each level, because it can use those that are given.
typedef struct mos_test_given {
  uint32_t service;
  // Makes the service when it is first needed, or gives the one that is there already. `in` has the values.
  mos_inst *(*make)(mos_inst *in);
  bool is_there; // `make` gives one that the test has made
} mos_test_given;
typedef struct mos_test_level {
  const mos_test_given *given;
  uint32_t count;
  bool is_own;     // there was a `with`
  uint32_t events; // where the instance has the list of the events that it heard, or 0
} mos_test_level;
// A service that is given is made at the position MOS_TEST_ITSELF plus its number, from which it doesn't see itself.
enum { MOS_TEST_ITSELF = 0x8000 };

typedef struct mos_test {
  const char *name;
  mos_at at;
  mos_task *(*run)(void);
} mos_test;
typedef struct mos_tests {
  const mos_test *all;
  uint32_t count;
  uint32_t clock;                              // the number of the service that tells the time
  const mos_kind *test_clock;                  // the implementation that tests move, or null
  double (*clock_starts)(const mos_inst *clock); // the time that it has at first
  double (*clock_works)(const mos_inst *clock);  // how long everything takes that runs in the background
  const mos_kind *test_random;                 // the same for random numbers
  int32_t (*random_seed)(const mos_inst *random);
  const char *language; // the first one of the program
} mos_tests;

// What generated code calls ------------------------------------------------------------------------------------------

// At the start of a test: what its `with` gives. `in` may be null.
void mos_test_around(mos_inst *in, const mos_test_level *level, mos_test_look look);
void mos_test_look_set(mos_test_look look); // the library's part of it
// Tasks that the code of a test starts belong to this.
mos_inst *mos_test_tasks(void);

// The service `number` for something at `pos` of `up`. When `made` is null, the implementation that is usual has to be made at `up` and `pos` of what
// this gives, and given to mos_test_made.
typedef struct mos_test_service {
  uint32_t number;
  bool usual, starts;
  mos_inst *made;
  mos_frame *up;
  struct mos_test_service *next;
} mos_test_service;
mos_test_service *mos_test_use(mos_frame *up, uint32_t pos, uint32_t number, const char *name, mos_at at);
void mos_test_made(mos_test_service *service, mos_inst *made);
// A service that a test makes: it is removed after all windows, and those that were made later before it.
mos_inst *mos_test_own(mos_inst *service);
// Keeps a service for an instance that uses it, and knows of both until the instance is removed.
void *mos_test_keep(mos_inst *service, mos_inst *user);

// The list of events that a window heard.
const void *mos_test_events(mos_test_view view);
mos_str mos_test_title(mos_test_view view, mos_at at);
mos_str mos_title_in(const mos_frame *main); // what components say with `page` below this one, or an empty text

// `expect`
MOS_NORETURN MOS_COLD void mos_test_wrong(mos_at at);
MOS_NORETURN MOS_COLD void mos_test_differs(mos_str left, mos_str right, mos_at at);

// What the library has for generated code ----------------------------------------------------------------------------

int mos_test_main(const mos_app *app, const mos_tests *tests, int argc, char **argv);

mos_test_view mos_test_render(mos_view given, double width, double height, mos_test_look look, const mos_test_level *level, mos_at at);
mos_found mos_test_find(mos_test_view view, uint32_t role, mos_str label, mos_at at);
mos_list *mos_test_find_all(mos_test_view view, uint32_t role, mos_at at);
mos_found mos_test_by_id(mos_test_view view, mos_str id, mos_at at);
bool mos_test_has(mos_test_view view, uint32_t role, mos_str label, mos_at at);
mos_str mos_test_text(mos_test_view view, mos_at at);
void mos_test_lead(mos_str place); // somebody clicks a message that leads to this place: the window that was opened last shows it
void mos_test_follow(void); // the program follows what the test has changed itself
mos_list *mos_test_announced(mos_test_view view, mos_at at);
mos_list *mos_test_spoken(mos_test_view view, mos_at at);
void mos_test_press(mos_test_view view, uint32_t key, bool shift, bool control, bool alt, bool meta, mos_at at);
void mos_test_hold(mos_test_view view, uint32_t key, bool shift, bool control, bool alt, bool meta, mos_at at);
void mos_test_release(mos_test_view view, uint32_t key, mos_at at);
void mos_test_hide(mos_test_view view, mos_at at);
bool mos_test_close(mos_test_view view, mos_at at);
bool mos_test_open(mos_test_view view, mos_str address, mos_at at);
void mos_test_open_files(mos_test_view view, const mos_list *paths, mos_at at);
void mos_test_show(mos_test_view view, mos_at at);
void mos_test_shortcut(mos_test_view view, mos_str text, bool shift, mos_at at);
void mos_test_press_text(mos_test_view view, mos_str text, bool shift, bool control, bool alt, bool meta, mos_at at);
void mos_test_type(mos_test_view view, mos_str text, mos_at at);
void mos_test_select(mos_test_view view, int32_t from, int32_t to, mos_at at);
void mos_test_compose(mos_test_view view, mos_str text, mos_at at);
void mos_test_finish(mos_test_view view, mos_str text, mos_at at);
void mos_test_settle(mos_test_view view, mos_at at);
void mos_test_resize(mos_test_view view, double width, double height, mos_at at);
void mos_test_restart(mos_test_view view, mos_at at);
bool mos_test_matches_picture(mos_test_view view, mos_str name, mos_at at); // `at` says beside which file the picture is

void mos_found_click(mos_found of, bool is_at, double x, double y, mos_at at); // in the middle, unless `is_at`
void mos_found_context_menu(mos_found of, bool is_at, double x, double y, mos_at at);
void mos_found_double_click(mos_found of, mos_at at);
void mos_found_hover(mos_found of, mos_at at);
void mos_found_focus(mos_found of, mos_at at);
void mos_found_type(mos_found of, mos_str text, mos_at at);
void mos_found_drag(mos_found of, double x, double y, double over, mos_opt_u32 to, mos_at at);
void mos_test_paste(mos_test_view view, const mos_list *items, mos_at at); // of `mos_drop_item`
void mos_found_drop(mos_found of, const mos_list *items, mos_at at); // of `mos_drop_item`
void mos_found_scroll(mos_found of, double x, double y, bool shift, bool control, bool alt, bool meta, mos_at at);
void mos_found_pinch(mos_found of, double times, mos_at at);
void mos_found_pull(mos_found of, double by, mos_at at);
mos_found mos_found_find(mos_found of, uint32_t role, mos_str label, mos_at at);
mos_list *mos_found_find_all(mos_found of, uint32_t role, mos_at at);
mos_str mos_found_text(mos_found of, mos_at at);
mos_str mos_found_label(mos_found of, mos_at at);
mos_str mos_found_value(mos_found of, mos_at at);
bool mos_found_checked(mos_found of, mos_at at);
bool mos_found_selected(mos_found of, mos_at at);
bool mos_found_disabled(mos_found of, mos_at at);
bool mos_found_focused(mos_found of, mos_at at);
typedef struct mos_bounds {
  double x, y, width, height;
} mos_bounds;
mos_bounds mos_found_bounds(mos_found of, mos_at at);
typedef struct mos_painted {
  mos_bounds box;
  double opacity, scale, rotate;
} mos_painted;
mos_painted mos_found_shown(mos_found of, mos_at at);

// TestClock and TestRandom, whose state the library has.
double mos_test_clock_now(const mos_inst *clock);
void mos_test_clock_advance(const mos_inst *clock, double ms, mos_at at);
void mos_test_clock_skip(const mos_inst *clock, double ms, mos_at at);
void mos_test_clock_sleep(mos_op *op, const mos_inst *clock, double ms);
void mos_test_clock_frame(mos_op *op, const mos_inst *clock);
double mos_test_random(const mos_inst *random);

// Work in the background of something that `owner` does. It arrives when nothing else is left to do, or as much later as the TestClock around `owner` says.
mos_task *mos_test_work(mos_inst *owner, const mos_work_kind *kind, mos_fn *given);
mos_task *mos_test_work_wait(mos_inst *owner);
// Waits until the TestClock around `owner` has gone on by `ms`. For ever if there is none, because then no time passes.
mos_task *mos_test_wait(mos_inst *owner, double ms);
bool mos_test_work_on(void); // lets the first one arrive that waits for no time. False if there is none

// Values for people, as they would be written in a program. Each adds to the string at `to`.
void mos_tell(mos_str *to, const char *text);
void mos_tell_text(mos_str *to, mos_str text); // as it is, without quotes
void mos_tell_int(mos_str *to, int64_t value);
void mos_tell_uint(mos_str *to, uint64_t value);
void mos_tell_float(mos_str *to, double value);
void mos_tell_char(mos_str *to, uint32_t value);
void mos_tell_str(mos_str *to, mos_str value);
void mos_tell_color(mos_str *to, uint32_t value);
// px, fr, deg, ms, b and %, in this order.
void mos_tell_dimension(mos_str *to, uint32_t dimension, double value);
// Before each item of a collection. False when there is a lot already: then this has said so.
bool mos_tell_next(mos_str *to, uint32_t *count);

// What the library calls ---------------------------------------------------------------------------------------------

// Opens a window for a `render`, as mos_window_open does.
mos_frame *mos_test_make(mos_view view, const mos_test_level *level, mos_node root, const mos_surroundings *around);
// For `view.restart()`, when the window has closed: ends the services that the program had for itself there and that nothing on another screen uses, the
// last made first, each in a turn. What the test has given belongs to the test, and so do the clock and the random numbers.
void mos_test_end_services(mos_test_view view);
// Opens another window with the same, which takes the place of the one that has closed.
mos_frame *mos_test_open_again(mos_test_view view, mos_node root, const mos_surroundings *around);
// The body, which is outside of turns.
bool mos_test_may_go(void); // what a task waits for with `until` holds now, also if only the code of the test has seen the change
bool mos_test_is_settled(void); // the code of the test has changed nothing that the program has to follow
void mos_test_start(mos_task *(*run)(void));
bool mos_test_is_over(void);
bool mos_test_let_go(void); // the same for the code of the test itself, which then can go on. For when the program has nothing to do
bool mos_test_go_on(void); // false when it, and all that it waits for, wait for something
// The clock that a window goes by, when it is one that the test moves and somebody has needed it already.
const mos_inst *mos_test_clock_of(const mos_frame *window);
// The same, made now if nobody needed it yet.
const mos_inst *mos_test_clock_for(mos_frame *window);
extern const mos_tests *mos_test_all;
// For mos_provided and mos_end.
const void *mos_test_provided(uint32_t id);
void mos_test_end(void);
// Ends what the code of the test has started and not waited for, the last first, each in a turn.
void mos_test_leave(void);

#endif
