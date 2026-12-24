// Random instances whose cells hold functions that keep other instances, made and removed, against a model that knows what can still be reached.
// Nothing reachable may be freed, and little that isn't may stay.
#include "test.h"

MOS_FN0(Fn, int32_t)

enum { CELLS = 3, KEPT = 2, OUTSIDE = 4, MOST = 6000 };
typedef struct Thing {
  mos_inst inst;
  uint32_t id;
  Fn cells[CELLS];
} Thing;
typedef struct { struct Fn_data fn; Thing *kept[KEPT]; uint32_t id; } keeps; // the second one may be null

// The model: what each instance and function refers to, by number.
typedef struct { bool there, removed, freed, seen; int cells[CELLS]; } thing_model;
typedef struct { int kept[KEPT]; } fn_model;
static thing_model things[MOST];
static fn_model fns[4 * MOST];
static uint32_t thing_count, fn_count;
static Thing *real[MOST]; // while it isn't removed
static Fn outside[OUTSIDE];
static int outside_model[OUTSIDE];

static int32_t keeps_call(const struct Fn_data *fn) { return (int32_t)((const keeps *)fn)->kept[0]->id; }
static void keeps_drop(void *fn) {
  for (int i = 0; i < KEPT; i++)
    if (((keeps *)fn)->kept[i]) mos_frame_drop(&((keeps *)fn)->kept[i]->inst.frame);
}
static void keeps_visit(const void *fn, mos_visitor *v) {
  for (int i = 0; i < KEPT; i++) mos_see(v, ((const keeps *)fn)->kept[i], mos_frame_visit);
}
static const mos_fn_kind keeps_kind = {sizeof(keeps), keeps_drop, keeps_visit};

static void Thing_drop(mos_frame *f) {
  Thing *t = (Thing *)f;
  CHECK(!things[t->id].freed, "%u is freed twice", t->id);
  things[t->id].freed = true;
  for (int i = 0; i < CELLS; i++)
    if (t->cells[i]) Fn_drop(t->cells[i]);
}
static void Thing_visit(const void *f, mos_visitor *v) {
  for (int i = 0; i < CELLS; i++)
    if (((const Thing *)f)->cells[i]) mos_see_fn(v, &((const Thing *)f)->cells[i]->head);
}
static const mos_kind Thing_kind = {.name = "Thing", .size = sizeof(Thing), .drop = Thing_drop, .visit = Thing_visit};

static void reach_fn(int fn);
static void reach(int thing) {
  if (thing < 0 || things[thing].seen) return;
  things[thing].seen = true;
  for (int i = 0; i < CELLS; i++) reach_fn(things[thing].cells[i]);
}
static void reach_fn(int fn) {
  if (fn < 0) return;
  for (int i = 0; i < KEPT; i++) reach(fns[fn].kept[i]);
}
static uint32_t check_all(void) {
  uint32_t left = 0;
  for (uint32_t i = 0; i < thing_count; i++) things[i].seen = false;
  for (uint32_t i = 0; i < thing_count; i++)
    if (!things[i].removed) reach((int)i);
  for (int i = 0; i < OUTSIDE; i++) reach_fn(outside_model[i]);
  for (uint32_t i = 0; i < thing_count; i++) {
    CHECK(!things[i].seen || !things[i].freed, "%u is freed, but can still be reached", i);
    left += !things[i].seen && !things[i].freed;
  }
  return left;
}

static int any_there(void) {
  for (int tries = 0; tries < 20; tries++) {
    uint32_t i = below(thing_count);
    if (!things[i].removed) return (int)i;
  }
  return -1;
}

int main(void) {
  static const mos_app app = {.interface = MOS_INTERFACE};
  mos_start(&app);
  for (int round = 0; round < 30; round++) {
    thing_count = fn_count = 0;
    memset(outside_model, -1, sizeof outside_model);
    uint32_t most_left = 0, chains = below(4);
    for (int step = 0; step < 4000; step++) {
      uint32_t what = below(10);
      int at = thing_count ? any_there() : -1;
      if (what < 3 || at < 0) {
        Thing *t = mos_frame_new(&Thing_kind, MOS_FRAME_INST, NULL, 0, 0);
        t->id = thing_count;
        things[thing_count] = (thing_model){.there = true, .cells = {-1, -1, -1}};
        real[thing_count++] = t;
      } else if (what < 7) { // a cell gets a function, or loses its own
        uint32_t cell = below(CELLS);
        Thing *t = real[at];
        Fn next = NULL;
        int next_model = -1;
        if (below(6)) {
          int a = below(3) ? any_there() : at, b = below(chains + 2) ? -1 : any_there();
          if (a < 0) a = at;
          keeps k = {.fn = {MOS_FN_OWNED(&keeps_kind), keeps_call}, .kept = {mos_frame_keep(&real[a]->inst.frame), b < 0 ? NULL : mos_frame_keep(&real[b]->inst.frame)}, .id = fn_count};
          next = mos_fn_new(&k.fn.head);
          next_model = (int)fn_count;
          fns[fn_count++] = (fn_model){{a, b}};
        } else if (below(2)) { // the same as somewhere else
          int from = any_there();
          if (from >= 0 && real[from]->cells[cell]) next = Fn_keep(real[from]->cells[cell]), next_model = things[from].cells[cell];
        }
        if (t->cells[cell]) Fn_drop(t->cells[cell]);
        t->cells[cell] = next, things[at].cells[cell] = next_model;
      } else if (what < 8) { // something else keeps one of its functions
        uint32_t slot = below(OUTSIDE), cell = below(CELLS);
        if (outside[slot]) see_number((uint64_t)outside[slot]->call(outside[slot])), Fn_drop(outside[slot]);
        outside[slot] = NULL, outside_model[slot] = -1;
        if (below(3) == 0 && real[at]->cells[cell]) outside[slot] = Fn_keep(real[at]->cells[cell]), outside_model[slot] = things[at].cells[cell];
      } else {
        things[at].removed = true;
        mos_frame_remove(&real[at]->inst.frame, false);
        real[at] = NULL;
      }
      mos_settle();
      if (step % 8 == 0) {
        uint32_t left = check_all();
        if (left > most_left) most_left = left;
      }
    }
    CHECK(most_left < 700, "%u instances stay that nobody can reach", most_left);
    see_number(most_left);
    for (int i = 0; i < OUTSIDE; i++)
      if (outside[i]) Fn_drop(outside[i]), outside[i] = NULL, outside_model[i] = -1;
    for (uint32_t i = 0; i < thing_count; i++)
      if (!things[i].removed) things[i].removed = true, mos_frame_remove(&real[i]->inst.frame, false);
    mos_end();
    CHECK(check_all() == 0, "something stays at the end");
    NO_BLOCKS_LEFT();
  }
  report("circles");
  return 0;
}
