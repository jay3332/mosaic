// Random programs over nested values, once with counted blocks that are changed in place and once with a model that copies everything.
// The first part is what the code generator writes for these types:
//
//   struct Item { id: int, name: string, tags: List<string> }
//   enum Tree { empty, leaf(Item), node(label: string, left: Tree, right: Tree) }
//   struct World { items: List<Item>, groups: Map<string, List<Item>>, tree: Tree, best: Item?, seen: Set<string>, sum: () -> int }
#include "test.h"

typedef struct Item {
  int32_t id;
  mos_str name;
  mos_strs tags;
} Item;
MOS_INLINE void Item_keep(const Item *x) { mos_keep(x->name), mos_keep(x->tags); }
MOS_INLINE void Item_drop(Item *x) { mos_str_drop(x->name), mos_strs_drop(x->tags); }
MOS_INLINE Item Item_copy(const Item *x) { return Item_keep(x), *x; }
MOS_INLINE void Item_set(Item *slot, Item value) {
  Item old = *slot;
  *slot = value;
  Item_drop(&old);
}
#define STR_SAME(a, b) mos_str_eq(*(a), *(b))
MOS_LIST_EQ(mos_strs, STR_SAME)
static bool Item_eq(const Item *a, const Item *b) { return a->id == b->id && mos_str_eq(a->name, b->name) && mos_strs_eq(a->tags, b->tags); }
MOS_TYPE(Item)
MOS_LIST(Items, Item, Item_type)
MOS_LIST_EQ(Items, Item_eq)

typedef struct Tree Tree;
typedef struct Tree_node Tree_node;
static void Tree_node_keep(const Tree_node *x);
static void Tree_node_drop(Tree_node *x);
typedef struct Tree_node_box_data *Tree_node_box;
enum { TREE_EMPTY, TREE_LEAF, TREE_NODE };
struct Tree {
  uint8_t tag;
  union {
    Item leaf;
    Tree_node_box node;
  } as;
};
struct Tree_node {
  mos_str label;
  Tree left, right;
};
MOS_BOX(Tree_node_box, Tree_node)
static void Tree_keep(const Tree *x) {
  switch (x->tag) {
    case TREE_LEAF: Item_keep(&x->as.leaf); break;
    case TREE_NODE: mos_keep(x->as.node); break;
  }
}
static void Tree_drop(Tree *x) {
  switch (x->tag) {
    case TREE_LEAF: Item_drop(&x->as.leaf); break;
    case TREE_NODE: Tree_node_box_drop(x->as.node); break;
  }
}
static void Tree_node_keep(const Tree_node *x) { mos_keep(x->label), Tree_keep(&x->left), Tree_keep(&x->right); }
static void Tree_node_drop(Tree_node *x) { mos_str_drop(x->label), Tree_drop(&x->left), Tree_drop(&x->right); }
static Tree Tree_copy(const Tree *x) { return Tree_keep(x), *x; }
static void Tree_set(Tree *slot, Tree value) {
  Tree old = *slot;
  *slot = value;
  Tree_drop(&old);
}

#define ITEMS_DROP(p) Items_drop(*(p))
MOS_MAP(Groups, mos_str, Items, MOS_STR_HASH, MOS_STR_SAME, MOS_KEEP, MOS_STR_DROP, MOS_KEEP, ITEMS_DROP)
#define ITEMS_SAME(a, b) Items_eq(*(a), *(b))
MOS_MAP_EQ(Groups, ITEMS_SAME)
MOS_SET(Names, mos_str, MOS_STR_HASH, MOS_STR_SAME, MOS_KEEP, MOS_STR_DROP)
MOS_MAP_LIST(Groups, mos_strs, keys, key, MOS_KEEP)
MOS_MAP_LIST(Names, mos_strs, to_list, key, MOS_KEEP)
MOS_FN0(fn_int, int32_t)

