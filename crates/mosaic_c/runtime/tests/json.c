// JSON of nested types. The first part is what the code generator writes for
//
//   enum Mark { low, high }
//   enum Shape { dot, circle(px), box(width: px, height: px) }
//   struct Note { id: int, text: string, mark: Mark = .low, due: float?, tags: List<string> = [], links: Map<string, int> = [:], shape: Shape, sizes: Map<int, float> = [:], seen: Set<string> = {} }
#include "test.h"

enum { SHAPE_DOT, SHAPE_CIRCLE, SHAPE_BOX };
typedef struct Shape {
  uint8_t tag;
  union {
    double circle;
    struct { double width, height; } box;
  } as;
} Shape;
MOS_MAP(Links, mos_str, int32_t, MOS_STR_HASH, MOS_STR_SAME, MOS_KEEP, MOS_STR_DROP, MOS_NOTHING, MOS_NOTHING)
MOS_MAP(Sizes, int32_t, double, MOS_HASH_INT, MOS_SAME, MOS_NOTHING, MOS_NOTHING, MOS_NOTHING, MOS_NOTHING)
MOS_SET(Seen, mos_str, MOS_STR_HASH, MOS_STR_SAME, MOS_KEEP, MOS_STR_DROP)
MOS_JSON_LIST(mos_strs, mos_str, MOS_WRITE_STR, mos_json_read_str)
MOS_JSON_DICT(Links, int32_t, MOS_WRITE_INT, mos_json_read_i32)
MOS_JSON_PAIRS(Sizes, int32_t, double, MOS_WRITE_INT, MOS_WRITE_F64, mos_json_read_i32, mos_json_read_f64, MOS_NOTHING)
MOS_JSON_SET(Seen, mos_str, MOS_WRITE_STR, mos_json_read_str, MOS_STR_DROP)

static const char *const Mark_names[] = {"low", "high"};
static const char *const Shape_names[] = {"dot", "circle", "box"};
static const char *const Shape_box_names[] = {"width", "height"};

static void Shape_write(mos_writer *w, const Shape *x) {
  if (x->tag == SHAPE_DOT) {
    MOS_JSON_RAW(w, "\"dot\"");
    return;
  }
  mos_json_open(w, '{');
  switch (x->tag) {
    case SHAPE_CIRCLE:
      MOS_JSON_NAME(w, "circle");
      mos_json_f64(w, x->as.circle);
      break;
    case SHAPE_BOX:
      MOS_JSON_NAME(w, "box");
      mos_json_open(w, '{');
      MOS_JSON_NAME(w, "width"), mos_json_f64(w, x->as.box.width);
      MOS_JSON_NAME(w, "height"), mos_json_f64(w, x->as.box.height);
      mos_json_close(w, '}');
      break;
  }
  mos_json_close(w, '}');
}
static bool Shape_read(mos_reader *r, Shape *out) {
  bool payload;
  if (!mos_json_read_variant(r, Shape_names, 3, &out->tag, &payload)) return false;
  switch (out->tag) {
    case SHAPE_CIRCLE:
      if (!payload) return mos_json_no_payload(r, "circle");
      if (!mos_json_read_f64(r, &out->as.circle)) return mos_json_in(r, "circle");
      break;
    case SHAPE_BOX: {
      mos_spot at[2];
      if (!payload) return mos_json_no_payload(r, "box");
      if (!mos_json_fields(r, Shape_box_names, 2, at)) return mos_json_in(r, "box");
      if (!mos_json_go(r, at[0])) return mos_json_no_field(r, "width"), mos_json_in(r, "box");
      if (!mos_json_read_f64(r, &out->as.box.width)) return mos_json_in(r, "width"), mos_json_in(r, "box");
      if (!mos_json_go(r, at[1])) return mos_json_no_field(r, "height"), mos_json_in(r, "box");
      if (!mos_json_read_f64(r, &out->as.box.height)) return mos_json_in(r, "height"), mos_json_in(r, "box");
      break;
    }
  }
  return true;
}

