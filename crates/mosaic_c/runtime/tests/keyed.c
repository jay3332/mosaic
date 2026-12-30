// `for` with keys against a model: random lists, with and without repeated keys, items with none to three nodes, and what is before and after them.
// The first part is what the code generator writes for
//
//   component Rows {
//     property wide: bool
//     state rows: List<Row> = []
//     Column {
//       if wide { Text("head") }
//       for row in rows key row.key {
//         if row.key % 4 != 0 { Text("$row.key/$row.value") }
//         if row.key % 3 == 0 { Text("more")  if wide { Text("wide") } }
//       }
//       if wide { Text("tail") }
//     }
//   }
//
// The last part does the same with `Column(lazy: true)`, without what is before and after.
#include "test.h"

typedef struct Row { int32_t key, value; } Row;
MOS_LIST(RowList, Row, mos_plain8)

static mos_style plain;
static const mos_prop text_props[] = {{MOS_P_TEXT, MOS_SLOT, 0, 0, {.u32 = 0}}};
static mos_style text_style = {text_props, NULL, 1, 0, 1, 0};
static MOS_LITERAL(s_head, 4, 4, "head");
static MOS_LITERAL(s_tail, 4, 4, "tail");
static MOS_LITERAL(s_more, 4, 4, "more");
static MOS_LITERAL(s_wide, 4, 4, "wide");

static mos_node text_new(mos_node parent, mos_node before, mos_str given) {
  mos_node n = mos_node_new(parent, before, MOS_NODE_TEXT, &text_style);
  mos_set_str(n, MOS_AT_SLOT(0, 0), given);
  return n;
}

typedef struct Rows {
  mos_inst inst;
  bool wide;
  RowList rows;
  mos_node n_head, n_tail;
  mos_each each;
  mos_lazy lazy; // in place of `each`
} Rows;
enum { ROWS_WIDE = 1, ROWS_ROWS = 2 };

typedef struct Rows_item {
  mos_block block;
  Row row;
  mos_node n_text, n_more, n_wide;
  uint32_t id; // of the test
} Rows_item;
enum { ITEM_ROW = 4 };
static bool is_lazy;
static uint32_t last_id, removed[2000], removed_count, left[2000], left_count;

static void item_show(Rows_item *b, uint32_t dirty) {
  Rows *self = b->block.self;
  mos_frame *f = &b->block.frame;
  if (dirty & ITEM_ROW) {
    bool text = mos_rem_i32(b->row.key, 4, 0) != 0;
    if (text && !b->n_text) b->n_text = text_new(f->parent, mos_node_after(f, 0), MOS_EMPTY);
    if (!text && b->n_text) mos_node_remove(b->n_text), b->n_text = 0;
    if (b->n_text) {
      static MOS_LITERAL(slash, 1, 1, "/");
      mos_set_str(b->n_text, MOS_AT_SLOT(0, 0), MOS_FORMAT(MOS_I(b->row.key), MOS_S(MOS_STR(slash)), MOS_I(b->row.value)));
    }
    bool more = mos_rem_i32(b->row.key, 3, 0) == 0;
    if (more && !b->n_more) b->n_more = text_new(f->parent, mos_node_after(f, 1), MOS_STR(s_more)), dirty |= ROWS_WIDE;
    if (!more && b->n_more) {
      if (b->n_wide) mos_node_remove(b->n_wide), b->n_wide = 0;
      mos_node_remove(b->n_more), b->n_more = 0;
    }
  }
  if (dirty & ROWS_WIDE && b->n_more) {
    if (self->wide && !b->n_wide) b->n_wide = text_new(f->parent, mos_node_after(f, 2), MOS_STR(s_wide));
    if (!self->wide && b->n_wide) mos_node_remove(b->n_wide), b->n_wide = 0;
  }
}
static mos_node item_at(mos_frame *f, uint32_t pos, uint32_t index) {
  Rows_item *b = (Rows_item *)f;
  MOS_UNUSED(index);
  switch (pos) {
    case 0: if (b->n_text) return b->n_text; MOS_FALLTHROUGH;
    case 1: if (b->n_more) return b->n_more; MOS_FALLTHROUGH;
    case 2: if (b->n_wide) return b->n_wide;
  }
  return MOS_END;
}
static void item_nodes(mos_frame *f, void (*visit)(mos_node)) {
  Rows_item *b = (Rows_item *)f;
  if (b->n_text) visit(b->n_text);
  if (b->n_more) visit(b->n_more);
  if (b->n_wide) visit(b->n_wide);
}
static void item_remove(mos_frame *f) { removed[removed_count++] = ((Rows_item *)f)->id; }
static void item_leave(mos_frame *f) {
  CHECK(!removed_count, "an item was removed before all had been asked how they leave");
  left[left_count++] = ((Rows_item *)f)->id;
}
static const mos_kind item_kind = {.name = "Rows.for", .size = sizeof(Rows_item), .at = item_at, .nodes = item_nodes, .leave = item_leave, .remove = item_remove};

