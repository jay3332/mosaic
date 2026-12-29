// What a program for the command line consists of besides its functions, for `mosaic build --quick`: the description of the app, and what its only
// window does. That window shows nothing. When it opens, it calls `main` and ends the program with what that gives.
#include "mosaic.h"
#include "mosaic/inst.h"
#include "mosaic/list.h"
#include "mosaic/str.h"

// `mosaic_cranelift::program` writes one, with this name.
typedef struct {
  const char *id, *name, *title, *version;
  const char *const *files;
  int32_t (*main)(mos_strs arguments);
  bool takes; // `main` gets the owner of its arguments
} mosc_command;
extern const mosc_command mosc_command_here;

static void call_main(mos_frame *f) {
  MOS_UNUSED(f);
  // The first one is the name of the program.
  mos_strs all = mos_cli_given();
  mos_strs arguments = (mos_strs)mos_list_slice((mos_list *)all, 1, INT32_MAX, &mos_strings);
  int32_t code = mosc_command_here.main(arguments);
  if (!mosc_command_here.takes) mos_strs_drop(arguments);
  // As `cli.end` in the library.
  mos_cli_finish(code >= 0 && code <= 255 ? code : 1);
}

static const mos_kind kind = {.name = "Program", .size = sizeof(mos_inst), .mounted = call_main};
static mos_frame *open_window(mos_node root) { return mos_frame_new(&kind, MOS_FRAME_INST, NULL, 0, root); }

int main(int argc, char **argv) {
  static const mos_window window = {.name = "run", .open = open_window};
  static mos_app app;
  app = (mos_app){
      .interface = MOS_INTERFACE,
      .id = mosc_command_here.id,
      .name = mosc_command_here.name,
      .title = mosc_command_here.title,
      .version = mosc_command_here.version,
      .files = mosc_command_here.files,
      .windows = &window,
      .window_count = 1,
  };
  return mos_main_line(&app, argc, argv);
}

#if defined(__linux__) && (defined(__x86_64__) || defined(__aarch64__))
// The first code of the process. A C compiler brings files for it (`crt1.o`), but where there is none, they aren't there either.
#if defined(__x86_64__)
__asm__(".text\n.globl _start\n.type _start, @function\n_start:\n"
        "  xorl %ebp, %ebp\n  movq %rsp, %rdi\n  movq %rdx, %rsi\n  andq $-16, %rsp\n  call mosc_start\n  hlt\n");
#else
__asm__(".text\n.globl _start\n.type _start, %function\n_start:\n"
        "  mov x29, #0\n  mov x30, #0\n  mov x1, x0\n  mov x0, sp\n  bl mosc_start\n  brk #1\n");
#endif

#define HIDDEN __attribute__((visibility("hidden")))
typedef void (*mosc_init)(int argc, char **argv, char **environment);
extern const mosc_init __init_array_start[] HIDDEN, __init_array_end[] HIDDEN;
// What C++ and Rust give to `__cxa_atexit`, to say which file they are in.
HIDDEN void *__dso_handle = &__dso_handle;

int __libc_start_main(int (*run)(int, char **), int argc, char **argv, mosc_init init, void (*end)(void), void (*unload)(void), void *stack);

// Before version 2.34, glibc leaves these to the program. Since then it doesn't call them itself when somebody gives it a function that does.
static void call_first(int argc, char **argv, char **environment) {
  for (const mosc_init *init = __init_array_start; init < __init_array_end; init++) (*init)(argc, argv, environment);
}

HIDDEN _Noreturn void mosc_start(void *stack, void (*unload)(void));
void mosc_start(void *stack, void (*unload)(void)) {
  int argc = (int)*(long *)stack;
  __libc_start_main(main, argc, (char **)stack + 1, call_first, NULL, unload, stack);
  __builtin_trap();
}
#endif