typedef struct World {
  Items items;
  Groups groups;
  Tree tree;
  struct { Item value; bool has; } best;
  Names seen;
  fn_int sum;
} World;
static void World_keep(const World *x) {
  mos_keep(x->items), mos_keep(x->groups), Tree_keep(&x->tree), mos_keep(x->seen), mos_keep(x->sum);
  if (x->best.has) Item_keep(&x->best.value);
}
static void World_drop(World *x) {
  Items_drop(x->items), Groups_drop(x->groups), Tree_drop(&x->tree), Names_drop(x->seen), fn_int_drop(x->sum);
  if (x->best.has) Item_drop(&x->best.value);
}

// `() => items.sum(x => x.id + x.tags.count) + extra.count`
typedef struct {
  struct fn_int_data fn;
  Items items;
  mos_str extra;
} sum_closure;
static int32_t sum_call(const struct fn_int_data *fn) {
  const sum_closure *c = (const sum_closure *)fn;
  int32_t sum = (int32_t)c->extra->chars;
  MOS_EACH(Item, x, c->items) sum = mos_add_i32(sum, mos_add_i32(x->id, (int32_t)x->tags->head.count, 0), 0);
  return sum;
}
static void sum_drop(void *closure) {
  sum_closure *c = closure;
  Items_drop(c->items), mos_str_drop(c->extra);
}
static fn_int make_sum(Items items, mos_str extra) {
  static const mos_fn_kind kind = {sizeof(sum_closure), sum_drop, NULL MOS_FN_MARK(NULL)};
  sum_closure c = {{MOS_FN_OWNED(&kind), sum_call}, Items_keep(items), mos_str_keep(extra)};
  return mos_fn_new(&c.fn.head);
}

// The model: a value is a number, a text, or a row of values, and is copied whole --------------------------------------

typedef struct val {
  int32_t number;
  char *text;
  uint32_t count;
  struct val *in;
} val;
static val number(int32_t x) { return (val){x, NULL, 0, NULL}; }
static val text(const char *s) {
  char *copy = malloc(strlen(s) + 1);
  strcpy(copy, s);
  return (val){0, copy, 0, NULL};
}
static val copy(const val *v) {
  val r = *v;
  if (v->text) r = text(v->text);
  r.in = NULL;
  if (v->count) r.in = malloc(v->count * sizeof *v->in);
  for (uint32_t i = 0; i < v->count; i++) r.in[i] = copy(&v->in[i]);
  return r;
}
static void drop(val *v) {
  for (uint32_t i = 0; i < v->count; i++) drop(&v->in[i]);
  free(v->text), free(v->in);
}
static void assign(val *slot, val value) {
  drop(slot);
  *slot = value;
}
static void put_at(val *v, uint32_t i, val x) {
  v->in = realloc(v->in, (v->count + 1) * sizeof *v->in);
  memmove(v->in + i + 1, v->in + i, (v->count - i) * sizeof *v->in);
  v->in[i] = x, v->count++;
}
static void push(val *v, val x) { put_at(v, v->count, x); }
static void take(val *v, uint32_t i) {
  drop(&v->in[i]);
  v->count--;
  memmove(v->in + i, v->in + i + 1, (v->count - i) * sizeof *v->in);
}
static void append(val *v, const char *more) {
  v->text = realloc(v->text, strlen(v->text) + strlen(more) + 1);
  strcat(v->text, more);
}
static bool same(const val *a, const val *b) {
  if (a->number != b->number || a->count != b->count || (a->text && strcmp(a->text, b->text))) return false;
  for (uint32_t i = 0; i < a->count; i++)
    if (!same(&a->in[i], &b->in[i])) return false;
  return true;
}
static val *entry(val *map, const char *key) {
  for (uint32_t i = 0; i < map->count; i++)
    if (strcmp(map->in[i].in[0].text, key) == 0) return &map->in[i];
  return NULL;
}

