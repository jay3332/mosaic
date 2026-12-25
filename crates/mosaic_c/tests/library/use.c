// A program in C with a library that is written in Mosaic. What it prints is compared with music.txt.
#include <math.h>
#include <stdio.h>
#include <string.h>

#include "music.h"

static int wrong;
#define CHECK(what) ((what) ? (void)0 : (void)(wrong++, printf("line %d: this isn't so: %s\n", __LINE__, #what)))

static void press(mosaic_view *view) { CHECK(mosaic_key(view, "enter")); }

static track_row *second;

static void played(void *context) {
  int *times = context;
  printf("played %d\n", ++*times);
  // Everything that is called here happens after this function.
  if (*times == 2) {
    CHECK(track_row_set_volume(second, 7));
    CHECK(mosaic_update() == 0);
    puts("still in it");
  }
  if (*times == 3) track_row_free(second), second = NULL;
}

static void rated(void *context, int32_t stars, const char *why, music_place at) {
  printf("%s: %d for %s at %g, %g in %s\n", (const char *)context, stars, why, at.x, at.y, at.name);
}

static void functions(void) {
  CHECK(!strcmp(music_twice("ab"), "abab"));
  double places[] = {1, 2, 6};
  CHECK(music_middle(places, 3) == 3);
  CHECK(isnan(music_middle(NULL, 0)));
  music_place place = music_moved((music_place){1, 2, "h\xC3\xA9re"}, 0.5);
  CHECK(place.x == 1.5 && place.y == 2 && !strcmp(place.name, "h\xC3\xA9re!"));
  CHECK(music_half(100) == 50);
  CHECK(!strcmp(music_shown(0xE9, "x"), "\xC3\xA9x"));
  CHECK(music_shown('a', NULL) == NULL);
}

static void properties(track_row *row) {
  CHECK(!track_row_set_title(row, NULL));
  CHECK(!track_row_set_title(row, "\xFF"));
  CHECK(!track_row_set_volume(row, 101));
  CHECK(!track_row_set_points(row, NULL, 2));
  CHECK(!track_row_set_place(row, (music_place){0, 0, NULL}));
}

static void instance(void) {
  int times = 0;
  second = track_row_new();
  mosaic_view *view = track_row_view(second);
  properties(second);
  mosaic_update();
  CHECK(!mosaic_frame(view) && !mosaic_pixels(view, NULL, NULL)); // it has no title yet
  puts("before the title");
  CHECK(track_row_set_title(second, "A") && track_row_set_title(second, "B"));
  track_row_on_play_all(second, played, &times);
  mosaic_update();

  properties(second);
  mosaic_update();
  CHECK(track_row_set_volume(second, 10) && track_row_set_volume(second, 20));
  puts("nothing yet");
  mosaic_update();

  mosaic_resize(view, 300, 200, 2);
  CHECK(mosaic_frame(view));
  CHECK(!mosaic_frame(view));
  CHECK(mosaic_next_frame(view) == INFINITY);
  uint32_t width = 0, height = 0;
  const uint8_t *pixels = mosaic_pixels(view, &width, &height);
  CHECK(pixels && width == 600 && height == 400);
  size_t dark = 0;
  for (size_t i = 0; i < (size_t)width * height; i++) dark += pixels[i * 4] < 100;
  CHECK(dark > 500); // letters
  double points[] = {1, 2};
  CHECK(track_row_set_points(second, points, 2) && track_row_set_note(second, "a note"));
  CHECK(mosaic_next_frame(view) == 0 && mosaic_frame(view));

  mosaic_focus(view, true);
  CHECK(mosaic_key(view, "tab"));
  press(view);
  press(view);
  CHECK(mosaic_key(view, "tab"));
  track_row_on_rate(second, rated, "rated");
  CHECK(track_row_set_place(second, (music_place){1.5, -2, "Rome"}));
  press(view);
  track_row_on_rate(second, NULL, NULL);
  press(view);
  CHECK(mosaic_key(view, "shift+tab"));
  press(view);
  CHECK(second == NULL && times == 3);
}

static void several(void) {
  track_row *rows[3];
  for (int i = 0; i < 3; i++) {
    char title[] = "row 0";
    title[4] = (char)('0' + i);
    rows[i] = track_row_new();
    CHECK(track_row_set_title(rows[i], title));
  }
  track_row *never = track_row_new();
  CHECK(track_row_set_note(never, "nobody sees it"));
  empty *nothing = empty_new();
  mosaic_update();
  CHECK(mosaic_frame(empty_view(nothing)));
  track_row_free(rows[1]);
  track_row_free(never);
  track_row_free(NULL);
  mosaic_update();
  mosaic_end();
  CHECK(!mosaic_frame(empty_view(nothing)));
  track_row_free(rows[0]);
  track_row_free(rows[2]);
  empty_free(nothing);
}

int main(void) {
  setvbuf(stdout, NULL, _IONBF, 0); // the library writes to the same place
  mosaic_set_time(0);
  functions();
  instance();
  for (int i = 0; i < 2; i++) several();
  if (!wrong) puts("done");
  return wrong != 0;
}
