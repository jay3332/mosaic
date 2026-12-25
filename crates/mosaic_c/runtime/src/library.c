#include "mosaic/library.h"

#if defined(MOS_LIBRARY)

static mos_item *items, **last = &items; // in the order in which they were made
static bool has_news;
uint32_t mos_item_calls;

mos_item *mos_item_new(const mos_item_kind *kind, const mos_app *app) {
  mos_library_begin(app);
  mos_item *item = memset(mos_alloc(kind->size), 0, kind->size);
  item->kind = kind;
  *last = item, last = &item->next;
  has_news = true; // it may need nothing
  return item;
}

void mos_item_free(mos_item *item) { item->is_gone = true, has_news = true; }

void mos_item_set(mos_item *item, uint32_t property) {
  item->given |= property, item->waiting |= property;
  has_news = true;
}

static uint32_t take(mos_item *item) {
  uint32_t waiting = item->waiting;
  item->waiting = 0;
  return waiting;
}

static void drop(mos_item *item) {
  if (item->kind->drop) item->kind->drop(item, take(item));
  mos_free(item, item->kind->size);
}

void mos_items_do(void) {
  if (mos_item_calls) return;
  while (has_news) {
    has_news = false;
    // All that was set until now is one cause.
    bool any = false;
    for (mos_item *i = items; i; i = i->next) {
      if (!i->frame || !i->waiting || i->is_gone) continue;
      i->kind->update(i, take(i));
      any = true;
    }
    if (any) mos_library_settle();
    for (mos_item **at = &items; *at;) {
      mos_item *i = *at;
      if (i->is_gone) {
        if (i->frame) i->frame = NULL, mos_item_close(i->window);
        if (!(*at = i->next)) last = at;
        drop(i);
        continue;
      }
      if (!i->frame && (i->given & i->kind->needs) == i->kind->needs) mos_item_open(i);
      at = &i->next;
    }
  }
}

void mos_items_end(void) {
  for (mos_item *i = items; i; i = i->next) i->frame = NULL;
}

static mos_frame *make(void *of, mos_frame *up, uint32_t pos, mos_node parent, mos_node before) {
  mos_item *item = of;
  MOS_UNUSED(up), MOS_UNUSED(pos), MOS_UNUSED(before);
  return item->kind->make(item, parent);
}
mos_frame *mos_item_show(mos_item *item, mos_node root, const mos_surroundings *around) {
  static const mos_view_kind kind = {.show = make};
  item->frame = mos_window_show((mos_view){&kind, item}, root, around);
  item->waiting = 0;
  return item->frame;
}

#endif
