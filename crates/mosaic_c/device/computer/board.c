// A board without a board: a program of this computer that plays one, to look at a program and to test it.
//
//     program WIDTH HEIGHT STEP…
//
// Everything above `board.h` is the same C as on a chip. The steps are done one after another:
//
//     down:X,Y  move:X,Y  up:X,Y   a finger; 20 ms pass before each
//     key:N                        a key, as `board.h` numbers them; 20 ms pass here too
//     wait:MS                      time passes, and what waits for it happens
//     picture:FILE                 what the display shows: a BMP with the same 16 bits for each pixel
//     tree:FILE                    every view with its place, in 1/64 px
//     memory:FILE                  the most bytes of the heap that were used at once until now, if they are counted: see below
//
// Time only passes by steps, so the same steps always give the same pictures. The program ends after the last one.
//
//     program WIDTH HEIGHT live
//
// Somebody else has the display, the clock and the finger: `mosaic run --target device`. Steps come as lines of the standard input, without any time
// passing for them, and with one more:
//
//     at:MS                        what time it is, since the start
//
// The standard output has what is painted, as records that begin with a letter, and with numbers that begin with the lowest byte:
//
//     L X Y WIDTH HEIGHT PIXELS    finished lines. All numbers have 16 bits
//     W UNTIL                      it waits for a step, or for this time in ms, which has 32 bits. What was painted before belongs together
//
// The program ends with its input.

// To count what the program takes from the heap, everything is compiled with names of this file for the functions of the heap. Here they are the
// ones of the computer. `mcu_memory_most` is the count, as `heap.c` has it on a chip: with the heads of blocks, and multiples of 8.
#ifdef malloc
#define IS_COUNTED
#undef malloc
#undef calloc
#undef realloc
#undef free
#endif
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#ifdef _WIN32
#include <fcntl.h>
#include <io.h>
#endif

#include "../scene.h"

#ifdef IS_COUNTED
enum { BEFORE = 16 }; // the size stands there, and what follows is still at a place for everything
static size_t used, most;

static size_t with_head(size_t bytes) {
  size_t size = (bytes + 8 + 7) & ~(size_t)7;
  return size < 16 ? 16 : size;
}
void *board_malloc(size_t bytes) {
  char *block = malloc(BEFORE + bytes);
  if (!block) return NULL;
  *(size_t *)(void *)block = bytes;
  used += with_head(bytes);
  if (used > most) most = used;
  return block + BEFORE;
}
void board_free(void *at) {
  if (!at) return;
  char *block = (char *)at - BEFORE;
  used -= with_head(*(size_t *)(void *)block);
  free(block);
}
void *board_calloc(size_t count, size_t size) {
  void *at = board_malloc(count * size);
  return at ? memset(at, 0, count * size) : NULL;
}
void *board_realloc(void *at, size_t bytes) {
  size_t has = at ? *(size_t *)(void *)((char *)at - BEFORE) : 0;
  if (at && has >= bytes) return at;
  void *to = board_malloc(bytes);
  if (to && at) memcpy(to, at, has), board_free(at);
  return to;
}
size_t mcu_memory_most(void) { return most; }
#endif

static uint16_t *display;
static int width, height;
static char **step; // the next one
static uint32_t now;
static bool is_live;

_Noreturn void board_stop(const char *code, const char *message, size_t bytes) {
  fprintf(stderr, "stops: %s: %.*s\n", code, (int)bytes, message);
  exit(3);
}
static _Noreturn void wrong(const char *what, const char *with) {
  fprintf(stderr, "%s: %s\n", what, with);
  exit(2);
}

uint32_t board_ms(void) { return now; }

static void put(FILE *f, uint32_t value, int bytes) {
  for (; bytes--; value >>= 8) fputc((int)(value & 255), f);
}

void board_lines(int x, int y, int wide, int high, const uint16_t *pixels) {
  if (x < 0 || y < 0 || x + wide > width || y + high > height) wrong("these lines aren't on the display", "a mistake in paint.c");
  if (is_live) {
    fputc('L', stdout), put(stdout, (uint32_t)x, 2), put(stdout, (uint32_t)y, 2), put(stdout, (uint32_t)wide, 2), put(stdout, (uint32_t)high, 2);
    for (int i = 0; i < wide * high; i++) put(stdout, pixels[i], 2);
  }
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

// A finger or a key.
static board_touch touch_of(const char *text) {
  static const char *const touches[] = {"down:", "move:", "up:"};
  const char *with = after(text, "key:");
  if (with) return (board_touch){0, 0, MCU_KEY, (uint32_t)strtoul(with, NULL, 10)};
  int x, y, what = 0;
  while (what < 3 && !(with = after(text, touches[what]))) what++;
  if (!with || sscanf(with, "%d,%d", &x, &y) != 2) wrong("not a step", text);
  return (board_touch){(int16_t)x, (int16_t)y, (uint8_t)what, 0};
}

// The next step of the standard input, or the end of the program.
static bool wait_live(board_touch *touch, uint32_t until) {
  char line[64];
  const char *with;
  fputc('W', stdout), put(stdout, until, 4), fflush(stdout);
  while (fgets(line, sizeof line, stdin)) {
    if (!(with = after(line, "at:"))) {
      *touch = touch_of(line);
      return true;
    }
    now = (uint32_t)strtoul(with, NULL, 10);
    if (until <= now) return false;
  }
  exit(0);
}

bool board_wait(board_touch *touch, uint32_t until) {
  static uint32_t rest; // ms that a `wait` still has
  static int turns;     // without any time passing
  if (until <= now) {
    if (++turns > 10000) wrong("the program never rests", "something in it is due at once, again and again");
    return false;
  }
  turns = 0;
  if (is_live) return wait_live(touch, until);
  for (; *step; step++) {
    const char *with;
    if ((with = after(*step, "picture:"))) {
      picture(with);
    } else if ((with = after(*step, "tree:"))) {
      FILE *f = file(with);
      list(f, 1, 0, 0, 0), finish(f, with); // the first node is the root
#ifdef IS_COUNTED
    } else if ((with = after(*step, "memory:"))) {
      FILE *f = file(with);
      fprintf(f, "%lu\n", (unsigned long)mcu_memory_most()), finish(f, with);
#endif
    } else if ((with = after(*step, "wait:"))) {
      if (!rest) rest = (uint32_t)strtoul(with, NULL, 10);
      if (until - now <= rest) {
        rest -= until - now, now = until;
        if (!rest) step++;
        return false;
      }
      now += rest, rest = 0;
    } else {
      *touch = touch_of(*step);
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
  is_live = argc == 4 && !strcmp(argv[3], "live");
#ifdef _WIN32
  if (is_live) _setmode(_fileno(stdout), _O_BINARY);
#endif
  mcu_run(width, height);
}
