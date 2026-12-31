// Uses every service once, in a `mount`, and prints what comes back.
#define _DEFAULT_SOURCE // usleep
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

#include "mosaic/program.h"

static mos_style column = {NULL, NULL, 0, 0, 0, 0};

typedef struct App {
  mos_inst inst;
  mos_run run;
} App;

// Strings that belong to nobody, as those of a program.
#define T(text) (literal(sizeof(text) - 1, text))
static mos_str literal(uint32_t bytes, const char *text) {
  static struct { uint32_t owners, bytes, chars; char text[200]; } all[200];
  static uint32_t used;
  if (used == sizeof all / sizeof *all) abort(); // it has to be larger
  uint32_t chars = 0;
  for (uint32_t i = 0; i < bytes; i++) chars += (text[i] & 0xC0) != 0x80;
  all[used].owners = MOS_STATIC, all[used].bytes = bytes, all[used].chars = chars;
  memcpy(all[used].text, text, bytes);
  return (mos_str)&all[used++];
}
static void say(const char *what, mos_str text) {
  if (text) printf("%s: %.*s\n", what, (int)text->bytes, text->text);
  else printf("%s: none\n", what);
}

// Texts in the languages of a program, with tables as the compiler writes them. The system speaks American English.
static void say_languages(void) {
  static const char tables[] = "usual en-Latn-US\nusual de-Latn-DE\nparent en-001 GB\n=en\nn.|,|-|%||||#%\n=de\nn,|.|-|%||||#\xC2\xA0%\nl und |, |, | und \n";
  mos_str languages = literal(sizeof tables - 1, tables), here = mos_locale_here(languages), near = mos_locale_tag(T("de-DE"), languages);
  mos_strs parts = mos_str_split(T("A B C"), T(" "));
  mos_str texts[] = {
    here, near, mos_locale_tag(T("ja-JP"), languages), mos_decimal(1234567.5049, 2), mos_number_text(T("1234567.5"), here, languages),
    mos_number_text(T("1234567.5"), near, languages), mos_percent_text(T("0.5"), near, languages), mos_list_text(parts, false, near, languages),
    mos_read_number(T("1.234,5"), near, languages), mos_read_number(T("many"), near, languages),
  };
  for (size_t i = 0; i < sizeof texts / sizeof *texts; i++) say("in a language", texts[i]);
  for (size_t i = 0; i < sizeof texts / sizeof *texts; i++) mos_str_drop_some(texts[i]);
  mos_strs_drop(parts);
}

static void files_keep(const void *items, uint32_t count) {
  for (const mos_file *i = items, *end = i + count; i < end; i++) mos_str_keep(i->path), mos_str_keep(i->name);
}
static void files_drop(void *items, uint32_t count) {
  for (mos_file *i = items, *end = i + count; i < end; i++) mos_str_drop(i->path), mos_str_drop(i->name);
}
static const mos_type file_type = {sizeof(mos_file), files_keep, files_drop};
MOS_LIST(mos_file_list, mos_file, file_type)

static void drop_str(void *at) { mos_str_drop_some(*(mos_str *)at); }
static void drop_data(void *at) {
  mos_bytes data = *(mos_bytes *)at;
  if (data) mos_bytes_drop(data);
}
static void drop_files(void *at) { mos_file_list_drop(*(mos_file_list *)at); }
static void drop_error(mos_file_error *e) {
  if (e->tag == 2) mos_str_drop(e->failed);
}
static void drop_done(void *at) {
  mos_file_done *r = at;
  if (r->tag) drop_error(&r->as.error);
}
static void drop_text(void *at) {
  mos_file_text *r = at;
  if (r->tag) drop_error(&r->as.error);
  else mos_str_drop(r->as.ok);
}
static void drop_bytes(void *at) {
  mos_file_bytes *r = at;
  if (r->tag) drop_error(&r->as.error);
  else mos_bytes_drop(r->as.ok);
}
static void drop_entry(void *at) {
  mos_file_entry *r = at;
  if (r->tag) drop_error(&r->as.error);
  else files_drop(&r->as.ok, 1);
}
static void drop_entries(void *at) {
  mos_file_entries *r = at;
  if (r->tag) drop_error(&r->as.error);
  else mos_file_list_drop(r->as.ok);
}
static void drop_http(void *at) {
  mos_http_result *r = at;
  if (r->tag == 0) mos_dict_drop(r->as.ok.headers), mos_bytes_drop(r->as.ok.body), mos_str_drop(r->as.ok.url);
  else if (r->as.error.tag == 2) mos_str_drop(r->as.error.as.status.body);
  else if (r->as.error.tag == 3) mos_str_drop(r->as.error.as.failed);
}

