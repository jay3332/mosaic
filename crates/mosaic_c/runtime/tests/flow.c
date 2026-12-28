// Every way out of an async function: `break`, `continue`, `?`, the end, and cancellation in each of its waits, with `defer`s in a loop, and with texts
// and results that must be released on each way. It runs with many inputs, and is removed after each number of timers. This is what is written for
//
//   async func part(name: string, wait: Duration) -> Result<string, string> {
//     defer print("part $name ends")
//     await clock.sleep(wait)
//     if name == "x" || name == "yy" { return .error(name) }
//     return .ok("$name!")
//   }
//   async func all(names: List<string>, last: string) -> Result<string, string> {
//     var out = ""
//     defer print("all ends with $out")
//     for name in names {
//       defer print("after $name")
//       if name == "skip" { continue }
//       let copy = name + name
//       defer print("end of $copy")
//       let (a, b) = await (part(name, wait: 1ms), part(copy, wait: 2ms))
//       if name == last { break }
//       let first = a?
//       defer print("got $first")
//       out += first
//       await clock.sleep(0ms)
//       out += b?
//     }
//     defer print("second block")
//     await clock.sleep(1ms)
//     return .ok(out)
//   }
#include "test.h"

static char logged[4096];
static uint32_t length;
static void say_text(mos_str s) {
  CHECK(length + s->bytes + 2 < sizeof logged, "too much text");
  memcpy(logged + length, s->text, s->bytes);
  length += s->bytes;
  logged[length++] = '\n', logged[length] = 0;
  mos_str_drop(s);
}
#define SAY(...) say_text(MOS_FORMAT(__VA_ARGS__))

typedef struct Result { uint8_t tag; union { mos_str ok, error; } as; } Result;
enum { OK, ERROR };
static void Result_drop(Result *r) { mos_str_drop(r->as.ok); }
static void drop_result(void *r) { Result_drop(r); }

static MOS_LITERAL(s_part, 5, 5, "part ");
static MOS_LITERAL(s_ends, 5, 5, " ends");
static MOS_LITERAL(s_x, 1, 1, "x");
static MOS_LITERAL(s_yy, 2, 2, "yy");
static MOS_LITERAL(s_skip, 4, 4, "skip");
static MOS_LITERAL(s_all, 14, 14, "all ends with ");
static MOS_LITERAL(s_after, 6, 6, "after ");
static MOS_LITERAL(s_end, 7, 7, "end of ");
static MOS_LITERAL(s_got, 4, 4, "got ");
static MOS_LITERAL(s_second, 12, 12, "second block");
static MOS_LITERAL(s_ok, 3, 3, "ok ");
static MOS_LITERAL(s_error, 6, 6, "error ");

typedef struct part_frame { mos_task task; Result result; mos_str name; double wait; } part_frame;
static void part_leave(part_frame *f) {
  SAY(MOS_S(MOS_STR(s_part)), MOS_S(f->name), MOS_S(MOS_STR(s_ends)));
  mos_str_drop(f->name);
}
static bool part_run(mos_task *task) {
  part_frame *f = (part_frame *)task;
  switch (task->state) {
    case 0:
      mos_wait_start(task, 1);
      mos_wait_for(task, 0, 0, mos_sleep(f->wait));
      if (task->waiting) return false;
      MOS_FALLTHROUGH;
    case 1:
      if (mos_str_eq(f->name, MOS_STR(s_x)) || mos_str_eq(f->name, MOS_STR(s_yy))) f->result = (Result){ERROR, {mos_str_keep(f->name)}};
      else f->result = (Result){OK, {MOS_FORMAT(MOS_S(f->name), MOS_C('!'))}};
  }
  part_leave(f);
  return true;
}
static void part_cancel(mos_task *task) { part_leave((part_frame *)task); }
static const mos_task_kind part_kind = {sizeof(part_frame), offsetof(part_frame, result), sizeof(Result), part_run, part_cancel, drop_result};
static mos_task *part(mos_str name, double wait, Result *out) {
  part_frame f = {.task = {.kind = &part_kind}, .name = mos_str_keep(name), .wait = wait};
  mos_task *call = mos_task_go(&f.task);
  if (!call) *out = f.result;
  return call;
}

