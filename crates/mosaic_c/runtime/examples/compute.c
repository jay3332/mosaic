// What the code generator writes for examples/compute.mos.
#include "mosaic/program.h"

static MOS_LITERAL(s_run, 3, 3, "run");
static MOS_LITERAL(s_Run, 3, 3, "Run");
static MOS_LITERAL(s_space, 1, 1, " ");
static MOS_LITERAL(s_list, 2, 2, ", ");
static MOS_LITERAL(s_words, 8, 8, " words, ");
static MOS_LITERAL(s_different, 23, 23, " different, most often ");
static MOS_LITERAL(s_primes, 7, 7, " primes");
static MOS_LITERAL(s_distance, 9, 9, "distance ");
static MOS_LITERAL(s_energy, 7, 7, "energy ");
static MOS_LITERAL(s_tree, 5, 5, "tree ");
static MOS_LITERAL(s_functions, 10, 10, "functions ");
static MOS_LITERAL(w_ka, 2, 2, "ka");
static MOS_LITERAL(w_to, 2, 2, "to");
static MOS_LITERAL(w_mi, 2, 2, "mi");
static MOS_LITERAL(w_re, 2, 2, "re");
static MOS_LITERAL(w_su, 2, 2, "su");
static MOS_LITERAL(w_ne_, 3, 2, "n\303\251");
static MOS_LITERAL(w_lo, 2, 2, "lo");
static MOS_LITERAL(w_vi, 2, 2, "vi");


enum { // what MOS_LARGE refers to
  C_s_run, C_s_Run,
};
static const void *const constants[] = {
  &s_run, &s_Run,
};

static const mos_theme themes[] = {{"Base", false, 0, NULL}, {"BaseDark", true, 0, NULL}};

// Styles -----------------------------------------------------------------------------------------------------------------

// examples/compute.mos:135 Column
static const mos_prop App_135_props[] = {
  MOS_PROP_F32(MOS_P_PAD_TOP, 16), MOS_PROP_F32(MOS_P_PAD_END, 16), MOS_PROP_F32(MOS_P_PAD_BOTTOM, 16), MOS_PROP_F32(MOS_P_PAD_START, 16),
  MOS_PROP_F32(MOS_P_GAP, 8),
};
static mos_style App_135 = {App_135_props, NULL, 5, 0, 0, 0};
// examples/compute.mos:136 Box
static const mos_prop App_136_props[] = {
  MOS_PROP_U32(MOS_P_ROLE, MOS_ROLE_BUTTON), MOS_PROP_LARGE(MOS_P_ID, C_s_run),
};
static mos_style App_136 = {App_136_props, NULL, 2, 0, 0, 0};
// examples/compute.mos:137 Text
static const mos_prop App_136b_props[] = {
  MOS_PROP_LARGE(MOS_P_TEXT, C_s_Run),
};
static mos_style App_136b = {App_136b_props, NULL, 1, 0, 0, 0};
// examples/compute.mos:137 Text
static const mos_prop App_137_props[] = {
  MOS_PROP_SLOT(MOS_P_TEXT, 0),
};
static mos_style App_137 = {App_137_props, NULL, 1, 0, 1, 0};

static MOS_LIST_LITERAL(syllables, mos_str, 8) = MOS_ITEMS(8, MOS_STR(w_ka), MOS_STR(w_to), MOS_STR(w_mi), MOS_STR(w_re), MOS_STR(w_su), MOS_STR(w_ne_), MOS_STR(w_lo), MOS_STR(w_vi));

// Types ----------------------------------------------------------------------------------------------------------------

MOS_LIST(List_int, int32_t, mos_plain4)
MOS_LIST(List_bool, bool, mos_plain1)

typedef struct Word {
  mos_str text;
  int32_t count;
} Word;
MOS_INLINE void Word_keep(const Word *x) { mos_keep(x->text); }
MOS_INLINE void Word_drop(Word *x) { mos_str_drop(x->text); }
MOS_TYPE(Word)
MOS_LIST(List_Word, Word, Word_type)
MOS_MAP(Map_string_int, mos_str, int32_t, MOS_STR_HASH, MOS_STR_SAME, MOS_KEEP, MOS_STR_DROP, MOS_NOTHING, MOS_NOTHING)

typedef struct Body {
  double x, y, vx, vy, mass;
} Body;
static const mos_type Body_type = {sizeof(Body), NULL, NULL};
MOS_LIST(List_Body, Body, Body_type)