// Compares, and feeds the hash that all targets must agree on.
static bool is_text(mos_str s, const val *v) { return see_text(s), s->bytes == strlen(v->text) && s->chars == s->bytes && memcmp(s->text, v->text, s->bytes) == 0; }
static bool is_strs(mos_strs xs, const val *v) {
  if (xs->head.count != v->count) return false;
  for (uint32_t i = 0; i < v->count; i++)
    if (!is_text(xs->at[i], &v->in[i])) return false;
  return true;
}
static bool is_item(const Item *x, const val *v) { return see_number((uint32_t)x->id), x->id == v->in[0].number && is_text(x->name, &v->in[1]) && is_strs(x->tags, &v->in[2]); }
static bool is_items(Items xs, const val *v) {
  if (xs->head.count != v->count) return false;
  for (uint32_t i = 0; i < v->count; i++)
    if (!is_item(&xs->at[i], &v->in[i])) return false;
  return true;
}
static bool is_tree(const Tree *x, const val *v) {
  if (x->tag != v->number) return false;
  if (x->tag == TREE_LEAF) return is_item(&x->as.leaf, &v->in[0]);
  if (x->tag == TREE_EMPTY) return true;
  const Tree_node *n = &x->as.node->value;
  return is_text(n->label, &v->in[0]) && is_tree(&n->left, &v->in[1]) && is_tree(&n->right, &v->in[2]);
}
static bool is_groups(Groups m, const val *v) {
  uint32_t i = 0;
  if (m->head.count != v->count) return false;
  MOS_ENTRIES(Groups, e, m) {
    if (!is_text(e->key, &v->in[i].in[0]) || !is_items(e->value, &v->in[i].in[1])) return false;
    i++;
  }
  return true;
}
enum { ITEMS, GROUPS, TREE, BEST, SEEN, SUM };
static void check(const World *w, const val *v, int step) {
  CHECK(is_items(w->items, &v->in[ITEMS]), "items differ after step %d", step);
  CHECK(is_groups(w->groups, &v->in[GROUPS]), "groups differ after step %d", step);
  CHECK(is_tree(&w->tree, &v->in[TREE]), "trees differ after step %d", step);
  CHECK(w->best.has == v->in[BEST].count && (!w->best.has || is_item(&w->best.value, &v->in[BEST].in[0])), "best differs after step %d", step);
  mos_strs seen_items = Names_to_list(w->seen);
  CHECK(is_strs(seen_items, &v->in[SEEN]), "seen differs after step %d", step);
  mos_strs_drop(seen_items);
  int32_t sum = (int32_t)strlen(v->in[SUM].in[1].text);
  for (uint32_t i = 0; i < v->in[SUM].in[0].count; i++) sum += v->in[SUM].in[0].in[i].in[0].number + (int32_t)v->in[SUM].in[0].in[i].in[2].count;
  CHECK(w->sum->call(w->sum) == sum, "a closure gives something else after step %d", step);
}

// Random programs -----------------------------------------------------------------------------------------------------

#define WORLDS 4
static World worlds[WORLDS];
static val models[WORLDS];

static const char *const words[] = {"red", "green", "blue", "", "a longer text that needs a block of its own", "x", "yy", "zzz", "four", "fifth", "six", "seven", "eight", "nine", "ten", "eleven"};
static const char *word(void) { return words[below(16)]; }

static Item new_item(val *m) {
  Item x = {(int32_t)below(100), NULL, mos_strs_new(0)};
  const char *name = word();
  x.name = mos_str_ascii(name, (uint32_t)strlen(name));
  *m = (val){0};
  val tags = {0};
  for (uint32_t n = below(3); n > 0; n--) {
    const char *tag = word();
    mos_strs_push(&x.tags, mos_str_ascii(tag, (uint32_t)strlen(tag)));
    push(&tags, text(tag));
  }
  push(m, number(x.id)), push(m, text(name)), push(m, tags);
  return x;
}

static World new_world(val *m) {
  World w = {.items = Items_new(0), .groups = Groups_new(0), .seen = Names_new(0)};
  w.sum = make_sum(w.items, MOS_EMPTY);
  *m = (val){0};
  for (int i = 0; i < 5; i++) push(m, (val){0});
  val sum = {0};
  push(&sum, (val){0}), push(&sum, text(""));
  push(m, sum);
  return w;
}

// A random place in a tree to change: every box on the way there becomes the only owner of what is in it.
static Tree *tree_place(Tree *t, val **m) {
  while (t->tag == TREE_NODE && below(4)) {
    Tree_node *n = Tree_node_box_change(&t->as.node);
    bool right = below(2);
    t = right ? &n->right : &n->left;
    *m = &(*m)->in[right ? 2 : 1];
  }
  return t;
}

