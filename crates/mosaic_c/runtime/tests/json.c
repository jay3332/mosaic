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
MOS_JSON_MAP(Links, mos_str, int32_t, MOS_WRITE_STR_KEY, MOS_WRITE_INT, mos_json_read_str, mos_json_read_i32, MOS_STR_DROP)
MOS_JSON_MAP(Sizes, int32_t, double, MOS_WRITE_INT_KEY, MOS_WRITE_F64, mos_json_read_key_i32, mos_json_read_f64, MOS_NOTHING)
MOS_JSON_SET(Seen, mos_str, MOS_WRITE_STR, mos_json_read_str, MOS_STR_DROP)

static const char *const Mark_names[] = {"low", "high"};
static const mos_json_case Shape_cases[] = {{"dot", false}, {"circle", true}, {"box", true}};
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
static bool Shape_box_read(mos_reader *r, Shape *out) {
  mos_spot at[2 + 1];
  if (!mos_json_fields(r, Shape_box_names, 2, at)) return false;
  for (uint32_t i; (i = mos_json_field(r, at, 2)) < 2;) {
    bool ok = false;
    switch (i) {
      case 0: ok = mos_json_read_f64(r, &out->as.box.width); break;
      case 1: ok = mos_json_read_f64(r, &out->as.box.height); break;
    }
    if (!ok) return mos_json_in_field(r, Shape_box_names, at, i);
  }
  if (!mos_json_has(at[0])) return mos_json_no_field(r, "width");
  if (!mos_json_has(at[1])) return mos_json_no_field(r, "height");
  return true;
}
static bool Shape_read(mos_reader *r, Shape *out) {
  if (!mos_json_read_variant(r, Shape_cases, 3, &out->tag)) return false;
  bool ok = true;
  switch (out->tag) {
    case SHAPE_CIRCLE: ok = mos_json_read_f64(r, &out->as.circle); break;
    case SHAPE_BOX: ok = Shape_box_read(r, out); break;
  }
  return ok || mos_json_in(r, Shape_cases[out->tag].name);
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
  MOS_JSON_NAME(w, "tags"), mos_strs_write(w, &x->tags);
  MOS_JSON_NAME(w, "links"), Links_write(w, &x->links);
  MOS_JSON_NAME(w, "shape"), Shape_write(w, &x->shape);
  MOS_JSON_NAME(w, "sizes"), Sizes_write(w, &x->sizes);
  MOS_JSON_NAME(w, "seen"), Seen_write(w, &x->seen);
  mos_json_close(w, '}');
}
static bool Note_read(mos_reader *r, Note *out) {
  static const char *const names[] = {"id", "text", "mark", "due", "tags", "links", "shape", "sizes", "seen"};
  mos_spot at[9 + 1];
  if (!mos_json_fields(r, names, 9, at)) return false;
  for (uint32_t i; (i = mos_json_field(r, at, 9)) < 9;) {
    bool ok = false;
    switch (i) {
      case 0: ok = mos_json_read_i32(r, &out->id); break;
      case 1: ok = mos_json_read_str(r, &out->text); break;
      case 2: ok = mos_json_read_case(r, Mark_names, 2, &out->mark); break;
      case 3: ok = !(out->due.has = !mos_json_null(r)) || mos_json_read_f64(r, &out->due.value); break;
      case 4: ok = mos_strs_read(r, &out->tags); break;
      case 5: ok = Links_read(r, &out->links); break;
      case 6: ok = Shape_read(r, &out->shape); break;
      case 7: ok = Sizes_read(r, &out->sizes); break;
      case 8: ok = Seen_read(r, &out->seen); break;
    }
    if (!ok) {
      mos_json_in_field(r, names, at, i);
      goto fail;
    }
  }
  if (!mos_json_has(at[0])) { mos_json_no_field(r, "id"); goto fail; }
  if (!mos_json_has(at[1])) { mos_json_no_field(r, "text"); goto fail; }
  if (!mos_json_has(at[6])) { mos_json_no_field(r, "shape"); goto fail; }
  if (!mos_json_has(at[2])) out->mark = 0;
  if (!mos_json_has(at[3])) out->due.has = false;
  if (!mos_json_has(at[4])) out->tags = mos_strs_new(0);
  if (!mos_json_has(at[5])) out->links = Links_new(0);
  if (!mos_json_has(at[7])) out->sizes = Sizes_new(0);
  if (!mos_json_has(at[8])) out->seen = Seen_new(0);
  return true;
fail:
  if (mos_json_has(at[8])) Seen_drop(out->seen);
  if (mos_json_has(at[7])) Sizes_drop(out->sizes);
  if (mos_json_has(at[5])) Links_drop(out->links);
  if (mos_json_has(at[4])) mos_strs_drop(out->tags);
  if (mos_json_has(at[1])) mos_str_drop(out->text);
  return false;
}

// Smaller types, for the tables below ---------------------------------------------------------------------------------