typedef struct Box_Expr_data *Box_Expr;
typedef struct Expr {
  uint8_t tag;
  union {
    int32_t number;
    struct {
      Box_Expr left, right;
    } add, multiply;
  } as;
} Expr;
enum { EXPR_NUMBER, EXPR_ADD, EXPR_MULTIPLY };
static void Expr_drop(Expr *x);
MOS_INLINE void Expr_keep(const Expr *x) {
  if (x->tag == EXPR_NUMBER) return;
  mos_keep(x->as.add.left), mos_keep(x->as.add.right);
}
MOS_BOX(Box_Expr, Expr)
static void Expr_drop(Expr *x) {
  if (x->tag == EXPR_NUMBER) return;
  Box_Expr_drop(x->as.add.right), Box_Expr_drop(x->as.add.left);
}

MOS_FN(Fn_int_int, int32_t, int32_t)
MOS_INLINE void Fn_int_int_keep_at(const Fn_int_int *x) { mos_keep(*x); }
MOS_LOCAL void Fn_int_int_keep_all(const void *items, uint32_t count) {
  for (const Fn_int_int *x = items; count > 0; count--) mos_keep(*x++);
}
MOS_LOCAL void Fn_int_int_drop_all(void *items, uint32_t count) {
  for (Fn_int_int *x = items; count > 0; count--) Fn_int_int_drop(*x++);
}
static const mos_type Fn_int_int_type = {sizeof(Fn_int_int), Fn_int_int_keep_all, Fn_int_int_drop_all};
MOS_LIST(List_Fn_int_int, Fn_int_int, Fn_int_int_type)

// Functions ------------------------------------------------------------------------------------------------------------

static int32_t Expr_value(const Expr *self) {
#line 22 "examples/compute.mos"
  MOS_CHECK_DEPTH(MOS_AT(0, 22));
  switch (self->tag) {
    case EXPR_NUMBER: return self->as.number;
    case EXPR_ADD: {
#line 24 "examples/compute.mos"
      int32_t t1 = Expr_value(&self->as.add.left->value);
      return mos_rem_i32(mos_add_i32(t1, Expr_value(&self->as.add.right->value), MOS_AT(0, 24)), 10007, MOS_AT(0, 24));
    }
    case EXPR_MULTIPLY: {
#line 25 "examples/compute.mos"
      int32_t t1 = Expr_value(&self->as.multiply.left->value);
      return mos_rem_i32(mos_mul_i32(t1, Expr_value(&self->as.multiply.right->value), MOS_AT(0, 25)), 10007, MOS_AT(0, 25));
    }
  }
  MOS_UNREACHABLE();
}
#line 135 "compute.c"

#line 31 "examples/compute.mos"
static int32_t f_next(int32_t state) { return mos_rem_i32(mos_mul_i32(state, 2141, MOS_AT(0, 31)), 1000003, MOS_AT(0, 31)); }

static mos_str f_text(int32_t count) {
  int32_t seed = 7;
  mos_str out = MOS_EMPTY;
  for (int32_t i = 0; i < count; i++) {
#line 37 "examples/compute.mos"
    if (i > 0) mos_str_append(&out, MOS_STR(s_space));
    seed = f_next(seed);
#line 39 "examples/compute.mos"
    for (int32_t t1 = 0, end = mos_rem_i32(seed, 3, MOS_AT(0, 39)); t1 <= end; t1++) {
      seed = f_next(seed);
#line 41 "examples/compute.mos"
      mos_str_append(&out, *mos_strs_at(MOS_LIST_OF(mos_strs, syllables), mos_rem_i32(seed, 8, MOS_AT(0, 41)), MOS_AT(0, 41)));
    }
  }
  return out;
}
#line 156 "compute.c"

#line 52 "examples/compute.mos"
#define COUNTED_AFTER(cx, a, b) ((a)->count == (b)->count ? mos_str_compare((a)->text, (b)->text) > 0 : (b)->count > (a)->count)
MOS_LIST_SORT(List_Word, Word, Word_type, counted, int, COUNTED_AFTER)
static List_Word f_counted(mos_strs words) {
  Map_string_int counts = Map_string_int_new(0);
  MOS_EACH(mos_str, word, words) {
#line 49 "examples/compute.mos"
    bool t1;
    int32_t *t2 = Map_string_int_open(&counts, *word, &t1);
    *t2 = mos_add_i32(t1 ? *t2 : 0, 1, MOS_AT(0, 49));
  }
  List_Word out = List_Word_new(0);
#line 51 "examples/compute.mos"
  MOS_ENTRIES(Map_string_int, e, counts) List_Word_push(&out, (Word){mos_str_keep(e->key), e->value});
  Map_string_int_drop(counts);
#line 52 "examples/compute.mos"
  return List_Word_counted(out, 0);
}
#line 176 "compute.c"

