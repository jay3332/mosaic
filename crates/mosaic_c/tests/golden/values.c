// ===== program.c
// Made by the Mosaic compiler. Changes are lost.
#include "mosaic/program.h"

typedef struct Todo {
  mos_str title;
  mos_strs tags;
  bool done;
} Todo;
MOS_INLINE void Todo_keep(const Todo *x) { mos_keep(x->title), mos_keep(x->tags); }
MOS_INLINE void Todo_drop(Todo *x) { mos_strs_drop(x->tags), mos_str_drop(x->title); }
MOS_COPIES(Todo)
MOS_TYPE(Todo)
MOS_LIST(List_Todo, Todo, Todo_type)
typedef struct Filter {
  uint8_t tag;
  union {
    mos_str with_tag;
    bool done;
  } as;
} Filter;
enum { FILTER_ALL, FILTER_WITH_TAG, FILTER_DONE };
MOS_INLINE void Filter_keep(const Filter *x) {
  switch (x->tag) {
    case FILTER_WITH_TAG: mos_keep(x->as.with_tag); break;
    default: break;
  }
}
MOS_INLINE void Filter_drop(Filter *x) {
  switch (x->tag) {
    case FILTER_WITH_TAG: mos_str_drop(x->as.with_tag); break;
    default: break;
  }
}
MOS_COPIES(Filter)
MOS_FN(Fn_string_bool, bool, mos_str)
typedef struct List_contains_lambda_string_data {
  struct Fn_string_bool_data fn;
  mos_str item;
} List_contains_lambda_string_data;
static void List_contains_lambda_string_drop(void *fn) {
  List_contains_lambda_string_data *c = (List_contains_lambda_string_data *)fn;
  mos_str_drop(c->item);
}
MOS_LOCAL const mos_fn_kind List_contains_lambda_string_kind = {sizeof(List_contains_lambda_string_data), List_contains_lambda_string_drop, NULL};

static bool List_contains_lambda_string(const struct Fn_string_bool_data *fn, mos_str x) {
  const List_contains_lambda_string_data *c = (const List_contains_lambda_string_data *)fn;
  return mos_str_eq(x, c->item);
}

static mos_opt_i32 List_find_index_string(mos_strs self, Fn_string_bool test) {
  for (int32_t i = 0, t1 = (int32_t)self->head.count; i < t1; i++) {
    if (test->call(test, self->at[i])) return (mos_opt_i32){.value = i, .has = true};
  }
  return (mos_opt_i32){0};
}

List_Todo f_shown(List_Todo todos, const Filter *filter) {
  List_Todo out = (List_Todo)&mos_no_items;
  MOS_EACH(Todo, x, todos) {
    bool t1;
    switch (filter->tag) {
      case FILTER_ALL: t1 = true; break;
      case FILTER_WITH_TAG: {
        List_contains_lambda_string_data t2 = {{MOS_FN_BORROWED, List_contains_lambda_string}, filter->as.with_tag};
        mos_opt_i32 t3 = List_find_index_string(x->tags, &t2.fn);
        t1 = t3.has;
        break;
      }
      default: t1 = x->done == filter->as.done; break;
    }
    if (t1) List_Todo_push(&out, Todo_copy(x));
  }
  return out;
}

static MOS_LITERAL(s_changed, 7, 7, "changed");

List_Todo f_toggle(List_Todo todos, int32_t i) {
  List_Todo out = todos;
  bool t1 = !List_Todo_at(out, i, MOS_AT(0, 11))->done;
  List_Todo_own(&out)[i].done = t1;
  mos_strs_push(&List_Todo_own(&out)[i].tags, MOS_STR(s_changed));
  return out;
}

MOS_OPTIONAL(Opt_Todo, Todo);
MOS_INLINE void Opt_Todo_keep(const Opt_Todo *x) {
  if (x->has) Todo_keep(&x->value);
}
MOS_INLINE void Opt_Todo_drop(Opt_Todo *x) {
  if (x->has) Todo_drop(&x->value);
}
MOS_COPIES(Opt_Todo)
static MOS_LITERAL(s___b48ec6d5, 2, 2, " (");
static MOS_LITERAL(s_nothing, 7, 7, "nothing");

mos_str f_label(const Opt_Todo *todo, int32_t n) {
  if (todo->has) return MOS_FORMAT(MOS_S(todo->value.title), MOS_S(MOS_STR(s___b48ec6d5)), MOS_I(n), MOS_C(')'));
  return MOS_STR(s_nothing);
}

MOS_MAP(Map_string_int, mos_str, int32_t, MOS_STR_HASH, MOS_STR_SAME, MOS_KEEP, MOS_STR_DROP, MOS_NOTHING, MOS_NOTHING)

Map_string_int f_counts(List_Todo todos) {
  Map_string_int out = (Map_string_int)&mos_no_entries;
  MOS_EACH(Todo, t, todos) {
    MOS_EACH(mos_str, tag, t->tags) {
      int32_t t1;
      const int32_t *t2 = Map_string_int_get(out, *tag);
      if (t2 != NULL) {
        int32_t it = *t2;
        t1 = it;
      }
      else t1 = 0;
      Map_string_int_put(&out, *tag, mos_add_i32(t1, 1, MOS_AT(0, 18)));
    }
  }
  return out;
}


