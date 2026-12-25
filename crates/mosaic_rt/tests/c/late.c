// Pictures that are decoded later than a node should show them. Each has another size, so the width of the node says which one it shows.
#include <stdio.h>

#include "mosaic/program.h"
#include "../../../mosaic_c/runtime/tests/fake_scene.h"

extern uint32_t fake_pictures(void);
extern void fake_picture_comes(mos_image image, uint32_t side);
extern float fake_width(mos_node node);

enum { SLOT };
static const mos_prop image_props[] = {MOS_PROP_SLOT(MOS_P_SOURCE, SLOT)};
static mos_style image_style = {image_props, NULL, 1, 0, 1, 0};
static const mos_prop row_props[] = {MOS_PROP_EXTENT(MOS_P_HEIGHT, MOS_EXTENT_LENGTH, 20)};
static mos_style row_style = {row_props, NULL, 1, 0, 0, 0};
static mos_node node;

// A file that is another one for each number. The library decodes it on another thread, but nobody takes what that gives.
static mos_image file(uint8_t n) {
  const char *text = "<svg xmlns='http://www.w3.org/2000/svg' width='1' height='1'/>";
  mos_bytes bytes = mos_bytes_new(80);
  for (const char *c = text; *c; c++) mos_bytes_push(&bytes, (uint8_t)*c);
  for (int i = 0; i <= n; i++) mos_bytes_push(&bytes, ' ');
  mos_image image = mos_image_bytes(bytes);
  mos_bytes_drop(bytes);
  return image;
}

static void say(const char *what) { fake_layout(), printf("%s: %g wide, %u pictures\n", what, (double)fake_width(node), fake_pictures()); }
static void show(mos_image image) { mos_set_image(node, MOS_AT_SLOT(0, SLOT), image); }

static const mos_theme themes[] = {{"Base", false, NULL}};
static const mos_app app = {.interface = MOS_INTERFACE, .id = "late", .name = "late", .title = "late", .version = "1", .themes = themes, .theme_count = 1};

int main(void) {
  setvbuf(stdout, NULL, _IONBF, 0); // in order with what the library writes
  mos_start(&app);
  mos_node row = mos_node_new(fake_window(), 0, MOS_NODE_ROW, &row_style);
  node = mos_node_new(row, 0, MOS_NODE_IMAGE, &image_style);
  mos_image all[8];
  for (uint8_t n = 0; n < 8; n++) all[n] = file(n);

  show(all[0]), say("the first one is wanted");
  fake_picture_comes(all[0], 10), say("it is there");
  show(all[1]), say("another one is wanted");
  fake_picture_comes(all[1], 11), say("it is there");

  // A new one in every frame, and each comes when it isn't wanted any more.
  show(all[2]), say("the next one");
  show(all[3]), say("and the next one");
  fake_picture_comes(all[2], 12), say("the one before comes");
  show(all[4]), say("and the next one");
  fake_picture_comes(all[3], 13), say("the one before comes");
  show(all[5]), say("and the next one");
  fake_picture_comes(all[5], 15), say("this one comes first");
  fake_picture_comes(all[4], 14), say("the one before comes too late");

  show(all[6]), say("one that can't be shown");
  fake_picture_comes(all[6], 0), say("that is known now");
  show(all[5]), say("one from before");
  show(all[6]), say("again the one that can't be shown");

  // One that nobody has any more is still shown until the next one comes, and is forgotten.
  show(all[5]), say("one from before");
  show(all[7]);
  for (int n = 0; n < 7; n++) mos_image_drop(all[n]);
  say("only the next one is left");
  fake_picture_comes(all[7], 17), mos_image_drop(all[7]), say("it is there");
  mos_node_remove(node), fake_layout(), printf("the node is gone: %u pictures\n", fake_pictures());
  return 0;
}
