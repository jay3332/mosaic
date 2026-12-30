// Pictures that only nodes have: how many the library knows after each step.
#include <stdio.h>

#include "mosaic/program.h"
#include "../../../mosaic_c/runtime/tests/fake_scene.h"

extern uint32_t fake_pictures(void);

enum { SLOT };
static const mos_prop image_props[] = {MOS_PROP_SLOT(MOS_P_SOURCE, SLOT)};
static mos_style image_style = {image_props, NULL, 1, 0, 1, 0};
static const mos_prop leaving_props[] = {MOS_PROP_SLOT(MOS_P_BACKGROUND, SLOT)};
static mos_style box_style = {leaving_props, NULL, 1, 0, 1, 0};
static const mos_prop canvas_props[] = {MOS_PROP_EXTENT(MOS_P_WIDTH, MOS_EXTENT_LENGTH, 20), MOS_PROP_EXTENT(MOS_P_HEIGHT, MOS_EXTENT_LENGTH, 20)};
static mos_style canvas_style = {canvas_props, NULL, 2, 0, 0, 0};

static mos_image made(uint8_t n) {
  mos_bytes pixel = mos_bytes_new(4);
  for (int i = 0; i < 4; i++) mos_bytes_push(&pixel, i < 3 ? n : 255);
  mos_image image = mos_image_pixels(pixel, 1);
  mos_bytes_drop(pixel);
  return image;
}

static void say(const char *what) { fake_layout(), printf("%s: %u\n", what, fake_pictures()); }

// As a program does it: the picture is made, given and dropped.
static void show(mos_node node, uint8_t n) {
  mos_image image = made(n);
  mos_set_image(node, MOS_AT_SLOT(0, SLOT), image);
  mos_image_drop(image);
}
static void fill(mos_node node, uint8_t n) {
  mos_paint paint = {.tag = MOS_PAINT_PICTURE, .as.picture = made(n)};
  mos_set_paint(node, MOS_AT_SLOT(0, SLOT), &paint);
  mos_image_drop(paint.as.picture);
}

static uint8_t drawn = 5;
static void draw(void *cx, mos_canvas *canvas, mos_size size) {
  MOS_UNUSED(cx), MOS_UNUSED(size);
  if (!drawn) return;
  mos_image image = made(drawn);
  if (drawn == 6) {
    static struct { mos_list head; mos_sprite items[2]; } list = {{1, 2, 2, 0}, {{.rect = {0, 0, 10, 20}, .opacity = 1}, {.rect = {10, 0, 10, 20}, .part = {{0, 0, 1, 1}, true}, .opacity = 1}}};
    mos_canvas_sprites(canvas, image, (mos_sprites)&list, false);
  } else {
    mos_canvas_image(canvas, image, &(mos_rect){0, 0, 20, 20});
  }
  mos_image_drop(image);
}

static const mos_theme themes[] = {{"Base", false, 0, NULL}};
static const mos_app app = {.interface = MOS_INTERFACE, .id = "pictures", .name = "pictures", .title = "pictures", .version = "1", .themes = themes, .theme_count = 1};

int main(void) {
  setvbuf(stdout, NULL, _IONBF, 0); // in order with what the library writes
  mos_start(&app);
  mos_node root = fake_window();
  say("nothing");
  mos_node a = mos_node_new(root, 0, MOS_NODE_IMAGE, &image_style), b = mos_node_new(root, 0, MOS_NODE_BOX, &box_style);
  show(a, 1), fill(b, 2), say("two nodes");
  fill(b, 1), say("both the same");
  show(a, 1), say("again the same");
  show(a, 3), say("another one");
  mos_image kept = made(4);
  mos_set_image(a, MOS_AT_SLOT(0, SLOT), kept), say("one that the program has too");
  mos_set_image(a, MOS_AT_SLOT(0, SLOT), NULL), say("only the program has it");
  mos_image_drop(kept), say("nobody has it");
  mos_set_unset(b, MOS_AT_SLOT(0, SLOT)), say("no background");
  fill(b, 2), mos_node_remove(b), say("the node is gone");
  mos_node c = mos_node_new(root, 0, MOS_NODE_CANVAS, &canvas_style);
  mos_node_draw(c, draw, NULL), say("a drawing");
  drawn = 6, mos_node_redraw(c), say("another drawing");
  drawn = 0, mos_node_redraw(c), say("an empty drawing");
  drawn = 7, mos_node_redraw(c), say("a drawing again");
  mos_node_remove(c), say("the drawing is gone");
  mos_image_drop(made(8)), say("one that nobody showed");
  return 0;
}