typedef struct {
  Rows *self;
  RowList rows;
  uint32_t dirty;
} Rows_each;
static uint32_t each_hash(void *cx, uint32_t i) { return mos_hash_u32((uint32_t)((Rows_each *)cx)->rows->at[i].key); }
static uint32_t each_same_hash(void *cx, uint32_t i) { return MOS_UNUSED(cx), MOS_UNUSED(i), 7; } // for tests: every search looks at all keys
static bool each_same(void *cx, uint32_t i, mos_frame *item) { return ((Rows_each *)cx)->rows->at[i].key == ((Rows_item *)item)->row.key; }
static mos_frame *each_make(void *cx, uint32_t i, mos_node before) {
  Rows_each *c = cx;
  Rows_item *b = mos_item_new(&item_kind, &c->self->inst.frame, 2, c->self->inst.frame.root, c->self, i);
  b->row = c->rows->at[i];
  b->id = ++last_id;
  if (b->row.key % 4 != 0) b->n_text = text_new(b->block.frame.parent, before, MOS_EMPTY);
  if (b->row.key % 3 == 0) b->n_more = text_new(b->block.frame.parent, before, MOS_STR(s_more));
  if (b->n_more && c->self->wide) b->n_wide = text_new(b->block.frame.parent, before, MOS_STR(s_wide));
  item_show(b, ITEM_ROW);
  return &b->block.frame;
}
static void each_set(void *cx, uint32_t i, mos_frame *item) {
  Rows_each *c = cx;
  Rows_item *b = (Rows_item *)item;
  uint32_t dirty = c->dirty;
  const Row *row = &c->rows->at[i];
  if (row->key != b->row.key || row->value != b->row.value) b->row = *row, dirty |= ITEM_ROW;
  if (dirty) item_show(b, dirty);
}
static mos_each_kind each_kind = {each_hash, each_same, each_make, each_set, 0};

static void Rows_show(Rows *self, uint32_t dirty) {
  mos_frame *f = &self->inst.frame;
  if (is_lazy) {
    Rows_each cx = {self, self->rows, dirty & ROWS_WIDE};
    mos_walk(f, 2);
    mos_lazy_update(&self->lazy, &each_kind, &cx, cx.rows->head.count, f, 2, f->root);
    return;
  }
  if (dirty & ROWS_WIDE) {
    mos_walk(f, 0);
    if (self->wide && !self->n_head) self->n_head = text_new(f->root, mos_node_after(f, 0), MOS_STR(s_head));
    if (!self->wide && self->n_head) mos_node_remove(self->n_head), self->n_head = 0;
  }
  if (dirty & (ROWS_ROWS | ROWS_WIDE)) {
    Rows_each cx = {self, self->rows, dirty & ROWS_WIDE};
    mos_walk(f, 2);
    mos_each_update(&self->each, &each_kind, &cx, cx.rows->head.count, f, 2);
  }
  if (dirty & ROWS_WIDE) {
    mos_walk(f, 4);
    if (self->wide && !self->n_tail) self->n_tail = text_new(f->root, mos_node_after(f, 4), MOS_STR(s_tail));
    if (!self->wide && self->n_tail) mos_node_remove(self->n_tail), self->n_tail = 0;
  }
}
static mos_node Rows_at(mos_frame *f, uint32_t pos, uint32_t index) {
  Rows *self = (Rows *)f;
  mos_node n;
  switch (pos) {
    case 1: // after the first `if`
    case 2: if ((n = mos_each_at(is_lazy ? &self->lazy.each : &self->each, index))) return n; MOS_FALLTHROUGH;
    case 3: if (self->n_tail) return self->n_tail; MOS_FALLTHROUGH;
    case 5: return 0;
  }
  return MOS_END;
}
static void Rows_update(mos_frame *f, uint32_t dirty) { Rows_show((Rows *)f, dirty); }
static void Rows_remove(mos_frame *f) {
  mos_lazy_remove(&((Rows *)f)->lazy, false);
  mos_each_remove(&((Rows *)f)->each, false);
}
static void Rows_items(void *cx, const mos_range *ranges, uint32_t count) {
  Rows *self = cx;
  Rows_each each = {self, self->rows, 0};
  mos_lazy_ask(&self->lazy, &each_kind, &each, ranges, count, &self->inst.frame, 2);
}
static void Rows_drop(mos_frame *f) { RowList_drop(((Rows *)f)->rows); }
static const mos_kind Rows_kind = {.name = "Rows", .size = sizeof(Rows), .update = Rows_update, .remove = Rows_remove, .drop = Rows_drop, .at = Rows_at};