typedef struct all_frame {
  mos_task task;
  Result result;
  mos_strs names;
  mos_str last, out, copy, first;
  uint32_t i;
  Result a, b;
} all_frame;
// The ends of blocks: the `defer`s, last first, and the values that were made between them.
static void all_leave_after(all_frame *f) { SAY(MOS_S(MOS_STR(s_after)), MOS_S(f->names->at[f->i])); }
static void all_leave_copy(all_frame *f) {
  SAY(MOS_S(MOS_STR(s_end)), MOS_S(f->copy));
  mos_str_drop(f->copy);
  all_leave_after(f);
}
static void all_leave_first(all_frame *f) {
  SAY(MOS_S(MOS_STR(s_got)), MOS_S(f->first));
  mos_str_drop(f->first);
  all_leave_copy(f);
}
static void all_leave(all_frame *f) {
  SAY(MOS_S(MOS_STR(s_all)), MOS_S(f->out));
  mos_str_drop(f->out), mos_str_drop(f->last), mos_strs_drop(f->names);
}
static bool all_run(mos_task *task) {
  all_frame *f = (all_frame *)task;
  switch (task->state) {
    case 0:
      f->out = MOS_EMPTY;
      for (f->i = 0; f->i < f->names->head.count; f->i++) {
        if (mos_str_eq(f->names->at[f->i], MOS_STR(s_skip))) {
          all_leave_after(f);
          continue;
        }
        f->copy = MOS_FORMAT(MOS_S(f->names->at[f->i]), MOS_S(f->names->at[f->i]));
        mos_wait_start(task, 1);
        mos_wait_for(task, 0, offsetof(all_frame, a), part(f->names->at[f->i], 1, &f->a));
        mos_wait_for(task, 1, offsetof(all_frame, b), part(f->copy, 2, &f->b));
        if (task->waiting) return false;
        MOS_FALLTHROUGH;
        case 1:
          if (mos_str_eq(f->names->at[f->i], f->last)) {
            Result_drop(&f->b), Result_drop(&f->a);
            all_leave_copy(f);
            break;
          }
          if (f->a.tag == ERROR) {
            f->result = f->a;
            Result_drop(&f->b);
            all_leave_copy(f);
            goto leave;
          }
          f->first = f->a.as.ok;
          mos_str_append(&f->out, f->first);
          mos_wait_start(task, 2);
          mos_wait_for(task, 0, 0, mos_sleep(0));
          if (task->waiting) return false;
          MOS_FALLTHROUGH;
        case 2:
          if (f->b.tag == ERROR) {
            f->result = f->b;
            all_leave_first(f);
            goto leave;
          }
          mos_str_append(&f->out, f->b.as.ok);
          mos_str_drop(f->b.as.ok);
          all_leave_first(f);
      }
      mos_wait_start(task, 3);
      mos_wait_for(task, 0, 0, mos_sleep(1));
      if (task->waiting) return false;
      MOS_FALLTHROUGH;
    case 3:
      f->result = (Result){OK, {mos_str_keep(f->out)}};
      SAY(MOS_S(MOS_STR(s_second)));
  }
leave:
  all_leave(f);
  return true;
}
static void all_cancel(mos_task *task) {
  all_frame *f = (all_frame *)task;
  switch (task->state) {
    case 1:
      if (task->got & 2) Result_drop(&f->b);
      if (task->got & 1) Result_drop(&f->a);
      all_leave_copy(f);
      break;
    case 2:
      Result_drop(&f->b);
      all_leave_first(f);
      break;
    case 3: SAY(MOS_S(MOS_STR(s_second))); break;
  }
  all_leave(f);
}
static const mos_task_kind all_kind = {sizeof(all_frame), offsetof(all_frame, result), sizeof(Result), all_run, all_cancel, drop_result};
static mos_task *all(mos_strs names, mos_str last, Result *out) {
  all_frame f = {.task = {.kind = &all_kind}, .names = mos_strs_keep(names), .last = mos_str_keep(last)};
  mos_task *call = mos_task_go(&f.task);
  if (!call) *out = f.result;
  return call;
}

// `mount { let r = await all(names, last)  print(r) }`
typedef struct mount_frame { mos_task task; mos_strs names; mos_str last; Result r; } mount_frame;
static bool mount_run(mos_task *task) {
  mount_frame *f = (mount_frame *)task;
  if (task->state == 0) {
    mos_wait_start(task, 1);
    mos_wait_for(task, 0, offsetof(mount_frame, r), all(f->names, f->last, &f->r));
    if (task->waiting) return false;
  }
  SAY(MOS_S(f->r.tag == OK ? MOS_STR(s_ok) : MOS_STR(s_error)), MOS_S(f->r.as.ok));
  Result_drop(&f->r);
  return true;
}
static const mos_task_kind mount_kind = {sizeof(mount_frame), 0, 0, mount_run, NULL, NULL};

// The model: goes through the source above with ordinary strings and a list of what is deferred, and stops after `left` timers ----------------------

