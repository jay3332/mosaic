// A program in C with a library that is written in Mosaic. What it prints is compared with music.txt.
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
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

static void looked(void *context, const char *text) {
  // The program is in the middle of something, so nothing can be asked of the scene, and nothing breaks.
  mosaic_view *view = *(mosaic_view **)context;
  mosaic_tree tree;
  float width = 1, height = 1;
  mosaic_natural(view, &width, &height);
  CHECK(width == 0 && height == 0 && !mosaic_access(view, &tree) && tree.count >= 4);
  // What it is given comes afterwards, in this order.
  CHECK(mosaic_text_field(view, NULL) && !mosaic_frame(view) && mosaic_update() == 0);
  CHECK(mosaic_select(view, 0, 5) && mosaic_type(view, "later") && mosaic_key(view, "tab"));
  printf("looks for %s\n", text);
}

static const mosaic_item *item_with(const mosaic_tree *tree, const char *role) {
  for (size_t i = 0; i < tree->count; i++)
    if (!strcmp(tree->items[i].role, role)) return &tree->items[i];
  printf("there is no %s\n", role);
  exit(1);
}

// The keyboard goes in and out, an input method writes, and assistive technology reads and presses.
static void finding(void) {
  finder *it = finder_new();
  mosaic_view *view = finder_view(it);
  finder_on_look(it, looked, &view);
  float width = 1, height = 1;
  mosaic_natural(view, &width, &height);
  CHECK(width == 0 && height == 0);
  mosaic_resize(view, 400, 300, 1);
  CHECK(mosaic_frame(view));
  mosaic_natural(view, &width, &height);
  CHECK(width == 216 && height > 60 && height < 300);

  // Only the field can have the focus.
  mosaic_focus(view, true);
  mosaic_field field;
  CHECK(!mosaic_text_field(view, &field));
  CHECK(mosaic_key(view, "tab") && mosaic_frame(view));
  CHECK(mosaic_text_field(view, &field) && mosaic_text_field(view, NULL));
  CHECK(!mosaic_key(view, "tab") && mosaic_frame(view) && !mosaic_text_field(view, NULL));
  CHECK(mosaic_key(view, "shift+tab") && mosaic_frame(view) && mosaic_text_field(view, &field));
  CHECK(!strcmp(field.kind, "search") && !*field.text && !field.multiline);
  // Nothing in it has a use for these.
  CHECK(!mosaic_key(view, "f5") && !mosaic_key(view, "control+f12") && !mosaic_key(view, "menu"));

  mosaic_compose(view, "n", 1, 1);
  mosaic_frame(view);
  CHECK(mosaic_text_field(view, &field) && !*field.text);
  mosaic_type(view, "na\xC3\xAFve");
  mosaic_frame(view);
  CHECK(mosaic_text_field(view, &field) && !strcmp(field.text, "na\xC3\xAFve") && field.from == 5 && field.to == 5);
  CHECK(field.height > 5 && field.x > 10);
  mosaic_replace(view, 2, 3, "i");
  mosaic_select(view, 0, 2);
  mosaic_frame(view);
  CHECK(mosaic_text_field(view, &field) && !strcmp(field.text, "naive") && field.from == 0 && field.to == 2);

  mosaic_tree tree;
  CHECK(mosaic_access(view, &tree) && tree.count >= 4 && !tree.items[0].parent);
  CHECK(!mosaic_access(view, &tree) && tree.count >= 4 && !tree.said);
  const mosaic_item *text = item_with(&tree, "search_field"), *loud = item_with(&tree, "slider");
  CHECK(!strcmp(text->label, "Song") && !strcmp(text->value, "naive") && !strcmp(text->kind, "search"));
  CHECK(tree.focus == text->id && text->from == 0 && text->to == 2 && !text->has_range);
  CHECK(loud->has_range && loud->now == 3 && loud->max == 10 && loud->width == 200 && loud->checked == -1);
  uint64_t button = item_with(&tree, "button")->id, song = text->id;
  CHECK(item_with(&tree, "button")->actions & MOSAIC_PRESS);
  CHECK(mosaic_assist(view, button, MOSAIC_PRESS, NULL));
  // What `looked` did has happened by now: another text, and Tab went on to the button.
  mosaic_frame(view);
  CHECK(mosaic_access(view, &tree) && !strcmp(item_with(&tree, "search_field")->value, "later") && tree.focus == button);
  // From outside it goes in at an end again.
  mosaic_blur(view);
  CHECK(mosaic_frame(view) && !mosaic_text_field(view, NULL));
  CHECK(mosaic_key(view, "tab") && mosaic_frame(view) && mosaic_text_field(view, NULL));
  CHECK(!mosaic_assist(view, song, MOSAIC_SET_TEXT, NULL) && !mosaic_assist(view, 0, MOSAIC_PRESS, NULL));
  CHECK(!mosaic_assist(view, button, 3, NULL));
  CHECK(mosaic_assist(view, song, MOSAIC_SET_TEXT, ""));
  mosaic_frame(view);
  CHECK(mosaic_access(view, &tree) && item_with(&tree, "button")->disabled && !*item_with(&tree, "search_field")->value);
  CHECK(!mosaic_access(view, NULL));
  CHECK(mosaic_access(view, &tree));

  CHECK(!strcmp(mosaic_cursor(view), "arrow"));
  mosaic_pointer(view, MOSAIC_MOVE, 60, field.y + field.height / 2, MOSAIC_MOUSE, 0, MOSAIC_PRIMARY, 0);
  CHECK(!strcmp(mosaic_cursor(view), "text"));
  finder *late = finder_new();
  view = finder_view(late);
  CHECK(!mosaic_text_field(view, NULL) && !strcmp(mosaic_cursor(view), "arrow"));
  mosaic_frame(view);
  CHECK(mosaic_access(view, &tree) && tree.count >= 4);
  mosaic_end();
  mosaic_natural(view, &width, &height);
  CHECK(width == 0 && !mosaic_access(view, &tree) && !tree.count && !tree.said);
  CHECK(!mosaic_assist(view, button, MOSAIC_PRESS, NULL));
  finder_free(late);
  finder_free(it);
}

