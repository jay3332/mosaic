#include "mosaic/foreign.h"

static mos_foreign mos_newest;

mos_foreign mos_foreign_new(void *handle, void (*close)(void *handle)) {
  mos_foreign f = (mos_foreign)mos_alloc(sizeof *f);
  f->owners = 1;
  f->handle = handle;
  f->close = close;
  f->newer = NULL;
  f->older = mos_newest;
  if (mos_newest) mos_newest->newer = f;
  mos_newest = f;
  return f;
}

static void *mos_foreign_unlink(mos_foreign f) {
  void *handle = f->handle;
  if (!handle) return NULL;
  f->handle = NULL;
  if (f->newer) f->newer->older = f->older;
  else mos_newest = f->older;
  if (f->older) f->older->newer = f->newer;
  return handle;
}

void mos_foreign_free(mos_foreign f) {
  void (*close)(void *) = f->close;
  void *handle = mos_foreign_unlink(f);
  mos_free(f, sizeof *f);
  if (handle && close) close(handle);
}

void *mos_foreign_get(mos_foreign f, mos_at at) {
  if (MOS_UNLIKELY(!f->handle)) mos_stop_text("extern.closed", "a closed handle was given to a foreign function", at);
  return f->handle;
}

void *mos_foreign_take(mos_foreign f, mos_at at) {
  mos_foreign_get(f, at);
  return mos_foreign_unlink(f);
}

void mos_foreign_end(void) {
  while (mos_newest) {
    mos_foreign f = mos_newest;
    void *handle = mos_foreign_unlink(f);
    if (f->close) f->close(handle);
  }
}

const char *mos_foreign_text(mos_str s, mos_at at) {
  if (MOS_UNLIKELY(memchr(s->text, 0, s->bytes) != NULL)) {
    mos_stop_text("extern.argument", "a text with the character U+0000 can't be given to C", at);
  }
  return s->text;
}

bool mos_foreign_char(uint32_t c) { return c < 0xD800 || (c > 0xDFFF && c <= 0x10FFFF); }

mos_str mos_foreign_string(const char *text) {
  size_t bytes = strlen(text);
  if (bytes > MOS_STR_MOST) mos_stop_memory();
  mos_bytes given = mos_bytes_new((uint32_t)bytes);
  memcpy(given->at, text, bytes);
  given->head.count = (uint32_t)bytes;
  mos_str s = mos_str_from_bytes(given);
  mos_bytes_drop(given);
  return s;
}

void mos_stop_result(const char *function, const char *value, const char *type, mos_at at) {
  const char *parts[] = {"the foreign function `", function, "` gave ", value, ", which isn't a `", type, "`"};
  char message[512];
  size_t bytes = 0;
  for (size_t i = 0; i < sizeof parts / sizeof *parts; i++) {
    size_t more = strlen(parts[i]), room = sizeof message - bytes;
    if (more > room) more = room;
    memcpy(message + bytes, parts[i], more);
    bytes += more;
  }
  mos_stop("extern.result", message, bytes, at);
}
