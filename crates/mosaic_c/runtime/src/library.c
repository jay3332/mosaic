#include "mosaic/library.h"

#if defined(MOS_LIBRARY)

static mos_guest *guests, **last = &guests; // in the order in which they were made
static bool has_news;
uint32_t mos_guest_calls;

mos_guest *mos_guest_new(const mos_guest_kind *kind, const mos_app *app) {
  mos_library_begin(app);
  mos_guest *guest = memset(mos_alloc(kind->size), 0, kind->size);
  guest->kind = kind;
  *last = guest, last = &guest->next;
  has_news = true; // it may need nothing
  return guest;
}

void mos_guest_set(mos_guest *guest, uint64_t property) {
  guest->given |= property, guest->waiting |= property;
  has_news = true;
}

static uint64_t take(mos_guest *guest) {
  uint64_t waiting = guest->waiting;
  guest->waiting = 0;
  return waiting;
}

static void drop(mos_guest *guest) {
  mos_guest_close(guest);
  if (guest->kind->drop) guest->kind->drop(guest, take(guest));
  mos_free(guest, guest->kind->size);
}

static void sweep(void) {
  mos_guest *gone = NULL, **end = &gone;
  for (mos_guest **at = &guests; *at;) {
    mos_guest *i = *at;
    if (!i->is_gone) {
      at = &i->next;
      continue;
    }
    *at = i->next;
    if (!i->next) last = at;
    i->next = NULL, *end = i, end = &i->next;
  }
  // Functions of the other program run while an instance goes, and can make and free others.
  while (gone) {
    mos_guest *i = gone;
    gone = i->next;
    drop(i);
  }
}

void mos_guest_free(mos_guest *guest) {
  if (!guest) return;
  guest->is_gone = true, has_news = true;
  if (guest->is_over && !mos_guest_calls) sweep();
}

void mos_guests_do(void) {
  if (mos_guest_calls) return;
  while (has_news) {
    has_news = false;
    // All that was set until now is one cause.
    bool any = false;
    for (mos_guest *i = guests; i; i = i->next) {
      if (!i->frame || !i->waiting || i->is_gone) continue;
      i->kind->update(i, take(i));
      any = true;
    }
    if (any) mos_library_settle();
    sweep();
    for (mos_guest *i = guests; i; i = i->next) {
      if (!i->frame && !i->is_gone && !i->is_over && (i->given & i->kind->needs) == i->kind->needs) mos_guest_open(i);
    }
  }
}

static mos_str *given; // what functions gave as results
static uint32_t given_count, given_room;
static void drop_given(void) {
  while (given_count) mos_str_drop(given[--given_count]);
}

void mos_guests_end(void) {
  for (mos_guest *i = guests; i; i = i->next) i->frame = NULL, i->is_over = true;
  drop_given();
  if (given) mos_free(given, given_room * sizeof *given);
  given = NULL, given_room = 0;
}

const char *mos_call_gives(mos_str text, mos_at at) {
  if (given_count == given_room) {
    uint32_t room = given_room ? given_room * 2 : 4;
    given = given ? mos_realloc(given, given_room * sizeof *given, room * sizeof *given) : mos_alloc(room * sizeof *given);
    given_room = room;
  }
  given[given_count++] = text;
  return mos_foreign_text(text, at);
}

void mos_stop_argument(const char *function, const char *value, const char *name, mos_at at) {
  mos_stop_parts("extern.argument", (const char *const[]){"`", function, "` was called with ", value, " for `", name, "`"}, 7, at);
}

void mos_call_begin(const mos_app *app) {
  drop_given();
  mos_library_begin(app);
  mos_guests_do();
}
void mos_call_end(void) {
  if (!mos_guest_calls) mos_library_settle();
}

static mos_frame *make(void *of, mos_frame *up, uint32_t pos, mos_node parent, mos_node before) {
  mos_guest *guest = of;
  MOS_UNUSED(up), MOS_UNUSED(pos), MOS_UNUSED(before);
  guest->waiting = 0; // it takes them all
  return guest->frame = guest->kind->make(guest, parent);
}
mos_frame *mos_guest_show(mos_guest *guest, mos_node root, const mos_surroundings *around) {
  static const mos_view_kind kind = {.show = make};
  return mos_window_show((mos_view){&kind, guest}, root, around);
}

#endif