static int32_t f_primes(int32_t limit) {
#line 56 "examples/compute.mos"
  bool t1 = false;
  List_bool crossed = (List_bool)mos_list_repeat(&t1, mos_add_i32(limit, 1, MOS_AT(0, 56)), &mos_plain1);
  bool *crossed_at = List_bool_own(&crossed);
  uint32_t crossed_count = crossed->head.count;
  int32_t found = 0;
  for (int32_t i = 2; i <= limit; i++) {
#line 59 "examples/compute.mos"
    if (crossed_at[mos_index(i, crossed_count, MOS_AT(0, 59))]) continue;
    found = mos_add_i32(found, 1, MOS_AT(0, 60));
#line 61 "examples/compute.mos"
    int32_t k = mos_add_i32(i, i, MOS_AT(0, 61));
    while (k <= limit) {
#line 63 "examples/compute.mos"
      crossed_at[mos_index(k, crossed_count, MOS_AT(0, 63))] = true;
#line 64 "examples/compute.mos"
      k = mos_add_i32(k, i, MOS_AT(0, 64));
    }
  }
  List_bool_drop(crossed);
  return found;
}
#line 201 "compute.c"

static int32_t f_distance(mos_str a, mos_str b) {
  mos_chars from = mos_str_chars(a);
  const mos_char *from_at = from->at;
  uint32_t from_count = from->head.count;
  mos_chars to = mos_str_chars(b);
  const mos_char *to_at = to->at;
  uint32_t to_count = to->head.count;
#line 74 "examples/compute.mos"
  List_int row = List_int_new(to_count + 1);
  for (int32_t i = 0; i <= (int32_t)to_count; i++) List_int_push(&row, i);
  int32_t *row_at = List_int_own(&row);
  uint32_t row_count = row->head.count;
  for (int32_t i = 0; i < (int32_t)from_count; i++) {
#line 76 "examples/compute.mos"
    int32_t corner = row_at[mos_index(0, row_count, MOS_AT(0, 76))];
#line 77 "examples/compute.mos"
    row_at[mos_index(0, row_count, MOS_AT(0, 77))] = mos_add_i32(i, 1, MOS_AT(0, 77));
    for (int32_t j = 0; j < (int32_t)to_count; j++) {
#line 79 "examples/compute.mos"
      int32_t change = mos_add_i32(corner, from_at[mos_index(i, from_count, MOS_AT(0, 79))] == to_at[mos_index(j, to_count, MOS_AT(0, 79))] ? 0 : 1, MOS_AT(0, 79));
#line 80 "examples/compute.mos"
      corner = row_at[mos_index(mos_add_i32(j, 1, MOS_AT(0, 80)), row_count, MOS_AT(0, 80))];
#line 81 "examples/compute.mos"
      int32_t t1 = mos_add_i32(j, 1, MOS_AT(0, 81));
      int32_t t2 = mos_add_i32(mos_min_i32(corner, row_at[mos_index(j, row_count, MOS_AT(0, 81))]), 1, MOS_AT(0, 81));
      row_at[mos_index(t1, row_count, MOS_AT(0, 81))] = mos_min_i32(change, t2);
    }
  }
#line 84 "examples/compute.mos"
  int32_t result = row_at[mos_index((int32_t)to_count, row_count, MOS_AT(0, 84))];
  List_int_drop(row), mos_chars_drop(to), mos_chars_drop(from);
  return result;
}
#line 236 "compute.c"

