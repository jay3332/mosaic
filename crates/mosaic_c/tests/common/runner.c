// Runs functions of a program one after the other, and says what each gives: `=== 3`, then what it prints, and then `= 42`, or `! int.overflow 12 …` when
// it stops. Blocks that nobody freed are reported when it doesn't stop.
#include <setjmp.h>
#include <sys/resource.h>

#define mos_stopped fake_stopped
#define mos_print fake_print
#include FAKE_SCENE
#undef mos_stopped
#undef mos_print

#include "mosaic/program.h"

extern void (*const mos_cases[])(mos_str *to);
extern int64_t mos_blocks;
static jmp_buf back;
static bool is_quiet;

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

int main(int argc, char **argv) {
  if (argc != 3) return 2;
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
        if (!is_quiet) write_text("=", to);
        mos_str_drop(to);
        leaked = mos_blocks - before;
        if (leaked == 0) break;
      }
      is_quiet = false;
      if (leaked != 0) printf("leak %d\n", (int)leaked);
    }
  }
  printf("end\n");
  return 0;
}
