// What tests need around functions in machine code: the core without a window, a call that ends when the program stops, and what was printed.
#define _GNU_SOURCE
#include <malloc.h>
#include <setjmp.h>
#include <signal.h>
#include <stdio.h>
#include <sys/resource.h>
#include <unistd.h>

#define mos_stopped fake_stopped
#define mos_print fake_print
#include "fake_scene.c"
#undef mos_stopped
#undef mos_print
void mos_print(mos_str line);

#include "mosaic/program.h"

typedef struct {
  const char *text;
  size_t bytes;
} text;
typedef struct {
  text code, message;
  uint32_t file, line;
} stop;

static jmp_buf back;
static stop last;
static char *printed;
static size_t used, room;
static const char *now = "";

static text copy(const char *from, size_t bytes) {
  char *to = more(NULL, bytes + 1);
  memcpy(to, from, bytes);
  return (text){to, bytes};
}
void mos_stopped(const char *code, const char *message, size_t bytes, const char *file, uint32_t line, uint32_t turn) {
  MOS_UNUSED(turn);
  free((char *)(uintptr_t)last.code.text);
  free((char *)(uintptr_t)last.message.text);
  last = (stop){copy(code, strlen(code)), copy(message, bytes), file ? (uint32_t)atoi(file) : 0, line};
  longjmp(back, 1);
}
// Each with its length in front, because a text can have several lines.
void mos_print(mos_str line) {
  size_t bytes = line->bytes;
  if (room < used + sizeof bytes + bytes) printed = more(printed, room = 2 * room + sizeof bytes + bytes);
  memcpy(printed + used, &bytes, sizeof bytes);
  memcpy(printed + used + sizeof bytes, line->text, bytes);
  used += sizeof bytes + bytes;
}

static void crashed(int number) {
  char line[256];
  int bytes = snprintf(line, sizeof line, "\nmachine code crashed with signal %d in %s\n", number, now);
  if (write(2, line, (size_t)bytes) < 0) _exit(3);
  _exit(2);
}

// Programs that want too much must stop, and not the computer.
static void leave_memory(rlim_t more) {
  struct rlimit limit;
  getrlimit(RLIMIT_AS, &limit);
  limit.rlim_cur = limit.rlim_max;
  FILE *sizes = more ? fopen("/proc/self/statm", "r") : NULL;
  unsigned long pages;
  if (sizes && fscanf(sizes, "%lu", &pages) == 1) limit.rlim_cur = pages * (rlim_t)sysconf(_SC_PAGESIZE) + more;
  if (sizes) fclose(sizes);
  setrlimit(RLIMIT_AS, &limit);
}

// Calls a function without parameters. `how` says what it gives: nothing, a number, or something that it writes to `out`. False when it stopped.
bool stand_in_call(void (*code)(void), int how, void *out, const char *name) {
  static const mos_app app;
  static char numbers[4096][5];
  static const char *files[4096];
  static char other[1 << 16];
  char here;
  if (!files[0]) {
    for (int i = 0; i < 4096; i++) snprintf(numbers[i], 5, "%d", i), files[i] = numbers[i];
    // What was given back, and what nobody has written to, isn't 0.
    mallopt(M_PERTURB, 0xA5);
    struct sigaction action = {.sa_handler = crashed, .sa_flags = SA_ONSTACK};
    const int signals[] = {SIGSEGV, SIGBUS, SIGILL, SIGFPE};
    for (int i = 0; i < 4; i++) sigaction(signals[i], &action, NULL);
  }
  // Each thread has its own.
  sigaltstack(&(stack_t){.ss_sp = other, .ss_size = sizeof other}, NULL);
  now = name;
  used = 0;
  mos_stack_end = (const char *)((uintptr_t)&here - 4000000);
  mos_app with_files = app;
  with_files.files = files;
  mos_start(&with_files);
  leave_memory((rlim_t)1 << 30);
  if (setjmp(back)) {
    leave_memory(0);
    return false;
  }
  switch (how) {
    case 0: code(); break;
    case 1: ((void (*)(void *))code)(out); break;
    case 2: *(uint8_t *)out = ((uint8_t (*)(void))code)(); break;
    case 3: *(uint16_t *)out = ((uint16_t (*)(void))code)(); break;
    case 4: *(uint32_t *)out = ((uint32_t (*)(void))code)(); break;
    case 5: *(uint64_t *)out = ((uint64_t (*)(void))code)(); break;
    case 6: *(float *)out = ((float (*)(void))code)(); break;
    default: *(double *)out = ((double (*)(void))code)(); break;
  }
  leave_memory(0);
  return true;
}
void stand_in_quiet(void) { mallopt(M_PERTURB, 0); }
const stop *stand_in_stop(void) { return &last; }
text stand_in_printed(void) { return (text){printed, used}; }
// How many blocks there are. A released build doesn't count them.
int64_t stand_in_blocks(void) {
#if defined(MOS_COUNT_BLOCKS)
  return mos_blocks;
#else
  return 0;
#endif
}