static double f_energy(int32_t count, int32_t steps) {
#line 88 "examples/compute.mos"
  List_Body bodies = List_Body_new(count > 0 ? (uint32_t)count : 0);
  for (int32_t i = 0; i < count; i++) {
    List_Body_push(&bodies, (Body){(double)mos_rem_i32(mos_mul_i32(i, 7, MOS_AT(0, 88)), 11, MOS_AT(0, 88)), (double)mos_rem_i32(mos_mul_i32(i, 5, MOS_AT(0, 88)), 13, MOS_AT(0, 88)), 0.0, 0.0,
      1.0 + (double)mos_rem_i32(i, 3, MOS_AT(0, 88))});
  }
  Body *bodies_at = List_Body_own(&bodies);
  uint32_t bodies_count = bodies->head.count;
  for (int32_t t1 = 0; t1 < steps; t1++) {
    for (int32_t i = 0; i < count; i++) {
      for (int32_t j = 0; j < count; j++) {
        if (i == j) continue;
#line 93 "examples/compute.mos"
        double dx = bodies_at[mos_index(j, bodies_count, MOS_AT(0, 93))].x - bodies_at[mos_index(i, bodies_count, MOS_AT(0, 93))].x;
#line 94 "examples/compute.mos"
        double dy = bodies_at[mos_index(j, bodies_count, MOS_AT(0, 94))].y - bodies_at[mos_index(i, bodies_count, MOS_AT(0, 94))].y;
        double square = dx * dx + dy * dy + 0.01;
#line 96 "examples/compute.mos"
        double pull = bodies_at[mos_index(j, bodies_count, MOS_AT(0, 96))].mass / (square * mos_sqrt(square));
#line 97 "examples/compute.mos"
        bodies_at[mos_index(i, bodies_count, MOS_AT(0, 97))].vx += dx * pull * 0.01;
#line 98 "examples/compute.mos"
        bodies_at[mos_index(i, bodies_count, MOS_AT(0, 98))].vy += dy * pull * 0.01;
      }
    }
    for (int32_t i = 0; i < count; i++) {
#line 102 "examples/compute.mos"
      double t2 = bodies_at[mos_index(i, bodies_count, MOS_AT(0, 102))].vx * 0.01;
      bodies_at[mos_index(i, bodies_count, MOS_AT(0, 102))].x += t2;
#line 103 "examples/compute.mos"
      double t3 = bodies_at[mos_index(i, bodies_count, MOS_AT(0, 103))].vy * 0.01;
      bodies_at[mos_index(i, bodies_count, MOS_AT(0, 103))].y += t3;
    }
  }
#line 106 "examples/compute.mos"
  double sum = 0.0;
  MOS_EACH(Body, b, bodies) sum = sum + 0.5 * b->mass * (b->vx * b->vx + b->vy * b->vy);
  List_Body_drop(bodies);
  return sum;
}
#line 279 "compute.c"

static Expr f_tree(int32_t depth, int32_t seed) {
#line 109 "examples/compute.mos"
  MOS_CHECK_DEPTH(MOS_AT(0, 109));
#line 110 "examples/compute.mos"
  if (depth == 0) return (Expr){.tag = EXPR_NUMBER, .as.number = mos_rem_i32(seed, 10, MOS_AT(0, 110))};
#line 111 "examples/compute.mos"
  Expr left = f_tree(mos_sub_i32(depth, 1, MOS_AT(0, 111)), f_next(seed));
#line 112 "examples/compute.mos"
  Expr right = f_tree(mos_sub_i32(depth, 1, MOS_AT(0, 112)), f_next(mos_add_i32(seed, depth, MOS_AT(0, 112))));
#line 113 "examples/compute.mos"
  if (mos_rem_i32(seed, 2, MOS_AT(0, 113)) == 0) return (Expr){.tag = EXPR_ADD, .as.add = {Box_Expr_new(&left), Box_Expr_new(&right)}};
  return (Expr){.tag = EXPR_MULTIPLY, .as.multiply = {Box_Expr_new(&left), Box_Expr_new(&right)}};
}
#line 294 "compute.c"

typedef struct f_steps_2 { // `(x: int) => …`
  struct Fn_int_int_data fn;
  int32_t i;
} f_steps_2;
static int32_t f_steps_2_call(const struct Fn_int_int_data *fn, int32_t x) {
  const f_steps_2 *self = (const f_steps_2 *)fn;
#line 116 "examples/compute.mos"
  return mos_rem_i32(mos_add_i32(mos_mul_i32(x, 31, MOS_AT(0, 116)), self->i, MOS_AT(0, 116)), 1000003, MOS_AT(0, 116));
}
#line 305 "compute.c"
static const mos_fn_kind f_steps_2_kind = {sizeof(f_steps_2), NULL, NULL MOS_FN_MARK(NULL)};
static List_Fn_int_int f_steps(int32_t count) {
#line 116 "examples/compute.mos"
  List_Fn_int_int out = List_Fn_int_int_new(count > 0 ? (uint32_t)count : 0);
  for (int32_t i = 1; i <= count; i++) {
    List_Fn_int_int_push(&out, mos_fn_new(&(f_steps_2){{MOS_FN_OWNED(&f_steps_2_kind), f_steps_2_call}, i}.fn.head));
  }
  return out;
}
#line 315 "compute.c"
static int32_t f_through(List_Fn_int_int functions, int32_t start) {
#line 117 "examples/compute.mos"
  int32_t x = start;
  MOS_EACH(Fn_int_int, f, functions) x = (*f)->call(*f, x);
  return x;
}
#line 322 "compute.c"

