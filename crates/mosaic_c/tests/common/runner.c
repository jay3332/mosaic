// Runs functions of a program one after the other, and says what each gives: `=== 3`, then what it prints, and then `= 42`, or `! int.overflow 12 …` when
// it stops. Blocks that nobody freed are reported when it doesn't stop.
#include <setjmp.h>

#define mos_stopped fake_stopped
#define mos_print fake_print
#include FAKE_SCENE
#undef mos_stopped
#undef mos_print

#include "mosaic/program.h"

extern void (*const mos_cases[])(mos_str *to);
extern int64_t mos_blocks;
static jmp_buf back;

void mos_print(mos_str line) { printf("> %u\n%.*s\n", line->bytes, FAKE_TEXT(line)); }
void mos_stopped(const char *code, const char *message, size_t bytes, const char *file, uint32_t line, uint32_t turn) {
  MOS_UNUSED(file), MOS_UNUSED(turn);
  printf("! %s %u %.*s\n", code, line, (int)bytes, message);
  longjmp(back, 1);
}

int main(int argc, char **argv) {
  if (argc != 3) return 2;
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
    volatile int64_t before = mos_blocks;
    mos_str volatile text = MOS_EMPTY;
    if (setjmp(back) == 0) {
      mos_str to = text;
      mos_cases[i](&to);
      printf("= %u\n%.*s\n", to->bytes, FAKE_TEXT(to));
      mos_str_drop(to);
      if (mos_blocks != before) printf("leak %d\n", (int)(mos_blocks - before));
    }
  }
  printf("end\n");
  return 0;
}
