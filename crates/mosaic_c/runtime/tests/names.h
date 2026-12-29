// Names of properties, events and the like in Mosaic. Made by tools/abi.py.
#include <stdint.h>

enum { KIND_EXTENT, KIND_F32, KIND_ENUM, KIND_I32, KIND_TRACKS, KIND_BOOL, KIND_PAINT, KIND_COLOR, KIND_SHADOW, KIND_FONT, KIND_STR, KIND_MOTION, KIND_TRANSITION, KIND_IMAGE, KIND_ICON, KIND_LOOP };
static const struct {
  const char *name;
  uint8_t kind;
} prop_names[] = {
    {"width", KIND_EXTENT},
    {"height", KIND_EXTENT},
    {"min_width", KIND_F32},
    {"max_width", KIND_F32},
    {"min_height", KIND_F32},
    {"max_height", KIND_F32},
    {"fill", KIND_F32},
    {"aspect", KIND_F32},
    {"align_self", KIND_ENUM},
    {"offset_x", KIND_F32},
    {"offset_y", KIND_F32},
    {"z", KIND_I32},
    {"column_span", KIND_I32},
    {"row_span", KIND_I32},
    {"sticky", KIND_ENUM},
    {"pad_top", KIND_F32},
    {"pad_end", KIND_F32},
    {"pad_bottom", KIND_F32},
    {"pad_start", KIND_F32},
    {"gap", KIND_F32},
    {"line_gap", KIND_F32},
    {"align", KIND_ENUM},
    {"justify", KIND_ENUM},
    {"columns", KIND_TRACKS},
    {"axis", KIND_ENUM},
    {"lazy", KIND_BOOL},
    {"background", KIND_PAINT},
    {"border_top_width", KIND_F32},
    {"border_end_width", KIND_F32},
    {"border_bottom_width", KIND_F32},
    {"border_start_width", KIND_F32},
    {"border_top_color", KIND_COLOR},
    {"border_top_style", KIND_ENUM},
    {"radius_top_start", KIND_F32},
    {"radius_top_end", KIND_F32},
    {"radius_bottom_end", KIND_F32},
    {"radius_bottom_start", KIND_F32},
    {"shadow", KIND_SHADOW},
    {"opacity", KIND_F32},
    {"blur", KIND_F32},
    {"backdrop_blur", KIND_F32},
    {"clip", KIND_BOOL},
    {"cursor", KIND_ENUM},
    {"blend", KIND_ENUM},
    {"scale", KIND_F32},
    {"rotate", KIND_F32},
    {"transform_origin", KIND_ENUM},
    {"color", KIND_COLOR},
    {"font", KIND_FONT},
    {"text_align", KIND_ENUM},
    {"text", KIND_STR},
    {"overflow", KIND_ENUM},
    {"max_lines", KIND_I32},
    {"underline", KIND_BOOL},
    {"strikethrough", KIND_BOOL},
    {"selectable", KIND_BOOL},
    {"animate", KIND_MOTION},
    {"enter", KIND_TRANSITION},
    {"exit", KIND_TRANSITION},
    {"shared", KIND_STR},
    {"role", KIND_ENUM},
    {"label", KIND_STR},
    {"hint", KIND_STR},
    {"value_text", KIND_STR},
    {"value_now", KIND_F32},
    {"value_min", KIND_F32},
    {"value_max", KIND_F32},
    {"level", KIND_I32},
    {"checked", KIND_ENUM},
    {"selected", KIND_BOOL},
    {"expanded", KIND_ENUM},
    {"disabled", KIND_BOOL},
    {"live", KIND_ENUM},
    {"hidden", KIND_BOOL},
    {"href", KIND_STR},
    {"focusable", KIND_BOOL},
    {"autofocus", KIND_BOOL},
    {"tab_index", KIND_I32},
    {"focus_group", KIND_ENUM},
    {"id", KIND_STR},
    {"value", KIND_STR},
    {"placeholder", KIND_STR},
    {"multiline", KIND_BOOL},
    {"secure", KIND_BOOL},
    {"input", KIND_ENUM},
    {"read_only", KIND_BOOL},
    {"max_length", KIND_I32},
    {"caret_color", KIND_COLOR},
    {"selection_color", KIND_COLOR},
    {"placeholder_color", KIND_COLOR},
    {"source", KIND_IMAGE},
    {"fit", KIND_ENUM},
    {"data", KIND_ICON},
    {"stroke_width", KIND_F32},
    {"anchor", KIND_ENUM},
    {"modal", KIND_BOOL},
    {"scrim", KIND_PAINT},
    {"focus_ring", KIND_COLOR},
    {"hover_only", KIND_BOOL},
    {"stick_to_end", KIND_BOOL},
    {"inert", KIND_BOOL},
    {"border_end_color", KIND_COLOR},
    {"border_bottom_color", KIND_COLOR},
    {"border_start_color", KIND_COLOR},
    {"border_end_style", KIND_ENUM},
    {"border_bottom_style", KIND_ENUM},
    {"border_start_style", KIND_ENUM},
    {"theme", KIND_ENUM},
    {"text_direction", KIND_ENUM},
    {"wrap", KIND_ENUM},
    {"raise", KIND_F32},
    {"mirror", KIND_BOOL},
    {"min_width_size", KIND_EXTENT},
    {"max_width_size", KIND_EXTENT},
    {"min_height_size", KIND_EXTENT},
    {"max_height_size", KIND_EXTENT},
    {"rows", KIND_TRACKS},
    {"direction", KIND_ENUM},
    {"loop", KIND_LOOP},
    {"stagger", KIND_F32},
    {"shared_at", KIND_I32},
    {"offset_x_part", KIND_F32},
    {"offset_y_part", KIND_F32},
    {"scroll_goal", KIND_ENUM},
    {"scroll_x", KIND_F32},
    {"scroll_y", KIND_F32},
    {"scroll_name", KIND_STR},
    {"scroll_align", KIND_ENUM},
    {"carry", KIND_I32},
    {"grip", KIND_BOOL},
    {"command_keys", KIND_STR},
    {"command_off", KIND_BOOL},
    {"selection_start", KIND_I32},
    {"selection_end", KIND_I32},
    {"caret_first", KIND_BOOL},
    {"enter_submits", KIND_BOOL},
};
static const char *const node_names[] = {"Row", "Column", "Box", "Grid", "Flow", "Scroll", "Text", "Span", "TextInput", "Image", "Icon", "Layer", "Canvas", "Custom", "Platform", 0};
static const char *const on_names[] = {"click", "double_click", "long_press", "context_menu", "hover", "pointer_down", "pointer_move", "pointer_up", "pointer_cancel", "drag", "wheel", "key", "focus", "blur", "appear", "disappear", "resize", "scroll", "drop", "change", "submit", "dismiss", "increment", "decrement", "key_up", "pull", "shortcut", "has_shortcut", "selection_change", 0};
static const char *const align_names[] = {"start", "center", "end", "stretch", "baseline", "top_start", "top", "top_end", "bottom_start", "bottom", "bottom_end", 0};
static const char *const justify_names[] = {"start", "center", "end", "between", "around", "evenly", 0};
static const char *const axis_names[] = {"vertical", "horizontal", "both", 0};
static const char *const sticky_names[] = {"off", "top", "bottom", "start", "end", 0};
static const char *const goal_names[] = {"nowhere", "start", "end", "at", "item", 0};
static const char *const scroll_align_names[] = {"nearest", "start", "center", "end", 0};
static const char *const overflow_names[] = {"wrap", "ellipsis", "clip", 0};
static const char *const wrap_names[] = {"auto", "balance", "off", 0};
static const char *const text_names[] = {"left_to_right", "right_to_left", 0};
static const char *const text_align_names[] = {"start", "center", "end", "justify", 0};
static const char *const repeat_names[] = {"once", "forever", "back_and_forth", 0};
static const char *const cue_names[] = {"alone", "with_parent", "in_sight", "by_scroll", 0};
static const char *const line_names[] = {"solid", "dashed", "dotted", 0};
static const char *const cursor_names[] = {"auto", "arrow", "pointer", "text", "grab", "grabbing", "crosshair", "move", "resize_horizontal", "resize_vertical", "resize_diagonal_up", "resize_diagonal_down", "not_allowed", "wait", "hidden", 0};
static const char *const blend_names[] = {"normal", "multiply", "screen", "overlay", "darken", "lighten", "plus", "difference", 0};
static const char *const fit_names[] = {"cover", "contain", "fill", "natural", 0};
static const char *const anchor_names[] = {"window", "window_top", "window_bottom", "window_start", "window_end", "window_bottom_end", "window_top_end", "below", "below_end", "below_center", "above", "above_center", "after", "before", "pointer", "window_top_start", "window_bottom_start", "caret", 0};
static const char *const role_names[] = {"generic", "button", "link", "heading", "text", "image", "text_field", "search_field", "checkbox", "switch", "radio", "radio_group", "slider", "stepper", "progress", "combo_box", "list_box", "option", "list", "list_item", "tree", "tree_item", "table", "table_row", "cell", "column_header", "tab_list", "tab", "tab_panel", "menu", "menu_bar", "menu_item", "dialog", "alert_dialog", "alert", "status", "tooltip", "group", "toolbar", "form", "separator", "main", "navigation", "banner", "footer", "aside", "article", "region", "search", 0};
static const char *const tristate_names[] = {"unset", "off", "on", "mixed", 0};
static const char *const live_names[] = {"off", "polite", "assertive", 0};
static const char *const input_names[] = {"text", "email", "url", "phone", "number", "decimal", "search", "password", "new_password", "one_time_code", "name", "username", "given_name", "family_name", "organization", "street", "city", "region", "postal_code", "country", "card_name", "card_number", "card_expiry", "card_code", 0};
static const char *const is_names[] = {"hovered", "pressed", "focused", "focus_visible", "disabled", "selected", "checked", "carried", "targeted", 0};