#define OP(name, T, drop) static mos_op *name(void) { \
  static const mos_task_kind kind = MOS_OP_KIND(T, drop); \
  return mos_op_new(&kind); \
}
OP(str_op, mos_str, drop_str)
OP(data_op, mos_bytes, drop_data)
OP(text_op, mos_file_text, drop_text)
OP(bytes_op, mos_file_bytes, drop_bytes)
OP(entry_op, mos_file_entry, drop_entry)
OP(entries_op, mos_file_entries, drop_entries)
OP(done_op, mos_file_done, drop_done)
OP(files_op, mos_file_list, drop_files)
OP(http_op, mos_http_result, drop_http)
OP(bool_op, bool, NULL)
OP(how_op, uint8_t, NULL)
OP(double_op, double, NULL)
static mos_task *void_op(void) {
  static const mos_task_kind kind = MOS_OP_KIND_VOID;
  return mos_op_new(&kind);
}

// Another program writes a file of this one.
static void other_writes(const char *name, const char *text) {
  char path[4096];
  snprintf(path, sizeof path, "%s/files/%s", getenv("MOSAIC_DATA"), name);
  FILE *file = fopen(path, "wb");
  if (!file) { printf("%s can't be written\n", path); return; }
  fputs(text, file), fclose(file);
}
static void other_removes(const char *name) {
  char path[4096];
  snprintf(path, sizeof path, "%s/files/%s", getenv("MOSAIC_DATA"), name);
  if (remove(path)) printf("%s can't be removed\n", path);
}

static const char *problem(const mos_file_error *e) { return (const char *[]){"not found", "denied", "failed", "already there"}[e->tag]; }
static void say_done(const char *what, mos_file_done *r) {
  printf("%s: %s\n", what, r->tag ? problem(&r->as.error) : "ok");
  drop_done(r);
}
static void say_text(const char *what, mos_file_text *r) {
  if (r->tag) printf("%s: %s\n", what, problem(&r->as.error));
  else say(what, r->as.ok);
  drop_text(r);
}
static void say_bytes(const char *what, mos_file_bytes *r) {
  if (r->tag == 0) printf("%s: \"%.*s\"\n", what, (int)r->as.ok->head.count, (const char *)r->as.ok->at);
  else if (r->as.error.tag == 2) printf("%s: %.*s\n", what, (int)r->as.error.failed->bytes, r->as.error.failed->text);
  else printf("%s: %s\n", what, problem(&r->as.error));
  drop_bytes(r);
}
static void say_file(const mos_file *f) {
  printf(" %.*s", (int)f->path->bytes, f->path->text);
  if (f->is_folder) printf("/");
  else printf("=%d", (int)f->size);
  if (f->changed.has) printf("@%.0f", f->changed.value - 1700000000000);
}
static void say_entry(const char *what, mos_file_entry *r) {
  printf("%s:", what);
  if (r->tag) printf(" %s", problem(&r->as.error));
  else say_file(&r->as.ok);
  printf("\n");
  drop_entry(r);
}
static void say_entries(const char *what, mos_file_entries *r) {
  printf("%s:", what);
  if (r->tag) printf(" %s", problem(&r->as.error));
  else MOS_EACH(mos_file, file, r->as.ok) say_file(file);
  printf("\n");
  drop_entries(r);
}
static void say_http(const char *what, mos_http_result *r, mos_str header) {
  if (r->tag == 0) {
    printf("%s: %d\n", what, r->as.ok.status);
    const mos_str *value = header ? mos_dict_get(r->as.ok.headers, header) : NULL;
    if (header) say("  header", value ? *value : NULL);
    mos_str body = mos_str_from_bytes(r->as.ok.body);
    if (body) say("  body", body), mos_str_drop(body);
    else {
      printf("  bytes:");
      MOS_EACH(uint8_t, byte, r->as.ok.body) printf(" %02x", *byte);
      printf("\n");
    }
    // The port is another one each time.
    size_t server = strlen(getenv("SERVER"));
    bool here = r->as.ok.url->bytes >= server && !memcmp(r->as.ok.url->text, getenv("SERVER"), server);
    if (here) printf("  from: %.*s\n", (int)(r->as.ok.url->bytes - server), r->as.ok.url->text + server);
    else say("  from", r->as.ok.url);
  } else {
    printf("%s: %s", what, (const char *[]){"offline", "timeout", "status", "failed"}[r->as.error.tag]);
    if (r->as.error.tag == 3) printf(": %.*s", (int)r->as.error.as.failed->bytes, r->as.error.as.failed->text);
    printf("\n");
  }
  drop_http(r);
}