static void chosen(void *context, const char *const *names, size_t names_count, const music_place *places, size_t places_count, music_kind kind,
                   const music_kind *maybe, const int32_t *limit, const music_place *at, music_entry first) {
  (void)context;
  for (size_t i = 0; i < names_count; i++) printf("[%s]", names[i]);
  for (size_t i = 0; i < places_count; i++) printf("(%s %g %g)", places[i].name, places[i].x, places[i].y);
  printf(" %d %d %d %s %s %d %d\n", kind, maybe ? (int)*maybe : -1, limit ? *limit : -1, at ? at->name : "nowhere", first.name, first.kind,
         first.stars ? *first.stars : -1);
}

static void values(void) {
  CHECK(music_next(MUSIC_KIND_LIVE_SET) == MUSIC_KIND_TALK && music_next(MUSIC_KIND_TALK) == MUSIC_KIND_SONG);
  int32_t many = 40, too_many = 101;
  music_entry entries[] = {{"one", MUSIC_KIND_SONG, &many}, {"two", MUSIC_KIND_LIVE_SET, NULL}, {"three", MUSIC_KIND_TALK, &many}};
  CHECK(music_sum(entries, 3, &many) == 120 && music_sum(NULL, 0, NULL) == 0);
  const char *names[] = {"b", "a", "c"};
  CHECK(!strcmp(music_best(names, 3), "a") && !music_best(NULL, 0));

  shelf *it = shelf_new();
  mosaic_view *view = shelf_view(it);
  shelf_on_chosen(it, chosen, NULL);
  const char *wrong_names[] = {"b", NULL}, *broken[] = {"b", "\xFF"};
  CHECK(!shelf_set_names(it, wrong_names, 2) && !shelf_set_names(it, broken, 2) && !shelf_set_names(it, NULL, 1));
  CHECK(shelf_set_names(it, names, 3) && shelf_set_names(it, names, 2));
  mosaic_update();
  CHECK(mosaic_frame(view));
  mosaic_focus(view, true);
  CHECK(mosaic_key(view, "tab"));
  press(view);

  music_kind talk = MUSIC_KIND_TALK, none = (music_kind)3, kinds[] = {MUSIC_KIND_SONG, MUSIC_KIND_TALK};
  bool yes = true;
  music_place rome = {1.5, -2, "Rome"}, unknown = {0, 0, NULL};
  CHECK(!shelf_set_kind(it, none) && !shelf_set_maybe(it, &none) && !shelf_set_limit(it, &too_many) && !shelf_set_at(it, &unknown));
  kinds[0] = none;
  CHECK(!shelf_set_kinds(it, kinds, 2));
  kinds[0] = MUSIC_KIND_SONG;
  CHECK(!shelf_set_first(it, (music_entry){"x", MUSIC_KIND_SONG, &too_many}));
  music_entry late[] = {entries[0], {"x", MUSIC_KIND_SONG, &too_many}};
  CHECK(!shelf_set_entries(it, late, 2));
  CHECK(shelf_set_entries(it, entries, 3) && shelf_set_kinds(it, kinds, 2) && shelf_set_kind(it, talk) && shelf_set_maybe(it, &talk));
  CHECK(shelf_set_loud(it, &yes) && shelf_set_limit(it, &many) && shelf_set_at(it, &rome) && shelf_set_first(it, entries[0]));
  mosaic_update();
  press(view);
  CHECK(shelf_set_names(it, NULL, 0) && shelf_set_entries(it, NULL, 0) && shelf_set_maybe(it, NULL) && shelf_set_loud(it, NULL));
  CHECK(shelf_set_limit(it, NULL) && shelf_set_at(it, NULL) && shelf_set_first(it, entries[1]));
  mosaic_update();
  press(view);
  CHECK(shelf_set_names(it, names, 3) && shelf_set_entries(it, entries, 2) && shelf_set_at(it, &rome)); // nobody takes them
  shelf_free(it);
  mosaic_update();
}

// The process would end with the code 70 after this.
static void stopped(void *context, const char *code, const char *message) {
  CHECK(context == &wrong && !strcmp(code, "extern.argument") && strstr(message, "half"));
  puts("heard it");
  exit(wrong != 0);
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
  finding();
  values();
  for (int i = 0; i < 2; i++) several();
  if (!wrong) puts("done");
  mosaic_on_stop(stopped, &wrong);
  music_half(101);
  return 1;
}
