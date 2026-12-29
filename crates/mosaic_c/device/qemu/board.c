// The board that QEMU plays (`mps2-an385`, `mps2-an386`, `mps2-an500`): the start of the chip, a display in memory that isn't counted, and
// somebody who touches it. What they do is SCRIPT: steps that the runner passes on.
#include <string.h>

#include "../board.h"

int main(int argc, char **argv); // of the program
void count_from(void);

#define WIDTH 320
#define HEIGHT 240
extern uint32_t _data_from[], _data[], _data_end[], _bss[], _bss_end[], _stack_end[], _stack[];
static uint16_t (*const display)[WIDTH] = (uint16_t (*)[WIDTH])0x21000000; // 16 MB of another memory
static uint32_t sent, calls;                                               // pixels since the last step

// Semihosting ---------------------------------------------------------------------------------------------------------

static int32_t host(int32_t what, const void *with) {
  register int32_t r0 __asm__("r0") = what;
  register const void *r1 __asm__("r1") = with;
  __asm__ volatile("bkpt 0xAB" : "+r"(r0) : "r"(r1) : "memory");
  return r0;
}
static void say(const char *text) { host(4, text); }
static void number(uint32_t x) {
  char text[12], *p = text + 11;
  *p = 0;
  do *--p = (char)('0' + x % 10);
  while (x /= 10);
  say(p);
}
static _Noreturn void leave(int code) {
  int32_t with[2] = {0x20026, code};
  host(0x20, with); // SYS_EXIT_EXTENDED
  for (;;) {}
}
static void save(const char *name) {
  int32_t open[3] = {(int32_t)name, 5, (int32_t)strlen(name)}; // "wb"
  int32_t file = host(1, open), write[3] = {file, (int32_t)display, WIDTH * HEIGHT * 2};
  host(5, write), host(2, &file);
}

// The start -----------------------------------------------------------------------------------------------------------

static uint8_t heap[MCU_HEAP] __attribute__((aligned(8)));
enum { FRESH = 0xA5A5A5A5 };

void start(void) {
#if defined(__ARM_FP)
  *(volatile uint32_t *)0xE000ED88 |= 0xF << 20; // the unit for `float`
  __asm__ volatile("dsb\nisb");
#endif
  for (uint32_t *p = _stack_end; p < (uint32_t *)__builtin_frame_address(0) - 16; p++) *p = FRESH;
  memcpy(_data, _data_from, (size_t)((char *)_data_end - (char *)_data));
  memset(_bss, 0, (size_t)((char *)_bss_end - (char *)_bss));
  mcu_memory(heap, sizeof heap);
  count_from();
  main(WIDTH, (char **)HEIGHT);
  leave(0);
}
static void fault(void) { say("stops: a fault of the processor\n"), leave(3); }
__attribute__((section(".vectors"), used)) static const void *const vectors[16] = {
  _stack, (void *)start, (void *)fault, (void *)fault, (void *)fault, (void *)fault, (void *)fault,
};

void __aeabi_unwind_cpp_pr0(void);
void __aeabi_unwind_cpp_pr0(void) {} // divisions of 64 bits would bring the whole unwinder

void board_stop(const char *code, const char *message, size_t bytes) {
  (void)bytes;
  say("stops: "), say(code), say(": "), say(message), say("\n"), leave(2);
}

// Between these two everything is counted, by tools/counts.c.
__attribute__((noinline, used)) void count_from(void) { __asm__ volatile(""); }
__attribute__((noinline, used)) void count_to(void) { __asm__ volatile(""); }
__attribute__((noinline, used)) void count_step(void) { __asm__ volatile(""); } // a step ends

void board_lines(int x, int y, int width, int height, const uint16_t *pixels) {
  count_to(); // a board has another part of the chip send them
  for (int i = 0; i < height; i++) memcpy(&display[y + i][x], pixels + i * width, (size_t)width * 2);
  sent += (uint32_t)(width * height), calls++;
  count_from();
}

static uint32_t now;
uint32_t board_ms(void) { return now; }

typedef struct step { const char *name; board_touch touch; } step; // a name ends a step and saves the picture
static const step script[] = {SCRIPT};

bool board_wait(board_touch *touch, uint32_t until) {
  static uint32_t at;
  static bool has_begun;
  count_to();
  if (!has_begun || script[at - 1].name) {
    const char *name = has_begun ? script[at - 1].name : "first";
    uint32_t *p = _stack_end;
    while (*p == FRESH) p++;
    say("step "), say(name), say(" pixels "), number(sent), say(" calls "), number(calls), say(" heap "), number((uint32_t)mcu_memory_used());
    say(" most "), number((uint32_t)mcu_memory_most()), say(" stack "), number((uint32_t)((char *)_stack - (char *)p)), say("\n");
    char file[40] = "picture-";
    strcat(strcat(file, name), ".raw"), save(file);
    sent = calls = 0, count_step();
  }
  has_begun = true;
  if (at == sizeof script / sizeof *script) leave(0);
  *touch = script[at++].touch;
  now += 20;
  (void)until;
  count_from();
  return true;
}