static mos_frame *Rows_open(mos_node root) {
  Rows *self = mos_frame_new(&Rows_kind, MOS_FRAME_INST, NULL, 0, root);
  self->rows = RowList_new(0);
  self->inst.frame.root = mos_node_new(root, 0, MOS_NODE_COLUMN, &plain);
  if (is_lazy) mos_node_lazy(self->inst.frame.root, Rows_items, self);
  Rows_show(self, UINT32_MAX);
  return &self->inst.frame;
}

// The model -----------------------------------------------------------------------------------------------------------

enum { MOST = 60 };
typedef struct { int32_t key, value; uint32_t id; } known;
static known now[MOST];
static uint32_t now_count;

static void expect_text(Rows *self, uint32_t *i, const char *want) {
  mos_node n = fake_child(self->inst.frame.root, *i);
  mos_str s = n ? fake_text(n, MOS_P_TEXT) : NULL;
  see(want, strlen(want));
  CHECK(s && s->bytes == strlen(want) && memcmp(s->text, want, s->bytes) == 0, "node %u is \"%.*s\" and not \"%s\"", *i, s ? (int)s->bytes : 0, s ? s->text : "", want);
  ++*i;
}

static uint32_t longest_rising(const uint32_t *x, uint32_t n) {
  uint32_t best[MOST], most = 0;
  for (uint32_t i = 0; i < n; i++) {
    best[i] = 1;
    for (uint32_t j = 0; j < i; j++)
      if (x[j] < x[i] && best[j] + 1 > best[i]) best[i] = best[j] + 1;
    if (best[i] > most) most = best[i];
  }
  return most;
}
static uint32_t nodes_of(int32_t key, bool wide) { return (key % 4 != 0) + (key % 3 == 0) * (1u + wide); }

static void round_with(Rows *self, const Row *rows, uint32_t count, bool wide, bool repeats, bool keys) {
  // The n-th new item with a key belongs to the n-th old one that has it.
  known next[MOST];
  bool taken[MOST] = {false};
  uint32_t from[MOST], kept = 0, before_id = last_id;
  for (uint32_t i = 0; i < count; i++) {
    next[i] = (known){rows[i].key, rows[i].value, 0};
    for (uint32_t j = 0; j < now_count && !next[i].id; j++)
      if (!taken[j] && (keys ? now[j].key == rows[i].key : j == i)) next[i].id = now[j].id, taken[j] = true, from[kept++] = j;
  }
  RowList list = RowList_new(count);
  for (uint32_t i = 0; i < count; i++) RowList_push(&list, rows[i]);
  RowList_set(&self->rows, list);
  uint32_t changes = ROWS_ROWS;
  bool wide_before = self->wide;
  if (self->wide != wide) self->wide = wide, changes |= ROWS_WIDE;
  uint64_t moved = fake_moved;
  removed_count = left_count = 0;
  mos_changed(&self->inst, changes, 0);
  mos_settle();

  CHECK(self->each.count == count, "count");
  uint32_t node = 0;
  if (wide) expect_text(self, &node, "head");
  for (uint32_t i = 0; i < count; i++) {
    Rows_item *b = (Rows_item *)self->each.items[i];
    CHECK(b->block.frame.index == i, "an item has the wrong place");
    CHECK(next[i].id ? b->id == next[i].id : b->id > before_id, "item %u with key %d was not kept, or is not new", i, rows[i].key);
    next[i].id = b->id;
    char want[40];
    snprintf(want, sizeof want, "%d/%d", rows[i].key, rows[i].value);
    if (rows[i].key % 4 != 0) expect_text(self, &node, want);
    if (rows[i].key % 3 == 0) expect_text(self, &node, "more");
    if (rows[i].key % 3 == 0 && wide) expect_text(self, &node, "wide");
  }
  if (wide) expect_text(self, &node, "tail");
  CHECK(!fake_child(self->inst.frame.root, node), "there are more nodes");
  // The others are removed, last to first.
  uint32_t r = 0;
  for (uint32_t j = now_count; j-- > 0;)
    if (!taken[j]) CHECK(r < removed_count && removed[r++] == now[j].id, "removed in another order");
  CHECK(r == removed_count, "removed too many");
  // Before that they are asked how they leave, first to last.
  CHECK(left_count == removed_count, "%u of %u have been asked", left_count, removed_count);
  for (uint32_t i = 0; i < left_count; i++) CHECK(left[i] == removed[removed_count - 1 - i], "asked in another order");
  if (keys) {
    // As few moves as possible, when each item is one node.
    bool single = true;
    for (uint32_t j = 0; j < now_count; j++) single &= !taken[j] || nodes_of(now[j].key, wide_before) == 1;
    uint32_t least = kept - longest_rising(from, kept);
    if (single) CHECK(fake_moved - moved == least, "moved %u and not %u", (unsigned)(fake_moved - moved), least);
    if (!least) CHECK(fake_moved == moved, "moved without need");
    see_number(fake_moved - moved);
  }
  MOS_UNUSED(repeats);
  now_count = count;
  memcpy(now, next, count * sizeof *next);
}