// The library of a program always says of what type a body is.
static mos_op *send_bytes(uint8_t method, const char *path, mos_bytes body, mos_str type, double timeout, bool redirects, int32_t most) {
  char url[200];
  snprintf(url, sizeof url, "%s%s", getenv("SERVER"), path);
  mos_dict headers = mos_dict_new(1);
  mos_dict_put(&headers, T("X-Sent"), T("b\xC3\xA4r"));
  if (body->head.count) mos_dict_put(&headers, T("Content-Type"), type);
  mos_request request = {literal((uint32_t)strlen(url), url), method, headers, body, timeout, redirects, most};
  mos_op *op = http_op();
  mos_http_send(op, &request);
  mos_dict_drop(headers);
  mos_bytes_drop(body);
  return op;
}
static mos_op *send_as(uint8_t method, const char *path, mos_str body, double timeout, bool redirects) {
  return send_bytes(method, path, mos_str_to_bytes(body), T("text/plain;charset=UTF-8"), timeout, redirects, 1000000);
}
static mos_op *send_no_text(void) {
  static const uint8_t all[] = {0, 0xFF, 0xC3, '\r', '\n', 0x80};
  mos_bytes body = mos_bytes_new(sizeof all);
  memcpy(body->at, all, sizeof all), body->head.count = sizeof all;
  return send_bytes(1, "/same", body, T("image/x-a"), 20000, true, 1000000);
}
static mos_op *send(uint8_t method, const char *path, mos_str body, double timeout) { return send_as(method, path, body, timeout, true); }

typedef struct {
  mos_task task;
  App *self;
  union {
    mos_str str;
    mos_bytes data;
    mos_file_text text;
    mos_file_bytes bytes;
    mos_file_entry entry;
    mos_file_entries entries;
    mos_file_done done;
    mos_file_list files;
    mos_http_result http;
    bool yes;
    uint8_t how;
    double ms;
    int32_t number;
  } got;
  mos_foreign box;
  int64_t size;
  double time;
} Mount;

// A function of a foreign library, which must not run twice at the same time with one handle.
typedef struct {
  mos_foreign_call call;
  mos_foreign box;
  int32_t *box_c, given;
} take_call;
static const char *own_end; // of the stack of the program, which other threads must not change
static void nothing(mos_work *work) { MOS_UNUSED(work); }
static void news_arrived(mos_work *work, mos_op *op) {
  printf("news from another thread%s\n", op ? " for an operation" : "");
  free(work);
}
static void take_run(mos_work *work) {
  take_call *c = (take_call *)work;
  c->given = *c->box_c;
  usleep(5000);
  if (c->given == 4) {
    mos_work *news = malloc(sizeof *news);
    *news = (mos_work){nothing, news_arrived, NULL, 0, NULL};
    mos_work_post(news);
  }
  *c->box_c = c->given - 1;
}
static void take_done(mos_work *work, mos_op *op) {
  take_call *c = (take_call *)work;
  int32_t given = c->given;
  if (mos_stack_end != own_end) puts("another thread has changed where the stack ends");
  mos_foreign_drop(c->box);
  mos_foreign_call_free(&c->call);
  if (op) mos_finished(op, &given);
}
static mos_task *take(mos_foreign box) {
  static const mos_task_kind kind = MOS_OP_KIND(int32_t, NULL);
  if (!own_end) own_end = mos_stack_end;
  take_call *c = (take_call *)mos_foreign_call_new(sizeof *c, take_run, take_done, 0);
  c->box = mos_foreign_keep(box);
  c->box_c = mos_foreign_lend(box, &c->call, 0);
  return mos_foreign_call_start(&c->call, &kind);
}

