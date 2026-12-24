#include "mosaic/foreign.h"

#include <stdlib.h>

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

// Null when it isn't UTF-8.
static mos_str mos_foreign_utf8(const uint8_t *from, size_t bytes) {
  if (bytes > MOS_STR_MOST) mos_stop_memory();
  mos_bytes given = mos_bytes_new((uint32_t)bytes);
  if (bytes) memcpy(given->at, from, bytes), given->head.count = (uint32_t)bytes;
  mos_str s = mos_str_from_bytes(given);
  mos_bytes_drop(given);
  return s;
}
mos_str mos_foreign_string(const char *text) { return mos_foreign_utf8((const uint8_t *)text, strlen(text)); }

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

// Rust and JavaScript -------------------------------------------------------------------------------------------------

void mos_pack_bytes(mos_pack *p, const void *from, size_t bytes) {
  if (bytes > p->room - p->count) {
    size_t room = p->room;
    while (bytes > room - p->count) {
      if (room > SIZE_MAX / 2) mos_stop_memory();
      room *= 2;
    }
    uint8_t *at = realloc(p->at == p->first ? NULL : p->at, room);
    if (!at) mos_stop_memory();
    if (p->at == p->first) memcpy(at, p->first, p->count);
    p->at = at;
    p->room = room;
  }
  if (bytes) memcpy(p->at + p->count, from, bytes);
  p->count += bytes;
}

void mos_pack_count(mos_pack *p, uint32_t count) { MOS_PACK(p, count); }
void mos_pack_bool(mos_pack *p, bool x) { MOS_PACK(p, x); }
void mos_pack_handle(mos_pack *p, void *handle) { MOS_PACK(p, handle); }
void mos_pack_str(mos_pack *p, mos_str s) {
  mos_pack_count(p, s->bytes);
  mos_pack_bytes(p, s->text, s->bytes);
}
void mos_pack_end(mos_pack *p) {
  if (p->at != p->first) free(p->at);
}

bool mos_unpack_bytes(mos_unpack *u, void *to, size_t bytes) {
  if (bytes > (size_t)(u->end - u->at)) return false;
  if (bytes) memcpy(to, u->at, bytes);
  u->at += bytes;
  return true;
}
bool mos_unpack_char(mos_unpack *u, uint32_t *to) { return MOS_UNPACK(u, *to) && mos_foreign_char(*to); }

bool mos_unpack_str(mos_unpack *u, mos_str *to) {
  uint32_t bytes;
  if (!MOS_UNPACK(u, bytes) || bytes > (size_t)(u->end - u->at)) return false;
  *to = mos_foreign_utf8(u->at, bytes);
  u->at += bytes;
  return *to != NULL;
}
bool mos_unpack_handle(mos_unpack *u, mos_foreign *to, void (*close)(void *handle)) {
  void *handle;
  if (!MOS_UNPACK(u, handle) || !handle) return false;
  *to = mos_foreign_new(handle, close);
  return true;
}

mos_str mos_answer_message(const mos_answer *answer) {
  mos_str message = mos_foreign_utf8(answer->at, answer->count);
  return message ? message : mos_foreign_string("");
}

mos_unpack mos_answer_given(const mos_answer *answer, const char *function, const char *type, mos_at at) {
  if (answer->state == MOS_FAILED) mos_stop("extern.failed", (const char *)answer->at, answer->count, at);
  if (answer->state == MOS_OTHER) {
    char value[256];
    size_t bytes = answer->count < sizeof value ? answer->count : sizeof value - 1;
    while (bytes < answer->count && bytes > 0 && (answer->at[bytes] & 0xC0) == 0x80) bytes--; // no half characters
    memcpy(value, answer->at, bytes);
    value[bytes] = 0;
    mos_stop_result(function, value, type, at);
  }
  return (mos_unpack){answer->at, answer->at + answer->count};
}