// examples/compute.mos App ---------------------------------------------------------------------------------------------

typedef struct App {
  mos_inst inst;
  mos_strs lines;
  mos_each for_137;
} App;
enum { APP_LINES = 1 };

static void App_run(App *self, int32_t size) {
#line 123 "examples/compute.mos"
  mos_str t1 = f_text(mos_mul_i32(1000, size, MOS_AT(0, 123)));
  mos_strs words = mos_str_split(t1, MOS_STR(s_space));
  mos_str_drop(t1);
  List_Word best = f_counted(words);
#line 125 "examples/compute.mos"
  mos_strs_set(&self->lines, mos_strs_new(0));
#line 126 "examples/compute.mos"
  List_Word t2 = List_Word_slice(List_Word_keep(best), 0, 3);
  mos_strs t3 = mos_strs_new(t2->head.count);
  MOS_EACH(Word, w, t2) mos_strs_push(&t3, MOS_FORMAT(MOS_S(w->text), MOS_S(MOS_STR(s_space)), MOS_I(w->count)));
  mos_str t4 = mos_strs_join(t3, MOS_STR(s_list));
  mos_strs_push(&self->lines, MOS_FORMAT(MOS_I(words->head.count), MOS_S(MOS_STR(s_words)), MOS_I(best->head.count), MOS_S(MOS_STR(s_different)), MOS_S(t4)));
  mos_str_drop(t4), mos_strs_drop(t3), List_Word_drop(t2);
#line 127 "examples/compute.mos"
  int32_t t5 = f_primes(mos_mul_i32(10000, size, MOS_AT(0, 127)));
  mos_strs_push(&self->lines, MOS_FORMAT(MOS_I(t5), MOS_S(MOS_STR(s_primes))));
#line 128 "examples/compute.mos"
  mos_str t6 = f_text(mos_mul_i32(20, size, MOS_AT(0, 128)));
  mos_str t7 = f_text(mos_add_i32(mos_mul_i32(20, size, MOS_AT(0, 128)), 7, MOS_AT(0, 128))), t8 = mos_str_upper(t7);
  mos_strs_push(&self->lines, MOS_FORMAT(MOS_S(MOS_STR(s_distance)), MOS_I(f_distance(t6, t8))));
  mos_str_drop(t8), mos_str_drop(t7), mos_str_drop(t6);
#line 129 "examples/compute.mos"
  mos_str t9 = mos_str_fixed(f_energy(20, mos_mul_i32(10, size, MOS_AT(0, 129))), 9, MOS_AT(0, 129));
  mos_strs_push(&self->lines, MOS_FORMAT(MOS_S(MOS_STR(s_energy)), MOS_S(t9)));
  mos_str_drop(t9);
#line 130 "examples/compute.mos"
  Expr t10 = f_tree(10, size);
  mos_strs_push(&self->lines, MOS_FORMAT(MOS_S(MOS_STR(s_tree)), MOS_I(Expr_value(&t10))));
  Expr_drop(&t10);
#line 131 "examples/compute.mos"
  List_Fn_int_int functions = f_steps(100);
#line 132 "examples/compute.mos"
  int32_t x = 1;
  for (int32_t t11 = 1, end = mos_mul_i32(size, 10, MOS_AT(0, 132)); t11 <= end; t11++) x = f_through(functions, x);
  mos_strs_push(&self->lines, MOS_FORMAT(MOS_S(MOS_STR(s_functions)), MOS_I(x)));
  List_Fn_int_int_drop(functions);
  List_Word_drop(best), mos_strs_drop(words);
  mos_changed(&self->inst, APP_LINES, 0);
}
#line 374 "compute.c"

// `for line in lines`