static void run(const char *name, bool repeats, bool keys, int rounds) {
  for (int round = 0; round < rounds; round++) {
    mos_node root = fake_window();
    mos_surroundings around = {800, 600, false, false, false, 0, true, 0, MOS_NO_CASE, true, true, false, false};
    Rows *self = (Rows *)mos_window_open(0, root, &around);
    now_count = 0;
    for (int n = 0; n < 30; n++) {
      Row rows[MOST];
      uint32_t count = now_count;
      for (uint32_t i = 0; i < count; i++) rows[i] = (Row){now[i].key, now[i].value};
      uint32_t kind = below(8);
      if (kind == 0) { // something else
        count = below(MOST / 2);
        for (uint32_t i = 0; i < count; i++) rows[i].key = (int32_t)below(repeats ? 12 : 200), rows[i].value = (int32_t)below(10);
      } else if (kind == 1) { // any order
        for (uint32_t i = count; i > 1; i--) {
          uint32_t j = below(i);
          Row x = rows[i - 1];
          rows[i - 1] = rows[j], rows[j] = x;
        }
      } else if (kind == 2) { // the other way around
        for (uint32_t i = 0; i < count / 2; i++) {
          Row x = rows[i];
          rows[i] = rows[count - 1 - i], rows[count - 1 - i] = x;
        }
      } else { // a few small changes
        for (uint32_t changes = 1 + below(4); changes > 0; changes--) {
          uint32_t what = below(4), i = count ? below(count) : 0, j = count ? below(count) : 0;
          Row x;
          x.key = (int32_t)below(repeats ? 12 : 200), x.value = (int32_t)below(10);
          if (what == 0 && count < MOST) {
            i = below(count + 1);
            memmove(rows + i + 1, rows + i, (count++ - i) * sizeof *rows);
            rows[i] = x;
          } else if (what == 1 && count) {
            memmove(rows + i, rows + i + 1, (--count - i) * sizeof *rows);
          } else if (what == 2 && count) {
            x = rows[i], rows[i] = rows[j], rows[j] = x;
          } else if (count) {
            rows[i].value++;
          }
        }
      }
      if (!repeats) { // leaves out what is there already
        uint32_t kept = 0;
        for (uint32_t i = 0; i < count; i++) {
          bool there = false;
          for (uint32_t j = 0; j < kept; j++) there |= rows[j].key == rows[i].key;
          if (!there) rows[kept++] = rows[i];
        }
        count = kept;
      }
      round_with(self, rows, count, below(4) ? self->wide : !self->wide, repeats, keys);
    }
    mos_window_closed(&self->inst.frame);
    mos_end();
    fake_reset();
    NO_BLOCKS_LEFT();
  }
  report(name);
}