typedef struct Note {
  int32_t id;
  mos_str text;
  uint8_t mark;
  mos_opt_f64 due;
  mos_strs tags;
  Links links;
  Shape shape;
  Sizes sizes;
  Seen seen;
} Note;
static void Note_drop(Note *x) { mos_str_drop(x->text), mos_strs_drop(x->tags), Links_drop(x->links), Sizes_drop(x->sizes), Seen_drop(x->seen); }
static void Note_write(mos_writer *w, const Note *x) {
  mos_json_open(w, '{');
  MOS_JSON_NAME(w, "id"), mos_json_i64(w, x->id);
  MOS_JSON_NAME(w, "text"), mos_json_str(w, x->text);
  MOS_JSON_NAME(w, "mark"), mos_json_name_value(w, Mark_names[x->mark]);
  if (x->due.has) MOS_JSON_NAME(w, "due"), mos_json_f64(w, x->due.value);
  else MOS_JSON_NAME(w, "due"), MOS_JSON_RAW(w, "null");
  MOS_JSON_NAME(w, "tags"), mos_strs_write(w, &x->tags);
  MOS_JSON_NAME(w, "links"), Links_write(w, &x->links);
  MOS_JSON_NAME(w, "shape"), Shape_write(w, &x->shape);
  MOS_JSON_NAME(w, "sizes"), Sizes_write(w, &x->sizes);
  MOS_JSON_NAME(w, "seen"), Seen_write(w, &x->seen);
  mos_json_close(w, '}');
}
// The fields that own something are released in turn when a later one can't be read.
static bool Note_read(mos_reader *r, Note *out) {
  static const char *const names[] = {"id", "text", "mark", "due", "tags", "links", "shape", "sizes", "seen"};
  mos_spot at[9];
  if (!mos_json_fields(r, names, 9, at)) return false;
  if (!mos_json_go(r, at[0])) return mos_json_no_field(r, "id");
  if (!mos_json_read_i32(r, &out->id)) return mos_json_in(r, "id");
  if (!mos_json_go(r, at[1])) return mos_json_no_field(r, "text");
  if (!mos_json_read_str(r, &out->text)) return mos_json_in(r, "text");
  if (!mos_json_go(r, at[2])) out->mark = 0;
  else if (!mos_json_read_case(r, Mark_names, 2, &out->mark)) { mos_json_in(r, "mark"); goto fail_1; }
  out->due = (mos_opt_f64){0, false};
  if (mos_json_go(r, at[3]) && !mos_json_null(r)) {
    if (!mos_json_read_f64(r, &out->due.value)) { mos_json_in(r, "due"); goto fail_1; }
    out->due.has = true;
  }
  if (!mos_json_go(r, at[4])) out->tags = mos_strs_new(0);
  else if (!mos_strs_read(r, &out->tags)) { mos_json_in(r, "tags"); goto fail_1; }
  if (!mos_json_go(r, at[5])) out->links = Links_new(0);
  else if (!Links_read(r, &out->links)) { mos_json_in(r, "links"); goto fail_4; }
  if (!mos_json_go(r, at[6])) { mos_json_no_field(r, "shape"); goto fail_5; }
  if (!Shape_read(r, &out->shape)) { mos_json_in(r, "shape"); goto fail_5; }
  if (!mos_json_go(r, at[7])) out->sizes = Sizes_new(0);
  else if (!Sizes_read(r, &out->sizes)) { mos_json_in(r, "sizes"); goto fail_5; }
  if (!mos_json_go(r, at[8])) out->seen = Seen_new(0);
  else if (!Seen_read(r, &out->seen)) { mos_json_in(r, "seen"); goto fail_7; }
  return true;
fail_7: Sizes_drop(out->sizes);
fail_5: Links_drop(out->links);
fail_4: mos_strs_drop(out->tags);
fail_1: mos_str_drop(out->text);
  return false;
}

// Tests ---------------------------------------------------------------------------------------------------------------