typedef struct Track { mos_str title; double price; mos_opt_i32 rating; } Track; // title: string, price: float, rating: int?
static void Track_keep(const Track *x) { mos_keep(x->title); }
static void Track_drop(Track *x) { mos_str_drop(x->title); }
MOS_TYPE(Track)
MOS_LIST(Tracks, Track, Track_type)
static void Track_write(mos_writer *w, const Track *x) {
  mos_json_open(w, '{');
  MOS_JSON_NAME(w, "title"), mos_json_str(w, x->title);
  MOS_JSON_NAME(w, "price"), mos_json_f64(w, x->price);
  if (x->rating.has) MOS_JSON_NAME(w, "rating"), mos_json_i64(w, x->rating.value);
  mos_json_close(w, '}');
}
static bool Track_read(mos_reader *r, Track *out) {
  static const char *const names[] = {"title", "price", "rating"};
  mos_spot at[3 + 1];
  if (!mos_json_fields(r, names, 3, at)) return false;
  for (uint32_t i; (i = mos_json_field(r, at, 3)) < 3;) {
    bool ok = false;
    switch (i) {
      case 0: ok = mos_json_read_str(r, &out->title); break;
      case 1: ok = mos_json_read_f64(r, &out->price); break;
      case 2: ok = !(out->rating.has = !mos_json_null(r)) || mos_json_read_i32(r, &out->rating.value); break;
    }
    if (!ok) { mos_json_in_field(r, names, at, i); goto fail; }
  }
  if (!mos_json_has(at[0])) { mos_json_no_field(r, "title"); goto fail; }
  if (!mos_json_has(at[1])) { mos_json_no_field(r, "price"); goto fail; }
  if (!mos_json_has(at[2])) out->rating.has = false;
  return true;
fail:
  if (mos_json_has(at[0])) mos_str_drop(out->title);
  return false;
}
MOS_JSON_LIST(Tracks, Track, Track_write, Track_read)

typedef struct Album { mos_str name; Tracks items; } Album;
static void Album_drop(Album *x) { Tracks_drop(x->items), mos_str_drop(x->name); }
static void Album_write(mos_writer *w, const Album *x) {
  mos_json_open(w, '{');
  MOS_JSON_NAME(w, "name"), mos_json_str(w, x->name);
  MOS_JSON_NAME(w, "items"), Tracks_write(w, &x->items);
  mos_json_close(w, '}');
}
static bool Album_read(mos_reader *r, Album *out) {
  static const char *const names[] = {"name", "items"};
  mos_spot at[2 + 1];
  if (!mos_json_fields(r, names, 2, at)) return false;
  for (uint32_t i; (i = mos_json_field(r, at, 2)) < 2;) {
    bool ok = i ? Tracks_read(r, &out->items) : mos_json_read_str(r, &out->name);
    if (!ok) { mos_json_in_field(r, names, at, i); goto fail; }
  }
  if (!mos_json_has(at[0])) { mos_json_no_field(r, "name"); goto fail; }
  if (!mos_json_has(at[1])) { mos_json_no_field(r, "items"); goto fail; }
  return true;
fail:
  if (mos_json_has(at[1])) Tracks_drop(out->items);
  if (mos_json_has(at[0])) mos_str_drop(out->name);
  return false;
}

// enum Form { none, rect(float, int?), named(size: float, name: string) }
typedef struct Form { uint8_t tag; double number; mos_opt_i32 more; mos_str name; } Form;
static void Form_drop(Form *x) { if (x->tag == 2) mos_str_drop(x->name); }
static void Form_write(mos_writer *w, const Form *x) {
  if (x->tag == 0) { mos_json_name_value(w, "none"); return; }
  mos_json_open(w, '{');
  if (x->tag == 1) MOS_JSON_NAME(w, "rect"); else MOS_JSON_NAME(w, "named");
  mos_json_open(w, '{');
  if (x->tag == 1) MOS_JSON_NAME(w, "0"); else MOS_JSON_NAME(w, "size");
  mos_json_f64(w, x->number);
  if (x->tag == 1) {
    MOS_JSON_NAME(w, "1");
    if (x->more.has) mos_json_i64(w, x->more.value); else MOS_JSON_RAW(w, "null");
  } else {
    MOS_JSON_NAME(w, "name"), mos_json_str(w, x->name);
  }
  mos_json_close(w, '}'), mos_json_close(w, '}');
}
static bool Form_read(mos_reader *r, Form *out) {
  static const mos_json_case cases[] = {{"none", false}, {"rect", true}, {"named", true}};
  static const char *const rect[] = {"0", "1"}, *const named[] = {"size", "name"};
  if (!mos_json_read_variant(r, cases, 3, &out->tag)) return false;
  if (out->tag == 0) return true;
  const char *const *names = out->tag == 1 ? rect : named;
  mos_spot at[2 + 1];
  if (!mos_json_fields(r, names, 2, at)) return mos_json_in(r, cases[out->tag].name);
  for (uint32_t i; (i = mos_json_field(r, at, 2)) < 2;) {
    bool ok;
    if (i == 0) ok = mos_json_read_f64(r, &out->number);
    else if (out->tag == 1) ok = !(out->more.has = !mos_json_null(r)) || mos_json_read_i32(r, &out->more.value);
    else ok = mos_json_read_str(r, &out->name);
    if (!ok) { mos_json_in_field(r, names, at, i); goto fail; }
  }
  if (!mos_json_has(at[0])) { mos_json_no_field(r, names[0]); goto fail; }
  if (!mos_json_has(at[1])) {
    if (out->tag == 2) { mos_json_no_field(r, names[1]); goto fail; }
    out->more.has = false;
  }
  return true;
fail:
  if (out->tag == 2 && mos_json_has(at[1])) mos_str_drop(out->name);
  return mos_json_in(r, cases[out->tag].name);
}