#define BY_ID(cx, a, b) (MOS_UNUSED(cx), (a)->id > (b)->id)
MOS_LIST_SORT(Items, Item, Item_type, sorted_by_id, int, BY_ID)

static void step(void) {
  uint32_t wi = below(WORLDS), oi = below(WORLDS);
  World *w = &worlds[wi], *o = &worlds[oi];
  val *m = &models[wi], *om = &models[oi];
  uint32_t count = w->items->head.count, i = count ? below(count) : 0, others = o->items->head.count, j = others ? below(others) : 0;
  const char *s = word();
  mos_str str = mos_str_ascii(s, (uint32_t)strlen(s));
  val *items = &m->in[ITEMS];
  switch (below(25)) {
    case 0: { // w = o
      World_keep(o);
      World old = *w;
      *w = *o;
      World_drop(&old);
      if (wi != oi) assign(m, copy(om));
      break;
    }
    case 1: { // w.items.push(Item(…))
      val v;
      Item x = new_item(&v);
      Items_push(&w->items, x);
      push(items, v);
      break;
    }
    case 2: // w.items.push(o.items[j])
      if (!others) break;
      {
        val v = copy(&om->in[ITEMS].in[j]);
        Item x = Item_copy(Items_at(o->items, (int32_t)j, 0));
        Items_push(&w->items, x);
        push(items, v);
      }
      break;
    case 3: // w.items[i].name += s
      if (!count) break;
      MOS_EXTEND(&Items_change(&w->items, (int32_t)i, 0)->name, MOS_S(str));
      append(&items->in[i].in[1], s);
      break;
    case 4: // w.items[i].tags.push(s)
      if (!count) break;
      mos_strs_push(&Items_change(&w->items, (int32_t)i, 0)->tags, mos_str_keep(str));
      push(&items->in[i].in[2], text(s));
      break;
    case 5: // w.items[i].tags[k] = s
      if (!count || !w->items->at[i].tags->head.count) break;
      {
        uint32_t k = below(w->items->at[i].tags->head.count);
        mos_str_set(mos_strs_change(&Items_change(&w->items, (int32_t)i, 0)->tags, (int32_t)k, 0), mos_str_keep(str));
        assign(&items->in[i].in[2].in[k], text(s));
      }
      break;
    case 6: // w.items[i] = o.items[j]
      if (!count || !others) break;
      {
        val v = copy(&om->in[ITEMS].in[j]);
        Item x = Item_copy(Items_at(o->items, (int32_t)j, 0));
        Item_set(Items_change(&w->items, (int32_t)i, 0), x);
        assign(&items->in[i], v);
      }
      break;
    case 7: { // w.items.remove(i)
      if (!count) break;
      Item x = Items_remove(&w->items, (int32_t)i, 0);
      CHECK(is_item(&x, &items->in[i]), "remove gives another item");
      Item_drop(&x);
      take(items, i);
      break;
    }
    case 8: { // w.items.insert(Item(…), i)
      val v;
      Item x = new_item(&v);
      i = below(count + 1);
      Items_insert(&w->items, x, (int32_t)i, 0);
      put_at(items, i, v);
      break;
    }
    case 9: { // w.items = w.items.slice(a, b), where the list is given away, or o.items.slice(a, b)
      int32_t a = (int32_t)below(6) - 2, b = (int32_t)below(others + 3);
      val v = {0};
      for (int32_t k = a < 0 ? 0 : a; k < b && k < (int32_t)others; k++) push(&v, copy(&om->in[ITEMS].in[k]));
      if (w == o) w->items = Items_slice(w->items, a, b);
      else Items_set(&w->items, Items_slice(Items_keep(o->items), a, b));
      assign(items, v);
      break;
    }
    case 10: { // w.items.append(o.items)
      if (count + others > 40) break;
      Items other = Items_keep(o->items);
      val v = copy(&om->in[ITEMS]);
      w->items = Items_concat(w->items, other);
      Items_drop(other);
      for (uint32_t k = 0; k < v.count; k++) push(items, copy(&v.in[k]));
      drop(&v);
      break;
    }
    case 11: { // w.items = w.items.sorted(x => x.id)
      w->items = Items_sorted_by_id(w->items, 0);
      for (uint32_t a = 1; a < items->count; a++)
        for (uint32_t b = a; b > 0 && items->in[b - 1].in[0].number > items->in[b].in[0].number; b--) {
          val x = items->in[b];
          items->in[b] = items->in[b - 1], items->in[b - 1] = x;
        }
      break;
    }
    case 12: // w.groups[s] = o.items
      Groups_put(&w->groups, str, Items_keep(o->items));
      {
        val v = copy(&om->in[ITEMS]), *e = entry(&m->in[GROUPS], s);
        if (e) {
          assign(&e->in[1], v);
        } else {
          val pair = {0};
          push(&pair, text(s)), push(&pair, v);
          push(&m->in[GROUPS], pair);
        }
      }
      break;
    case 13: { // var group = w.groups[s] ?? []; group.push(Item(…)); w.groups[s] = group
      val v;
      Item x = new_item(&v);
      const Items *found = Groups_get(w->groups, str);
      Items group = found ? Items_keep(*found) : Items_new(0);
      Items_push(&group, x);
      Groups_put(&w->groups, str, group);
      val *e = entry(&m->in[GROUPS], s);
      if (!e) {
        val pair = {0};
        push(&pair, text(s)), push(&pair, (val){0});
        push(&m->in[GROUPS], pair);
        e = entry(&m->in[GROUPS], s);
      }
      push(&e->in[1], v);
      break;
    }
    case 14: { // w.groups.remove(s)
      Items old;
      val *e = entry(&m->in[GROUPS], s);
      bool there = Groups_remove(&w->groups, str, &old);
      CHECK(there == (e != NULL), "remove of a map");
      if (there) {
        CHECK(is_items(old, &e->in[1]), "remove gives another value");
        Items_drop(old);
        take(&m->in[GROUPS], (uint32_t)(e - m->in[GROUPS].in));
      }
      break;
    }
    case 15: { // w.tree at some place = node(label, o.tree, itself)
      val *mt = &m->in[TREE];
      Tree right = Tree_copy(&o->tree);
      val mr = copy(&om->in[TREE]);
      Tree *t = tree_place(&w->tree, &mt);
      Tree_node n = {mos_str_keep(str), *t, right};
      if (below(3) == 0) Tree_set(&n.left, (Tree){0}), Tree_set(&n.right, (Tree){0}), assign(mt, (val){0}), assign(&mr, (val){0}); // keeps them small
      t->tag = TREE_NODE;
      t->as.node = Tree_node_box_new(&n);
      val v = {.number = TREE_NODE};
      push(&v, text(s)), push(&v, *mt), push(&v, mr);
      *mt = v;
      break;
    }
    case 16: { // w.tree at some place = leaf(Item(…))
      val *mt = &m->in[TREE], v = {.number = TREE_LEAF}, x;
      Tree *t = tree_place(&w->tree, &mt);
      Item leaf = new_item(&x);
      Tree_set(t, (Tree){.tag = TREE_LEAF, .as.leaf = leaf});
      push(&v, x);
      assign(mt, v);
      break;
    }
    case 17: { // changes a leaf or a label deep inside
      val *mt = &m->in[TREE];
      Tree *t = tree_place(&w->tree, &mt);
      if (t->tag == TREE_LEAF) MOS_EXTEND(&t->as.leaf.name, MOS_S(str)), append(&mt->in[0].in[1], s);
      if (t->tag == TREE_NODE) mos_str_set(&Tree_node_box_change(&t->as.node)->label, mos_str_keep(str)), assign(&mt->in[0], text(s));
      break;
    }
    case 18: // w.best = w.items[i], or none
      if (w->best.has) Item_drop(&w->best.value);
      w->best.has = count > 0;
      assign(&m->in[BEST], (val){0});
      if (count) w->best.value = Item_copy(&w->items->at[i]), push(&m->in[BEST], copy(&items->in[i]));
      break;
    case 19: // w.best?.tags.push(s)
      if (w->best.has) mos_strs_push(&w->best.value.tags, mos_str_keep(str)), push(&m->in[BEST].in[0].in[2], text(s));
      break;
    case 20: { // w.seen.insert(s)
      bool there = false;
      for (uint32_t k = 0; k < m->in[SEEN].count; k++) there |= strcmp(m->in[SEEN].in[k].text, s) == 0;
      CHECK(Names_contains(w->seen, str) == there && Names_insert(&w->seen, str) == !there, "insert of a set");
      if (!there) push(&m->in[SEEN], text(s));
      break;
    }
    case 21: // w.seen.remove(s)
      for (uint32_t k = 0; k <= m->in[SEEN].count; k++) {
        bool there = k < m->in[SEEN].count;
        if (there && strcmp(m->in[SEEN].in[k].text, s)) continue;
        CHECK(Names_remove(&w->seen, str) == there, "remove of a set");
        if (there) take(&m->in[SEEN], k);
        break;
      }
      break;
    case 22: { // w.sum = () => …
      fn_int f = make_sum(o->items, str), old = w->sum;
      w->sum = f;
      fn_int_drop(old);
      assign(&m->in[SUM].in[0], copy(&om->in[ITEMS]));
      assign(&m->in[SUM].in[1], text(s));
      break;
    }
    case 23: { // for x in w.items { if x.id > 50 { w.items.push(x) } }: goes over the list as it was
      if (count > 20) break;
      Items xs = Items_keep(w->items);
      MOS_EACH(Item, x, xs)
        if (x->id > 50) Items_push(&w->items, Item_copy(x));
      Items_drop(xs);
      for (uint32_t k = 0; k < count; k++)
        if (items->in[k].in[0].number > 50) push(items, copy(&items->in[k]));
      break;
    }
    case 24: { // w.items = .filled(n, Item(…))
      val v, all = {0};
      Item x = new_item(&v);
      int32_t n = (int32_t)below(10);
      Items_set(&w->items, (Items)mos_list_repeat(&x, n, &Item_type));
      Item_drop(&x);
      for (int32_t k = 0; k < n; k++) push(&all, copy(&v));
      drop(&v), assign(items, all);
      break;
    }
  }
  mos_str_drop(str);
}

