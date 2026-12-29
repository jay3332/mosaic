// Stands for a graphics driver: opening it takes long, and it has an exit handler of its own, as real ones do. It never touches a card.
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>

static volatile int is_over;
static void say(const char *text) { ssize_t n = write(2, text, strlen(text)); (void)n; }
static void over(void) { is_over = 1; say("driver: closed\n"); }

void *vkGetInstanceProcAddr(void *instance, const char *name) {
  (void)instance, (void)name;
  static int is_open;
  if (is_open) return NULL;
  is_open = 1;
  atexit(over);
  say("driver: opening\n");
  for (int i = 0; i < 200; i++) {
    nanosleep(&(struct timespec){0, 10000000}, NULL);
    if (is_over) {
      say("driver: used after its end\n");
      _exit(99);
    }
  }
  say("driver: open\n");
  return NULL;
}
