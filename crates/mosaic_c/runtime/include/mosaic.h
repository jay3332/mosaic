// The interface between a program and the runtime library: the scene, the platform, and what describes the program.
//
// Generated code calls the library with these functions, and the library calls the program through function pointers and through the
// few functions at the end. Everything runs on one thread. Unless a comment says otherwise, pointers and counted values that are passed are
// borrowed for the call, and what is returned belongs to the caller.
#ifndef MOSAIC_H
#define MOSAIC_H

// Compilers for C++ know `T x[]` at the end of a struct too, but say that it isn't in the standard.
#if defined(__cplusplus) && defined(__GNUC__)
#pragma GCC diagnostic push
#pragma GCC diagnostic ignored "-Wpedantic"
#endif

#include "mosaic/abi.h"
#include "mosaic/map.h"
#include "mosaic/str.h"

#ifdef __cplusplus
extern "C" {
#endif

#define MOS_INTERFACE 72 // changes whenever something here changes

// Types of the standard library that the scene and the platform understand ---------------------------------------------
// They have the representation that generated code gives to every struct and enum: fields in order; an enum with payloads is a
// `tag` with the number of the case, and a union `as`. Px, angles, ratios and times in ms are `double`.
// Generated code has types of its own for them, and reads one as the other. That is what `MOS_ALIASES` allows.

typedef uint32_t mos_color; // 0xRRGGBBAA

typedef struct MOS_ALIASES mos_point { double x, y; } mos_point;
typedef struct MOS_ALIASES mos_size { double width, height; } mos_size;
typedef struct MOS_ALIASES mos_rect { double x, y, width, height; } mos_rect;
typedef struct MOS_ALIASES mos_limits { double width, height; } mos_limits;

typedef struct MOS_ALIASES mos_extent {
  uint8_t tag; // MOS_EXTENT_…
  double value;
} mos_extent;
enum { MOS_EXTENT_AUTO, MOS_EXTENT_HUG, MOS_EXTENT_WEIGHT, MOS_EXTENT_LENGTH, MOS_EXTENT_PART };

typedef struct MOS_ALIASES mos_font {
  mos_str family;
  double size, line;
  int32_t weight;
  double tracking;
  bool italic, tabular, ligatures;
} mos_font;

// What `Font.measure` gives.
typedef struct MOS_ALIASES mos_text_size {
  double width, height;
  int32_t lines;
} mos_text_size;

typedef struct mos_image_data { uint32_t owners; } *mos_image; // the rest is up to the library
void mos_image_free(mos_image image);
MOS_INLINE mos_image mos_image_keep(mos_image image) {
  mos_keep(image);
  return image;
}
MOS_INLINE void mos_image_drop(mos_image image) {
  if (mos_left(image)) mos_image_free(image);
}
MOS_INLINE void mos_image_set(mos_image *slot, mos_image value) {
  mos_image old = *slot;
  *slot = value;
  mos_image_drop(old);
}
MOS_SOME(mos_image)
bool mos_image_eq(mos_image a, mos_image b); // from the same file or address, or the same bytes
uint32_t mos_image_hash(mos_image image); // never 0, which is a gap in a map

typedef struct MOS_ALIASES mos_stop_at { mos_color color; double at; } mos_stop_at; // `Stop`
typedef struct mos_stops_data *mos_stops;       // MOS_LIST(mos_stops, mos_stop_at, …)
typedef struct mos_paints_data *mos_paints;     // MOS_LIST(mos_paints, mos_paint, …)
typedef struct MOS_ALIASES mos_paint {
  uint8_t tag; // MOS_PAINT_…
  union {
    mos_color solid;
    struct { double angle; mos_stops stops; } linear;
    struct { double x, y, radius; mos_stops stops; } radial;
    struct { double x, y, angle; mos_stops stops; } conic;
    mos_paints layers;
    mos_image picture;
  } as;
} mos_paint;
enum { MOS_PAINT_SOLID, MOS_PAINT_LINEAR, MOS_PAINT_RADIAL, MOS_PAINT_CONIC, MOS_PAINT_LAYERS, MOS_PAINT_PICTURE };

typedef struct MOS_ALIASES mos_shadow_layer { double x, y, blur, spread; mos_color color; bool inset; } mos_shadow_layer;
typedef struct mos_shadow_layers_data *mos_shadow_layers; // MOS_LIST(mos_shadow_layers, mos_shadow_layer, …)
typedef struct MOS_ALIASES mos_shadow { mos_shadow_layers layers; } mos_shadow;

typedef struct MOS_ALIASES mos_motion {
  uint8_t tag; // MOS_MOTION_…
  union {
    struct { double duration, x1, y1, x2, y2, delay; } curve;
    struct { double stiffness, damping, mass, delay; } spring;
    struct { int32_t count; double duration, delay; } steps;
  } as;
} mos_motion;
enum { MOS_MOTION_INSTANT, MOS_MOTION_CURVE, MOS_MOTION_SPRING, MOS_MOTION_STEPS };
MOS_OPTIONAL(mos_opt_motion, mos_motion);
typedef struct MOS_ALIASES mos_motions { mos_opt_motion all, place, size, color, opacity; } mos_motions; // `Motions`; a part without one has that for `all`
MOS_OPTIONAL(mos_opt_motions, mos_motions);

typedef struct MOS_ALIASES mos_offset { double length, part; } mos_offset; // `Offset`; the part is one of the view's own size
typedef struct MOS_ALIASES mos_transition {
  double opacity;
  mos_offset offset_x, offset_y;
  double scale, rotate;
  bool collapse;
  mos_opt_motions motion; // parts without one, when there is none for `all`, have that of the theme
  double delay;
  uint8_t repeats; // MOS_REPEAT_…
  bool with_parent;
} mos_transition;

typedef struct mos_extents_data *mos_extents; // MOS_LIST(mos_extents, mos_extent, …)
typedef struct MOS_ALIASES mos_fit_tracks {
  double min;
  int32_t most; // 0 or less is no limit
} mos_fit_tracks;
typedef struct MOS_ALIASES mos_tracks {
  uint8_t tag; // MOS_TRACKS_…
  union { int32_t count; mos_fit_tracks fit; mos_extents list; } as; // `fit` for both FIT and FILL
} mos_tracks;
typedef struct mos_numbers { const float *at; uint32_t count; } mos_numbers; // all numbers in a value, for things in space
enum { MOS_TRACKS_COUNT, MOS_TRACKS_FIT, MOS_TRACKS_LIST, MOS_TRACKS_FILL };

typedef struct MOS_ALIASES mos_icon { mos_str name; double size; mos_str path; double stroke; uint8_t fill_rule; bool mirrored; } mos_icon; // `IconData`; the rule is 0 for nonzero and 1 for evenodd

typedef struct MOS_ALIASES mos_modifiers { bool shift, control, alt, meta; } mos_modifiers;
typedef struct MOS_ALIASES mos_pointer {
  mos_point position, window_position;
  mos_size view_size;
  uint8_t kind, button;
  double pressure;
  mos_modifiers modifiers;
  int32_t id, clicks;
} mos_pointer;
typedef struct MOS_ALIASES mos_drag {
  uint8_t phase;
  mos_point start, position, offset, delta, velocity;
  mos_size size;
  bool claimed;
} mos_drag;
typedef struct MOS_ALIASES mos_place { double x, y, z; } mos_place; // in space, as `float3`
typedef struct MOS_ALIASES mos_hit { mos_place at, scene_at, normal; mos_pointer pointer; } mos_hit;
typedef struct MOS_ALIASES mos_space_drag {
  mos_drag pointer;
  struct { mos_hit value; bool has; } over;
  mos_place began, taken, eye, way;
} mos_space_drag;
typedef struct MOS_ALIASES mos_seen { mos_size size; mos_place middle; double radius, height; bool in_scroll; } mos_seen;
typedef struct MOS_ALIASES mos_wheel { mos_point delta; mos_modifiers modifiers; mos_point position; } mos_wheel;
typedef struct MOS_ALIASES mos_key { uint8_t named; mos_str text; mos_modifiers modifiers; bool repeated, command; mos_str base; } mos_key;
enum {
  MOS_KEY_CHARACTER, MOS_KEY_ENTER, MOS_KEY_TAB, MOS_KEY_SPACE, MOS_KEY_ESCAPE, MOS_KEY_BACKSPACE, MOS_KEY_DELETE, MOS_KEY_UP, MOS_KEY_DOWN,
  MOS_KEY_LEFT, MOS_KEY_RIGHT, MOS_KEY_HOME, MOS_KEY_END, MOS_KEY_PAGE_UP, MOS_KEY_PAGE_DOWN, MOS_KEY_INSERT, MOS_KEY_MENU, MOS_KEY_F1,
  MOS_KEY_OTHER = MOS_KEY_F1 + 12,
};
typedef struct MOS_ALIASES mos_scroll_position { mos_point offset; mos_size viewport, content; uint8_t goal; mos_str name; uint8_t align; } mos_scroll_position;
typedef struct MOS_ALIASES mos_file { mos_str path, name; int64_t size; mos_opt_f64 changed; bool is_folder; } mos_file; // `changed` is in ms since 1970
typedef struct MOS_ALIASES mos_text_range { int32_t start, end; bool caret_first; } mos_text_range;
typedef struct MOS_ALIASES mos_pull { double distance; bool let_go; } mos_pull;
typedef struct MOS_ALIASES mos_drop_item {
  uint8_t tag; // MOS_DROP_…
  union { mos_str text; mos_file file; mos_bytes picture; } as;
} mos_drop_item;
enum { MOS_DROP_TEXT, MOS_DROP_FILE, MOS_DROP_PICTURE };

// Styles --------------------------------------------------------------------------------------------------------------
// Data that needs no work at the start. `mosaic_ir::style` says how attributes are divided into these.

// A property and where its value comes from. Also an entry of a theme, where `prop` has no meaning.
typedef struct mos_prop {
  uint8_t prop; // MOS_P_…
  uint8_t from; // MOS_CONST, …
  uint8_t tag;  // for extents: MOS_EXTENT_…. For a large `animate`: 1 if it is a mos_motions, and not a mos_motion
  uint8_t more; // 0
  union { float f32; int32_t i32; uint32_t u32; } as; // `bool`, enums and colors are u32, extents f32
} mos_prop;
enum {
  MOS_CONST,  // the value is in `as`. A paint is a color
  MOS_LARGE,  // `as.u32` is a place in mos_app.constants: a mos_str, or a pointer to a mos_font, mos_paint, …
  MOS_TOKEN,  // `as.u32` is a token of the current theme
  MOS_SLOT,   // `as.u32` is a slot of this layer, set with mos_set_…
};

#define MOS_PROP_F32(prop, x) {prop, MOS_CONST, 0, 0, {.f32 = (x)}}
#define MOS_PROP_I32(prop, x) {prop, MOS_CONST, 0, 0, {.i32 = (x)}}
#define MOS_PROP_U32(prop, x) {prop, MOS_CONST, 0, 0, {.u32 = (x)}} // bool, enums, colors
#define MOS_PROP_EXTENT(prop, tag, x) {prop, MOS_CONST, tag, 0, {.f32 = (x)}}
#define MOS_PROP_LARGE(prop, constant) {prop, MOS_LARGE, 0, 0, {.u32 = (constant)}}
#define MOS_PROP_MOTIONS(prop, constant) {prop, MOS_LARGE, 1, 0, {.u32 = (constant)}}
#define MOS_PROP_TOKEN(prop, token) {prop, MOS_TOKEN, 0, 0, {.u32 = (token)}}
#define MOS_PROP_LENGTH_TOKEN(prop, token) {prop, MOS_TOKEN, MOS_EXTENT_LENGTH, 0, {.u32 = (token)}}
#define MOS_PROP_SLOT(prop, slot) {prop, MOS_SLOT, 0, 0, {.u32 = (slot)}}

// Conditions, each followed by its parts: MOS_WHEN_ALL with count 2 is followed by two conditions.
typedef struct mos_cond {
  uint8_t what;  // MOS_WHEN_…
  uint8_t which; // interaction, slot, or how many parts
  float from, below;
} mos_cond;
enum {
  MOS_WHEN_INTERACTION, // MOS_IS_…
  MOS_WHEN_DARK, MOS_WHEN_REDUCED_MOTION,
  MOS_WHEN_SELF_WIDTH, MOS_WHEN_WINDOW_WIDTH, // from … up to, but not including, below
  MOS_WHEN_SLOT, MOS_WHEN_NOT, MOS_WHEN_ALL, MOS_WHEN_ANY,
  MOS_WHEN_CAN_HOVER,
};
typedef struct mos_rule {
  const mos_cond *cond;
  const mos_prop *props;
  uint16_t count;
} mos_rule;

typedef struct mos_style {
  const mos_prop *props; // in order of `prop`
  const mos_rule *rules; // later ones win
  uint16_t prop_count;
  uint8_t rule_count, slot_count;
  uint32_t id; // the library's own number for it, 0 until first used
} mos_style;

// The scene -----------------------------------------------------------------------------------------------------------

typedef uint32_t mos_node; // 0 is none. Numbers of removed nodes may be used again.

// To be called before a scene in space is made with `mos_node_new`. Only programs that call this have what paints it.
void mos_space_use(void);
// A new node inside `parent`, before the node `before` or at the end.
mos_node mos_node_new(mos_node parent, mos_node before, uint32_t kind, mos_style *style);
// Another style over those the node has. Gives the number of this layer: 0 is the style that the node was made with, and the next one 1.
uint32_t mos_node_layer(mos_node node, mos_style *style);
// Moves a node before another child of its parent, or to the end.
void mos_node_move(mos_node node, mos_node before);
// Takes a node and all inside away.
void mos_node_remove(mos_node node);

// Values of slots. `slot` is MOS_AT_SLOT(layer, slot) of the node's style. Setting what is already there does nothing.
#define MOS_AT_SLOT(layer, slot) ((uint32_t)(layer) << 8 | (slot))
void mos_set_f32(mos_node node, uint32_t slot, double value);
void mos_set_i32(mos_node node, uint32_t slot, int32_t value);
void mos_set_bool(mos_node node, uint32_t slot, bool value);
void mos_set_enum(mos_node node, uint32_t slot, uint32_t value);
void mos_set_color(mos_node node, uint32_t slot, mos_color value);
void mos_set_extent(mos_node node, uint32_t slot, mos_extent value);
void mos_set_token(mos_node node, uint32_t slot, uint32_t token); // the token's value, also after the theme changed
void mos_set_unset(mos_node node, uint32_t slot);                 // as if the property weren't there
void mos_set_str(mos_node node, uint32_t slot, mos_str given);    // takes the string over
void mos_set_font(mos_node node, uint32_t slot, const mos_font *value);
void mos_set_paint(mos_node node, uint32_t slot, const mos_paint *value);
void mos_set_shadow(mos_node node, uint32_t slot, const mos_shadow *value);
void mos_set_motion(mos_node node, uint32_t slot, const mos_motion *value);
void mos_set_motions(mos_node node, uint32_t slot, const mos_motions *value);
void mos_set_transition(mos_node node, uint32_t slot, const mos_transition *value);
void mos_set_tracks(mos_node node, uint32_t slot, const mos_tracks *value);
void mos_set_image(mos_node node, uint32_t slot, mos_image value); // null is none; the node is an owner of its own
void mos_set_icon(mos_node node, uint32_t slot, const mos_icon *value);
// Sets a slot to all numbers that mos_number and mos_number_color gave since the last call: for things in space.
void mos_set_numbers(mos_node node, uint32_t slot);
void mos_number(float value);
void mos_number_color(mos_color value); // red, green, blue and alpha from 0 to 1

// Handlers. The library calls `call` with what a node was made to listen with, and then mos_settle: that is a turn.
// `data` depends on the event: mos_pointer for clicks and pointers, bool for hover, mos_drag, mos_wheel, mos_key, mos_size for
// resize, mos_hit and mos_space_drag for clicks, pointers and drags of things in space, mos_seen for measure,
// mos_scroll_position, mos_pull, mos_drop_items for drop and paste, mos_str for change, mos_text_range for selection_change, and
// null for the rest. True means that a key or the wheel was used. Typing in a field with a selection is one turn with both, `change` last.
typedef struct mos_handler {
  uint32_t event; // MOS_ON_…
  bool (*call)(void *cx, const void *data);
} mos_handler;
typedef struct mos_drop_items_data *mos_drop_items; // MOS_LIST(mos_drop_items, mos_drop_item, …)
typedef struct mos_file_list_data *mos_file_list; // MOS_LIST(mos_file_list, mos_file, …)
void mos_node_on(mos_node node, const mos_handler *handlers, uint32_t count, void *cx); // can be called several times
// The same for a gesture, whose handlers hear every event before those that mos_node_on adds. Several gestures hear it in the order in which they came.
void mos_node_gesture(mos_node node, const mos_handler *handlers, uint32_t count, void *gesture);

// The node is the root of a component that asks for its width, its height or both: after a layout that changed one of those, mos_resized is called. A
// change of the other alone is no new size. Several can ask for the same node, each for something else, and are told in the order in which they did.
// `knows` is the size of the component if it had another root before, so that the size of this one is no first size for it, and null otherwise.
void mos_node_watch_size(mos_node node, void *cx, bool width, bool height, const mos_size *knows);

// The node is the root of a component that asks for `self.hovered`, `self.pressed` or `self.focused`: `wants` has the bit `1 << MOS_IS_…` of each. When
// one of them is different from what the component knows, mos_state_changed is called. `holds` are the bits that it takes for true: another root before
// this one had them. After the next layout it hears whether they hold for this one. Several can ask for the same node.
void mos_node_watch_state(mos_node node, void *cx, uint32_t wants, uint32_t holds);

// `focus.to` of this instance can find the node by its `id`: the instance has made it, or it is the root view of a component that the instance uses.
// Only needed when the node may have an `id`.
void mos_node_named(mos_node node, const void *instance);

// `claim()` in a gesture that the node has, given as the `cx` of its handlers: from now on what is pressed on the node belongs to it alone.
void mos_node_claim(mos_node node, const void *gesture);
// Whether a press that this gesture has claimed goes on. If so, `pointer_cancel` is about another one, and the gesture keeps what it knows.
bool mos_node_has_press(mos_node node, const void *gesture);

// `theme` in a view: a place in mos_app.themes for the node and everything in it, or MOS_NO_THEME for that of what is around it.
#define MOS_NO_THEME UINT32_MAX
void mos_node_theme(mos_node node, uint32_t theme);
// The same for what the use of a component gives its root, with the number of the layer that it adds there. The node's own theme lies on it.
void mos_node_theme_around(mos_node node, uint32_t layer, uint32_t theme);

// A Column with `lazy`: during layout the library calls `items` for those of its items that must exist, then mos_settle. They are in ranges `from` up
// to, but not including, `to`, in order: the ones near the visible part, and any others that have the focus, a press, a gesture or the start of a drag.
typedef struct mos_range {
  uint32_t from, to;
} mos_range;
void mos_node_lazy(mos_node node, void (*items)(void *cx, const mos_range *ranges, uint32_t count), void *cx);
// `taken` of the items were taken out at `at`, and `put` others put in their place.
void mos_node_splice(mos_node node, uint32_t at, uint32_t taken, uint32_t put);
// The views in it are now those of these items, in order. After mos_node_splice, once they are there.
void mos_node_exist(mos_node node, const uint32_t *items, uint32_t count);

// What views carry to other places, and what takes it. The library finds the views and the places, and asks the program for the values. Types are told
// apart by numbers, and 0 is none.
//
// `carry`: `bring` calls `to(with, value, hash)` with a pointer to the value and the hash of its key, and gives what that gives. It calls nothing for
// `none`. `what` is 0 as long as that is the value; when it changes, this is called again. `cx` is the frame that the value is from.
typedef bool mos_brought(void *with, const void *value, uint32_t hash);
typedef bool mos_bring(void *cx, mos_brought *to, void *with);
void mos_node_carry(mos_node node, int32_t what, mos_bring *bring, void *cx);
// `on drop`: `value` points to what was carried, and `before` to that of the item behind the new place, or is null. `what` is -1 for files and text from
// other programs, a mos_drop_items. With a condition, `call` says whether it holds, and does nothing else if it `asks`. Can be called several times.
typedef struct mos_take {
  int32_t what, before;
  bool is_asked;
  bool (*call)(void *cx, const void *value, const void *before, bool asks);
} mos_take;
void mos_node_takes(mos_node node, const mos_take *takes, uint32_t count, void *cx);
// A `for` whose views are children of the node, and whose items carry what goes between those of a target, always or maybe. `count` is that of its
// mos_each, by which mos_node_items_end finds it before it is taken away; the `for` is at `pos` of the frame `f`, and at `at` in the source.
typedef struct mos_places {
  int32_t what, before;
  bool is_sure;
} mos_places;
void mos_node_items(mos_node node, const uint32_t *count, void *f, uint32_t pos, const mos_places *places, uint32_t places_count, mos_at at);
void mos_node_items_end(const uint32_t *count);

// `draw`. Called while painting, and only looks at the program.
typedef struct mos_canvas mos_canvas;
void mos_node_draw(mos_node node, void (*paint)(void *cx, mos_canvas *canvas, mos_size size), void *cx);
void mos_node_redraw(mos_node node);
// `layout`. Called during layout, and only looks at the program.
typedef uint32_t mos_child;
MOS_LIST(mos_children, mos_child, mos_plain4)
void mos_node_arrange(mos_node node, mos_size (*arrange)(void *cx, mos_children children, mos_limits limits), void *cx);
void mos_node_rearrange(mos_node node);

// `Font.measure`: how much room a `Text` with these properties takes. Can be called at any time, also from `draw` and `layout`. The answer is
// another one after `fonts` of mos_surroundings has changed. Without a limit, `max_lines` is 0.
void mos_text_measure(mos_str text, const mos_font *font, mos_opt_f64 width, int32_t max_lines, mos_text_size *size);

typedef struct mos_paths_data *mos_path_commands; // MOS_LIST(…, mos_path_command, …)
typedef struct MOS_ALIASES mos_path_command { uint8_t tag; mos_point points[3]; } mos_path_command; // move, line, quad, cubic, close
typedef struct mos_doubles_data *mos_doubles; // List<px>
typedef struct MOS_ALIASES mos_stroke { double width; mos_color color; uint8_t cap, join; mos_doubles dash; double dash_offset; } mos_stroke;
MOS_OPTIONAL(mos_opt_rect, mos_rect);
typedef struct mos_sprites_data *mos_sprites; // MOS_LIST(…, mos_sprite, …)
typedef struct MOS_ALIASES mos_sprite { mos_rect rect; mos_opt_rect part; bool mirrored; double rotate, opacity; mos_color tint; } mos_sprite;
void mos_canvas_fill_rect(mos_canvas *c, const mos_rect *rect, const mos_paint *paint, double radius);
void mos_canvas_stroke_rect(mos_canvas *c, const mos_rect *rect, const mos_stroke *stroke, double radius);
void mos_canvas_fill_circle(mos_canvas *c, mos_point center, double radius, const mos_paint *paint);
void mos_canvas_stroke_circle(mos_canvas *c, mos_point center, double radius, const mos_stroke *stroke);
void mos_canvas_line(mos_canvas *c, mos_point from, mos_point to, const mos_stroke *stroke);
void mos_canvas_arc(mos_canvas *c, mos_point center, double radius, double start, double sweep, const mos_stroke *stroke);
void mos_canvas_fill_path(mos_canvas *c, mos_path_commands path, const mos_paint *paint, uint32_t fill_rule);
void mos_canvas_stroke_path(mos_canvas *c, mos_path_commands path, const mos_stroke *stroke);
void mos_canvas_text(mos_canvas *c, mos_str text, mos_point at, const mos_font *font, mos_color color, uint32_t align);
double mos_canvas_measure(mos_canvas *c, mos_str text, const mos_font *font);
void mos_canvas_image(mos_canvas *c, mos_image image, const mos_rect *rect);
void mos_canvas_sprites(mos_canvas *c, mos_image sheet, mos_sprites list, bool smooth); // the list is only lent
// `pixel`: all of a drawing, or of an effect, is what a function says. A graphics card runs the shader, and otherwise the library calls `color`,
// also after `paint` and on several threads at once.
typedef struct mos_sight mos_sight; // what is behind the drawing, and the pictures that it reads
typedef struct mos_shader_stop { const char *file, *message; uint32_t line; } mos_shader_stop; // `message` is that of a `panic`, or null
typedef struct mos_shader {
  mos_str vertex, fragment; // GLSL, null where only Metal is
  mos_str metal;            // null elsewhere
  // `stop` becomes 0, or the number of a place in `stops` times 8 and the reason, as in `mosaic_shader`. The color counts even then.
  mos_color (*color)(const float *numbers, const mos_sight *sight, mos_point at, mos_size size, uint32_t *stop);
  const mos_shader_stop *stops; // null in a finished program, which says nothing about them
  uint64_t key;                 // another one for every other shader
  uint32_t stop_count, numbers, pictures;
  bool is_effect;
} mos_shader;
void mos_canvas_pixels(mos_canvas *c, const mos_shader *shader, mos_size size, const float *numbers, const mos_image *pictures);
// `layer.at`, `image.at` and `image.value` in such a function. `picture` is a place in `pictures`.
mos_color mos_sight_behind(const mos_sight *sight, float x, float y);
mos_color mos_sight_picture(const mos_sight *sight, uint32_t picture, float x, float y, bool is_smooth);
float mos_sight_value(const mos_sight *sight, uint32_t picture, float x, float y, bool is_smooth);
void mos_canvas_save(mos_canvas *c);
void mos_canvas_restore(mos_canvas *c);
void mos_canvas_translate(mos_canvas *c, mos_point by);
void mos_canvas_rotate(mos_canvas *c, double degrees);
void mos_canvas_scale(mos_canvas *c, double by);
void mos_canvas_clip_rect(mos_canvas *c, const mos_rect *rect, double radius);
void mos_canvas_clip_path(mos_canvas *c, mos_path_commands path, uint32_t fill_rule);
void mos_child_place(mos_child child, double x, double y, mos_opt_f64 width, mos_opt_f64 height);
mos_size mos_child_measure(mos_child child, mos_opt_f64 width);
mos_size mos_child_size(mos_child child);
double mos_child_natural_width(mos_child child);

// The platform --------------------------------------------------------------------------------------------------------
// Functions with a `mos_op` take time: the library calls mos_finished with the result later, never before it returns.
// After mos_op_dropped it must not.

typedef struct mos_task mos_op;
void mos_op_dropped(mos_op *op);

double mos_time(void);                         // ms since some moment; never goes back, and stands still during a turn. For timers
double mos_clock_now(void);                    // ms since 1970, when the turn began
double mos_clock_utc_offset(double at);        // ms
void mos_next_turn(mos_op *op);                // nothing: as soon as this turn is over
void mos_clock_frame(mos_op *op);              // result: double, ms from now to that frame
double mos_random_float(void);                 // 0 up to 1
mos_str mos_random_fresh(int32_t bytes);       // a secret of so many random bytes, in the signs of an address. Stops if there are none
mos_str mos_storage_get(mos_str key);          // null is none
void mos_storage_set(mos_str key, mos_str value);
void mos_storage_remove(mos_str key);
void mos_storage_changed(mos_op *op, mos_str key); // nothing: by somebody else
void mos_clipboard_read_text(mos_op *op);      // result: mos_str, null is none
void mos_clipboard_write_text(mos_op *op, mos_str text); // bool
void mos_clipboard_read_picture(mos_op *op);   // mos_bytes, null is none
void mos_clipboard_write_picture(mos_op *op, mos_bytes data); // bool
void mos_takes_paste(void); // a view with `on paste` is there: files and pictures are pasted from now on, and not only text
// These are for the window that `inside` is in, the root of the calling component, or 0 for the first one that is open.
void mos_window_set_title(mos_node inside, mos_str title);
bool mos_window_announce(mos_node inside, mos_str text, bool urgent); // whether a screen reader can be told here
bool mos_window_of_app(int32_t number); // opens that window of the app or brings it to the front, unless there is only one window here
void mos_window_close(mos_node inside);
void mos_window_closing(mos_op *op, mos_node inside); // nothing: somebody wants to close it, and it stays open. Then mos_window_close closes it
void mos_window_keep_awake(mos_op *op, mos_node inside); // the case of `NotAwake`. The screen stays on as long as this waits
void mos_window_menu_choice(mos_op *op, mos_str menus, mos_node inside); // mos_str: the number of what was chosen, null where there is no bar
void mos_window_set_full_screen(mos_op *op, bool on, mos_node inside); // bool: whether it is so now
void mos_window_open_url(mos_str url);
void mos_haptics_tap(uint8_t tap); // a case of `Tap`
void mos_speech_utter(mos_op *op, mos_str text, mos_str language); // the case of `Spoken`, at the end. Nobody hears more once it is dropped
// Looks inside this node, the root of the calling instance, for the first one with this `id` among those given to mos_node_named with the instance. 0 is
// the whole window, and null means every node.
void mos_focus_to(mos_node inside, const void *instance, mos_str id);
// If the call before finds nothing, this is asked: the component around that one.
void mos_focus_or(mos_node inside, const void *instance);
// Gives it back to what had it last outside of this node, the root of the calling instance, if that is still there.
void mos_focus_back(mos_node inside);
void mos_focus_clear(void);
mos_str mos_system_platform(void);
mos_str mos_system_language(void);
bool mos_page_is_on_apple(void);
void mos_print(mos_str line);

// The command line: the intrinsics of std/core/cli.mos. Only programs of mos_main_line have one. For others there are no arguments and no input, and
// what they write goes where mos_print goes.
mos_strs mos_cli_given(void);                // the name that the program was called by, and its arguments
bool mos_cli_fact(uint8_t about);
void mos_cli_put(mos_str text, bool is_complaint);
void mos_cli_chunk(mos_op *op);              // result: mos_str, null is the end
void mos_cli_screen(mos_op *op);             // result: bool. Shows the second window of the app below the prompt until mos_cli_leave
void mos_cli_leave(void);
void mos_cli_finish(int32_t code);           // ends the program when the turn is over

// Texts in the language of somebody: the intrinsics of std/core/locale.mos and dates.mos. `languages` is a text of the program with the tables
// that its functions read, as `Languages::read` of mosaic_locale takes it. A static text, which these functions keep.
mos_str mos_locale_here(mos_str languages); // the tag of the locale that somebody has set in the system
mos_str mos_locale_tag(mos_str wanted, mos_str languages);
mos_str mos_locale_name(mos_str tag, mos_str languages);
bool mos_locale_right_to_left(mos_str tag, mos_str languages);
bool mos_locale_has_24_hours(mos_str tag, mos_str languages);
int32_t mos_locale_first_weekday(mos_str tag, mos_str languages);
bool mos_locale_is_weekend(int32_t weekday, mos_str tag, mos_str languages);
mos_str mos_decimal(double value, int32_t digits);
int32_t mos_money_digits(mos_str currency);
double mos_zone_offset(mos_str zone, double at); // ms, as mos_clock_utc_offset for a place such as `Europe/Vienna`. NAN if the system doesn't know it
mos_str mos_number_text(mos_str number, mos_str tag, mos_str languages);
mos_str mos_percent_text(mos_str part, mos_str tag, mos_str languages);
mos_str mos_compact_text(mos_str number, mos_str tag, mos_str languages);
mos_str mos_money_text(mos_str number, mos_str currency, mos_str tag, mos_str languages);
mos_str mos_unit_text(mos_str number, mos_str unit, int32_t length, mos_str tag, mos_str languages);
mos_str mos_duration_text(double ms, int32_t units, int32_t length, mos_str tag, mos_str languages);
mos_str mos_list_text(mos_strs items, bool is_or, mos_str tag, mos_str languages);
mos_str mos_read_number(mos_str text, mos_str tag, mos_str languages); // null is none
mos_str mos_date_text(int32_t year, int32_t month, int32_t day, int32_t style, mos_str tag, mos_str languages);
mos_str mos_dates_text(int32_t year, int32_t month, int32_t day, int32_t to_year, int32_t to_month, int32_t to_day, int32_t style, mos_str tag, mos_str languages);
mos_str mos_time_text(int32_t hour, int32_t minute, int32_t second, bool seconds, mos_str tag, mos_str languages);
mos_str mos_times_text(int32_t hour, int32_t minute, int32_t to_hour, int32_t to_minute, mos_str tag, mos_str languages);
mos_str mos_moment_text(int32_t year, int32_t month, int32_t day, int32_t hour, int32_t minute, int32_t style, mos_str tag, mos_str languages);
mos_str mos_weekday_text(int32_t weekday, int32_t length, mos_str tag, mos_str languages);
mos_str mos_month_text(int32_t month, int32_t length, mos_str tag, mos_str languages);
mos_str mos_ago_text(double seconds, int32_t year, int32_t month, int32_t day, int32_t now_year, int32_t now_month, int32_t now_day, int32_t length, mos_str tag, mos_str languages);
mos_str mos_days_ago_text(int32_t year, int32_t month, int32_t day, int32_t now_year, int32_t now_month, int32_t now_day, int32_t length, mos_str tag, mos_str languages);

mos_image mos_image_url(mos_str address);
mos_image mos_image_bytes(mos_bytes data);
mos_str mos_about_model(mos_bytes data); // what is in the file of a model, as JSON
mos_image mos_image_pixels(mos_bytes data, int32_t width); // red, green, blue and alpha of each, not multiplied
mos_image mos_image_values(const mos_list *data, int32_t width); // of `float`: one number for each
mos_image mos_image_still(double width, double height); // gray, or one clear pixel for 0

MOS_MAP(mos_dict, mos_str, mos_str, MOS_STR_HASH, MOS_STR_SAME, MOS_KEEP, MOS_STR_DROP, MOS_KEEP, MOS_STR_DROP) // Map<string, string>
typedef struct MOS_ALIASES mos_request { mos_str url; uint8_t method; mos_dict headers; mos_bytes body; double timeout; bool redirects; int32_t most; } mos_request;
typedef struct MOS_ALIASES mos_response { int32_t status; mos_dict headers; mos_bytes body; mos_str url; double took; } mos_response; // with any status; 0 is a redirect that a page isn't told more about
typedef struct MOS_ALIASES mos_http_error {
  uint8_t tag; // offline, timeout, failed as 3. `status` is only for the program
  union { struct { int32_t code; mos_str body; } status; mos_str failed; } as;
} mos_http_error;
typedef struct MOS_ALIASES mos_http_result { uint8_t tag; union { mos_response ok; mos_http_error error; } as; } mos_http_result;
void mos_http_send(mos_op *op, const mos_request *request); // result: mos_http_result

// Answers that come in parts, each with a number that `mos_http_line` gives. `mos_http_close` ends one, also while something of it is waited for.
typedef struct MOS_ALIASES mos_http_part { uint8_t tag; union { mos_bytes ok; mos_http_error error; } as; } mos_http_part;
int32_t mos_http_line(void);
void mos_http_open(mos_op *op, int32_t line, const mos_request *request); // mos_http_result, without a body. `timeout` is that of the silence
bool mos_http_is_there(int32_t line);                                     // from `mos_http_open` to `mos_http_close`
void mos_http_hear(mos_op *op, int32_t line, double timeout);             // mos_http_part: the next bytes, or none at the end
void mos_http_close(int32_t line);
// A port of this computer for a path, where a browser sees the text in this language. 0 if that can't be.
int32_t mos_door_open(mos_str path, mos_str language, mos_str text);
void mos_door_hear(mos_op *op, int32_t port);                            // mos_str: the next place, null once the port is closed
void mos_door_close(int32_t port);
int32_t mos_http_left(int32_t line); // how many bytes of the request's body have left

// The place of the device. The first asks the person if nobody has yet: 0 is yes, 1 refused, 2 unsupported, 3 unavailable. `reason` is for Android.
void mos_location_allowed(mos_op *op, bool is_exact, mos_str reason); // int32_t
typedef struct MOS_ALIASES mos_located {
  int32_t what; // 0 for a place, or as above
  double latitude, longitude, accuracy, at;
} mos_located;
void mos_location_measured(mos_op *op, bool is_exact, double since); // mos_located: the first one after `since`, in ms since 1970

// Connections of sockets. The program gives each a number of its own.
typedef struct MOS_ALIASES mos_socket_news {
  uint8_t what; // open, offline, refused, failed, impossible, text, bytes, closed
  int32_t code;
  mos_str text;
  mos_bytes data;
} mos_socket_news;
void mos_socket_open(mos_op *op, int32_t line, mos_str url, mos_strs protocols); // mos_socket_news
void mos_socket_receive(mos_op *op, int32_t line);                               // mos_socket_news
void mos_socket_send(mos_op *op, int32_t line, mos_str text);                    // nothing, when it has left
void mos_socket_send_bytes(mos_op *op, int32_t line, mos_bytes data);            // nothing, when it has left
void mos_socket_close(int32_t line);
void mos_socket_online(mos_op *op); // nothing, when the network is back

// Players of recordings, and short sounds. The program gives a number to each of them, and to each recording that a player gets.
typedef struct MOS_ALIASES mos_tape_news {
  uint8_t what; // `What` of the library
  int32_t number;
  double place, width, height;
  mos_str text;
} mos_tape_news;
bool mos_tape_has_volume(void);
void mos_tape_load(int32_t line, int32_t number, mos_str address, double place, bool runs);
void mos_tape_follow(int32_t line, int32_t number, mos_str address);
void mos_tape_run(int32_t line, bool runs);
void mos_tape_move(int32_t line, double place);
void mos_tape_adjust(int32_t line, double volume, double speed);
void mos_tape_close(int32_t line);
void mos_tape_next(mos_op *op, int32_t line);  // mos_tape_news
void mos_tape_place(mos_op *op, int32_t line); // double
void mos_tape_begin(int32_t sound, mos_str address, double volume, double speed, double side, double moment);
void mos_tape_end(int32_t sound, double fade);
void mos_tape_loudness(double volume);
void mos_tape_hold(mos_str address, mos_bytes data); // what the next call with this address means
void mos_tape_show(int32_t line, mos_str title, mos_str by, mos_str album, mos_image cover, double length, double place, double speed, bool runs, bool has_next); // `cover` can be null
void mos_tape_show_nothing(int32_t line);
void mos_tape_films(void);                // before the first call: players get pictures too
mos_image mos_tape_picture(int32_t line); // stays the same while what it shows changes

// Recordings with the microphone. The program gives a number to each.
typedef struct MOS_ALIASES mos_heard {
  uint8_t what; // `Sense` of the library
  double level, place;
  mos_bytes data;
  mos_str text;
} mos_heard;
void mos_microphone_open(int32_t number, double at_most, mos_str reason); // `reason` is empty where the system shows it
void mos_microphone_close(int32_t number, bool keep);
void mos_microphone_news(mos_op *op, int32_t number); // mos_heard

// The camera. The program gives a number to each time that it is open, and one is open at most.
typedef struct MOS_ALIASES mos_camera_sees {
  uint8_t what; // `Seen` of the library
  double width, height;
  bool is_front, has_back, has_front;
  mos_str text;
} mos_camera_sees;
typedef struct MOS_ALIASES mos_shot {
  mos_bytes data; // empty if there is no photo
  double width, height;
  mos_str text;
} mos_shot;
void mos_camera_start(int32_t number, bool front, mos_str reason); // `reason` is empty where the system shows it
void mos_camera_stop(int32_t number);
void mos_camera_news(mos_op *op, int32_t number);  // mos_camera_sees
mos_image mos_camera_sight(void);                  // like `mos_tape_picture`
void mos_camera_shoot(mos_op *op, int32_t number); // mos_shot

// Gamepads, each with a number that stays the same while it is connected.
typedef struct MOS_ALIASES mos_pad_news {
  uint8_t what; // came, gone, down, up, unsupported, refused
  int32_t pad;
  int32_t code; // the button, or the kind
  mos_str name;
  bool can_rumble;
} mos_pad_news;
typedef struct MOS_ALIASES mos_pad_state { double left_x, left_y, right_x, right_y, left_trigger, right_trigger; int32_t held; } mos_pad_state;
void mos_pad_next(mos_op *op); // mos_pad_news. One call at a time, and nothing looks at gamepads before the first one
void mos_pad_axes(int32_t pad, mos_pad_state *state);
void mos_pad_rumble(int32_t pad, double strong, double weak, double time);
void mos_pad_type(mos_op *op, int32_t key, bool repeated); // bool: whether something has used it. 0 to 5: up, down, left, right, enter, escape

// Texts that the system keeps for this program alone.
typedef struct MOS_ALIASES mos_secret_told {
  uint8_t what; // done, text, nothing, unsupported, locked, refused, failed
  mos_str text; // the secret, or why it has failed
} mos_secret_told;
void mos_secrets_get(mos_op *op, mos_str name);                // mos_secret_told
void mos_secrets_set(mos_op *op, mos_str name, mos_str value); // mos_secret_told
void mos_secrets_remove(mos_op *op, mos_str name);             // mos_secret_told

// Pictures as files and as pixels: four bytes each, red, green, blue and alpha, not multiplied.
typedef struct MOS_ALIASES mos_converted {
  uint8_t what; // done, unknown, broken, too_large
  int32_t width;
  mos_str why;
  mos_bytes data;
} mos_converted;
void mos_picture_decode(mos_op *op, mos_bytes file, int32_t max_side, int32_t max_pixels); // mos_converted: pixels. No limit for the sides is 0
void mos_picture_encode(mos_op *op, mos_bytes pixels, int32_t width);                      // mos_converted: a PNG file

typedef struct MOS_ALIASES mos_file_error { uint8_t tag; mos_str failed; } mos_file_error; // not_found, denied, failed, already_exists
typedef struct MOS_ALIASES mos_file_text { uint8_t tag; union { mos_str ok; mos_file_error error; } as; } mos_file_text;
typedef struct MOS_ALIASES mos_file_bytes { uint8_t tag; union { mos_bytes ok; mos_file_error error; } as; } mos_file_bytes;
typedef struct MOS_ALIASES mos_file_entry { uint8_t tag; union { mos_file ok; mos_file_error error; } as; } mos_file_entry;
typedef struct MOS_ALIASES mos_file_entries { uint8_t tag; union { mos_file_list ok; mos_file_error error; } as; } mos_file_entries;
typedef struct MOS_ALIASES mos_file_done { uint8_t tag; union { mos_file_error error; } as; } mos_file_done;
void mos_files_read(mos_op *op, mos_str path);        // mos_file_text
void mos_files_read_bytes(mos_op *op, mos_str path);  // mos_file_bytes
void mos_files_write(mos_op *op, mos_str path, mos_str text, bool overwrite);        // mos_file_done
void mos_files_write_bytes(mos_op *op, mos_str path, mos_bytes data, bool overwrite); // mos_file_done
void mos_files_remove(mos_op *op, mos_str path);
void mos_files_part(mos_op *op, mos_str path, int64_t from, int64_t to, bool whole_lines); // mos_file_bytes
void mos_files_append(mos_op *op, mos_str path, mos_bytes data);          // mos_file_done
void mos_files_entry(mos_op *op, mos_str path);       // mos_file_entry
void mos_files_entries(mos_op *op, mos_str folder);   // mos_file_entries
void mos_files_change(mos_op *op, int32_t what, mos_str from, mos_str to); // mos_file_done. Makes the folder `from`, moves, copies, moves over a file
// Nothing, once the file has another size or time than these, or -INFINITY for a time that nobody knows. Unless `is_known`: by somebody else, since the
// program last read or wrote it.
void mos_files_changed(mos_op *op, mos_str path, bool is_known, int64_t size, double time);
void mos_files_choose(mos_op *op, mos_strs types, bool many);     // mos_file_list
void mos_files_pick(mos_op *op, mos_str name, bool is_folder);    // mos_file_list: a folder, or a place for a file with this name. One or none
void mos_files_save_as(mos_op *op, mos_str name, mos_bytes data); // bool
void mos_notifications_request(mos_op *op); // bool
void mos_notifications_show(mos_op *op, mos_str title, mos_str text); // bool
void mos_notifications_schedule(mos_op *op, mos_str title, mos_str text, double at, mos_str id); // the case of `Scheduled`. `at` is in ms since 1970
void mos_notifications_withdraw(mos_str id);
// The same with a place in the program, such as `/chats/7`, that a click opens. A program that calls these says so first, in its `main`: the system may have
// started it for a message.
void mos_notifications_listen(void);
void mos_notifications_show_place(mos_op *op, mos_str title, mos_str text, mos_str to); // bool
void mos_notifications_schedule_place(mos_op *op, mos_str title, mos_str text, double at, mos_str id, mos_str to); // uint8_t
// Waits for what somebody does with it. int32_t: the number of the button, -1 for a click on the message, -2 when it is gone, -3 when nobody has seen it
void mos_notifications_question(mos_op *op, mos_str title, mos_str text, mos_strs buttons, mos_str to, mos_str id);
void mos_share_send(mos_op *op, mos_str text, mos_str title, mos_str url); // uint8_t: shared, copied, cancelled

// Something that runs on another thread, for functions of foreign libraries. Part of a larger block.
typedef struct mos_work {
  void (*run)(struct mos_work *work);              // there: uses nothing of the program but this block
  void (*done)(struct mos_work *work, mos_op *op); // here, later: ends the block, and calls mos_finished unless `op` is null: then nobody waits any more
  const uint64_t *lines;                           // works with the same number never run at the same time, but in the order in which they were started
  uint32_t line_count;
  void (*cancel)(struct mos_work *work); // or null: here, when nobody waits any more while `run` runs, which should end soon then. If it hasn't begun, it never does
} mos_work;
void mos_work_start(mos_op *op, mos_work *work);
void mos_background_start(mos_op *op, mos_work *work); // for work of the program itself: as many at once as there are processors but one, in their order
void mos_work_wait(uint64_t line); // until none of those that were started has this number, or any number for 0

// Something that several threads do together, in pieces. It is over when the thread that began it says so.
typedef struct mos_help {
  bool (*run)(struct mos_help *help); // on each thread that comes: does pieces. True when none are left, false when it goes because a work needs the thread
} mos_help;
void mos_help_start(mos_help *help, uint32_t most); // lets up to so many come, now or as soon as they have nothing else to do
void mos_help_end(mos_help *help);                  // nobody comes any more: waits for those that are there
bool mos_help_stays(void);                          // no work waits for a thread
uint64_t mos_help_time(void);                       // in ns, from any start

void mos_work_post(mos_work *work); // from every thread: only calls `done` here later, with null for `op`

// Unicode, for text that isn't ASCII ------------------------------------------------------------------------------------

mos_str mos_unicode_upper(mos_str s);
mos_str mos_unicode_lower(mos_str s);
mos_strs mos_unicode_graphemes(mos_str s);
int32_t mos_unicode_cells(mos_str s);
bool mos_unicode_is_letter(mos_char c);

// Colors as people see them --------------------------------------------------------------------------------------------

mos_color mos_oklch(double lightness, double chroma, double hue, double alpha);
double mos_color_lightness(mos_color c);
double mos_color_chroma(mos_color c);
double mos_color_hue(mos_color c);
mos_color mos_color_covered(mos_color c, mos_color top);
mos_color mos_color_mix(mos_color c, mos_color other, double amount);
double mos_color_contrast(mos_color c, mos_color other);

// The program ---------------------------------------------------------------------------------------------------------

typedef struct mos_theme {
  const char *name;
  bool dark;
  const mos_prop *tokens; // mos_app.token_count of them
} mos_theme;

// What a theme makes of the one around it, where that isn't just the theme. All are places in mos_app.themes for the usual size of text and contrast.
typedef struct mos_laid {
  uint16_t around, theme, gives;
} mos_laid;

struct mos_frame;
typedef struct mos_window {
  const char *name;
  struct mos_frame *(*open)(mos_node root); // makes the main component inside the root node of a new window
  mos_str title;                            // null is the title of the app
  double width, height, min_width, min_height, max_width, max_height; // 0 is up to the platform
} mos_window;

typedef struct mos_app {
  uint32_t interface; // MOS_INTERFACE
  const char *id, *name, *title, *version;
  const char *const *files;     // names of source files, by the number in a mos_at
  const void *const *constants; // what MOS_LARGE refers to
  const mos_theme *themes;
  const mos_window *windows;    // all open at the start where a program can have several, otherwise the first one
  uint16_t constant_count, theme_count, token_count, window_count;
  uint16_t light_theme, dark_theme;
  uint16_t terminal_theme, terminal_dark_theme; // for terminals with a light and with a dark background
  uint8_t fidelity; // native, balanced, exact
  uint8_t optimize; // balanced, speed, size, memory
  uint8_t renderer; // auto, cpu, gpu
  // 1 + the number of the tokens `motion.enter` and `motion.exit`, or 0: how transitions move that have no motion.
  uint16_t enter_motion, exit_motion;
  // The same for `color.surface`, which is behind everything in a window, and `motion.settle`, for views with `shared` without `animate`.
  uint16_t surface_token, settle_token;
  // The same for `color.text`, `font.body` and `color.focus`: the color, font and focus ring of everything in a window that says nothing else.
  uint16_t color_token, font_token, focus_token;
  // What the library calls in services by itself, and then mos_settle, all in one turn. Null if the program doesn't use the service.
  void (*push)(struct mos_frame *window, mos_str path); // `router.push`: a link in this window leads to a place in the program. The path is lent
  void (*travelled)(void);                              // `time_zone.travelled`: this place has other clocks now, as in another time zone
  // Whether the language of the program that is shown is written from right to left, which is the direction of every window. Null if none is.
  // It is called when a window opens, after mos_start.
  bool (*right_to_left)(void);
  // Also what the library calls in services by itself. Both are lent.
  void (*arrive)(struct mos_frame *window, mos_str path);           // `arrivals.arrive`: the system has opened an address of the program. Null: `push`
  void (*arrive_files)(struct mos_frame *window, mos_list *paths);  // `arrivals.arrive_files`: it has opened these files
  const char *const *schemes; // how the addresses of the program begin, and a null behind them. Null if there are none
  bool once;                  // whoever starts the program again gets the one that runs
  // For a program that follows the size of text of the system: how many of `themes` there are for one size. Behind them they come again in the same
  // order for each larger one, in the steps of `TEXT_SIZES` in mosaic_abi. Everywhere else a theme is one of the first ones. Otherwise 0.
  uint16_t size_themes;
  // Where those begin that a person gets who wants more contrast: all of the others once more. Without sizes of text, `size_themes` is the same number,
  // because it is how many themes there are. 0 if the program has none.
  uint16_t contrast_themes;
  // `router.step_back`: a person goes back with the button or the gesture of a phone. False if there is nowhere to go. With `only_asks` it stays. Like
  // `push` otherwise.
  bool (*step_back)(struct mos_frame *window, bool only_asks);
  void (*films)(void); // `mos_tape_films` in a program that shows what its players play. Null if they are only heard, and then it has no code for more
  const mos_laid *laid; // where themes lie on each other
  uint16_t laid_count;
} mos_app;

// `main` of a program is `return mos_main(&app, argc, argv);`.
int mos_main(const mos_app *app, int argc, char **argv);
// The same for a program for the command line: `app { run = main }`. Its only window is never seen, and has no root node.
int mos_main_line(const mos_app *app, int argc, char **argv);

// Says why the program stops, with a code of appendix E of the specification, and ends it. `file` is null when the place isn't known.
MOS_NORETURN void mos_stopped(const char *code, const char *message, size_t bytes, const char *file, uint32_t line, uint32_t turn);
// Builds with MOS_DEVELOP: something that people should know of.
void mos_warned(const char *code, const char *message, const char *file, uint32_t line);

// What the library calls in the program ---------------------------------------------------------------------------------
// Each is called between turns. What happens while a turn runs, such as a view that loses the focus because it is removed, or an operation that is
// finished as soon as it starts, waits until the turn is over, and is then left out when its node or operation is gone.

typedef struct mos_surroundings {
  double window_width, window_height;
  bool dark, reduced_motion;
  bool right_to_left;
  uint16_t theme; // place in mos_app.themes
  bool can_hover; // the main pointer is no finger
  int32_t fonts; // how often the fonts have changed, and with them the sizes of texts
  uint8_t storage_problem; // why the last mos_storage_set or mos_storage_remove didn't work, as `StorageProblem?`: 0 no room, 1 not allowed, or MOS_NO_CASE
  bool visible; // the window isn't minimized, and in no tab or program in the background
  bool active; // and it has the keyboard
  bool typing; // a field in it has the focus
  bool full_screen; // it fills the screen
} mos_surroundings;

void mos_start(const mos_app *app);                    // before anything else
struct mos_frame *mos_window_open(uint32_t window, mos_node root, const mos_surroundings *around);
void mos_window_closed(struct mos_frame *window);      // removes everything in it; a whole turn
void mos_surroundings_set(struct mos_frame *window, const mos_surroundings *around); // then mos_settle
void mos_settle(void);   // ends a turn: resumes tasks, starts watches, updates views
void mos_handles(void);  // before a handler of the program runs
const char *mos_begun(void); // what a program does that never comes to an end, if that is a handler or a watch: words for a person. Otherwise null
// After a layout, in tree order, for each root that asked and has another size; then the `resize` handlers of nodes, and then mos_settle, all in one turn.
void mos_resized(void *cx, mos_size size);
// For each that asked with mos_node_watch_state and for which something else holds now: all that it wants to know and that holds. Then mos_settle, all in
// one turn, which comes before the events that belong to it.
void mos_state_changed(void *cx, uint32_t holds);
// After a layout without new sizes: a turn with `mount` and `appear` of what is new, and one for components that have lost their root view while something
// held in it. True when something ran and may need another layout.
bool mos_mounted(void);
void mos_finished(mos_op *op, void *result);           // moves the result out of `result`; a whole turn
double mos_wake_at(void);                              // when the next timer is due, by mos_time, or infinity
void mos_wake(double now); // a turn for each timer that is due by then, but not for those that these turns start
void mos_end(void);        // the end of the program: a turn for each window that is left, and one for all services, from the last to the first

extern const mos_app *mos_program;
extern uint32_t mos_turn; // counts from 1

#ifdef __cplusplus
}
#endif

#if defined(__cplusplus) && defined(__GNUC__)
#pragma GCC diagnostic pop
#endif

#endif
