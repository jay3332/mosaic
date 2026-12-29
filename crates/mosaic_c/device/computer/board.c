// A board without a board: a program of this computer that plays one, to look at a program and to test it.
//
//     program WIDTH HEIGHT STEP…
//
// Everything above `board.h` is the same C as on a chip. The steps are done one after another:
//
//     down:X,Y  move:X,Y  up:X,Y   a finger; 20 ms pass before each
//     wait:MS                      time passes, and what waits for it happens
//     picture:FILE                 what the display shows: a BMP with the same 16 bits for each pixel
//     tree:FILE                    every view with its place, in 1/64 px
//
// Time only passes by steps, so the same steps always give the same pictures. The program ends after the last one.
#include <stdio.h>
#include <string.h>

#include "../scene.h"

static uint16_t *display;
static int width, height;
static char **step; // the next one
static uint32_t now;

_Noreturn void board_stop(const char *code, const char *message, size_t bytes) {
  fprintf(stderr, "stops: %s: %.*s\n", code, (int)bytes, message);
  exit(3);
}
static _Noreturn void wrong(const char *what, const char *with) {
  fprintf(stderr, "%s: %s\n", what, with);
  exit(2);
}

uint32_t board_ms(void) { return now; }

void board_lines(int x, int y, int wide, int high, const uint16_t *pixels) {
  if (x < 0 || y < 0 || x + wide > width || y + high > height) wrong("these lines aren't on the display", "a mistake in paint.c");
  for (int i = 0; i < high; i++) memcpy(display + (size_t)(y + i) * (size_t)width + x, pixels + i * wide, (size_t)wide * 2);
}

static FILE *file(const char *path) {
  FILE *f = fopen(path, "wb");
  if (!f) wrong("can't write", path);
  return f;
}
static void finish(FILE *f, const char *path) {
  if (ferror(f) | fclose(f)) wrong("can't write", path);
}

static void put(FILE *f, uint32_t value, int bytes) {
  for (; bytes--; value >>= 8) fputc((int)(value & 255), f);
}
static void picture(const char *path) {
  FILE *f = file(path);
  uint32_t line = ((uint32_t)width * 2 + 3) & ~3u, bytes = line * (uint32_t)height;
  fputs("BM", f), put(f, 66 + bytes, 4), put(f, 0, 4), put(f, 66, 4);
  put(f, 40, 4), put(f, (uint32_t)width, 4), put(f, (uint32_t)-height, 4), put(f, 1, 2), put(f, 16, 2); // from the top down
  put(f, 3, 4), put(f, bytes, 4), put(f, 0, 4), put(f, 0, 4), put(f, 0, 4), put(f, 0, 4);
  put(f, 0xF800, 4), put(f, 0x07E0, 4), put(f, 0x001F, 4); // where red, green and blue are
  for (int y = 0; y < height; y++) {
    for (int x = 0; x < width; x++) put(f, display[y * width + x], 2);
    put(f, 0, (int)line - width * 2);
  }
  finish(f, path);
}

// One line for each view: how deep it is, its kind, x, y, width and height, in the order of the tree.
static void list(FILE *f, uint32_t number, int depth, fx x, fx y) {
  static const char *const kinds[] = {"Row", "Column", "Box", "Grid", "Flow", "Scroll", "Text", "Span", "TextInput", "Image", "Icon", "Layer", "Canvas", "Custom", "Platform"};
  const node *n = mcu_node(number);
  fprintf(f, "%d %s %d %d %d %d\n", depth, kinds[n->kind], (int)x, (int)y, (int)n->w, (int)n->h);
  for (uint32_t c = n->first; c; c = mcu_node(c)->next) {
    const node *k = mcu_node(c);
    if (mcu_is_apart(k)) list(f, c, depth + 1, k->x, k->y);
    else list(f, c, depth + 1, x + k->x + k->look.x, y + k->y + k->look.y - n->scrolled);
  }
}

static const char *after(const char *text, const char *start) {
  size_t n = strlen(start);
  return strncmp(text, start, n) ? NULL : text + n;
}

bool board_wait(board_touch *touch, uint32_t until) {
  static uint32_t rest; // ms that a `wait` still has
  static int turns;     // without any time passing
  if (until <= now) {
    if (++turns > 10000) wrong("the program never rests", "something in it is due at once, again and again");
    return false;
  }
  for (turns = 0; *step; step++) {
    static const char *const touches[] = {"down:", "move:", "up:"};
    const char *with;
    if ((with = after(*step, "picture:"))) {
      picture(with);
    } else if ((with = after(*step, "tree:"))) {
      FILE *f = file(with);
      list(f, 1, 0, 0, 0), finish(f, with); // the first node is the root
    } else if ((with = after(*step, "wait:"))) {
      if (!rest) rest = (uint32_t)strtoul(with, NULL, 10);
      if (until - now <= rest) {
        rest -= until - now, now = until;
        if (!rest) step++;
        return false;
      }
      now += rest, rest = 0;
    } else {
      int x, y, what = 0;
      while (what < 3 && !(with = after(*step, touches[what]))) what++;
      if (!with || sscanf(with, "%d,%d", &x, &y) != 2) wrong("not a step", *step);
      *touch = (board_touch){(int16_t)x, (int16_t)y, (uint8_t)what};
      step++, now += 20;
      return true;
    }
  }
  exit(0);
}

int main(int argc, char **argv) {
  if (argc < 3 || (width = atoi(argv[1])) < 1 || (height = atoi(argv[2])) < 1 || width > MCU_WIDTH * MCU_LINES || width > 32000 || height > 32000) {
    wrong("usage", "program WIDTH HEIGHT STEP…");
  }
  display = calloc((size_t)width * (size_t)height, sizeof *display), step = argv + 3;
  if (!display) wrong("no memory", "for the display");
  mcu_run(width, height);
}