static void programs(int rounds) {
  for (int round = 0; round < rounds; round++) {
    for (int i = 0; i < WORLDS; i++) worlds[i] = new_world(&models[i]);
    for (int n = 0; n < 80; n++) {
      step();
      for (int i = 0; i < WORLDS; i++) check(&worlds[i], &models[i], n);
    }
    CHECK(Items_eq(worlds[0].items, worlds[1].items) == same(&models[0].in[ITEMS], &models[1].in[ITEMS]), "equality of lists");
    for (int i = 0; i < WORLDS; i++) World_drop(&worlds[i]), drop(&models[i]);
    NO_BLOCKS_LEFT();
  }
  report("random programs");
}

// Maps ----------------------------------------------------------------------------------------------------------------

MOS_MAP(IntMap, int32_t, int32_t, MOS_HASH_INT, MOS_SAME, MOS_NOTHING, MOS_NOTHING, MOS_NOTHING, MOS_NOTHING)
MOS_MAP_EQ(IntMap, MOS_SAME)

static void maps(void) {
  enum { KEYS = 500 };
  for (int round = 0; round < 200; round++) {
    uint32_t keys = 1 + below(round % 2 ? KEYS : 12), order_count = 0;
    int32_t values[KEYS], order[KEYS];
    bool there[KEYS] = {false};
    IntMap m = IntMap_new(0), shared = NULL;
    uint32_t shared_count = 0;
    for (int n = 0; n < 1000; n++) {
      int32_t key = (int32_t)below(keys), value = (int32_t)below(1000), out;
      if (below(100) == 0) {
        if (shared) {
          CHECK(shared->head.count == shared_count, "a shared map changed");
          IntMap_drop(shared);
        }
        shared = IntMap_keep(m), shared_count = m->head.count;
      }
      if (below(5) < 3) {
        IntMap_put(&m, key * 7919, value);
        if (!there[key]) order[order_count++] = key;
        there[key] = true, values[key] = value;
      } else {
        bool had = IntMap_remove(&m, key * 7919, &out);
        CHECK(had == there[key] && (!had || out == values[key]), "remove");
        if (had) {
          uint32_t i = 0;
          while (order[i] != key) i++;
          memmove(order + i, order + i + 1, (--order_count - i) * sizeof *order);
        }
        there[key] = false;
      }
      key = (int32_t)below(keys);
      const int32_t *found = IntMap_get(m, key * 7919);
      CHECK((found != NULL) == there[key] && (!found || *found == values[key]), "get");
      if (n % 50 == 0) {
        uint32_t i = 0;
        CHECK(m->head.count == order_count, "count");
        MOS_ENTRIES(IntMap, e, m) {
          CHECK(e->key == order[i] * 7919 && e->value == values[order[i]], "order");
          see_number((uint32_t)e->key), i++;
        }
        IntMap back = IntMap_new(0);
        for (i = order_count; i-- > 0;) IntMap_put(&back, order[i] * 7919, values[order[i]]);
        CHECK(IntMap_eq(m, back), "maps are equal in any order");
        if (order_count) IntMap_put(&back, order[0] * 7919, -1);
        CHECK(IntMap_eq(m, back) == !order_count, "maps with another value aren't equal");
        IntMap_drop(back);
      }
    }
    if (shared) IntMap_drop(shared);
    IntMap_drop(m);
  }
  report("maps");
}