typedef struct App_137_item {
  mos_block block;
  mos_str line;
} App_137_item;
static void App_137_drop(mos_frame *f) { mos_str_drop(((App_137_item *)f)->line); }
static const mos_kind App_137_kind = {.name = "App.for", .size = sizeof(App_137_item), .drop = App_137_drop};
typedef struct App_137_cx {
  App *self;
  mos_strs items;
} App_137_cx;
static bool App_137_same(void *cx, uint32_t i, mos_frame *item) { return MOS_UNUSED(cx), MOS_UNUSED(i), MOS_UNUSED(item), true; }
static mos_frame *App_137_make(void *cx, uint32_t i, mos_node before) {
  App_137_cx *c = cx;
  App_137_item *b = mos_item_new(&App_137_kind, &c->self->inst.frame, 1, c->self->inst.frame.root, c->self, i);
  mos_frame *f = &b->block.frame;
  b->line = mos_str_keep(c->items->at[i]);
#line 137 "examples/compute.mos"
  f->root = mos_node_new(f->parent, before, MOS_NODE_TEXT, &App_137);
  mos_set_str(f->root, MOS_AT_SLOT(0, 0), mos_str_keep(b->line));
  return f;
}
#line 399 "compute.c"
static void App_137_set(void *cx, uint32_t i, mos_frame *f) {
  App_137_item *b = (App_137_item *)f;
  mos_str line = ((App_137_cx *)cx)->items->at[i];
  if (mos_str_eq(line, b->line)) return;
  mos_str_set(&b->line, mos_str_keep(line));
#line 137 "examples/compute.mos"
  mos_set_str(f->root, MOS_AT_SLOT(0, 0), mos_str_keep(b->line));
}
#line 408 "compute.c"
static const mos_each_kind App_137_each = {NULL, App_137_same, App_137_make, App_137_set, MOS_AT(0, 137)};

static mos_node App_at(mos_frame *f, uint32_t pos, uint32_t index) {
  mos_node n;
  switch (pos) {
    case 1: // in Column 135
      if ((n = mos_each_at(&((App *)f)->for_137, index))) return n;
      MOS_FALLTHROUGH;
    case 2: return 0;
  }
  return MOS_END;
}
static void App_show(App *self, uint32_t dirty) {
#line 137 "examples/compute.mos"
  if (dirty & APP_LINES) {
    mos_walk(&self->inst.frame, 1);
    mos_each_update(&self->for_137, &App_137_each, &(App_137_cx){self, self->lines}, self->lines->head.count, &self->inst.frame, 1);
  }
}
#line 428 "compute.c"
static void App_update(mos_frame *f, uint32_t dirty) { App_show((App *)f, dirty); }
static bool App_136_click(void *cx, const void *data) {
  App *self = cx;
  MOS_UNUSED(data);
#line 136 "examples/compute.mos"
  App_run(self, 10);
  return true;
}
#line 437 "compute.c"
static const mos_handler App_136_on[] = {{MOS_ON_CLICK, App_136_click}};
static void App_remove(mos_frame *f) { mos_each_remove(&((App *)f)->for_137, false); }
static void App_drop(mos_frame *f) { mos_strs_drop(((App *)f)->lines); }
static const mos_kind App_kind = {.name = "App", .size = sizeof(App), .update = App_update, .remove = App_remove, .drop = App_drop, .at = App_at};

static mos_frame *App_open(mos_node parent) {
  App *self = mos_frame_new(&App_kind, MOS_FRAME_INST, NULL, 0, parent);
  mos_frame *f = &self->inst.frame;
  self->lines = mos_strs_new(0);
#line 135 "examples/compute.mos"
  f->root = mos_node_new(parent, 0, MOS_NODE_COLUMN, &App_135);
#line 136 "examples/compute.mos"
  mos_node box_136 = mos_node_new(f->root, 0, MOS_NODE_BOX, &App_136);
  mos_node_on(box_136, App_136_on, 1, self);
#line 136 "examples/compute.mos"
  mos_node_new(box_136, 0, MOS_NODE_TEXT, &App_136b);
  App_show(self, UINT32_MAX);
  return f;
}
#line 457 "compute.c"

// Program --------------------------------------------------------------------------------------------------------------

static const char *const files[] = {"examples/compute.mos"};
static const mos_window windows[] = {{.name = "App", .open = App_open}};
static const mos_app app = {
  .interface = MOS_INTERFACE, .id = "compute", .name = "compute", .title = "compute", .version = "0.1.0",
  .files = files, .constants = constants, .themes = themes, .windows = windows,
  .constant_count = sizeof constants / sizeof *constants, .theme_count = 2, .token_count = 0, .window_count = 1,
  .light_theme = 0, .dark_theme = 1, .terminal_theme = 1, .terminal_dark_theme = 1,
};
int main(int argc, char **argv) { return mos_main(&app, argc, argv); }