// Lists of up to MOST rows of which only some exist: several in a row, and up to two that are held anywhere. An item that existed before and is still
// wanted is kept, wherever it is.
static void run_lazy(const char *name, bool keys, int rounds) {
  is_lazy = true;
  for (int round = 0; round < rounds; round++) {
    mos_surroundings around = {800, 600, false, false, false, 0, true, 0, MOS_NO_CASE, true, true, false, false};
    Rows *self = (Rows *)mos_window_open(0, fake_window(), &around);
    mos_node column = self->inst.frame.root;
    uint32_t count = 0, from = 0, to = 20;
    now_count = 0;
    for (int n = 0; n < 40; n++) {
      Row rows[MOST];
      count = self->rows->head.count;
      memcpy(rows, self->rows->at, count * sizeof *rows);
      uint32_t what = below(5), at = below(count + 1);
      if (what == 0) { // others in one place
        uint32_t taken = below(count - at + 1), put = below(6);
        if (count - taken + put > MOST) put = 0;
        memmove(rows + at + put, rows + at + taken, (count - at - taken) * sizeof *rows);
        for (uint32_t i = 0; i < put; i++) rows[at + i] = (Row){(int32_t)++last_id * 7, 0};
        count = count - taken + put;
      } else if (what == 1 && count) { // some in other places
        for (uint32_t i = below(4); i > 0; i--) {
          uint32_t j = below(count), k = below(count);
          Row x = rows[j];
          rows[j] = rows[k], rows[k] = x;
        }
      } else if (what == 2 && count) {
        rows[below(count)].value++;
      }
      RowList list = RowList_new(count);
      for (uint32_t i = 0; i < count; i++) RowList_push(&list, rows[i]);
      RowList_set(&self->rows, list);
      if (what > 2) from = below(count + 10), to = from + below(25);
      mos_range ranges[3] = {{from, to}};
      uint32_t range_count = 1;
      for (uint32_t held = below(3); held > 0; held--) {
        // More often one that is there.
        uint32_t item = now_count && below(4) ? (uint32_t)now[below(now_count)].value : below(count + 1), i = range_count;
        bool is_there = false;
        for (uint32_t r = 0; r < range_count; r++) is_there |= ranges[r].from <= item && item < ranges[r].to;
        if (is_there) continue;
        for (; i > 0 && ranges[i - 1].from > item; i--) ranges[i] = ranges[i - 1];
        ranges[i] = (mos_range){item, item + 1}, range_count++;
      }
      fake_ranges(column, ranges, range_count);
      uint32_t before_id = last_id;
      removed_count = left_count = 0;
      mos_changed(&self->inst, ROWS_ROWS, 0);
      mos_settle();
      // Those that are only out of sight later haven't changed since they were last up to date, so nobody asks them.
      CHECK(left_count == removed_count, "%u of %u have been asked", left_count, removed_count);
      for (uint32_t i = 0; i < left_count; i++) CHECK(left[i] == removed[removed_count - 1 - i], "asked in another order");
      fake_layout();

      uint32_t node = 0, there = 0;
      const mos_each *each = &self->lazy.each;
      known next[MOST];
      CHECK(fake_total(column) == count, "the library knows of %u items, and there are %u", fake_total(column), count);
      for (uint32_t i = 0; i < count; i++) {
        bool wanted = false;
        for (uint32_t r = 0; r < range_count; r++) wanted |= ranges[r].from <= i && i < ranges[r].to;
        if (!wanted) continue;
        CHECK(there < each->count, "item %u isn't there", i);
        Rows_item *b = (Rows_item *)each->items[there];
        uint32_t id = 0;
        for (uint32_t j = 0; j < now_count; j++)
          if (keys ? now[j].key == rows[i].key : now[j].value == (int32_t)i) id = now[j].id;
        CHECK(b->block.frame.index == i, "an item has the wrong place");
        CHECK(id ? b->id == id : b->id > before_id, "item %u was not kept, or is not new", i);
        char want[40];
        snprintf(want, sizeof want, "%d/%d", rows[i].key, rows[i].value);
        if (rows[i].key % 4 != 0) expect_text(self, &node, want);
        if (rows[i].key % 3 == 0) expect_text(self, &node, "more");
        next[there++] = (known){rows[i].key, (int32_t)i, b->id};
      }
      CHECK(each->count == there && !fake_child(column, node), "there are more items, or more nodes");
      memcpy(now, next, there * sizeof *next), now_count = there;
    }
    mos_window_closed(&self->inst.frame);
    mos_end();
    fake_reset();
    NO_BLOCKS_LEFT();
  }
  report(name);
  is_lazy = false;
}

int main(void) {
  static const mos_window windows[] = {{.name = "Rows", .open = Rows_open}};
  static const mos_app app = {.interface = MOS_INTERFACE, .windows = windows, .window_count = 1};
  mos_start(&app);
  run("different keys", false, true, 3000);
  run("repeated keys", true, true, 3000);
  each_kind.hash = each_same_hash;
  run("the same hash", true, true, 1000);
  each_kind.hash = NULL;
  run("without keys", true, false, 1000);
  run_lazy("lazy without keys", false, 1000);
  each_kind.hash = each_hash;
  run_lazy("lazy", true, 2000);
  return 0;
}