// Sorting -------------------------------------------------------------------------------------------------------------

typedef struct Pair { int32_t key, place; } Pair;
MOS_LIST(Pairs, Pair, mos_plain8)
#define PAIR_AFTER(cx, a, b) (++*(cx), (a)->key > (b)->key)
MOS_LIST_SORT(Pairs, Pair, mos_plain8, sorted, uint32_t *, PAIR_AFTER)

// As it is written in std/core/collections.mos.
static uint32_t as_written(Pair *xs, uint32_t count) {
  Pair other[600], *from = xs, *to = other;
  uint32_t compared = 0;
  for (uint32_t width = 1; width < count; width *= 2) {
    for (uint32_t start = 0; start < count;) {
      uint32_t middle = start + width < count ? start + width : count, end = middle + width < count ? middle + width : count, a = start, b = middle;
      for (uint32_t k = start; k < end; k++) {
        if (a < middle && (b >= end || (compared++, !(from[a].key > from[b].key)))) to[k] = from[a++];
        else to[k] = from[b++];
      }
      start = end;
    }
    Pair *done = to;
    to = from, from = done;
  }
  if (from != xs) memcpy(xs, from, count * sizeof *xs);
  return compared;
}
static void sorting(void) {
  for (int round = 0; round < 3000; round++) {
    uint32_t n = below(round % 50 ? 40 : 600), range = 1 + below(100), compared = 0;
    Pairs xs = Pairs_new(n);
    Pair want[600];
    for (uint32_t i = 0; i < n; i++) want[i] = (Pair){(int32_t)below(range), (int32_t)i}, Pairs_push(&xs, want[i]);
    Pairs before = below(2) ? Pairs_keep(xs) : NULL;
    if (before) CHECK(n == 0 || memcmp(before->at, want, n * sizeof *want) == 0, "before sorting");
    xs = Pairs_sorted(xs, &compared);
    if (before) {
      CHECK(n < 2 || memcmp(before->at, want, n * sizeof *want) == 0, "a shared list was sorted");
      Pairs_drop(before);
    }
    uint32_t wanted = as_written(want, n);
    CHECK(n == 0 || memcmp(xs->at, want, n * sizeof *want) == 0, "sorting %u items", n);
    CHECK(compared == wanted, "sorting %u items compares %u times and not %u", n, compared, wanted);
    for (uint32_t i = 1; i < n; i++) CHECK(want[i - 1].key < want[i].key || (want[i - 1].key == want[i].key && want[i - 1].place < want[i].place), "the order");
    see(want, n * sizeof *want);
    Pairs_drop(xs);
  }
  report("sorting");
}

int main(void) {
  static const mos_app app = {.interface = MOS_INTERFACE};
  mos_start(&app);
  programs(4000);
  maps();
  sorting();
  NO_BLOCKS_LEFT();
  return 0;
}
