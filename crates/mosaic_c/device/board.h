// What a board brings. Everything else is the same on every chip.
#ifndef MCU_BOARD_H
#define MCU_BOARD_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

typedef struct board_touch {
  int16_t x, y; // px from the top left corner
  uint8_t what; // MCU_…
} board_touch;
enum { MCU_DOWN, MCU_MOVE, MCU_UP };

uint32_t board_ms(void); // since the start
// These pixels are finished: 5 bits of red, 6 of green, 5 of blue. They are only lent for the call.
void board_lines(int x, int y, int width, int height, const uint16_t *pixels);
// Waits until somebody touches the display, or until `until` in ms. False if nothing was touched.
bool board_wait(board_touch *touch, uint32_t until);
// Says why the program ends. There is nobody to go back to.
_Noreturn void board_stop(const char *code, const char *message, size_t bytes);

// The one block of memory that the program may use. Before anything else.
void mcu_memory(void *start, size_t bytes);
size_t mcu_memory_used(void), mcu_memory_most(void); // with the heads of blocks

#endif