// struct Settings { title: string, rest: Rest, volume: int? }, with whole numbers in the rest
MOS_JSON_REST(Links, int32_t, MOS_WRITE_INT, mos_json_read_i32)
typedef struct Settings { mos_str title; Links rest; mos_opt_i32 volume; } Settings;
static void Settings_drop(Settings *x) { mos_str_drop(x->title), Links_drop(x->rest); }
static void Settings_write(mos_writer *w, const Settings *x) {
  static const char *const names[] = {"title", "volume"};
  mos_json_open(w, '{');
  MOS_JSON_NAME(w, "title"), mos_json_str(w, x->title);
  if (x->volume.has) MOS_JSON_NAME(w, "volume"), mos_json_i64(w, x->volume.value);
  Links_write_rest(w, &x->rest, names, 2);
  mos_json_close(w, '}');
}
static bool Settings_read(mos_reader *r, Settings *out) {
  static const char *const names[] = {"title", "volume"};
  mos_spot at[2 + 1];
  mos_json_rest rest;
  if (!mos_json_fields_and_rest(r, names, 2, at, &rest)) return false;
  out->rest = Links_new(0);
  for (uint32_t i; (i = mos_json_entry(r, names, at, 2, &rest)) <= 2;) {
    bool ok = false;
    switch (i) {
      case 0: ok = mos_json_read_str(r, &out->title); break;
      case 1: ok = !(out->volume.has = !mos_json_null(r)) || mos_json_read_i32(r, &out->volume.value); break;
      case 2:
        if (!Links_read_rest(r, &rest, &out->rest)) goto fail;
        continue;
    }
    if (!ok) { mos_json_in_field(r, names, at, i); goto fail; }
  }
  if (!mos_json_has(at[0])) { mos_json_no_field(r, "title"); goto fail; }
  if (!mos_json_has(at[1])) out->volume.has = false;
  mos_json_entries_drop(rest.entries);
  return true;
fail:
  mos_json_entries_drop(rest.entries);
  Links_drop(out->rest);
  if (mos_json_has(at[0])) mos_str_drop(out->title);
  return false;
}

typedef struct Pair { int32_t a; mos_str b; } Pair; // (int, string)
static void Pair_drop(Pair *x) { mos_str_drop(x->b); }
static void Pair_write(mos_writer *w, const Pair *x) {
  mos_json_open(w, '[');
  mos_json_item(w), mos_json_i64(w, x->a);
  mos_json_item(w), mos_json_str(w, x->b);
  mos_json_close(w, ']');
}
static bool Pair_read(mos_reader *r, Pair *out) {
  mos_spot at[2];
  if (!mos_json_tuple(r, 2, at)) return false;
  if (at[0].at == MOS_MISSING) return mos_json_no_item(r, 0);
  r->now = at[0];
  if (!mos_json_read_i32(r, &out->a)) return mos_json_in_item(r, 0);
  if (at[1].at == MOS_MISSING) return mos_json_no_item(r, 1);
  r->now = at[1];
  return mos_json_read_str(r, &out->b) || mos_json_in_item(r, 1);
}

typedef int32_t Percent; // type Percent = int where 0 <= self and self <= 100
static bool Percent_read(mos_reader *r, Percent *out) { return mos_json_read_i32(r, out) && ((*out >= 0 && *out <= 100) || mos_json_refused(r, "Percent")); }

MOS_LIST(Ints, int32_t, mos_plain4)
MOS_JSON_LIST(Ints, int32_t, MOS_WRITE_INT, mos_json_read_i32)
MOS_LIST(Colors, uint32_t, mos_plain4)
MOS_JSON_LIST(Colors, uint32_t, MOS_WRITE_COLOR, mos_json_read_color)
MOS_LIST(Chars, mos_char, mos_plain4)
MOS_JSON_LIST(Chars, mos_char, MOS_WRITE_CHAR, mos_json_read_char)
MOS_SET(IntSet, int32_t, MOS_HASH_INT, MOS_SAME, MOS_NOTHING, MOS_NOTHING)
MOS_JSON_SET(IntSet, int32_t, MOS_WRITE_INT, mos_json_read_i32, MOS_NOTHING)
MOS_MAP(Names, int32_t, mos_str, MOS_HASH_INT, MOS_SAME, MOS_NOTHING, MOS_NOTHING, MOS_KEEP, MOS_STR_DROP)
MOS_JSON_MAP(Names, int32_t, mos_str, MOS_WRITE_INT_KEY, MOS_WRITE_STR, mos_json_read_key_i32, mos_json_read_str, MOS_NOTHING)
MOS_MAP(Large, uint64_t, bool, MOS_HASH_INT, MOS_SAME, MOS_NOTHING, MOS_NOTHING, MOS_NOTHING, MOS_NOTHING)
MOS_JSON_MAP(Large, uint64_t, bool, MOS_WRITE_U64_KEY, MOS_WRITE_BOOL, mos_json_read_key_u64, mos_json_read_bool, MOS_NOTHING)
static bool Mark_read(mos_reader *r, uint8_t *out) { return mos_json_read_case(r, Mark_names, 2, out); }
static void Mark_write_key(mos_writer *w, const uint8_t *x) { mos_json_key_case(w, Mark_names[*x]); }
MOS_MAP(Marks, uint8_t, int32_t, MOS_HASH_INT, MOS_SAME, MOS_NOTHING, MOS_NOTHING, MOS_NOTHING, MOS_NOTHING)
MOS_JSON_MAP(Marks, uint8_t, int32_t, Mark_write_key, MOS_WRITE_INT, Mark_read, mos_json_read_i32, MOS_NOTHING)

