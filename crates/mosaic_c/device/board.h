// What a board brings. Everything else is the same on every chip.
//
// `mosaic build --target device` writes a folder with all of the C. The project of a board compiles every .c file in `program`, `device` and
// `core/src`, as GNU C11 with -Idevice -Icore/include -ffp-contract=off -DMOS_CHUNK=1024. With -ffunction-sections and the linker's
// --gc-sections, only what the program uses gets into the flash, and without them the linker asks for functions that nobody needs.
// The project writes the functions `board_…` below, and calls `mcu_run`. `device/computer/board.c` is an example, for a computer.
#ifndef MCU_BOARD_H
#define MCU_BOARD_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

// The pixels that are made at a time. More lines need fewer walks over the views, and more memory. A wider display has fewer lines.
#ifndef MCU_LINES
#define MCU_LINES 16
#endif
#ifndef MCU_WIDTH
#define MCU_WIDTH 320
#endif

// The program, which the compiler has written: runs for ever on a display of this size. The board calls it when it is ready.
void mcu_run(int width, int height);

typedef struct board_touch {
  int16_t x, y; // px from the top left corner
  uint8_t what; // MCU_…
  uint32_t key; // only for MCU_KEY: a character that was typed, or one of the keys below
} board_touch;
enum { MCU_DOWN, MCU_MOVE, MCU_UP, MCU_KEY };
// Keys, for boards that have some. MCU_NEXT, MCU_BEFORE and MCU_ENTER are enough to reach and press everything: a knob that is turned and pressed.
enum {
  MCU_ENTER = 13,      // presses what has the focus
  MCU_NEXT = 9,        // the focus goes on
  MCU_BEFORE = 11,     // and back
  MCU_ESCAPE = 27,     // closes what is open
  MCU_BACKSPACE = 8, MCU_DELETE = 127,
  MCU_KEY_UP = 28, MCU_KEY_DOWN, MCU_KEY_LEFT, MCU_KEY_RIGHT, // scroll, or what the view with the focus does with them
};

uint32_t board_ms(void); // since the start
// These pixels are finished: 5 bits of red, 6 of green, 5 of blue. They are only lent for the call.
void board_lines(int x, int y, int width, int height, const uint16_t *pixels);
// Waits until somebody touches the display or a key, or until `until` in ms. False if nothing was touched.
bool board_wait(board_touch *touch, uint32_t until);
// Says why the program ends. There is nobody to go back to.
_Noreturn void board_stop(const char *code, const char *message, size_t bytes);

// For programs with `random`: a number that nobody can predict, such as one from the noise of the chip. A board can call it at any time and as
// often as it wants. Without it, a program that asks before anybody has touched the display gets the same numbers after each start.
void mcu_random(uint32_t seed);

// Only with MCU_ALONE, for a chip without a C library that has a heap: the one block of memory that the program may use. Before anything else.
void mcu_memory(void *start, size_t bytes);
size_t mcu_memory_used(void), mcu_memory_most(void); // with the heads of blocks

#endif