#define WITH(make, start) ({ mos_op *op = make(); start; op; })
#define AWAIT(state, call) \
  mos_wait_start(task, state); \
  mos_wait_for(task, 0, offsetof(Mount, got), call); \
  if (task->waiting) return false; \
  MOS_FALLTHROUGH; \
  case state:

static bool Mount_run(mos_task *task) {
  Mount *f = (Mount *)task;
  switch (task->state) {
    case 0: {
      mos_str was = mos_storage_get(T("count"));
      say("storage before", was);
      mos_storage_set(T("count"), was ? T("again") : T("first \xF0\x9F\x8C\xB1"));
      mos_str is = mos_storage_get(T("count"));
      say("storage", is);
      mos_str_drop_some(was), mos_str_drop(is);
      mos_storage_set(T("other"), T("x")), mos_storage_remove(T("other"));
      is = mos_storage_get(T("other"));
      say("storage removed", is);
      double a = mos_random_float(), b = mos_random_float();
      printf("random: %.6f %.6f\n", a, b);
      mos_str one = mos_random_fresh(32), two = mos_random_fresh(32);
      printf("fresh: %d signs, %s\n", mos_str_count(one), mos_str_eq(one, two) ? "the same" : "another one each time");
      mos_str_drop(one), mos_str_drop(two);
      printf("clock: %.0f, offset %.0f, time %.0f\n", mos_clock_now(), mos_clock_utc_offset(0), mos_time());
      mos_str upper = mos_unicode_upper(T("stra\xC3\x9F" "e"));
      say("upper", upper), mos_str_drop(upper);
      say_languages();
      // Nobody ever writes this one. That holds nothing up.
      mos_task_own(&f->self->inst, WITH(void_op, mos_files_changed(op, T("never.txt"), false, 0, 0)));
      mos_window_set_title(0, T("A title")), mos_window_open_url(T("https://example.org/")), mos_window_open_url(T("file:///etc/passwd"));
      mos_haptics_tap(2), mos_haptics_tap(0), mos_haptics_tap(200); // There is no such case.
    }
      AWAIT(1, WITH(done_op, mos_files_write(op, T("notes/a.txt"), T("Gr\xC3\xBC\xC3\x9F" "e"), true)))
      say_done("write", &f->got.done);
      AWAIT(2, WITH(done_op, mos_files_write_bytes(op, T("b.bin"), (mos_bytes)&(MOS_LIST_LITERAL(, uint8_t, 3)) MOS_ITEMS(3, 1, 255, 0), true)))
      say_done("write bytes", &f->got.done);
      AWAIT(26, WITH(done_op, mos_files_write(op, T("b.bin"), T("x"), false)))
      say_done("write again", &f->got.done);
      other_writes("notes/a.txt", "by others");
      AWAIT(27, WITH(void_op, mos_files_changed(op, T("notes/a.txt"), false, 0, 0)))
      printf("changed\n");
      AWAIT(28, WITH(done_op, mos_files_write(op, T("notes/a.txt"), T("Gr\xC3\xBC\xC3\x9F" "e"), true)))
      say_done("write", &f->got.done);
      AWAIT(3, WITH(text_op, mos_files_read(op, T("notes/a.txt"))))
      say_text("read", &f->got.text);
      AWAIT(4, WITH(bytes_op, mos_files_read_bytes(op, T("b.bin"))))
      printf("read bytes: %u, last but one %u\n", f->got.bytes.as.ok->head.count, f->got.bytes.as.ok->at[1]), drop_bytes(&f->got.bytes);
      AWAIT(5, WITH(text_op, mos_files_read(op, T("b.bin"))))
      say_text("read what isn't text", &f->got.text);
      AWAIT(6, WITH(text_op, mos_files_read(op, T("missing"))))
      say_text("read missing", &f->got.text);
      AWAIT(7, WITH(text_op, mos_files_read(op, T("../../secret"))))
      say_text("read outside", &f->got.text);
      AWAIT(68, WITH(text_op, mos_files_whole_path(op, T("notes/x.db"))))
      printf("whole path: %d\n", f->got.text.tag == 0 && strstr(f->got.text.as.ok->text, "notes") > f->got.text.as.ok->text), drop_text(&f->got.text);
      AWAIT(8, WITH(entries_op, mos_files_entries(op, T(""))))
      say_entries("entries", &f->got.entries);
      AWAIT(9, WITH(entries_op, mos_files_entries(op, T("notes"))))
      say_entries("entries of notes", &f->got.entries);
      AWAIT(42, WITH(entries_op, mos_files_entries(op, T("nowhere"))))
      say_entries("entries of nothing", &f->got.entries);
      AWAIT(43, WITH(entry_op, mos_files_entry(op, T("notes/"))))
      say_entry("entry", &f->got.entry);
      AWAIT(44, WITH(entry_op, mos_files_entry(op, T("nowhere"))))
      say_entry("entry of nothing", &f->got.entry);
      AWAIT(45, WITH(done_op, mos_files_append(op, T("log/a.txt"), (mos_bytes)&(MOS_LIST_LITERAL(, uint8_t, 4)) MOS_ITEMS(4, 'a', 10, 'b', 'c'))))
      say_done("append", &f->got.done);
      AWAIT(46, WITH(done_op, mos_files_append(op, T("log/a.txt"), (mos_bytes)&(MOS_LIST_LITERAL(, uint8_t, 2)) MOS_ITEMS(2, 10, 'd'))))
      say_done("append", &f->got.done);
      AWAIT(47, WITH(bytes_op, mos_files_part(op, T("log/a.txt"), 1, 4, false)))
      say_bytes("part", &f->got.bytes);
      AWAIT(48, WITH(bytes_op, mos_files_part(op, T("log/a.txt"), 2, 4, true)))
      say_bytes("whole lines", &f->got.bytes);
      AWAIT(49, WITH(bytes_op, mos_files_part(op, T("log/a.txt"), 5, INT64_C(1) << 40, false)))
      say_bytes("too large", &f->got.bytes);
      AWAIT(50, WITH(done_op, mos_files_change(op, 0, T("some/folder"), MOS_EMPTY)))
      say_done("make folder", &f->got.done);
      AWAIT(51, WITH(done_op, mos_files_change(op, 1, T("log"), T("some/log"))))
      say_done("move", &f->got.done);
      AWAIT(52, WITH(done_op, mos_files_change(op, 2, T("some/log"), T("some/copy"))))
      say_done("copy", &f->got.done);
      AWAIT(53, WITH(done_op, mos_files_change(op, 2, T("some/log"), T("some/copy"))))
      say_done("copy again", &f->got.done);
      AWAIT(54, WITH(done_op, mos_files_change(op, 1, T("some"), T("some/copy/some"))))
      say_done("move into itself", &f->got.done);
      AWAIT(55, WITH(entries_op, mos_files_entries(op, T("some"))))
      say_entries("entries of some", &f->got.entries);
      AWAIT(56, WITH(entry_op, mos_files_entry(op, T("some/copy/a.txt"))))
      f->size = f->got.entry.as.ok.size, f->time = f->got.entry.as.ok.changed.value;
      say_entry("entry", &f->got.entry);
      // What it was before is known, so it doesn't matter who changes it.
      AWAIT(57, WITH(done_op, mos_files_append(op, T("some/copy/a.txt"), (mos_bytes)&(MOS_LIST_LITERAL(, uint8_t, 1)) MOS_ITEMS(1, 'e'))))
      say_done("append", &f->got.done);
      AWAIT(58, WITH(void_op, mos_files_changed(op, T("some/copy/a.txt"), true, f->size, f->time)))
      printf("changed since\n");
      other_removes("some/copy/a.txt");
      AWAIT(59, WITH(void_op, mos_files_changed(op, T("some/copy/a.txt"), true, f->size + 1, f->time)))
      printf("changed since\n");
      AWAIT(10, WITH(done_op, mos_files_remove(op, T("b.bin"))))
      say_done("remove", &f->got.done);
      AWAIT(11, WITH(done_op, mos_files_remove(op, T("b.bin"))))
      say_done("remove again", &f->got.done);

      AWAIT(40, WITH(bool_op, mos_clipboard_write_text(op, T("copied"))))
      printf("copied: %d\n", f->got.yes);
      AWAIT(12, WITH(str_op, mos_clipboard_read_text(op)))
      say("clipboard", f->got.str), drop_str(&f->got.str);
      // It has a text now, and then only a picture. What doesn't begin as a PNG file never gets there.
      AWAIT(61, WITH(data_op, mos_clipboard_read_picture(op)))
      printf("picture: %d\n", f->got.data != NULL);
      AWAIT(62, WITH(bool_op, mos_clipboard_write_picture(op, (mos_bytes)&(MOS_LIST_LITERAL(, uint8_t, 9)) MOS_ITEMS(9, 137, 'P', 'N', 'G', 13, 10, 26, 10, 7))))
      printf("copied: %d\n", f->got.yes);
      AWAIT(63, WITH(bool_op, mos_clipboard_write_picture(op, (mos_bytes)&(MOS_LIST_LITERAL(, uint8_t, 3)) MOS_ITEMS(3, 'G', 'I', 'F'))))
      printf("copied: %d\n", f->got.yes);
      AWAIT(64, WITH(data_op, mos_clipboard_read_picture(op)))
      printf("picture: %u bytes, the last one %d\n", f->got.data->head.count, f->got.data->at[8]), mos_bytes_drop(f->got.data);
      AWAIT(65, WITH(str_op, mos_clipboard_read_text(op)))
      printf("text: %d\n", f->got.str != NULL);
      AWAIT(41, WITH(bool_op, mos_notifications_request(op)))
      printf("may notify: %d\n", f->got.yes);
      AWAIT(13, WITH(bool_op, mos_notifications_show(op, T("Title"), T("Text"))))
      printf("notification: %d\n", f->got.yes);
      AWAIT(66, WITH(bool_op, mos_notifications_show_place(op, T("Title"), T("Text"), T("/tea"))))
      printf("one with a place: %d\n", f->got.yes);
      AWAIT(14, WITH(how_op, mos_share_send(op, T("look"), T(""), T("https://example.org/"))))
      printf("share: %d\n", f->got.how);
      AWAIT(67, WITH(how_op, mos_speech_utter(op, T("Hello"), T("en"))))
      printf("read aloud: %d\n", f->got.how);
      AWAIT(15, WITH(files_op, mos_files_choose(op, (mos_strs)&mos_no_items, false)))
      printf("chosen: %u\n", f->got.files->head.count), drop_files(&f->got.files);
      AWAIT(60, WITH(files_op, mos_files_pick(op, T("a.txt"), false)))
      printf("place: %u\n", f->got.files->head.count), drop_files(&f->got.files);
      AWAIT(16, WITH(double_op, mos_clock_frame(op)))
      printf("frame: %g\n", f->got.ms);
      // Called in the turn of a frame, so the time to the next one.
      AWAIT(29, WITH(double_op, mos_clock_frame(op)))
      printf("frame after it: %g\n", f->got.ms);

      AWAIT(17, send(0, "/hello", MOS_EMPTY, 20000))
      say_http("get", &f->got.http, T("x-answer"));
      AWAIT(18, send(1, "/echo", T("bo\xC3\xA7" "dy"), 20000))
      say_http("post", &f->got.http, T("content-type"));
      AWAIT(37, send_no_text())
      say_http("no text", &f->got.http, T("content-type"));
      AWAIT(19, send(0, "/missing", MOS_EMPTY, 20000))
      say_http("missing", &f->got.http, NULL);
      AWAIT(20, send(0, "/slow", MOS_EMPTY, 200))
      say_http("slow", &f->got.http, NULL);
      AWAIT(21, send(0, "/moved", MOS_EMPTY, 20000))
      say_http("moved", &f->got.http, T("x-answer"));
      AWAIT(22, WITH(http_op, mos_http_send(op, &(mos_request){T("http://127.0.0.1:1/"), 0, (mos_dict)&mos_no_entries, (mos_bytes)&mos_no_items, 20000, true, 1000000})))
      say_http("nobody there", &f->got.http, NULL);
      AWAIT(23, WITH(http_op, mos_http_send(op, &(mos_request){T("file:///etc/passwd"), 0, (mos_dict)&mos_no_entries, (mos_bytes)&mos_no_items, 20000, true, 1000000})))
      say_http("no web", &f->got.http, NULL);
      // Every status is an answer here. What leads elsewhere is only followed if the program wants it.
      AWAIT(32, send_as(0, "/moved?a=1#b", MOS_EMPTY, 20000, false))
      say_http("not followed", &f->got.http, T("location"));
      AWAIT(33, send_as(0, "/missing", MOS_EMPTY, 20000, false))
      say_http("still missing", &f->got.http, NULL);
      AWAIT(34, send(0, "/nowhere", MOS_EMPTY, 20000))
      say_http("leads nowhere", &f->got.http, NULL);
      AWAIT(35, send(6, "/echo", MOS_EMPTY, 20000))
      say_http("options", &f->got.http, T("content-type"));
      AWAIT(36, send(5, "/hello", MOS_EMPTY, 20000))
      say_http("head", &f->got.http, T("x-answer"));
      AWAIT(38, send_bytes(0, "/hello", (mos_bytes)&mos_no_items, T(""), 20000, true, 3))
      say_http("three bytes", &f->got.http, T("x-answer"));
      AWAIT(39, send(0, "/trailer", MOS_EMPTY, 20000))
      say_http("trailer", &f->got.http, T("x-t"));
      // What nobody waits for any more is forgotten, also when it comes.
      mos_run_go(&f->self->run, &f->self->inst, send(0, "/slow", MOS_EMPTY, 20000), NULL);
      mos_run_stop(&f->self->run);
      // Calls that nobody waits for run too, and later ones wait for them, also those that aren't async.
      static int32_t number = 5;
      f->box = mos_foreign_new(&number, NULL);
      mos_run_go(&f->self->run, &f->self->inst, take(f->box), NULL);
      mos_run_stop(&f->self->run);
      AWAIT(24, take(f->box))
      printf("foreign: %d\n", f->got.number);
      mos_run_go(&f->self->run, &f->self->inst, take(f->box), NULL);
      mos_run_stop(&f->self->run);
      printf("foreign after it: %d\n", *(int32_t *)mos_foreign_get(f->box, 0));
      mos_foreign_drop(f->box);
      AWAIT(25, mos_sleep(20))
      printf("end\n");
      mos_window_close(0);
  }
  return true;
}

