// Runs functions of a program one after the other, and says what each gives: `=== 3`, then what it prints, and then `= 42`, or `! int.overflow 12 …` when
// it stops. Blocks that nobody freed are reported when it doesn't stop.
#include <setjmp.h>
#include <sys/resource.h>

#define mos_stopped fake_stopped
#define mos_print fake_print
#include FAKE_SCENE
#undef mos_stopped
#undef mos_print
void mos_print(mos_str line); // `program.h` uses it

#include "mosaic/program.h"

bool mos_case_wait(mos_task *call, void *result);
extern void (*const mos_cases[])(mos_str *to);
extern int64_t mos_blocks;
static jmp_buf back;
static bool is_quiet;
static double cancel_at = INFINITY; // when an async function is cancelled
static mos_inst owner;

static void write_text(const char *sign, mos_str text) { // which may have zeros in it
  printf("%s %u\n", sign, text->bytes);
  fwrite(text->text, 1, text->bytes, stdout);
  printf("\n");
}
void mos_print(mos_str line) {
  if (!is_quiet) write_text(">", line);
}
void mos_stopped(const char *code, const char *message, size_t bytes, const char *file, uint32_t line, uint32_t turn) {
  MOS_UNUSED(file), MOS_UNUSED(turn);
  is_quiet = false;
  printf("! %s %u %.*s\n", code, line, (int)bytes, message);
  longjmp(back, 1);
}

typedef struct {
  mos_run run;
  void *result;
  size_t size;
  bool done;
} case_wait;
static void told(mos_run *run, void *result) {
  case_wait *w = (case_wait *)run;
  if (w->size) memcpy(w->result, result, w->size);
  w->done = true;
}
// Lets the time go on until the call has finished or is cancelled.
bool mos_case_wait(mos_task *call, void *result) {
  if (!call) return true;
  case_wait w = {.run = {.told = told}, .result = result, .size = call->kind->result_size};
  double start = fake_time;
  mos_run_go(&w.run, &owner, call, NULL);
  while (!w.done) {
    if (cancel_at > 0 && fake_work_ends()) continue;
    double due = mos_wake_at();
    if (!(due - start < cancel_at)) {
      if (!is_quiet) printf("> 9\ncancelled\n");
      mos_run_stop(&w.run);
      return false;
    }
    fake_time = due;
    mos_wake(due);
  }
  return true;
}

int main(int argc, char **argv) {
  if (argc != 3 && argc != 4) return 2;
  if (argc == 4) cancel_at = atof(argv[3]);
#if !defined(__SANITIZE_ADDRESS__) && !defined(CHECKED)
  // Programs that want too much must stop, and not the computer.
  setrlimit(RLIMIT_AS, &(struct rlimit){(rlim_t)1 << 30, (rlim_t)1 << 30});
#endif
  char here;
  mos_stack_end = &here - 4000000;
  static const mos_app app; // without names of files
  static const char *files[4096];
  mos_app with_files = app;
  with_files.files = files;
  for (volatile int i = atoi(argv[1]); i < atoi(argv[2]); i++) {
    printf("=== %d\n", i);
    fflush(stdout);
    mos_start(&with_files);
    if (setjmp(back) == 0) {
      int64_t leaked = 0;
      // What is still there after the first turn can be a constant that was made, after the second it can't.
      for (int turn = 0; turn < 2; turn++) {
        int64_t before = mos_blocks;
        mos_str to = MOS_EMPTY;
        is_quiet = turn > 0;
        mos_cases[i](&to);
        while (fake_work_ends()) {}
        if (!is_quiet) write_text("=", to);
        mos_str_drop(to);
        leaked = mos_blocks - before;
        if (leaked == 0) break;
      }
      is_quiet = false;
      if (leaked != 0) printf("leak %d\n", (int)leaked);
    } else if (owner.tasks || mos_wake_at() < INFINITY) {
      return 0; // the next one needs a program without old tasks
    }
  }
  printf("end\n");
  return 0;
}