static mos_str encode(const Note *x, bool pretty) {
  mos_writer w;
  mos_json_begin(&w, pretty);
  Note_write(&w, x);
  return mos_json_text(&w);
}
static bool decode(mos_str text, Note *out, mos_json_error *error) {
  mos_reader r;
  bool ok = mos_json_start(&r, text) && Note_read(&r, out);
  mos_json_stop(&r);
  if (!ok) *error = r.error;
  return ok;
}

static mos_str random_text(void) {
  static const mos_char letters[] = {'a', 'b', '"', '\\', '\n', 1, 0x7F, 0xE9, 0x20AC, 0x1F600, '/', ' '};
  mos_str s = MOS_EMPTY;
  for (uint32_t n = below(8); n > 0; n--) MOS_EXTEND(&s, MOS_C(letters[below(12)]));
  return s;
}
static double random_number(void) {
  uint32_t kind = below(4);
  double x = below(2000) - 1000.0;
  return kind == 0 ? x : kind == 1 ? x / 8 : kind == 2 ? x * 1e300 : x / 3e200;
}

static void round_trips(void) {
  for (int i = 0; i < 20000; i++) {
    Note x = {.id = (int32_t)random_u64(), .tags = mos_strs_new(0), .links = Links_new(0), .sizes = Sizes_new(0), .seen = Seen_new(0)};
    x.text = random_text();
    x.mark = (uint8_t)below(2);
    x.due.has = below(2), x.due.value = random_number();
    for (uint32_t n = below(4); n > 0; n--) mos_strs_push(&x.tags, random_text());
    for (uint32_t n = below(12); n > 0; n--) {
      mos_str key = random_text();
      Links_put(&x.links, key, (int32_t)below(100));
      Seen_insert(&x.seen, key);
      mos_str_drop(key);
    }
    for (uint32_t n = below(3); n > 0; n--) {
      int32_t key = (int32_t)below(5);
      Sizes_put(&x.sizes, key, random_number());
    }
    x.shape.tag = (uint8_t)below(3);
    if (x.shape.tag == SHAPE_CIRCLE) x.shape.as.circle = random_number();
    if (x.shape.tag == SHAPE_BOX) x.shape.as.box.width = random_number(), x.shape.as.box.height = random_number();
    bool pretty = below(2);
    mos_str text = encode(&x, pretty), copy = mos_str_utf8(text->text, text->bytes);
    CHECK(copy->chars == text->chars, "characters were counted wrong");
    see_text(text);
    if (getenv("PRINT_JSON")) printf("%.*s%c", FAKE_TEXT(text), 0);
    Note y;
    mos_json_error error;
    CHECK(decode(text, &y, &error), "%.*s: %.*s, at %.*s", FAKE_TEXT(text), FAKE_TEXT(error.message), FAKE_TEXT(error.path));
    mos_str again = encode(&y, pretty);
    CHECK(mos_str_eq(text, again), "%.*s and then %.*s", FAKE_TEXT(text), FAKE_TEXT(again));
    // Cut or changed anywhere, it says why it can't be read, or is something else.
    uint32_t place = below(text->bytes);
    copy->text[place] = "{}[],:\"0ax-"[below(11)];
    if (below(2)) copy->bytes = place + 1, copy = mos_realloc(copy, mos_str_size(text->bytes), mos_str_size(copy->bytes));
    Note_drop(&y);
    if (decode(copy, &y, &error)) Note_drop(&y);
    else see_text(error.message), see_text(error.path), mos_str_drop(error.message), mos_str_drop(error.path);
    mos_str_drop(copy), mos_str_drop(text), mos_str_drop(again);
    Note_drop(&x);
  }
  report("round trips");
}