static void App_mounted(mos_frame *f) {
  static const mos_task_kind kind = {sizeof(Mount), 0, 0, Mount_run, NULL, NULL};
  Mount m = {.task = {.kind = &kind}, .self = (App *)f};
  mos_task_own(&((App *)f)->inst, mos_task_go(&m.task));
}
static void App_remove(mos_frame *f) { mos_run_stop(&((App *)f)->run); }
static const mos_kind App_kind = {.name = "App", .size = sizeof(App), .mounted = App_mounted, .remove = App_remove};
static mos_frame *App_open(mos_node parent) {
  App *self = mos_frame_new(&App_kind, MOS_FRAME_INST, NULL, 0, parent);
  self->inst.frame.root = mos_node_new(parent, 0, MOS_NODE_COLUMN, &column);
  return &self->inst.frame;
}

static const mos_theme themes[] = {{"Base", false, NULL}, {"BaseDark", true, NULL}};
static const mos_window windows[] = {{.name = "App", .open = App_open}};
static const mos_app app = {
  .interface = MOS_INTERFACE, .id = "services", .name = "services", .title = "services", .version = "1.2.3",
  .themes = themes, .windows = windows, .theme_count = 2, .window_count = 1, .dark_theme = 1, .terminal_theme = 1,
};
int main(int argc, char **argv) {
  setvbuf(stdout, NULL, _IONBF, 0); // in order with what the library writes
  return mos_main(&app, argc, argv);
}