typedef struct Tree *Tree; // struct Tree { kids: List<Tree> }
MOS_LOCAL void Tree_keep_all(const void *p, uint32_t count);
MOS_LOCAL void Tree_drop_all(void *p, uint32_t count);
static const mos_type Tree_type = {sizeof(void *), Tree_keep_all, Tree_drop_all};
MOS_LIST(Trees, Tree, Tree_type) // a struct with one list has the size of the list
static void Tree_keep_all(const void *p, uint32_t count) { for (const Trees *x = p; count; count--, x++) Trees_keep(*x); }
static void Tree_drop_all(void *p, uint32_t count) { for (Trees *x = p; count; count--, x++) Trees_drop(*x); }
static void Trees_write(mos_writer *w, const Trees *x) {
  mos_json_open(w, '{');
  MOS_JSON_NAME(w, "kids"), mos_json_open(w, '[');
  MOS_EACH(Tree, kid, *x) mos_json_item(w), Trees_write(w, (const Trees *)(const void *)kid);
  mos_json_close(w, ']'), mos_json_close(w, '}');
}
static bool Trees_read(mos_reader *r, Trees *out) {
  static const char *const names[] = {"kids"};
  mos_spot at[1 + 1];
  uint32_t count = 0;
  if (!mos_json_fields(r, names, 1, at)) return false;
  if (mos_json_field(r, at, 1) == 1) return mos_json_no_field(r, "kids");
  if (!mos_json_list(r, &count)) return mos_json_in_field(r, names, at, 0);
  *out = Trees_new(count);
  for (uint32_t i = 0; i < count; i++) {
    mos_spot here = r->now;
    if (!Trees_read(r, (Trees *)(void *)&(*out)->at[i])) return Trees_drop(*out), mos_json_in_item(r, i), mos_json_in_field(r, names, at, 0);
    (*out)->head.count++;
    mos_json_next(r, here);
  }
  return true;
}

// Any of these, by name.
typedef union Any {
  bool b; int32_t i; int64_t l; uint8_t byte; uint64_t u; double f; float f32; mos_char c; uint32_t color; mos_str s; Shape shape; Track track; Album album; Settings settings;
  Form form; Pair pair; Ints ints; Colors colors; Chars chars; IntSet set; Links links; Names names; Large large; Marks marks; uint8_t mark; Trees tree;
} Any;
#define NO_DROP(p) ((void)(p))
#define TYPES(X) \
  X("bool", b, mos_json_read_bool, MOS_WRITE_BOOL, NO_DROP) \
  X("int", i, mos_json_read_i32, MOS_WRITE_INT, NO_DROP) \
  X("Percent", i, Percent_read, MOS_WRITE_INT, NO_DROP) \
  X("int64", l, mos_json_read_i64, MOS_WRITE_INT, NO_DROP) \
  X("uint8", byte, mos_json_read_u8, MOS_WRITE_INT, NO_DROP) \
  X("uint64", u, mos_json_read_u64, MOS_WRITE_U64, NO_DROP) \
  X("float", f, mos_json_read_f64, MOS_WRITE_F64, NO_DROP) \
  X("float32", f32, mos_json_read_f32, MOS_WRITE_F64, NO_DROP) \
  X("char", c, mos_json_read_char, MOS_WRITE_CHAR, NO_DROP) \
  X("Color", color, mos_json_read_color, MOS_WRITE_COLOR, NO_DROP) \
  X("string", s, mos_json_read_str, MOS_WRITE_STR, MOS_STR_DROP) \
  X("Mark", mark, Mark_read, MARK_WRITE, NO_DROP) \
  X("Shape", shape, Shape_read, Shape_write, NO_DROP) \
  X("Form", form, Form_read, Form_write, Form_drop) \
  X("Track", track, Track_read, Track_write, Track_drop) \
  X("Album", album, Album_read, Album_write, Album_drop) \
  X("Settings", settings, Settings_read, Settings_write, Settings_drop) \
  X("(int, string)", pair, Pair_read, Pair_write, Pair_drop) \
  X("List<int>", ints, Ints_read, Ints_write, DROP(Ints)) \
  X("List<Color>", colors, Colors_read, Colors_write, DROP(Colors)) \
  X("List<char>", chars, Chars_read, Chars_write, DROP(Chars)) \
  X("Set<int>", set, IntSet_read, IntSet_write, DROP(IntSet)) \
  X("Map<string, int>", links, Links_read, Links_write, DROP(Links)) \
  X("Map<int, string>", names, Names_read, Names_write, DROP(Names)) \
  X("Map<uint64, bool>", large, Large_read, Large_write, DROP(Large)) \
  X("Map<Mark, int>", marks, Marks_read, Marks_write, DROP(Marks)) \
  X("Tree", tree, Trees_read, Trees_write, DROP(Trees))