static void fails(const char *json, const char *message, const char *path) {
  mos_str text = mos_str_utf8(json, strlen(json));
  Note y;
  mos_json_error e;
  CHECK(!decode(text, &y, &e), "%s can be read", json);
  CHECK(e.message->bytes == strlen(message) && memcmp(e.message->text, message, e.message->bytes) == 0, "%s says %.*s", json, FAKE_TEXT(e.message));
  CHECK(e.path->bytes == strlen(path) && memcmp(e.path->text, path, e.path->bytes) == 0, "%s says %.*s at %.*s", json, FAKE_TEXT(e.message), FAKE_TEXT(e.path));
  mos_str_drop(e.message), mos_str_drop(e.path), mos_str_drop(text);
}
static void reads(const char *json, const char *want) {
  mos_str text = mos_str_utf8(json, strlen(json));
  Note y;
  mos_json_error e;
  CHECK(decode(text, &y, &e), "%s can't be read: %.*s", json, FAKE_TEXT(e.message));
  mos_str again = encode(&y, false);
  CHECK(again->bytes == strlen(want) && memcmp(again->text, want, again->bytes) == 0, "%s becomes %.*s", json, FAKE_TEXT(again));
  mos_str_drop(again), mos_str_drop(text);
  Note_drop(&y);
}

int main(void) {
  round_trips();
#define REST ",\"links\":{},\"shape\":\"dot\",\"sizes\":[],\"seen\":[]}"
  reads("{\"shape\":\"dot\",\"text\":\"\",\"id\":1}", "{\"id\":1,\"text\":\"\",\"mark\":\"low\",\"due\":null,\"tags\":[]" REST);
  reads(" { \"shape\" : \"dot\" , \"text\" : \"\\u00e9\\ud83d\\ude00\\ud800\\/\" , \"id\" : 1e2 , \"x\" : [ 1 , { } ] , \"id\" : -0 } ",
    "{\"id\":0,\"text\":\"\xC3\xA9\xF0\x9F\x98\x80\xEF\xBF\xBD/\",\"mark\":\"low\",\"due\":null,\"tags\":[]" REST);
  reads("{\"\\u0069d\":7,\"text\":\"\",\"tags\":[\"a\"],\"links\":{\"b\":true,\"a\":1,\"b\":2},\"shape\":\"dot\"}",
    "{\"id\":7,\"text\":\"\",\"mark\":\"low\",\"due\":null,\"tags\":[\"a\"],\"links\":{\"b\":2,\"a\":1},\"shape\":\"dot\",\"sizes\":[],\"seen\":[]}");
  fails("", "the text ends too early", "");
  fails("{\"id\":", "the text ends too early", "");
  fails("{\"id\":\n 1,}", "unexpected \"}\" in line 2, column 4", "");
  fails("[1] x", "unexpected \"x\" in line 1, column 5", "");
  fails("[01]", "unexpected \"1\" in line 1, column 3", "");
  fails("[1]", "expected an object but found a list", "");
  fails("{}", "there is no \"id\"", "");
  fails("{\"id\":\"1\"}", "expected a number but found a text", "id");
  fails("{\"id\":1.5}", "1.5 is not a whole number that fits", "id");
  fails("{\"id\":3000000000}", "3000000000 is not a whole number that fits", "id");
  fails("{\"id\":1,\"text\":\"\",\"tags\":[\"a\",\"b\",null]}", "expected a text but found null", "tags.2");
  fails("{\"id\":1,\"text\":\"\",\"links\":{\"a\":1,\"x y\":true},\"tags\":[\"a\"]}", "expected a number but found a boolean", "links.x y");
  fails("{\"id\":1,\"text\":\"\",\"mark\":\"middle\"}", "there is no case \"middle\"", "mark");
  fails("{\"id\":1,\"text\":\"\"}", "there is no \"shape\"", "");
  fails("{\"id\":1,\"text\":\"\",\"shape\":{\"box\":{\"width\":1}}}", "there is no \"height\"", "shape.box");
  fails("{\"id\":1,\"text\":\"\",\"shape\":\"circle\"}", "\"circle\" needs values", "shape");
  fails("{\"id\":1,\"text\":\"\",\"shape\":{}}", "the object is empty", "shape");
  fails("{\"id\":1,\"text\":\"\",\"shape\":\"dot\",\"sizes\":[[1,2],[3]]}", "too few items", "sizes.1.1");
  NO_BLOCKS_LEFT();
  return 0;
}