static char wanted[4096], deferred[16][64], total[512];
static int count, left;
static void add(char *to, size_t room, const char *a, const char *b, const char *c) {
  size_t used = strlen(to);
  CHECK((size_t)snprintf(to + used, room - used, "%s%s%s", a, b, c) < room - used, "too much text");
}
static void defer(const char *a, const char *b, const char *c) { deferred[count][0] = 0, add(deferred[count++], sizeof *deferred, a, b, c); }
static void leave_to(int depth) {
  while (count > depth) {
    count--;
    if (count == 0) add(wanted, sizeof wanted, deferred[0], total, "\n"); // it reads `out` when it runs
    else add(wanted, sizeof wanted, deferred[count], "", "\n");
  }
}
// False when it is cancelled in this wait.
static bool waits(void) {
  if (left-- > 0) return true;
  leave_to(0);
  return false;
}
static bool is(const char *a, const char *b) { return strcmp(a, b) == 0; }
static void model(const char *const *names, uint32_t n, const char *last) {
  wanted[0] = 0, total[0] = 0, count = 0;
  defer("all ends with ", "", "");
  for (uint32_t i = 0; i < n; i++) {
    const char *name = names[i];
    char copy[64] = "", first[64] = "", second[64] = "";
    defer("after ", name, "");
    if (is(name, "skip")) {
      leave_to(1);
      continue;
    }
    add(copy, sizeof copy, name, name, ""), add(first, sizeof first, name, "!", ""), add(second, sizeof second, copy, "!", "");
    defer("end of ", copy, "");
    defer("part ", name, " ends"), defer("part ", copy, " ends");
    if (!waits()) return;
    add(wanted, sizeof wanted, deferred[3], "\n", ""), memcpy(deferred[3], deferred[4], sizeof *deferred), count--; // the first one ends first
    if (!waits()) return;
    leave_to(3);
    if (is(name, last)) {
      leave_to(1);
      break;
    }
    if (is(name, "x") || is(name, "yy")) {
      leave_to(0), add(wanted, sizeof wanted, "error ", name, "\n");
      return;
    }
    defer("got ", first, "");
    add(total, sizeof total, first, "", "");
    if (!waits()) return;
    if (is(copy, "x") || is(copy, "yy")) {
      leave_to(0), add(wanted, sizeof wanted, "error ", copy, "\n");
      return;
    }
    add(total, sizeof total, second, "", "");
    leave_to(1);
  }
  defer("second block", "", "");
  if (!waits()) return;
  leave_to(0), add(wanted, sizeof wanted, "ok ", total, "\n");
}

static uint32_t compare(const char *const *names, uint32_t n, const char *last) {
  static const mos_kind kind = {.name = "App", .size = sizeof(mos_inst)};
  for (int timers = 0;; timers++) {
    left = timers;
    model(names, n, last);
    length = 0, logged[0] = 0, fake_time = 0;
    mos_inst *app = mos_frame_new(&kind, MOS_FRAME_INST, NULL, 0, 0);
    mount_frame f = {.task = {.kind = &mount_kind}, .names = mos_strs_new(n), .last = mos_str_utf8(last, strlen(last))};
    for (uint32_t i = 0; i < n; i++) f.names->at[f.names->head.count++] = mos_str_utf8(names[i], strlen(names[i]));
    mos_strs mine = f.names;
    mos_str my_last = f.last;
    mos_task *call = mos_task_go(&f.task);
    mos_strs_drop(mine), mos_str_drop(my_last); // the function has its own
    if (call) mos_task_own(app, call);
    mos_settle();
    for (int i = 0; i < timers && mos_wake_at() < 1e300; i++) {
      double due = mos_wake_at();
      if (due > fake_time) fake_time = due;
      mos_wake(fake_time);
    }
    bool ended = !(mos_wake_at() < 1e300);
    mos_frame_remove(&app->frame, false);
    mos_end_removed();
    CHECK(strcmp(logged, wanted) == 0, "after %d timers\n%s\nand should be\n%s", timers, logged, wanted);
    see(logged, length);
    mos_end();
    NO_BLOCKS_LEFT();
    static const mos_app program = {.interface = MOS_INTERFACE};
    mos_start(&program);
    if (ended) return (uint32_t)timers;
  }
}

int main(void) {
  static const mos_app program = {.interface = MOS_INTERFACE};
  static const char *const known[] = {"a", "bc", "skip", "x", "y", "\303\251"};
  mos_start(&program);
  uint32_t ways = 0;
  for (int round = 0; round < 400; round++) {
    const char *names[4];
    uint32_t n = below(5);
    // Names that fail are rarer, so that loops go on.
    for (uint32_t i = 0; i < n; i++) names[i] = known[below(4) ? below(3) : below(6)];
    ways += compare(names, n, known[below(6)]) + 1;
  }
  CHECK(ways > 1500, "only %u ways", ways);
  report("ways out");
  return 0;
}