#define MARK_WRITE(w, p) mos_json_name_value(w, Mark_names[*(p)])
#define DROP(Name) Name##_drop_at
#define DROP_AT(Name) static void Name##_drop_at(Name *x) { Name##_drop(*x); }
DROP_AT(Ints) DROP_AT(Colors) DROP_AT(Chars) DROP_AT(IntSet) DROP_AT(Links) DROP_AT(Names) DROP_AT(Large) DROP_AT(Marks) DROP_AT(Trees)

enum { READ, WRITE, WRITE_PRETTY, FORGET };
static bool with_type(const char *type, int what, mos_reader *r, mos_writer *w, Any *x) {
#define ONE_TYPE(name, field, read, write, drop) \
  if (strcmp(type, name) == 0) { \
    if (what == READ) return read(r, &x->field); \
    if (what == FORGET) drop(&x->field); \
    else write(w, &x->field); \
    return true; \
  }
  TYPES(ONE_TYPE)
  CHECK(false, "no type %s", type);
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
    mos_json_error error = {0};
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

static bool same(mos_str text, const char *want) { return text->bytes == strlen(want) && memcmp(text->text, want, text->bytes) == 0; }

static mos_str written(const char *type, Any *x, bool pretty) {
  mos_writer w;
  mos_json_begin(&w, pretty);
  with_type(type, WRITE, NULL, &w, x);
  return mos_json_text(&w);
}
// `text` can be read, and is then written as `want`.
static void reads(const char *type, const char *text, const char *want) {
  mos_str s = mos_str_utf8(text, strlen(text));
  Any x;
  mos_reader r;
  bool ok = mos_json_start(&r, s) && with_type(type, READ, &r, NULL, &x);
  CHECK(ok, "%s can't be read as %s: %.*s at %.*s", text, type, FAKE_TEXT(r.error.message), FAKE_TEXT(r.error.path));
  mos_json_stop(&r);
  mos_str again = written(type, &x, false), pretty = written(type, &x, true);
  CHECK(same(again, want), "%s as %s becomes %.*s", text, type, FAKE_TEXT(again));
  with_type(type, FORGET, NULL, NULL, &x);
  // The same with line breaks.
  ok = mos_json_start(&r, pretty) && with_type(type, READ, &r, NULL, &x);
  CHECK(ok, "%.*s can't be read", FAKE_TEXT(pretty));
  mos_json_stop(&r);
  mos_str last = written(type, &x, false);
  CHECK(mos_str_eq(last, again), "%.*s becomes %.*s", FAKE_TEXT(pretty), FAKE_TEXT(last));
  with_type(type, FORGET, NULL, NULL, &x);
  mos_str_drop(s), mos_str_drop(again), mos_str_drop(pretty), mos_str_drop(last);
}
static void fails(const char *type, const char *text, const char *message, const char *path) {
  mos_str s = mos_str_utf8(text, strlen(text));
  Any x;
  mos_reader r;
  bool ok = mos_json_start(&r, s) && with_type(type, READ, &r, NULL, &x);
  mos_json_stop(&r);
  CHECK(!ok, "%s can be read as %s", text, type);
  CHECK((!message || same(r.error.message, message)) && same(r.error.path, path), "%s as %s: %.*s, at \"%.*s\" and not \"%s\"", text, type,
    FAKE_TEXT(r.error.message), FAKE_TEXT(r.error.path), path);
  mos_str_drop(r.error.message), mos_str_drop(r.error.path), mos_str_drop(s);
}

static void both_ways(void) {
  static const char *const all[][2] = {
    {"bool", "true"}, {"int", "-7"}, {"int64", "-9223372036854775808"}, {"int64", "9223372036854775807"}, {"uint64", "18446744073709551615"},
    {"float", "0.1"}, {"float", "2"}, {"char", "\"\xC3\xA9\""}, {"char", "\"\\u0000\""}, {"Percent", "100"},
    {"string", "\"a\\\"b\\\\c\\n\\r\\t\\u0001\\u0008\\u000c\\u001f/\x7F\xC3\xA9\xF0\x9F\x98\x80\""}, {"string", "\"a\\u0000b\""},
    {"Color", "\"#ff8000\""}, {"Color", "\"#ff800080\""}, {"(int, string)", "[1,\"x\"]"}, {"List<int>", "[]"}, {"List<int>", "[1,2]"},
    {"List<Color>", "[\"#000000\",\"#ffffff00\"]"}, {"List<char>", "[\"a\",\"\\\"\"]"}, {"Set<int>", "[3,1]"}, {"Map<string, int>", "{}"},
    {"Map<string, int>", "{\"2\":1,\"a b\":2,\"1\":3,\"\":4,\"\\n\":5}"}, {"Map<int, string>", "{\"-5\":\"x\",\"4\":\"y\"}"},
    {"Map<uint64, bool>", "{\"18446744073709551615\":true,\"0\":false}"}, {"Map<Mark, int>", "{\"high\":1}"}, {"Track", "{\"title\":\"A\",\"price\":1.5}"},
    {"Track", "{\"title\":\"A\",\"price\":1.5,\"rating\":4}"}, {"Settings", "{\"title\":\"A\"}"},
    {"Settings", "{\"title\":\"A\",\"volume\":3,\"b\":1,\"2\":2,\"1\":3,\"rest\":4,\"\":5,\"\\n\":6}"}, {"Mark", "\"low\""}, {"Shape", "\"dot\""}, {"Shape", "{\"circle\":2.5}"},
    {"Shape", "{\"box\":{\"width\":1,\"height\":2}}"}, {"Form", "\"none\""}, {"Form", "{\"rect\":{\"0\":2.5,\"1\":1}}"},
    {"Form", "{\"rect\":{\"0\":2.5,\"1\":null}}"}, {"Form", "{\"named\":{\"size\":2.5,\"name\":\"n\"}}"}, {"Tree", "{\"kids\":[{\"kids\":[]},{\"kids\":[]}]}"},
  };
  for (size_t i = 0; i < sizeof all / sizeof *all; i++) reads(all[i][0], all[i][1], all[i][1]);
}

static void with_line_breaks(void) {
  mos_reader r;
  static const char text[] = "{\"name\":\"B\",\"items\":[{\"title\":\"A\",\"price\":1.5,\"rating\":4}],\"x\":0}";
  mos_str given = mos_str_utf8(text, sizeof text - 1);
  Any x;
  CHECK(mos_json_start(&r, given) && Album_read(&r, &x.album), "%.*s", FAKE_TEXT(r.error.message));
  mos_json_stop(&r);
  mos_str_drop(given);
  mos_str s = written("Album", &x, true);
  CHECK(same(s, "{\n  \"name\": \"B\",\n  \"items\": [\n    {\n      \"title\": \"A\",\n      \"price\": 1.5,\n      \"rating\": 4\n    }\n  ]\n}"), "%.*s", FAKE_TEXT(s));
  mos_str_drop(s), Album_drop(&x.album);
  x.album = (Album){MOS_EMPTY, Tracks_new(0)};
  CHECK(same(s = written("Album", &x, true), "{\n  \"name\": \"\",\n  \"items\": []\n}"), "%.*s", FAKE_TEXT(s));
  mos_str_drop(s);
}

static void other_ways_to_write_the_same(void) {
  static const char *const all[][3] = {
    {"int", " \t\r\n 1e3 ", "1000"}, {"int", "5.0", "5"}, {"int", "-0", "0"}, {"int", "0e999999999999999999999", "0"}, {"int", "-0.0e-5", "0"},
    {"int", "2147483647.000", "2147483647"}, {"int", "-21474836480e-1", "-2147483648"}, {"int", "0.0000000000000000000000000000007e31", "7"},
    {"int", "70000000000000000000000000000000000000000e-40", "7"}, {"uint64", "1.8446744073709551615e19", "18446744073709551615"}, {"uint64", "-0", "0"},
    {"int64", "9007199254740993.0", "9007199254740993"}, {"int64", "-9.223372036854775808E+18", "-9223372036854775808"}, {"float", "1E+2", "100"}, {"float", "-0", "0"},
    {"float", "1e-999", "0"}, {"float32", "0.1", "0.10000000149011612"},
    {"string", "\"\\u0041\\/\\b\\f\\ud83d\\ude00\"", "\"A/\\u0008\\u000c\xF0\x9F\x98\x80\""}, {"Color", "\"#F80\"", "\"#ff8800\""},
    {"char", "\"\\uD83D\\uDE00\"", "\"\xF0\x9F\x98\x80\""}, {"List<int>", "[ 1 , 2 ]", "[1,2]"}, {"(int, string)", "[1,\"x\",{},3]", "[1,\"x\"]"},
    {"Track", "{\"x\":[{}],\"price\":\"wrong\",\"title\":\"A\",\"pri\\u0063e\":1,\"rating\":null}", "{\"title\":\"A\",\"price\":1}"},
    {"Track", "{\"\\ud800\":1,\"price\":1,\"title\":\"A\"}", "{\"title\":\"A\",\"price\":1}"},
    {"Settings", "{\"b\":1,\"volume\":null,\"c\":2,\"title\":\"A\"}", "{\"title\":\"A\",\"b\":1,\"c\":2}"},
    {"Settings", "{\"b\":[],\"title\":0,\"c\":\"\",\"\\u0062\":2,\"titl\\u0065\":\"A\",\"c\":3,\"b\":4}", "{\"title\":\"A\",\"b\":4,\"c\":3}"},
    {"Map<string, int>", "{\"a\":\"wrong\",\"b\":2,\"a\":1}", "{\"a\":1,\"b\":2}"},
    {"Map<string, int>", "{\"a\":1,\"b\":2,\"a\":3}", "{\"a\":3,\"b\":2}"},
    {"Map<string, int>", "{\"a\":[],\"b\":{},\"\\u0061\":true,\"b\":2,\"c\":3,\"a\":4,\"b\":5}", "{\"a\":4,\"b\":5,\"c\":3}"},
    {"Map<int, string>", "{\"1\":\"a\",\"01\":\"b\"}", "{\"1\":\"b\"}"}, {"Map<int, string>", "{\"1\":2,\"+01\":\"b\"}", "{\"1\":\"b\"}"},
    {"Map<int, string>", "{\"-0\":2,\"2\":\"c\",\"0\":\"b\"}", "{\"0\":\"b\",\"2\":\"c\"}"}, {"Form", "{\"rect\":{\"0\":1}}", "{\"rect\":{\"0\":1,\"1\":null}}"},
    {"Form", "{\"rect\":{\"0\":\"x\"},\"named\":1,\"rect\":{\"0\":1,\"1\":2}}", "{\"rect\":{\"0\":1,\"1\":2}}"}, {"Set<int>", "[1,2,1]", "[1,2]"},
  };
  for (size_t i = 0; i < sizeof all / sizeof *all; i++) reads(all[i][0], all[i][1], all[i][2]);
}

static void errors_say_where(void) {
  static const char *const all[][4] = {
    {"int", "", "the text ends too early", ""}, {"int", "5.5", "5.5 isn't a whole number that fits", ""}, {"int", "2147483648", NULL, ""}, {"int", "-2147483649", NULL, ""},
    {"int", "1e10", "1e10 isn't a whole number that fits", ""}, {"int", "1e-1", NULL, ""}, {"int", "1e99999999999999999999", NULL, ""}, {"int", "1e-99999999999999999999", NULL, ""},
    {"int", "\"5\"", "expected a number but found a text", ""}, {"int", "null", NULL, ""}, {"float", "null", "expected a number but found null", ""}, {"float32", "null", NULL, ""}, {"uint8", "-1", NULL, ""}, {"uint8", "256", NULL, ""},
    {"uint64", "18446744073709551616", NULL, ""}, {"uint64", "-1", NULL, ""}, {"int64", "9223372036854775808", NULL, ""}, {"Percent", "101", "the value isn't a `Percent`", ""},
    {"bool", "null", "expected a boolean but found null", ""}, {"char", "\"ab\"", "expected one character", ""}, {"char", "\"\"", NULL, ""}, {"Color", "\"red\"", NULL, ""},
    {"string", "\"\\ud83d\"", "the text has half of a character in it", ""}, {"string", "\"\\ude00\\ud83d\"", NULL, ""}, {"string", "\"\\ud83dA\"", NULL, ""},
    {"string", "\"\\ud83d\\u0041\"", NULL, ""}, {"List<int>", "[1,2,\"x\"]", NULL, "2"}, {"(int, string)", "[1]", "too few items", "1"}, {"(int, string)", "[1,2]", NULL, "1"},
    {"(int, string)", "[]", "too few items", "0"}, {"Album", "{\"name\":\"\",\"items\":[{\"title\":\"\",\"price\":1},{\"title\":\"\",\"price\":\"x\"}]}", NULL, "items.1.price"},
    {"Album", "{\"items\":[{\"title\":\"\"}]}", "there is no \"price\"", "items.0.price"}, {"Album", "{\"items\":[]}", "there is no \"name\"", "name"},
    {"Album", "[]", "expected an object but found a list", ""},
    // The first in the order of the text, not of the declaration.
    {"Track", "{\"rating\":true,\"price\":true,\"title\":true}", NULL, "rating"}, {"Track", "{\"price\":true}", NULL, "price"},
    {"Settings", "{\"title\":\"A\",\"b\":[1],\"volume\":true}", NULL, "b"}, {"Settings", "{\"title\":\"A\",\"volume\":true,\"b\":[1]}", NULL, "volume"},
    {"Settings", "{\"b\":1}", "there is no \"title\"", "title"}, {"Settings", "{\"b\":\"\",\"title\":\"A\",\"b\":\"\"}", NULL, "b"}, {"Settings", "[]", NULL, ""},
    {"Settings", "{\"title\":\"A\",\"\\ud83d\":1}", "the text has half of a character in it", ""},
    {"Track", "{\"rating\":1,\"title\":\"a\",\"price\":true}", NULL, "price"}, {"Mark", "\"middle\"", "there is no case \"middle\"", ""}, {"Mark", "{}", NULL, ""},
    {"Shape", "{}", "the object is empty", ""}, {"Shape", "[]", "expected a text or an object but found a list", ""}, {"Shape", "\"circle\"", "\"circle\" needs values", ""},
    {"Shape", "{\"dot\":1}", "\"dot\" has no values, so it is written as a text", ""}, {"Shape", "{\"circle\":\"x\"}", NULL, "circle"}, {"Shape", "{\"box\":1}", NULL, "box"},
    {"Shape", "{\"x\":1,\"circle\":1}", "there is no case \"x\"", ""}, {"Shape", "{\"box\":{\"width\":1}}", "there is no \"height\"", "box.height"},
    {"Form", "{\"rect\":{\"1\":2}}", NULL, "rect.0"}, {"Form", "{\"named\":{\"name\":\"n\",\"size\":\"\"}}", NULL, "named.size"},
    {"Form", "{\"named\":{\"size\":1,\"name\":2}}", NULL, "named.name"}, {"Map<string, int>", "{\"a.b\":1,\"c\":\"x\"}", NULL, "c"},
    {"Map<string, int>", "{\"a\":\"x\",\"b\":\"y\",\"a\":1}", NULL, "b"}, {"Map<string, int>", "{\"a\":\"x\",\"b\":1,\"a\":\"z\",\"c\":\"y\"}", NULL, "a"},
    {"Map<string, int>", "{\"a\":\"x\",\"\\udc00\":1,\"a\":1}", "the text has half of a character in it", ""},
    {"Map<int, string>", "{\"1\":\"a\",\"x\":\"b\"}", "the key \"x\" isn't a whole number that fits", "x"}, {"Map<int, string>", "{\"1\":2,\"x\":\"b\"}", NULL, "1"},
    {"Map<int, string>", "{\"\":\"\"}", NULL, ""}, {"Map<int, string>", "{\"1.0\":\"\"}", NULL, "1.0"}, {"Map<uint64, bool>", "{\"18446744073709551616\":true}", NULL, "18446744073709551616"},
    {"Map<uint64, bool>", "{\"-1\":true}", NULL, "-1"}, {"Map<uint64, bool>", "{\"+\":true}", NULL, "+"}, {"Map<Mark, int>", "{\"middle\":1}", "there is no case \"middle\"", "middle"},
    {"List<int>", "[1,\n  \xC3\xA9]", "unexpected '\xC3\xA9' in line 2, column 3", ""},
  };
  for (size_t i = 0; i < sizeof all / sizeof *all; i++) fails(all[i][0], all[i][1], all[i][2], all[i][3]);
  static const char *const no_json[] = {"[1,]", "[,1]", "[1 2]", "[1", "]", "[1]]", "[1] 2", "{", "nul", "nulll", "True", "'a'", "+1", "01", "1.", ".5", "1e", "-", "--1", "0x1", "NaN",
    "Infinity", "\"a", "\"\n\"", "\"\\x\"", "\"\\u12g4\"", "\"\\u12\"", "\"\\", "{1:2}", "{\"a\"}", "{\"a\":}", "{\"a\":1,}", "{,}", "/**/1", "\xEF\xBB\xBF" "1", "\xC2\xA0" "1", "[1}", "{\"a\":1]"};
  for (size_t i = 0; i < sizeof no_json / sizeof *no_json; i++) fails("List<int>", no_json[i], NULL, "");
}

static void deep_values(void) {
  // Each has an object and a list.
  static char text[499 * 11 + 11 + 11 + 1], deeper[sizeof text + 1000];
  char *p = text, *end = text + sizeof text;
  for (int i = 0; i < 499; i++) p += snprintf(p, (size_t)(end - p), "{\"kids\":[");
  p += snprintf(p, (size_t)(end - p), "{\"kids\":[]}");
  for (int i = 0; i < 499; i++) p += snprintf(p, (size_t)(end - p), "]}");
  reads("Tree", text, text);
  snprintf(deeper, sizeof deeper, "{\"kids\":[%s]}", text);
  fails("Tree", deeper, "lists and objects are nested too deep", "");
}

// What a field has isn't written a second time, also when the field is left out, and with other names.
static void rest_without_fields(void) {
  Any x = {.settings = {mos_str_utf8("A", 1), Links_new(0), {.has = false}}};
  static const char *const keys[] = {"volume", "b", "title", "Title", "vol"};
  for (int i = 0; i < 5; i++) {
    mos_str key = mos_str_utf8(keys[i], strlen(keys[i]));
    Links_put(&x.settings.rest, key, i);
    mos_str_drop(key);
  }
  mos_str s = written("Settings", &x, false);
  CHECK(same(s, "{\"title\":\"A\",\"b\":1,\"Title\":3,\"vol\":4}"), "%.*s", FAKE_TEXT(s));
  mos_str_drop(s);
  mos_writer w;
  mos_json_begin(&w, false);
  w.names = MOS_NAMES_PASCAL;
  Settings_write(&w, &x.settings);
  s = mos_json_text(&w);
  CHECK(same(s, "{\"Title\":\"A\",\"volume\":0,\"b\":1,\"title\":2,\"vol\":4}"), "%.*s", FAKE_TEXT(s));
  mos_str_drop(s), Settings_drop(&x.settings);
}

// Time must not grow faster than the text.
static void many_entries_that_are_wrong(void) {
  static const char entry[] = "\"a\":[],";
  uint32_t count = 200000;
  for (int good = 0; good < 2; good++) {
    char *text = malloc(count * (sizeof entry - 1) + 32), *p = text;
    *p++ = '{';
    for (uint32_t i = 0; i < count; i++) memcpy(p, entry, sizeof entry - 1), p[1] = "ab"[i % 2], p += sizeof entry - 1;
    strcpy(p, good ? "\"b\":1,\"a\":2}" : "\"b\":1,\"a\":\"\"}");
    if (good) reads("Map<string, int>", text, "{\"a\":2,\"b\":1}");
    else fails("Map<string, int>", text, "expected a number but found a text", "a");
    free(text);
  }
}

int main(void) {
  round_trips();
  both_ways();
  with_line_breaks();
  other_ways_to_write_the_same();
  errors_say_where();
  deep_values();
  rest_without_fields();
  many_entries_that_are_wrong();
  NO_BLOCKS_LEFT();
  return 0;
}
