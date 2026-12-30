// What the code generator writes for examples/todo.mos.
#include "mosaic/program.h"

static MOS_LITERAL(s_system, 6, 6, "system");
static MOS_LITERAL(s_to_do, 5, 5, "To do");
static MOS_LITERAL(s_all_done, 8, 8, "All done");
static MOS_LITERAL(s_left, 5, 5, " left");
static MOS_LITERAL(s_new_item, 8, 8, "New item");
static MOS_LITERAL(s_what, 17, 17, "What needs doing?");
static MOS_LITERAL(s_add, 3, 3, "Add");
static MOS_LITERAL(s_show, 4, 4, "Show");
static MOS_LITERAL(s_all, 3, 3, "All");
static MOS_LITERAL(s_open, 4, 4, "Open");
static MOS_LITERAL(s_done, 4, 4, "Done");
static MOS_LITERAL(s_nothing, 12, 12, "Nothing here");
static MOS_LITERAL(s_items_you, 35, 35, "Items you add show up in this list.");
static MOS_LITERAL(s_clear_done, 10, 10, "Clear done");
static MOS_LITERAL(s_cleared, 8, 8, "Cleared ");
static MOS_LITERAL(s_cleared_done, 5, 5, " done");
static MOS_LITERAL(s_edit_item, 9, 9, "Edit item");
static MOS_LITERAL(s_edit, 5, 5, "Edit ");
static MOS_LITERAL(s_delete, 7, 7, "Delete ");
static MOS_LITERAL(s_todos, 5, 5, "todos");
static MOS_LITERAL(s_no_items, 2, 2, "[]");
static MOS_LITERAL(s_input, 5, 5, "input");
static MOS_LITERAL(s_letters, 36, 36, "abcdefghijklmnopqrstuvwxyz0123456789");
static MOS_LITERAL(s_pencil, 6, 6, "pencil");
static MOS_LITERAL(s_pencil_path, 137, 137, "M21.174 6.812a1 1 0 0 0-3.986-3.987L3.842 16.174a2 2 0 0 0-.5.83l-1.321 4.352a.5.5 0 0 0 .623.622l4.353-1.32a2 2 0 0 0 .83-.497zM15 5l4 4");
static MOS_LITERAL(s_trash, 5, 5, "trash");
static MOS_LITERAL(s_trash_path, 101, 101, "M10 11v6M14 11v6M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6M3 6h18M8 6V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2");
static MOS_LITERAL(s_check, 5, 5, "check");
static MOS_LITERAL(s_check_path, 15, 15, "M20 6 9 17l-5-5");
static MOS_LITERAL(s_list_checks, 11, 11, "list-checks");
static MOS_LITERAL(s_list_checks_path, 48, 48, "M13 5h8M13 12h8M13 19h8M3 17l2 2 4-4M3 7l2 2 4-4");
static MOS_LITERAL(s_circle_check, 12, 12, "circle-check");
static MOS_LITERAL(s_circle_check_path, 60, 60, "M2 12a10 10 0 1 0 20 0a10 10 0 1 0 -20 0zM16 9l-5.5 5.5L8 12");
static MOS_LITERAL(s_circle_exclamation_point, 24, 24, "circle-exclamation-point");
static MOS_LITERAL(s_circle_exclamation_point_path, 67, 67, "M2 12a10 10 0 1 0 20 0a10 10 0 1 0 -20 0zM12 8L12 12M12 16L12.01 16");

static const mos_shadow no_shadow = {MOS_LIST_OF(mos_shadow_layers, mos_no_items)};
static const mos_transition tooltip_enter = {0, {0, 0}, {4, 0}, 1, 0, false, {{.all = {{MOS_MOTION_CURVE, {.curve = {120, 0, 0, 0.58, 1, 0}}}, true}}, true}, 0, MOS_REPEAT_ONCE, true};
static const mos_transition tooltip_exit = {0, {0, 0}, {0, 0}, 1, 0, false, {{.all = {{MOS_MOTION_CURVE, {.curve = {120, 0, 0, 0.58, 1, 0}}}, true}}, true}, 0, MOS_REPEAT_ONCE, true};
static const mos_icon list_checks = {MOS_STR(s_list_checks), 24, MOS_STR(s_list_checks_path), 2, 0, false};
static const mos_transition check_enter = {0, {0, 0}, {0, 0}, 0.4, 0, false, {{.all = {{MOS_MOTION_CURVE, {.curve = {120, 0, 0, 0.58, 1, 0}}}, true}}, true}, 0, MOS_REPEAT_ONCE, true};
static const mos_icon check = {MOS_STR(s_check), 24, MOS_STR(s_check_path), 2, 0, false};
static const mos_transition toast_enter = {0, {0, 0}, {16, 0}, 0.96, 0, false, {{.all = {{MOS_MOTION_SPRING, {.spring = {420, 38, 1, 0}}}, true}}, true}, 0, MOS_REPEAT_ONCE, true};
static const mos_transition toast_exit = {0, {0, 0}, {0, 0}, 0.96, 0, false, {.has = false}, 0, MOS_REPEAT_ONCE, true};
static const mos_icon circle_check = {MOS_STR(s_circle_check), 24, MOS_STR(s_circle_check_path), 2, 0, false};
static const mos_icon circle_exclamation_point = {MOS_STR(s_circle_exclamation_point), 24, MOS_STR(s_circle_exclamation_point_path), 2, 0, false};
static const mos_font font_label_semibold = {MOS_STR(s_system), 14, 20, 600, 0, false, false, true};
static const mos_transition expand = {0, {0, 0}, {0, 0}, 1, 0, true, {.has = false}, 0, MOS_REPEAT_ONCE, true};
static const mos_font font_label_small = {MOS_STR(s_system), 13, 18, 500, 0, false, false, true};
static MOS_LIST_LITERAL(shadow_sm_layers, mos_shadow_layer, 1) = MOS_ITEMS(1, {0, 1, 2, 0, 0x050B180F, false});
static const mos_shadow shadow_sm = {MOS_LIST_OF(mos_shadow_layers, shadow_sm_layers)};
static const mos_font font_label = {MOS_STR(s_system), 14, 20, 500, 0, false, false, true};
static const mos_motion motion_quick = {MOS_MOTION_CURVE, {.curve = {120, 0, 0, 0.58, 1, 0}}};
static MOS_LIST_LITERAL(shadow_md_layers, mos_shadow_layer, 2) = MOS_ITEMS(2, {0, 1, 2, 0, 0x050B180D, false}, {0, 4, 12, -2, 0x050B1814, false});
static const mos_shadow shadow_md = {MOS_LIST_OF(mos_shadow_layers, shadow_md_layers)};
static const mos_font font_caption = {MOS_STR(s_system), 12, 16, 400, 0, false, false, true};
static const mos_font font_heading = {MOS_STR(s_system), 18, 26, 600, -0.1, false, false, true};
static const mos_font font_title = {MOS_STR(s_system), 28, 34, 650, -0.5, false, false, true};
static const mos_font font_small = {MOS_STR(s_system), 14, 20, 400, 0, false, false, true};
static MOS_LIST_LITERAL(shadow_focus_layers, mos_shadow_layer, 1) = MOS_ITEMS(1, {0, 0, 0, 3, 0x2D74E840, false});
static const mos_shadow shadow_focus = {MOS_LIST_OF(mos_shadow_layers, shadow_focus_layers)};
static MOS_LIST_LITERAL(shadow_lg_layers, mos_shadow_layer, 3) = MOS_ITEMS(3, {0, 2, 4, 0, 0x050B180D, false}, {0, 8, 20, -4, 0x050B181A, false}, {0, 24, 56, -12, 0x050B182E, false});
static const mos_shadow shadow_lg = {MOS_LIST_OF(mos_shadow_layers, shadow_lg_layers)};
static const mos_motion motion_settle = {MOS_MOTION_SPRING, {.spring = {420, 38, 1, 0}}};
static MOS_LIST_LITERAL(shadow_sm_dark_layers, mos_shadow_layer, 1) = MOS_ITEMS(1, {0, 1, 2, 0, 0x050B182E, false});
static const mos_shadow shadow_sm_dark = {MOS_LIST_OF(mos_shadow_layers, shadow_sm_dark_layers)};
static MOS_LIST_LITERAL(shadow_md_dark_layers, mos_shadow_layer, 2) = MOS_ITEMS(2, {0, 1, 2, 0, 0x050B1826, false}, {0, 4, 12, -2, 0x050B183D, false});
static const mos_shadow shadow_md_dark = {MOS_LIST_OF(mos_shadow_layers, shadow_md_dark_layers)};
static MOS_LIST_LITERAL(shadow_focus_dark_layers, mos_shadow_layer, 1) = MOS_ITEMS(1, {0, 0, 0, 3, 0x6DA4FF40, false});
static const mos_shadow shadow_focus_dark = {MOS_LIST_OF(mos_shadow_layers, shadow_focus_dark_layers)};
static MOS_LIST_LITERAL(shadow_lg_dark_layers, mos_shadow_layer, 3) = MOS_ITEMS(3, {0, 2, 4, 0, 0x050B1826, false}, {0, 8, 20, -4, 0x050B184D, false}, {0, 24, 56, -12, 0x050B188A, false});
static const mos_shadow shadow_lg_dark = {MOS_LIST_OF(mos_shadow_layers, shadow_lg_dark_layers)};
static const mos_icon pencil = {MOS_STR(s_pencil), 24, MOS_STR(s_pencil_path), 2, 0, false};
static const mos_icon trash = {MOS_STR(s_trash), 24, MOS_STR(s_trash_path), 2, 0, false};

enum { // what MOS_LARGE refers to
  C_no_shadow, C_tooltip_enter, C_tooltip_exit, C_list_checks, C_s_items_you, C_s_input, C_check_enter, C_check, C_s_show, C_toast_enter,
  C_toast_exit, C_circle_check, C_circle_exclamation_point, C_font_label_semibold, C_expand, C_font_label_small, C_shadow_sm, C_font_label,
  C_motion_quick, C_shadow_md, C_font_caption, C_font_heading, C_font_title, C_font_small, C_shadow_focus, C_shadow_lg, C_motion_settle,
  C_shadow_sm_dark, C_shadow_md_dark, C_shadow_focus_dark, C_shadow_lg_dark,
};
static const void *const constants[] = {
  &no_shadow, &tooltip_enter, &tooltip_exit, &list_checks, &s_items_you, &s_input, &check_enter, &check, &s_show, &toast_enter, &toast_exit,
  &circle_check, &circle_exclamation_point, &font_label_semibold, &expand, &font_label_small, &shadow_sm, &font_label, &motion_quick,
  &shadow_md, &font_caption, &font_heading, &font_title, &font_small, &shadow_focus, &shadow_lg, &motion_settle, &shadow_sm_dark,
  &shadow_md_dark, &shadow_focus_dark, &shadow_lg_dark,
};

enum { // tokens
  T_control_height, T_space_lg, T_space_sm, T_color_surface_raised, T_color_line, T_radius_md, T_shadow_sm, T_color_text, T_font_label,
  T_motion_quick, T_button_hovered, T_button_pressed, T_space_xs, T_radius_sm, T_shadow_md, T_color_surface, T_font_caption, T_color_text_muted,
  T_color_hover, T_color_press, T_font_heading, T_font_title, T_space_xxl, T_color_surface_sunken, T_radius_lg, T_font_small, T_space_xl,
  T_space_md, T_color_line_strong, T_color_focus, T_shadow_focus, T_color_accent, T_color_selection, T_radius_xs, T_color_on_accent, T_space_xxs,
  T_segments_height, T_shadow_lg, T_motion_settle, T_toasts_hovered, T_control_small, T_color_accent_strong, T_color_on_accent_strong,
};
static const mos_prop Base_tokens[] = {
  MOS_PROP_F32(0, 36), MOS_PROP_F32(0, 16), MOS_PROP_F32(0, 8), MOS_PROP_U32(0, 0xFFFFFFFF), MOS_PROP_U32(0, 0xE1E3E7FF), MOS_PROP_F32(0, 8),
  MOS_PROP_LARGE(0, C_shadow_sm), MOS_PROP_U32(0, 0x151A20FF), MOS_PROP_LARGE(0, C_font_label), MOS_PROP_LARGE(0, C_motion_quick),
  MOS_PROP_U32(0, 0xF3F3F4FF), MOS_PROP_U32(0, 0xE7E8E8FF), MOS_PROP_F32(0, 4), MOS_PROP_F32(0, 6), MOS_PROP_LARGE(0, C_shadow_md),
  MOS_PROP_U32(0, 0xFDFDFFFF), MOS_PROP_LARGE(0, C_font_caption), MOS_PROP_U32(0, 0x595F69FF), MOS_PROP_U32(0, 0x151A200D),
  MOS_PROP_U32(0, 0x151A201A), MOS_PROP_LARGE(0, C_font_heading), MOS_PROP_LARGE(0, C_font_title), MOS_PROP_F32(0, 32),
  MOS_PROP_U32(0, 0xF3F4F7FF), MOS_PROP_F32(0, 12), MOS_PROP_LARGE(0, C_font_small), MOS_PROP_F32(0, 24), MOS_PROP_F32(0, 12),
  MOS_PROP_U32(0, 0x858B94FF), MOS_PROP_U32(0, 0x2D74E8FF), MOS_PROP_LARGE(0, C_shadow_focus), MOS_PROP_U32(0, 0x2269DCFF),
  MOS_PROP_U32(0, 0x2269DC40), MOS_PROP_F32(0, 4), MOS_PROP_U32(0, 0xFFFFFFFF), MOS_PROP_F32(0, 2), MOS_PROP_F32(0, 30),
  MOS_PROP_LARGE(0, C_shadow_lg), MOS_PROP_LARGE(0, C_motion_settle), MOS_PROP_U32(0, 0xFDFDFF26), MOS_PROP_F32(0, 28),
  MOS_PROP_U32(0, 0x0E59CBFF), MOS_PROP_U32(0, 0xFFFFFFFF),
};
static const mos_prop BaseDark_tokens[] = {
  MOS_PROP_F32(0, 36), MOS_PROP_F32(0, 16), MOS_PROP_F32(0, 8), MOS_PROP_U32(0, 0x171B20FF), MOS_PROP_U32(0, 0x282C31FF), MOS_PROP_F32(0, 8),
  MOS_PROP_LARGE(0, C_shadow_sm_dark), MOS_PROP_U32(0, 0xECEFF3FF), MOS_PROP_LARGE(0, C_font_label), MOS_PROP_LARGE(0, C_motion_quick),
  MOS_PROP_U32(0, 0x282C31FF), MOS_PROP_U32(0, 0x33363BFF), MOS_PROP_F32(0, 4), MOS_PROP_F32(0, 6), MOS_PROP_LARGE(0, C_shadow_md_dark),
  MOS_PROP_U32(0, 0x0F1216FF), MOS_PROP_LARGE(0, C_font_caption), MOS_PROP_U32(0, 0xA4AAB3FF), MOS_PROP_U32(0, 0xECEFF314),
  MOS_PROP_U32(0, 0xECEFF321), MOS_PROP_LARGE(0, C_font_heading), MOS_PROP_LARGE(0, C_font_title), MOS_PROP_F32(0, 32),
  MOS_PROP_U32(0, 0x090B0FFF), MOS_PROP_F32(0, 12), MOS_PROP_LARGE(0, C_font_small), MOS_PROP_F32(0, 24), MOS_PROP_F32(0, 12),
  MOS_PROP_U32(0, 0x6F757EFF), MOS_PROP_U32(0, 0x6DA4FFFF), MOS_PROP_LARGE(0, C_shadow_focus_dark), MOS_PROP_U32(0, 0x296CD8FF),
  MOS_PROP_U32(0, 0x296CD873), MOS_PROP_F32(0, 4), MOS_PROP_U32(0, 0xFFFFFFFF), MOS_PROP_F32(0, 2), MOS_PROP_F32(0, 30),
  MOS_PROP_LARGE(0, C_shadow_lg_dark), MOS_PROP_LARGE(0, C_motion_settle), MOS_PROP_U32(0, 0x0F121626), MOS_PROP_F32(0, 28),
  MOS_PROP_U32(0, 0x397BE9FF), MOS_PROP_U32(0, 0x0B0C0EFF),
};
static const mos_theme themes[] = {
  {"Base", false, 0, Base_tokens},
  {"BaseDark", true, 0, BaseDark_tokens},
};

// Styles -----------------------------------------------------------------------------------------------------------------

// std/ui/buttons.mos Row
static const mos_prop Button_13_props[] = {
  MOS_PROP_LENGTH_TOKEN(MOS_P_HEIGHT, T_control_height), MOS_PROP_TOKEN(MOS_P_PAD_END, T_space_lg), MOS_PROP_TOKEN(MOS_P_PAD_START, T_space_lg),
  MOS_PROP_TOKEN(MOS_P_GAP, T_space_sm), MOS_PROP_U32(MOS_P_JUSTIFY, MOS_JUSTIFY_CENTER), MOS_PROP_TOKEN(MOS_P_BACKGROUND, T_color_surface_raised),
  MOS_PROP_F32(MOS_P_BORDER_TOP, 1), MOS_PROP_F32(MOS_P_BORDER_END, 1), MOS_PROP_F32(MOS_P_BORDER_BOTTOM, 1), MOS_PROP_F32(MOS_P_BORDER_START, 1),
  MOS_PROP_TOKEN(MOS_P_BORDER_TOP_COLOR, T_color_line), MOS_PROP_TOKEN(MOS_P_RADIUS_TOP_START, T_radius_md),
  MOS_PROP_TOKEN(MOS_P_RADIUS_TOP_END, T_radius_md), MOS_PROP_TOKEN(MOS_P_RADIUS_BOTTOM_END, T_radius_md),
  MOS_PROP_TOKEN(MOS_P_RADIUS_BOTTOM_START, T_radius_md), MOS_PROP_TOKEN(MOS_P_SHADOW, T_shadow_sm), MOS_PROP_U32(MOS_P_CURSOR, MOS_CURSOR_POINTER),
  MOS_PROP_TOKEN(MOS_P_COLOR, T_color_text), MOS_PROP_TOKEN(MOS_P_FONT, T_font_label), MOS_PROP_TOKEN(MOS_P_ANIMATE, T_motion_quick),
  MOS_PROP_U32(MOS_P_ROLE, MOS_ROLE_BUTTON), MOS_PROP_TOKEN(MOS_P_BORDER_END_COLOR, T_color_line),
  MOS_PROP_TOKEN(MOS_P_BORDER_BOTTOM_COLOR, T_color_line), MOS_PROP_TOKEN(MOS_P_BORDER_START_COLOR, T_color_line),
};
static const mos_prop Button_13_when_0[] = {
  MOS_PROP_TOKEN(MOS_P_BACKGROUND, T_button_hovered),
};
static const mos_cond Button_13_if_0[] = {{MOS_WHEN_INTERACTION, MOS_IS_HOVERED, 0, 0}};
static const mos_prop Button_13_when_1[] = {
  MOS_PROP_TOKEN(MOS_P_BACKGROUND, T_button_pressed), MOS_PROP_LARGE(MOS_P_SHADOW, C_no_shadow),
};
static const mos_cond Button_13_if_1[] = {{MOS_WHEN_INTERACTION, MOS_IS_PRESSED, 0, 0}};
static const mos_prop Button_13_when_2[] = {
  MOS_PROP_LARGE(MOS_P_SHADOW, C_no_shadow), MOS_PROP_F32(MOS_P_OPACITY, 0.5f), MOS_PROP_U32(MOS_P_CURSOR, MOS_CURSOR_NOT_ALLOWED),
};
static const mos_cond Button_13_if_2[] = {{MOS_WHEN_INTERACTION, MOS_IS_DISABLED, 0, 0}};
static const mos_rule Button_13_rules[] = {{Button_13_if_0, Button_13_when_0, 1}, {Button_13_if_1, Button_13_when_1, 2}, {Button_13_if_2, Button_13_when_2, 3}};
static mos_style Button_13 = {Button_13_props, Button_13_rules, 24, 3, 0, 0};
// std/ui/overlays.mos Layer
static const mos_prop Tooltip_11_props[] = {
  MOS_PROP_F32(MOS_P_MAX_WIDTH, 280), MOS_PROP_TOKEN(MOS_P_GAP, T_space_sm), MOS_PROP_LARGE(MOS_P_ENTER, C_tooltip_enter),
  MOS_PROP_LARGE(MOS_P_EXIT, C_tooltip_exit), MOS_PROP_U32(MOS_P_HIDDEN, true), MOS_PROP_U32(MOS_P_ANCHOR, MOS_ANCHOR_ABOVE_CENTER),
  MOS_PROP_U32(MOS_P_HOVER_ONLY, true),
};
static mos_style Tooltip_11 = {Tooltip_11_props, NULL, 7, 0, 0, 0};
// std/ui/overlays.mos Row
static const mos_prop Tooltip_15_props[] = {
  MOS_PROP_TOKEN(MOS_P_PAD_TOP, T_space_xs), MOS_PROP_TOKEN(MOS_P_PAD_END, T_space_sm), MOS_PROP_TOKEN(MOS_P_PAD_BOTTOM, T_space_xs),
  MOS_PROP_TOKEN(MOS_P_PAD_START, T_space_sm), MOS_PROP_TOKEN(MOS_P_GAP, T_space_sm), MOS_PROP_TOKEN(MOS_P_BACKGROUND, T_color_text),
  MOS_PROP_TOKEN(MOS_P_RADIUS_TOP_START, T_radius_sm), MOS_PROP_TOKEN(MOS_P_RADIUS_TOP_END, T_radius_sm),
  MOS_PROP_TOKEN(MOS_P_RADIUS_BOTTOM_END, T_radius_sm), MOS_PROP_TOKEN(MOS_P_RADIUS_BOTTOM_START, T_radius_sm),
  MOS_PROP_TOKEN(MOS_P_SHADOW, T_shadow_md), MOS_PROP_TOKEN(MOS_P_COLOR, T_color_surface), MOS_PROP_TOKEN(MOS_P_FONT, T_font_caption),
};
static mos_style Tooltip_15 = {Tooltip_15_props, NULL, 13, 0, 0, 0};
// std/ui/overlays.mos Text
static const mos_prop Tooltip_16_props[] = {
  MOS_PROP_SLOT(MOS_P_TEXT, 0),
};
static mos_style Tooltip_16 = {Tooltip_16_props, NULL, 1, 0, 1, 0};
// std/ui/buttons.mos Box
static const mos_prop IconButton_78_props[] = {
  MOS_PROP_LENGTH_TOKEN(MOS_P_WIDTH, T_control_height), MOS_PROP_LENGTH_TOKEN(MOS_P_HEIGHT, T_control_height),
  MOS_PROP_U32(MOS_P_ALIGN, MOS_ALIGN_CENTER), MOS_PROP_TOKEN(MOS_P_RADIUS_TOP_START, T_radius_md), MOS_PROP_TOKEN(MOS_P_RADIUS_TOP_END, T_radius_md),
  MOS_PROP_TOKEN(MOS_P_RADIUS_BOTTOM_END, T_radius_md), MOS_PROP_TOKEN(MOS_P_RADIUS_BOTTOM_START, T_radius_md),
  MOS_PROP_U32(MOS_P_CURSOR, MOS_CURSOR_POINTER), MOS_PROP_TOKEN(MOS_P_COLOR, T_color_text_muted), MOS_PROP_TOKEN(MOS_P_ANIMATE, T_motion_quick),
  MOS_PROP_U32(MOS_P_ROLE, MOS_ROLE_BUTTON), MOS_PROP_SLOT(MOS_P_LABEL, 0),
};
static const mos_prop IconButton_78_when_0[] = {
  MOS_PROP_TOKEN(MOS_P_BACKGROUND, T_color_hover), MOS_PROP_TOKEN(MOS_P_COLOR, T_color_text),
};
static const mos_cond IconButton_78_if_0[] = {{MOS_WHEN_INTERACTION, MOS_IS_HOVERED, 0, 0}};
static const mos_prop IconButton_78_when_1[] = {
  MOS_PROP_TOKEN(MOS_P_BACKGROUND, T_color_press),
};
static const mos_cond IconButton_78_if_1[] = {{MOS_WHEN_INTERACTION, MOS_IS_PRESSED, 0, 0}};
static const mos_prop IconButton_78_when_2[] = {
  MOS_PROP_F32(MOS_P_OPACITY, 0.45f), MOS_PROP_U32(MOS_P_CURSOR, MOS_CURSOR_NOT_ALLOWED),
};
static const mos_cond IconButton_78_if_2[] = {{MOS_WHEN_INTERACTION, MOS_IS_DISABLED, 0, 0}};
static const mos_rule IconButton_78_rules[] = {{IconButton_78_if_0, IconButton_78_when_0, 2}, {IconButton_78_if_1, IconButton_78_when_1, 1}, {IconButton_78_if_2, IconButton_78_when_2, 2}};
static mos_style IconButton_78 = {IconButton_78_props, IconButton_78_rules, 12, 3, 1, 0};
// std/ui/buttons.mos Icon
static const mos_prop IconButton_87_props[] = {
  MOS_PROP_EXTENT(MOS_P_WIDTH, MOS_EXTENT_LENGTH, 18), MOS_PROP_EXTENT(MOS_P_HEIGHT, MOS_EXTENT_LENGTH, 18), MOS_PROP_SLOT(MOS_P_DATA, 0),
};
static mos_style IconButton_87 = {IconButton_87_props, NULL, 3, 0, 1, 0};
// std/ui/basics.mos Text
static const mos_prop Heading_24_props[] = {
  MOS_PROP_TOKEN(MOS_P_COLOR, T_color_text), MOS_PROP_SLOT(MOS_P_FONT, 2), MOS_PROP_SLOT(MOS_P_TEXT, 0), MOS_PROP_U32(MOS_P_ROLE, MOS_ROLE_HEADING),
  MOS_PROP_SLOT(MOS_P_LEVEL, 1),
};
static mos_style Heading_24 = {Heading_24_props, NULL, 5, 0, 3, 0};
// std/ui/basics.mos Column
static const mos_prop EmptyState_204_props[] = {
  MOS_PROP_TOKEN(MOS_P_PAD_TOP, T_space_xxl), MOS_PROP_TOKEN(MOS_P_PAD_END, T_space_xxl), MOS_PROP_TOKEN(MOS_P_PAD_BOTTOM, T_space_xxl),
  MOS_PROP_TOKEN(MOS_P_PAD_START, T_space_xxl), MOS_PROP_TOKEN(MOS_P_GAP, T_space_sm), MOS_PROP_U32(MOS_P_ALIGN, MOS_ALIGN_CENTER),
  MOS_PROP_U32(MOS_P_TEXT_ALIGN, MOS_TEXT_ALIGN_CENTER),
};
static mos_style EmptyState_204 = {EmptyState_204_props, NULL, 7, 0, 0, 0};
// std/ui/basics.mos Box
static const mos_prop EmptyState_206_props[] = {
  MOS_PROP_EXTENT(MOS_P_WIDTH, MOS_EXTENT_LENGTH, 44), MOS_PROP_EXTENT(MOS_P_HEIGHT, MOS_EXTENT_LENGTH, 44),
  MOS_PROP_U32(MOS_P_ALIGN, MOS_ALIGN_CENTER), MOS_PROP_TOKEN(MOS_P_BACKGROUND, T_color_surface_sunken),
  MOS_PROP_TOKEN(MOS_P_RADIUS_TOP_START, T_radius_lg), MOS_PROP_TOKEN(MOS_P_RADIUS_TOP_END, T_radius_lg),
  MOS_PROP_TOKEN(MOS_P_RADIUS_BOTTOM_END, T_radius_lg), MOS_PROP_TOKEN(MOS_P_RADIUS_BOTTOM_START, T_radius_lg),
  MOS_PROP_TOKEN(MOS_P_COLOR, T_color_text_muted),
};
static mos_style EmptyState_206 = {EmptyState_206_props, NULL, 9, 0, 0, 0};
// std/ui/basics.mos Icon
static const mos_prop EmptyState_206b_props[] = {
  MOS_PROP_EXTENT(MOS_P_WIDTH, MOS_EXTENT_LENGTH, 20), MOS_PROP_EXTENT(MOS_P_HEIGHT, MOS_EXTENT_LENGTH, 20),
  MOS_PROP_LARGE(MOS_P_DATA, C_list_checks),
};
static mos_style EmptyState_206b = {EmptyState_206b_props, NULL, 3, 0, 0, 0};
// std/ui/basics.mos Box
static const mos_prop EmptyState_207_props[] = {
  MOS_PROP_LENGTH_TOKEN(MOS_P_HEIGHT, T_space_xs),
};
static mos_style EmptyState_207 = {EmptyState_207_props, NULL, 1, 0, 0, 0};
// std/ui/basics.mos Text
static const mos_prop EmptyState_210_props[] = {
  MOS_PROP_F32(MOS_P_MAX_WIDTH, 360), MOS_PROP_TOKEN(MOS_P_COLOR, T_color_text_muted), MOS_PROP_TOKEN(MOS_P_FONT, T_font_small),
  MOS_PROP_LARGE(MOS_P_TEXT, C_s_items_you),
};
static mos_style EmptyState_210 = {EmptyState_210_props, NULL, 4, 0, 0, 0};
// std/ui/basics.mos Box
static const mos_prop EmptyState_211_props[] = {
  MOS_PROP_TOKEN(MOS_P_PAD_TOP, T_space_sm),
};
static mos_style EmptyState_211 = {EmptyState_211_props, NULL, 1, 0, 0, 0};
// std/ui/navigation.mos Column
static const mos_prop Page_116_props[] = {
  MOS_PROP_EXTENT(MOS_P_WIDTH, MOS_EXTENT_WEIGHT, 1), MOS_PROP_U32(MOS_P_ALIGN, MOS_ALIGN_CENTER),
};
static mos_style Page_116 = {Page_116_props, NULL, 2, 0, 0, 0};
// std/ui/navigation.mos Column
static const mos_prop Page_117_props[] = {
  MOS_PROP_EXTENT(MOS_P_WIDTH, MOS_EXTENT_PART, 1), MOS_PROP_F32(MOS_P_MAX_WIDTH, 960), MOS_PROP_TOKEN(MOS_P_PAD_TOP, T_space_xxl),
  MOS_PROP_TOKEN(MOS_P_PAD_END, T_space_xl), MOS_PROP_TOKEN(MOS_P_PAD_BOTTOM, T_space_xxl), MOS_PROP_TOKEN(MOS_P_PAD_START, T_space_xl),
  MOS_PROP_TOKEN(MOS_P_GAP, T_space_xl),
};
static const mos_prop Page_117_when_0[] = {
  MOS_PROP_TOKEN(MOS_P_PAD_TOP, T_space_xl), MOS_PROP_TOKEN(MOS_P_PAD_END, T_space_lg), MOS_PROP_TOKEN(MOS_P_PAD_BOTTOM, T_space_xl),
  MOS_PROP_TOKEN(MOS_P_PAD_START, T_space_lg),
};
static const mos_cond Page_117_if_0[] = {{MOS_WHEN_SELF_WIDTH, 0, 0, 600}};
static const mos_rule Page_117_rules[] = {{Page_117_if_0, Page_117_when_0, 4}};
static mos_style Page_117 = {Page_117_props, Page_117_rules, 7, 1, 0, 0};
// std/ui/navigation.mos Flow
static const mos_prop Page_121_props[] = {
  MOS_PROP_TOKEN(MOS_P_GAP, T_space_lg), MOS_PROP_U32(MOS_P_ALIGN, MOS_ALIGN_END), MOS_PROP_U32(MOS_P_JUSTIFY, MOS_JUSTIFY_BETWEEN),
};
static mos_style Page_121 = {Page_121_props, NULL, 3, 0, 0, 0};
// std/ui/navigation.mos Column
static const mos_prop Page_122_props[] = {
  MOS_PROP_TOKEN(MOS_P_GAP, T_space_xs),
};
static mos_style Page_122 = {Page_122_props, NULL, 1, 0, 0, 0};
// std/ui/navigation.mos Text
static const mos_prop Page_124_props[] = {
  MOS_PROP_TOKEN(MOS_P_COLOR, T_color_text_muted), MOS_PROP_SLOT(MOS_P_TEXT, 0),
};
static mos_style Page_124 = {Page_124_props, NULL, 2, 0, 1, 0};
// std/ui/fields.mos Column
static const mos_prop Field_10_props[] = {
  MOS_PROP_F32(MOS_P_GAP, 6),
};
static mos_style Field_10 = {Field_10_props, NULL, 1, 0, 0, 0};
// std/ui/fields.mos Row
static const mos_prop TextField_43_props[] = {
  MOS_PROP_LENGTH_TOKEN(MOS_P_HEIGHT, T_control_height), MOS_PROP_TOKEN(MOS_P_PAD_END, T_space_md), MOS_PROP_TOKEN(MOS_P_PAD_START, T_space_md),
  MOS_PROP_TOKEN(MOS_P_GAP, T_space_sm), MOS_PROP_TOKEN(MOS_P_BACKGROUND, T_color_surface_raised), MOS_PROP_F32(MOS_P_BORDER_TOP, 1),
  MOS_PROP_F32(MOS_P_BORDER_END, 1), MOS_PROP_F32(MOS_P_BORDER_BOTTOM, 1), MOS_PROP_F32(MOS_P_BORDER_START, 1),
  MOS_PROP_TOKEN(MOS_P_BORDER_TOP_COLOR, T_color_line_strong), MOS_PROP_TOKEN(MOS_P_RADIUS_TOP_START, T_radius_md),
  MOS_PROP_TOKEN(MOS_P_RADIUS_TOP_END, T_radius_md), MOS_PROP_TOKEN(MOS_P_RADIUS_BOTTOM_END, T_radius_md),
  MOS_PROP_TOKEN(MOS_P_RADIUS_BOTTOM_START, T_radius_md), MOS_PROP_U32(MOS_P_CURSOR, MOS_CURSOR_TEXT), MOS_PROP_TOKEN(MOS_P_ANIMATE, T_motion_quick),
  MOS_PROP_U32(MOS_P_FOCUS_RING, 0), MOS_PROP_TOKEN(MOS_P_BORDER_END_COLOR, T_color_line_strong),
  MOS_PROP_TOKEN(MOS_P_BORDER_BOTTOM_COLOR, T_color_line_strong), MOS_PROP_TOKEN(MOS_P_BORDER_START_COLOR, T_color_line_strong),
};
static const mos_prop TextField_43_when_0[] = {
  MOS_PROP_F32(MOS_P_BORDER_TOP, 1), MOS_PROP_F32(MOS_P_BORDER_END, 1), MOS_PROP_F32(MOS_P_BORDER_BOTTOM, 1), MOS_PROP_F32(MOS_P_BORDER_START, 1),
  MOS_PROP_TOKEN(MOS_P_BORDER_TOP_COLOR, T_color_focus), MOS_PROP_TOKEN(MOS_P_SHADOW, T_shadow_focus),
  MOS_PROP_TOKEN(MOS_P_BORDER_END_COLOR, T_color_focus), MOS_PROP_TOKEN(MOS_P_BORDER_BOTTOM_COLOR, T_color_focus),
  MOS_PROP_TOKEN(MOS_P_BORDER_START_COLOR, T_color_focus),
};
static const mos_cond TextField_43_if_0[] = {{MOS_WHEN_INTERACTION, MOS_IS_FOCUSED, 0, 0}};
static const mos_prop TextField_43_when_1[] = {
  MOS_PROP_F32(MOS_P_OPACITY, 0.55f),
};
static const mos_cond TextField_43_if_1[] = {{MOS_WHEN_INTERACTION, MOS_IS_DISABLED, 0, 0}};
static const mos_rule TextField_43_rules[] = {{TextField_43_if_0, TextField_43_when_0, 9}, {TextField_43_if_1, TextField_43_when_1, 1}};
static mos_style TextField_43 = {TextField_43_props, TextField_43_rules, 20, 2, 0, 0};
// std/ui/fields.mos TextInput
static const mos_prop TextField_55_props[] = {
  MOS_PROP_F32(MOS_P_FILL, 1), MOS_PROP_TOKEN(MOS_P_FONT, T_font_small), MOS_PROP_SLOT(MOS_P_LABEL, 1), MOS_PROP_LARGE(MOS_P_ID, C_s_input),
  MOS_PROP_SLOT(MOS_P_VALUE, 0), MOS_PROP_SLOT(MOS_P_PLACEHOLDER, 2), MOS_PROP_U32(MOS_P_SECURE, false), MOS_PROP_U32(MOS_P_INPUT, MOS_INPUT_TEXT),
  MOS_PROP_TOKEN(MOS_P_CARET_COLOR, T_color_accent), MOS_PROP_TOKEN(MOS_P_SELECTION_COLOR, T_color_selection),
  MOS_PROP_TOKEN(MOS_P_PLACEHOLDER_COLOR, T_color_text_muted),
};
static mos_style TextField_55 = {TextField_55_props, NULL, 11, 0, 3, 0};
// std/ui/fields.mos Row
static const mos_prop Checkbox_120_props[] = {
  MOS_PROP_TOKEN(MOS_P_GAP, T_space_sm), MOS_PROP_U32(MOS_P_ALIGN, MOS_ALIGN_START), MOS_PROP_TOKEN(MOS_P_RADIUS_TOP_START, T_radius_xs),
  MOS_PROP_TOKEN(MOS_P_RADIUS_TOP_END, T_radius_xs), MOS_PROP_TOKEN(MOS_P_RADIUS_BOTTOM_END, T_radius_xs),
  MOS_PROP_TOKEN(MOS_P_RADIUS_BOTTOM_START, T_radius_xs), MOS_PROP_U32(MOS_P_CURSOR, MOS_CURSOR_POINTER), MOS_PROP_U32(MOS_P_ROLE, MOS_ROLE_CHECKBOX),
  MOS_PROP_SLOT(MOS_P_LABEL, 0), MOS_PROP_SLOT(MOS_P_CHECKED, 1),
};
static const mos_prop Checkbox_120_when_0[] = {
  MOS_PROP_F32(MOS_P_OPACITY, 0.5f),
};
static const mos_cond Checkbox_120_if_0[] = {{MOS_WHEN_INTERACTION, MOS_IS_DISABLED, 0, 0}};
static const mos_rule Checkbox_120_rules[] = {{Checkbox_120_if_0, Checkbox_120_when_0, 1}};
static mos_style Checkbox_120 = {Checkbox_120_props, Checkbox_120_rules, 10, 1, 2, 0};
// std/ui/fields.mos Box
static const mos_prop Checkbox_125_props[] = {
  MOS_PROP_EXTENT(MOS_P_WIDTH, MOS_EXTENT_LENGTH, 18), MOS_PROP_EXTENT(MOS_P_HEIGHT, MOS_EXTENT_LENGTH, 18), MOS_PROP_F32(MOS_P_OFFSET_Y, 1),
  MOS_PROP_U32(MOS_P_ALIGN, MOS_ALIGN_CENTER), MOS_PROP_SLOT(MOS_P_BACKGROUND, 0), MOS_PROP_F32(MOS_P_BORDER_TOP, 1),
  MOS_PROP_F32(MOS_P_BORDER_END, 1), MOS_PROP_F32(MOS_P_BORDER_BOTTOM, 1), MOS_PROP_F32(MOS_P_BORDER_START, 1),
  MOS_PROP_SLOT(MOS_P_BORDER_TOP_COLOR, 1), MOS_PROP_TOKEN(MOS_P_RADIUS_TOP_START, T_radius_xs), MOS_PROP_TOKEN(MOS_P_RADIUS_TOP_END, T_radius_xs),
  MOS_PROP_TOKEN(MOS_P_RADIUS_BOTTOM_END, T_radius_xs), MOS_PROP_TOKEN(MOS_P_RADIUS_BOTTOM_START, T_radius_xs),
  MOS_PROP_TOKEN(MOS_P_COLOR, T_color_on_accent), MOS_PROP_TOKEN(MOS_P_ANIMATE, T_motion_quick), MOS_PROP_SLOT(MOS_P_BORDER_END_COLOR, 1),
  MOS_PROP_SLOT(MOS_P_BORDER_BOTTOM_COLOR, 1), MOS_PROP_SLOT(MOS_P_BORDER_START_COLOR, 1),
};
static mos_style Checkbox_125 = {Checkbox_125_props, NULL, 19, 0, 2, 0};
// std/ui/fields.mos Icon
static const mos_prop Checkbox_133_props[] = {
  MOS_PROP_EXTENT(MOS_P_WIDTH, MOS_EXTENT_LENGTH, 14), MOS_PROP_EXTENT(MOS_P_HEIGHT, MOS_EXTENT_LENGTH, 14),
  MOS_PROP_LARGE(MOS_P_ENTER, C_check_enter), MOS_PROP_LARGE(MOS_P_DATA, C_check), MOS_PROP_F32(MOS_P_STROKE_WIDTH, 3),
};
static mos_style Checkbox_133 = {Checkbox_133_props, NULL, 5, 0, 0, 0};
// std/ui/fields.mos Column
static const mos_prop Checkbox_136_props[] = {
  MOS_PROP_F32(MOS_P_FILL, 1),
};
static mos_style Checkbox_136 = {Checkbox_136_props, NULL, 1, 0, 0, 0};
// std/ui/fields.mos Text
static const mos_prop Checkbox_137_props[] = {
  MOS_PROP_TOKEN(MOS_P_FONT, T_font_small), MOS_PROP_SLOT(MOS_P_TEXT, 0),
};
static mos_style Checkbox_137 = {Checkbox_137_props, NULL, 2, 0, 1, 0};
// std/ui/fields.mos Row
static const mos_prop Segments_204_props[] = {
  MOS_PROP_F32(MOS_P_PAD_TOP, 3), MOS_PROP_F32(MOS_P_PAD_END, 3), MOS_PROP_F32(MOS_P_PAD_BOTTOM, 3), MOS_PROP_F32(MOS_P_PAD_START, 3),
  MOS_PROP_TOKEN(MOS_P_GAP, T_space_xxs), MOS_PROP_U32(MOS_P_ALIGN, MOS_ALIGN_STRETCH), MOS_PROP_TOKEN(MOS_P_BACKGROUND, T_color_surface_sunken),
  MOS_PROP_TOKEN(MOS_P_RADIUS_TOP_START, T_radius_md), MOS_PROP_TOKEN(MOS_P_RADIUS_TOP_END, T_radius_md),
  MOS_PROP_TOKEN(MOS_P_RADIUS_BOTTOM_END, T_radius_md), MOS_PROP_TOKEN(MOS_P_RADIUS_BOTTOM_START, T_radius_md),
  MOS_PROP_U32(MOS_P_ROLE, MOS_ROLE_RADIO_GROUP), MOS_PROP_LARGE(MOS_P_LABEL, C_s_show), MOS_PROP_U32(MOS_P_FOCUS_GROUP, MOS_AXIS_HORIZONTAL),
};
static mos_style Segments_204 = {Segments_204_props, NULL, 14, 0, 0, 0};
// std/ui/fields.mos Box
static const mos_prop Segments_207_props[] = {
  MOS_PROP_LENGTH_TOKEN(MOS_P_HEIGHT, T_segments_height), MOS_PROP_F32(MOS_P_FILL, 1), MOS_PROP_TOKEN(MOS_P_PAD_END, T_space_md),
  MOS_PROP_TOKEN(MOS_P_PAD_START, T_space_md), MOS_PROP_U32(MOS_P_ALIGN, MOS_ALIGN_CENTER), MOS_PROP_SLOT(MOS_P_BACKGROUND, 3),
  MOS_PROP_TOKEN(MOS_P_RADIUS_TOP_START, T_radius_sm), MOS_PROP_TOKEN(MOS_P_RADIUS_TOP_END, T_radius_sm),
  MOS_PROP_TOKEN(MOS_P_RADIUS_BOTTOM_END, T_radius_sm), MOS_PROP_TOKEN(MOS_P_RADIUS_BOTTOM_START, T_radius_sm), MOS_PROP_SLOT(MOS_P_SHADOW, 4),
  MOS_PROP_U32(MOS_P_CURSOR, MOS_CURSOR_POINTER), MOS_PROP_SLOT(MOS_P_COLOR, 2), MOS_PROP_TOKEN(MOS_P_FONT, T_font_label),
  MOS_PROP_TOKEN(MOS_P_ANIMATE, T_motion_quick), MOS_PROP_U32(MOS_P_ROLE, MOS_ROLE_RADIO), MOS_PROP_SLOT(MOS_P_LABEL, 0),
  MOS_PROP_SLOT(MOS_P_CHECKED, 1),
};
static mos_style Segments_207 = {Segments_207_props, NULL, 18, 0, 5, 0};
// std/ui/fields.mos Text
static const mos_prop Segments_214_props[] = {
  MOS_PROP_SLOT(MOS_P_TEXT, 0), MOS_PROP_U32(MOS_P_OVERFLOW, MOS_OVERFLOW_ELLIPSIS),
};
static mos_style Segments_214 = {Segments_214_props, NULL, 2, 0, 1, 0};
// std/ui/overlays.mos Layer
static const mos_prop Toasts_199_props[] = {
  MOS_PROP_TOKEN(MOS_P_GAP, T_space_lg), MOS_PROP_U32(MOS_P_ANCHOR, MOS_ANCHOR_WINDOW_BOTTOM),
};
static mos_style Toasts_199 = {Toasts_199_props, NULL, 2, 0, 0, 0};
// std/ui/overlays.mos Column
static const mos_prop Toasts_200_props[] = {
  MOS_PROP_TOKEN(MOS_P_GAP, T_space_sm), MOS_PROP_U32(MOS_P_ALIGN, MOS_ALIGN_CENTER), MOS_PROP_U32(MOS_P_LIVE, MOS_LIVE_POLITE),
};
static mos_style Toasts_200 = {Toasts_200_props, NULL, 3, 0, 0, 0};
// std/ui/overlays.mos Row
static const mos_prop Toasts_202_props[] = {
  MOS_PROP_EXTENT(MOS_P_HEIGHT, MOS_EXTENT_LENGTH, 44), MOS_PROP_SLOT(MOS_P_PAD_END, 0), MOS_PROP_TOKEN(MOS_P_PAD_START, T_space_lg),
  MOS_PROP_TOKEN(MOS_P_GAP, T_space_sm), MOS_PROP_TOKEN(MOS_P_BACKGROUND, T_color_text), MOS_PROP_TOKEN(MOS_P_RADIUS_TOP_START, T_radius_lg),
  MOS_PROP_TOKEN(MOS_P_RADIUS_TOP_END, T_radius_lg), MOS_PROP_TOKEN(MOS_P_RADIUS_BOTTOM_END, T_radius_lg),
  MOS_PROP_TOKEN(MOS_P_RADIUS_BOTTOM_START, T_radius_lg), MOS_PROP_TOKEN(MOS_P_SHADOW, T_shadow_lg), MOS_PROP_TOKEN(MOS_P_COLOR, T_color_surface),
  MOS_PROP_TOKEN(MOS_P_FONT, T_font_small), MOS_PROP_TOKEN(MOS_P_ANIMATE, T_motion_settle), MOS_PROP_LARGE(MOS_P_ENTER, C_toast_enter),
  MOS_PROP_LARGE(MOS_P_EXIT, C_toast_exit), MOS_PROP_U32(MOS_P_ROLE, MOS_ROLE_STATUS),
};
static mos_style Toasts_202 = {Toasts_202_props, NULL, 16, 0, 1, 0};
// std/ui/overlays.mos Icon
static const mos_prop Toasts_208_props[] = {
  MOS_PROP_EXTENT(MOS_P_WIDTH, MOS_EXTENT_LENGTH, 18), MOS_PROP_EXTENT(MOS_P_HEIGHT, MOS_EXTENT_LENGTH, 18),
  MOS_PROP_LARGE(MOS_P_DATA, C_circle_check),
};
static mos_style Toasts_208 = {Toasts_208_props, NULL, 3, 0, 0, 0};
// std/ui/overlays.mos Icon
static const mos_prop Toasts_209_props[] = {
  MOS_PROP_EXTENT(MOS_P_WIDTH, MOS_EXTENT_LENGTH, 18), MOS_PROP_EXTENT(MOS_P_HEIGHT, MOS_EXTENT_LENGTH, 18),
  MOS_PROP_LARGE(MOS_P_DATA, C_circle_exclamation_point),
};
static mos_style Toasts_209 = {Toasts_209_props, NULL, 3, 0, 0, 0};
// std/ui/overlays.mos Text
static const mos_prop Toasts_212_props[] = {
  MOS_PROP_SLOT(MOS_P_TEXT, 0), MOS_PROP_U32(MOS_P_OVERFLOW, MOS_OVERFLOW_ELLIPSIS),
};
static mos_style Toasts_212 = {Toasts_212_props, NULL, 2, 0, 1, 0};
// std/ui/overlays.mos Box
static const mos_prop Toasts_214_props[] = {
  MOS_PROP_EXTENT(MOS_P_HEIGHT, MOS_EXTENT_LENGTH, 36), MOS_PROP_TOKEN(MOS_P_PAD_END, T_space_md), MOS_PROP_TOKEN(MOS_P_PAD_START, T_space_md),
  MOS_PROP_U32(MOS_P_ALIGN, MOS_ALIGN_CENTER), MOS_PROP_TOKEN(MOS_P_RADIUS_TOP_START, T_radius_md), MOS_PROP_TOKEN(MOS_P_RADIUS_TOP_END, T_radius_md),
  MOS_PROP_TOKEN(MOS_P_RADIUS_BOTTOM_END, T_radius_md), MOS_PROP_TOKEN(MOS_P_RADIUS_BOTTOM_START, T_radius_md),
  MOS_PROP_U32(MOS_P_CURSOR, MOS_CURSOR_POINTER), MOS_PROP_LARGE(MOS_P_FONT, C_font_label_semibold), MOS_PROP_U32(MOS_P_ROLE, MOS_ROLE_BUTTON),
  MOS_PROP_TOKEN(MOS_P_FOCUS_RING, T_color_surface),
};
static const mos_prop Toasts_214_when_0[] = {
  MOS_PROP_TOKEN(MOS_P_BACKGROUND, T_toasts_hovered),
};
static const mos_cond Toasts_214_if_0[] = {{MOS_WHEN_INTERACTION, MOS_IS_HOVERED, 0, 0}};
static const mos_rule Toasts_214_rules[] = {{Toasts_214_if_0, Toasts_214_when_0, 1}};
static mos_style Toasts_214 = {Toasts_214_props, Toasts_214_rules, 12, 1, 0, 0};
// std/ui/overlays.mos Text
static const mos_prop Toasts_221_props[] = {
  MOS_PROP_SLOT(MOS_P_TEXT, 0),
};
static mos_style Toasts_221 = {Toasts_221_props, NULL, 1, 0, 1, 0};
// examples/todo.mos:86 Row
static const mos_prop TodoRow_86_props[] = {
  MOS_PROP_F32(MOS_P_MIN_HEIGHT, 44), MOS_PROP_TOKEN(MOS_P_PAD_END, T_space_sm), MOS_PROP_TOKEN(MOS_P_PAD_START, T_space_sm),
  MOS_PROP_TOKEN(MOS_P_GAP, T_space_sm), MOS_PROP_TOKEN(MOS_P_RADIUS_TOP_START, T_radius_md), MOS_PROP_TOKEN(MOS_P_RADIUS_TOP_END, T_radius_md),
  MOS_PROP_TOKEN(MOS_P_RADIUS_BOTTOM_END, T_radius_md), MOS_PROP_TOKEN(MOS_P_RADIUS_BOTTOM_START, T_radius_md),
  MOS_PROP_U32(MOS_P_ROLE, MOS_ROLE_LIST_ITEM),
};
static const mos_prop TodoRow_86_when_0[] = {
  MOS_PROP_TOKEN(MOS_P_BACKGROUND, T_color_hover),
};
static const mos_cond TodoRow_86_if_0[] = {{MOS_WHEN_INTERACTION, MOS_IS_HOVERED, 0, 0}};
static const mos_rule TodoRow_86_rules[] = {{TodoRow_86_if_0, TodoRow_86_when_0, 1}};
static mos_style TodoRow_86 = {TodoRow_86_props, TodoRow_86_rules, 9, 1, 0, 0};
// examples/todo.mos:88 what is set on TextField
static const mos_prop TodoRow_88_props[] = {
  MOS_PROP_F32(MOS_P_FILL, 1), MOS_PROP_U32(MOS_P_AUTOFOCUS, true),
};
static mos_style TodoRow_88 = {TodoRow_88_props, NULL, 2, 0, 0, 0};
// examples/todo.mos:97 what is set on Checkbox
static const mos_prop TodoRow_97_props[] = {
  MOS_PROP_F32(MOS_P_FILL, 1), MOS_PROP_SLOT(MOS_P_OPACITY, 0),
};
static mos_style TodoRow_97 = {TodoRow_97_props, NULL, 2, 0, 1, 0};
// examples/todo.mos:98 and 99 Small of std/ui/buttons.mos on IconButton
static const mos_prop TodoRow_98_props[] = {
  MOS_PROP_LENGTH_TOKEN(MOS_P_WIDTH, T_control_small), MOS_PROP_LENGTH_TOKEN(MOS_P_HEIGHT, T_control_small),
};
static mos_style TodoRow_98 = {TodoRow_98_props, NULL, 2, 0, 0, 0};
// examples/todo.mos:54 Scroll
static const mos_prop App_54_props[] = {
  MOS_PROP_EXTENT(MOS_P_WIDTH, MOS_EXTENT_WEIGHT, 1), MOS_PROP_EXTENT(MOS_P_HEIGHT, MOS_EXTENT_WEIGHT, 1),
};
static mos_style App_54 = {App_54_props, NULL, 2, 0, 0, 0};
// examples/todo.mos:56 Row
static const mos_prop App_56_props[] = {
  MOS_PROP_TOKEN(MOS_P_GAP, T_space_sm),
};
static mos_style App_56 = {App_56_props, NULL, 1, 0, 0, 0};
// examples/todo.mos:57 what is set on TextField
static const mos_prop App_57_props[] = {
  MOS_PROP_F32(MOS_P_FILL, 1), MOS_PROP_U32(MOS_P_AUTOFOCUS, true),
};
static mos_style App_57 = {App_57_props, NULL, 2, 0, 0, 0};
// examples/todo.mos:58 what is set on Button, with Primary of std/ui/buttons.mos
static const mos_prop App_58_props[] = {
  MOS_PROP_TOKEN(MOS_P_BACKGROUND, T_color_accent), MOS_PROP_F32(MOS_P_BORDER_TOP, 0), MOS_PROP_F32(MOS_P_BORDER_END, 0),
  MOS_PROP_F32(MOS_P_BORDER_BOTTOM, 0), MOS_PROP_F32(MOS_P_BORDER_START, 0), MOS_PROP_TOKEN(MOS_P_COLOR, T_color_on_accent),
  MOS_PROP_SLOT(MOS_P_DISABLED, 0),
};
static const mos_prop App_58_when_0[] = {
  MOS_PROP_TOKEN(MOS_P_BACKGROUND, T_color_accent_strong), MOS_PROP_TOKEN(MOS_P_COLOR, T_color_on_accent_strong),
};
static const mos_cond App_58_if_0[] = {{MOS_WHEN_INTERACTION, MOS_IS_HOVERED, 0, 0}};
static const mos_prop App_58_when_1[] = {
  MOS_PROP_TOKEN(MOS_P_BACKGROUND, T_color_accent_strong), MOS_PROP_F32(MOS_P_SCALE, 0.98f), MOS_PROP_TOKEN(MOS_P_COLOR, T_color_on_accent_strong),
};
static const mos_cond App_58_if_1[] = {{MOS_WHEN_INTERACTION, MOS_IS_PRESSED, 0, 0}};
static const mos_rule App_58_rules[] = {{App_58_if_0, App_58_when_0, 2}, {App_58_if_1, App_58_when_1, 3}};
static mos_style App_58 = {App_58_props, App_58_rules, 7, 2, 1, 0};
// examples/todo.mos:64 Column
static const mos_prop App_64_props[] = {
  MOS_PROP_TOKEN(MOS_P_GAP, T_space_xs), MOS_PROP_U32(MOS_P_ROLE, MOS_ROLE_LIST),
};
static mos_style App_64 = {App_64_props, NULL, 2, 0, 0, 0};
// examples/todo.mos:66 what is set on TodoRow
static const mos_prop App_66_props[] = {
  MOS_PROP_TOKEN(MOS_P_ANIMATE, T_motion_settle), MOS_PROP_LARGE(MOS_P_ENTER, C_expand), MOS_PROP_LARGE(MOS_P_EXIT, C_expand),
};
static mos_style App_66 = {App_66_props, NULL, 3, 0, 0, 0};
// examples/todo.mos:73 Row
static mos_style App_73 = {NULL, NULL, 0, 0, 0, 0};
// examples/todo.mos:73 what is set on Button, with Quiet and Small of std/ui/buttons.mos
static const mos_prop App_73b_props[] = {
  MOS_PROP_LENGTH_TOKEN(MOS_P_HEIGHT, T_control_small), MOS_PROP_TOKEN(MOS_P_PAD_END, T_space_md), MOS_PROP_TOKEN(MOS_P_PAD_START, T_space_md),
  MOS_PROP_U32(MOS_P_BACKGROUND, 0), MOS_PROP_F32(MOS_P_BORDER_TOP, 0), MOS_PROP_F32(MOS_P_BORDER_END, 0), MOS_PROP_F32(MOS_P_BORDER_BOTTOM, 0),
  MOS_PROP_F32(MOS_P_BORDER_START, 0), MOS_PROP_TOKEN(MOS_P_RADIUS_TOP_START, T_radius_sm), MOS_PROP_TOKEN(MOS_P_RADIUS_TOP_END, T_radius_sm),
  MOS_PROP_TOKEN(MOS_P_RADIUS_BOTTOM_END, T_radius_sm), MOS_PROP_TOKEN(MOS_P_RADIUS_BOTTOM_START, T_radius_sm),
  MOS_PROP_LARGE(MOS_P_SHADOW, C_no_shadow), MOS_PROP_LARGE(MOS_P_FONT, C_font_label_small),
};
static const mos_prop App_73b_when_0[] = {
  MOS_PROP_TOKEN(MOS_P_BACKGROUND, T_color_hover),
};
static const mos_cond App_73b_if_0[] = {{MOS_WHEN_INTERACTION, MOS_IS_HOVERED, 0, 0}};
static const mos_prop App_73b_when_1[] = {
  MOS_PROP_TOKEN(MOS_P_BACKGROUND, T_color_press),
};
static const mos_cond App_73b_if_1[] = {{MOS_WHEN_INTERACTION, MOS_IS_PRESSED, 0, 0}};
static const mos_rule App_73b_rules[] = {{App_73b_if_0, App_73b_when_0, 1}, {App_73b_if_1, App_73b_when_1, 1}};
static mos_style App_73b = {App_73b_props, App_73b_rules, 14, 2, 0, 0};

// Types ----------------------------------------------------------------------------------------------------------------

static void IconData_drop(mos_icon *x) { mos_str_drop(x->path), mos_str_drop(x->name); }

typedef struct Todo {
  mos_str id, text;
  bool done;
} Todo;
MOS_INLINE void Todo_keep(const Todo *x) { mos_keep(x->id), mos_keep(x->text); }
MOS_INLINE void Todo_drop(Todo *x) { mos_str_drop(x->text), mos_str_drop(x->id); }
MOS_INLINE Todo Todo_copy(const Todo *x) { return Todo_keep(x), *x; }
MOS_INLINE void Todo_set(Todo *slot, Todo value) {
  Todo old = *slot;
  *slot = value;
  Todo_drop(&old);
}
MOS_INLINE bool Todo_eq(const Todo *a, const Todo *b) { return a->done == b->done && mos_str_eq(a->id, b->id) && mos_str_eq(a->text, b->text); }
MOS_TYPE(Todo)
MOS_LIST(List_Todo, Todo, Todo_type)
MOS_LIST_EQ(List_Todo, Todo_eq)

static void Todo_write(mos_writer *w, const Todo *x) {
  mos_json_open(w, '{');
  MOS_JSON_NAME(w, "id"), mos_json_str(w, x->id);
  MOS_JSON_NAME(w, "text"), mos_json_str(w, x->text);
  MOS_JSON_NAME(w, "done"), mos_json_bool(w, x->done);
  mos_json_close(w, '}');
}
static bool Todo_read(mos_reader *r, Todo *out) {
  static const char *const names[] = {"id", "text", "done"};
  mos_spot at[3 + 1];
  if (!mos_json_fields(r, names, 3, at)) return false;
  for (uint32_t i; (i = mos_json_field(r, at, 3)) < 3;) {
    bool ok = false;
    switch (i) {
      case 0: ok = mos_json_read_str(r, &out->id); break;
      case 1: ok = mos_json_read_str(r, &out->text); break;
      case 2: ok = mos_json_read_bool(r, &out->done); break;
    }
    if (!ok) {
      mos_json_in_field(r, names, at, i);
      goto fail;
    }
  }
  if (!mos_json_has(at[0])) {
    mos_json_no_field(r, "id");
    goto fail;
  }
  if (!mos_json_has(at[1])) {
    mos_json_no_field(r, "text");
    goto fail;
  }
  if (!mos_json_has(at[2])) out->done = false;
  return true;
fail:
  if (mos_json_has(at[1])) mos_str_drop(out->text);
  if (mos_json_has(at[0])) mos_str_drop(out->id);
  return false;
}
MOS_JSON_LIST(List_Todo, Todo, Todo_write, Todo_read)

typedef struct Result_List_Todo_JsonError {
  uint8_t tag; // ok, error
  union {
    List_Todo ok;
    mos_json_error error;
  } as;
} Result_List_Todo_JsonError;
static void Result_List_Todo_JsonError_drop(Result_List_Todo_JsonError *x) {
  if (x->tag == 0) List_Todo_drop(x->as.ok);
  else mos_str_drop(x->as.error.path), mos_str_drop(x->as.error.message);
}
static mos_str encode_List_Todo(List_Todo value) {
  mos_writer w;
  mos_json_begin(&w, false);
  List_Todo_write(&w, &value);
  return mos_json_text(&w);
}
static Result_List_Todo_JsonError decode_List_Todo(mos_str text) {
  Result_List_Todo_JsonError result = {0};
  mos_reader r;
  result.tag = mos_json_start(&r, text) && List_Todo_read(&r, &result.as.ok) ? 0 : 1;
  mos_json_stop(&r);
  if (result.tag == 1) result.as.error = r.error;
  return result;
}

typedef uint8_t Show;
enum { SHOW_ALL, SHOW_OPEN, SHOW_DONE };
MOS_LIST(List_Show, Show, mos_plain1)
static MOS_LIST_LITERAL(Show_all, Show, 3) = MOS_ITEMS(3, SHOW_ALL, SHOW_OPEN, SHOW_DONE);
static mos_str Show_title(Show self) {
#line 14 "examples/todo.mos"
  switch (self) {
    case SHOW_ALL: return MOS_STR(s_all);
    case SHOW_OPEN: return MOS_STR(s_open);
    case SHOW_DONE: return MOS_STR(s_done);
  }
  MOS_UNREACHABLE();
}
#line 620 "todo.c"
static bool Show_accepts(Show self, const Todo *todo) {
#line 15 "examples/todo.mos"
  switch (self) {
    case SHOW_ALL: return true;
    case SHOW_OPEN: return !todo->done;
    case SHOW_DONE: return todo->done;
  }
  MOS_UNREACHABLE();
}
#line 630 "todo.c"

typedef uint8_t Tone;
enum { TONE_NEUTRAL, TONE_ACCENT, TONE_SUCCESS, TONE_WARNING, TONE_DANGER };

MOS_FN0(Fn_void, void)

typedef struct Toast {
  int32_t id;
  mos_str text;
  Tone tone;
  mos_str action;
  Fn_void run;
} Toast;
MOS_INLINE void Toast_keep(const Toast *x) { mos_keep(x->text), mos_keep(x->action), mos_keep(x->run); }
MOS_INLINE void Toast_drop(Toast *x) { Fn_void_drop(x->run), mos_str_drop(x->action), mos_str_drop(x->text); }
MOS_INLINE Toast Toast_copy(const Toast *x) { return Toast_keep(x), *x; }
MOS_INLINE void Toast_set(Toast *slot, Toast value) {
  Toast old = *slot;
  *slot = value;
  Toast_drop(&old);
}
MOS_TYPE(Toast)
MOS_LIST(List_Toast, Toast, Toast_type)

// std/core/services.mos:24 ---------------------------------------------------------------------------------------------

static int32_t random_int(int32_t low, int32_t high) {
#line 28 "std/core/services.mos"
  return mos_add_i32(low, mos_floor_i32(mos_random_float() * ((double)high - (double)low + 1.0), MOS_AT(5, 28)), MOS_AT(5, 28));
}
#line 661 "todo.c"
static mos_str random_id(void) {
#line 30 "std/core/services.mos"
  mos_strs t1 = mos_strs_new(12);
  for (int32_t i = 1; i <= 12; i++) {
    mos_str t2 = mos_str_slice(MOS_STR(s_letters), random_int(0, 35), INT32_MAX);
    mos_strs_push(&t1, mos_str_slice(t2, 0, 1));
    mos_str_drop(t2);
  }
  mos_str t3 = mos_strs_join(t1, MOS_EMPTY);
  mos_strs_drop(t1);
  return t3;
}
#line 674 "todo.c"

// examples/todo.mos:18 -------------------------------------------------------------------------------------------------

typedef struct todos {
  mos_inst inst;
  mos_source source;
  List_Todo items;
  int32_t left;
  List_Todo watched_34; // what `watch items` saw last
} todos;
enum { TODOS_ITEMS = 1, TODOS_LEFT = 2 };

static int32_t todos_left(todos *self) {
  if (self->inst.frame.stale & TODOS_LEFT) {
    self->inst.frame.stale &= ~(uint32_t)TODOS_LEFT;
#line 21 "examples/todo.mos"
    int32_t value = 0;
    MOS_EACH(Todo, t, self->items) {
      if (!t->done) value = mos_add_i32(value, 1, MOS_AT(6, 99));
    }
    if (value != self->left) self->left = value, self->inst.frame.dirty |= TODOS_LEFT;
  }
  return self->left;
}
#line 699 "todo.c"

static void todos_add(todos *self, mos_str text) {
#line 23 "examples/todo.mos"
  List_Todo_push(&self->items, (Todo){random_id(), mos_str_keep(text), false});
  mos_changed(&self->inst, TODOS_ITEMS, TODOS_LEFT);
}
#line 706 "todo.c"
static void todos_toggle(todos *self, mos_str id) {
#line 25 "examples/todo.mos"
  List_Todo t1 = List_Todo_keep(self->items);
  for (int32_t i = 0, end = (int32_t)t1->head.count; i < end; i++) {
    const Todo *t = &t1->at[i];
    if (!mos_str_eq(t->id, id)) continue;
    bool t2 = !t->done;
    List_Todo_change(&self->items, i, MOS_AT(1, 25))->done = t2;
    mos_changed(&self->inst, TODOS_ITEMS, TODOS_LEFT);
  }
  List_Todo_drop(t1);
}
#line 719 "todo.c"
static void todos_remove(todos *self, mos_str id) {
#line 31 "examples/todo.mos"
  Todo *xs = List_Todo_own(&self->items);
  uint32_t stay = 0;
  for (uint32_t i = 0, end = self->items->head.count; i < end; i++) {
    if (!mos_str_eq(xs[i].id, id)) xs[stay++] = xs[i];
    else Todo_drop(&xs[i]);
  }
  List_Todo_cut(self->items, stay);
  mos_changed(&self->inst, TODOS_ITEMS, TODOS_LEFT);
}
#line 731 "todo.c"
static void todos_rename(todos *self, mos_str id, mos_str text) {
#line 28 "examples/todo.mos"
  mos_str t1 = mos_str_trim(text);
  bool t2 = mos_str_is_empty(t1);
  mos_str_drop(t1);
  if (t2) {
    todos_remove(self, id);
    return;
  }
#line 29 "examples/todo.mos"
  List_Todo t3 = List_Todo_keep(self->items);
  for (int32_t i = 0, end = (int32_t)t3->head.count; i < end; i++) {
    if (!mos_str_eq(t3->at[i].id, id)) continue;
    mos_str t4 = mos_str_trim(text);
    mos_str_set(&List_Todo_change(&self->items, i, MOS_AT(1, 29))->text, t4);
    mos_changed(&self->inst, TODOS_ITEMS, TODOS_LEFT);
  }
  List_Todo_drop(t3);
}
#line 751 "todo.c"
static void todos_clear_done(todos *self) {
#line 32 "examples/todo.mos"
  Todo *xs = List_Todo_own(&self->items);
  uint32_t stay = 0;
  for (uint32_t i = 0, end = self->items->head.count; i < end; i++) {
    if (!xs[i].done) xs[stay++] = xs[i];
    else Todo_drop(&xs[i]);
  }
  List_Todo_cut(self->items, stay);
  mos_changed(&self->inst, TODOS_ITEMS, TODOS_LEFT);
}
#line 763 "todo.c"

static bool todos_watch(mos_inst *i) {
  todos *self = (todos *)i;
  bool started = false;
#line 34 "examples/todo.mos"
  if (!List_Todo_eq(self->items, self->watched_34)) {
    started = true;
    List_Todo_set(&self->watched_34, List_Todo_keep(self->items));
    mos_str t1 = encode_List_Todo(self->items);
    mos_storage_set(MOS_STR(s_todos), t1);
    mos_str_drop(t1);
  }
  return started;
}
#line 778 "todo.c"
static bool todos_spread(mos_inst *i) {
  todos_left((todos *)i);
  return mos_source_changed(&((todos *)i)->source, i->frame.dirty);
}
static void todos_tell(mos_inst *i, uint32_t cells) { mos_source_stale(&((todos *)i)->source, cells); }
static void todos_drop(mos_frame *f) {
  todos *self = (todos *)f;
  List_Todo_drop(self->watched_34), List_Todo_drop(self->items);
}
static const mos_kind todos_kind = {.name = "todos", .size = sizeof(todos), .drop = todos_drop, .watch = todos_watch, .spread = todos_spread, .tell = todos_tell};
static void *todos_made;
static todos *todos_use(void) {
  if (todos_made) return todos_made;
  todos *self = mos_frame_new(&todos_kind, MOS_FRAME_INST, NULL, 0, 0);
#line 20 "examples/todo.mos"
  mos_str t1 = mos_storage_get(MOS_STR(s_todos));
  Result_List_Todo_JsonError t2 = decode_List_Todo(t1 ? t1 : MOS_STR(s_no_items));
  mos_str_drop_some(t1);
  if (t2.tag == 0) self->items = t2.as.ok;
  else Result_List_Todo_JsonError_drop(&t2), self->items = List_Todo_new(0);
  self->inst.frame.stale = TODOS_LEFT;
  todos_left(self);
  self->watched_34 = List_Todo_keep(self->items);
  mos_global_add(&self->inst, &todos_made);
  return todos_made = self;
}
#line 805 "todo.c"

// std/ui/overlays.mos:175 ----------------------------------------------------------------------------------------------

typedef struct toasts {
  mos_inst inst;
  mos_source source;
  List_Toast shown;
  int32_t next_id;
} toasts;
enum { TOASTS_SHOWN = 1 }; // nothing looks at `next_id`

static void toasts_close(toasts *self, int32_t id) {
#line 188 "std/ui/overlays.mos"
  Toast *xs = List_Toast_own(&self->shown);
  uint32_t stay = 0;
  for (uint32_t i = 0, end = self->shown->head.count; i < end; i++) {
    if (xs[i].id != id) xs[stay++] = xs[i];
    else Toast_drop(&xs[i]);
  }
  List_Toast_cut(self->shown, stay);
  mos_changed(&self->inst, TOASTS_SHOWN, 0);
}
#line 828 "todo.c"

typedef struct toasts_expire_frame {
  mos_task task;
  toasts *self;
  int32_t id;
  double after;
} toasts_expire_frame;
static bool toasts_expire_run(mos_task *task) {
  toasts_expire_frame *f = (toasts_expire_frame *)task;
  switch (task->state) {
    case 0:
#line 190 "std/ui/overlays.mos"
      mos_wait_start(task, 1);
      mos_wait_for(task, 0, 0, mos_sleep(f->after));
      if (task->waiting) return false;
      MOS_FALLTHROUGH;
    case 1:
#line 191 "std/ui/overlays.mos"
      toasts_close(f->self, f->id);
      return true;
  }
  MOS_UNREACHABLE();
}
#line 852 "todo.c"
static const mos_task_kind toasts_expire_kind = {sizeof(toasts_expire_frame), 0, 0, toasts_expire_run, NULL, NULL};
static mos_task *toasts_expire(toasts *self, int32_t id, double after) {
  toasts_expire_frame frame = {.task = {.kind = &toasts_expire_kind}, .self = self, .id = id, .after = after};
  return mos_task_go(&frame.task);
}

static void toasts_show(toasts *self, mos_str text, Tone tone, mos_str action, Fn_void run) {
#line 182 "std/ui/overlays.mos"
  Toast toast = {self->next_id, mos_str_keep(text), tone, mos_str_keep(action), Fn_void_keep(run)};
#line 183 "std/ui/overlays.mos"
  self->next_id = mos_add_i32(self->next_id, 1, MOS_AT(4, 183));
#line 184 "std/ui/overlays.mos"
  List_Toast_push(&self->shown, Toast_copy(&toast));
  mos_changed(&self->inst, TOASTS_SHOWN, 0);
#line 185 "std/ui/overlays.mos"
  mos_task_own(&self->inst, toasts_expire(self, toast.id, mos_str_is_empty(action) ? 4000.0 : 8000.0));
  Toast_drop(&toast);
}
#line 871 "todo.c"
static void toasts_show_run(const struct Fn_void_data *fn) { MOS_UNUSED(fn); } // the default of `run`
static const struct Fn_void_data toasts_show_run_fn = {MOS_FN_STATIC, toasts_show_run};

static bool toasts_spread(mos_inst *i) { return mos_source_changed(&((toasts *)i)->source, i->frame.dirty); }
static void toasts_tell(mos_inst *i, uint32_t cells) { mos_source_stale(&((toasts *)i)->source, cells); }
static void toasts_drop(mos_frame *f) { List_Toast_drop(((toasts *)f)->shown); }
static const mos_kind toasts_kind = {.name = "toasts", .size = sizeof(toasts), .drop = toasts_drop, .spread = toasts_spread, .tell = toasts_tell};
static void *toasts_made;
static toasts *toasts_use(void) {
  if (toasts_made) return toasts_made;
  toasts *self = mos_frame_new(&toasts_kind, MOS_FRAME_INST, NULL, 0, 0);
  self->shown = List_Toast_new(0);
  self->next_id = 1;
  mos_global_add(&self->inst, &toasts_made);
  return toasts_made = self;
}

// std/ui/buttons.mos:6 ------------------------------------------------------------------------------------------------
// No use sets `icon` or `busy`: what depends on them isn't here.

typedef struct Button_events {
  void (*click)(void *cx);
} Button_events;
typedef struct Button {
  mos_inst inst;
  const Button_events *on; // what the use listens to, and the frame where it is written
  void *cx;
  mos_view children;
  mos_slot slot_27;
} Button;
enum { BUTTON_CHILDREN = 1 };

static mos_node Button_at(mos_frame *f, uint32_t pos, uint32_t index) {
  MOS_UNUSED(f), MOS_UNUSED(index);
  return pos == 2 ? 0 : MOS_END; // in Row 13, after `children`
}
static void Button_show(Button *self, uint32_t dirty) {
#line 26 "std/ui/buttons.mos"
  if (dirty & BUTTON_CHILDREN) {
    mos_walk(&self->inst.frame, 1);
    mos_slot_change(&self->slot_27, self->children, &self->inst.frame, 1, self->inst.frame.root);
  }
}
#line 915 "todo.c"
static void Button_update(mos_frame *f, uint32_t dirty) { Button_show((Button *)f, dirty); }
static bool Button_13_click(void *cx, const void *data) {
  Button *self = cx;
  MOS_UNUSED(data);
#line 19 "std/ui/buttons.mos"
  if (self->on && self->on->click) self->on->click(self->cx);
  return true;
}
#line 924 "todo.c"
static const mos_handler Button_13_on[] = {{MOS_ON_CLICK, Button_13_click}};
static void Button_remove(mos_frame *f) {
  Button *self = (Button *)f;
  self->on = NULL;
  mos_slot_remove(&self->slot_27, false);
}
static void Button_drop(mos_frame *f) { mos_view_drop(((Button *)f)->children); }
static const mos_kind Button_kind = {.name = "Button", .size = sizeof(Button), .update = Button_update, .remove = Button_remove, .drop = Button_drop, .at = Button_at};

static Button *Button_new(mos_frame *up, uint32_t pos, mos_node parent, mos_node before, const Button_events *on, void *cx, mos_view children) {
  Button *self = mos_frame_new(&Button_kind, MOS_FRAME_INST, up, pos, parent);
  mos_frame *f = &self->inst.frame;
  self->on = on, self->cx = cx;
  self->children = children;
#line 12 "std/ui/buttons.mos"
  f->root = mos_node_new(parent, before, MOS_NODE_ROW, &Button_13);
  mos_node_on(f->root, Button_13_on, 1, self);
  Button_show(self, UINT32_MAX);
  return self;
}
#line 945 "todo.c"

// std/ui/overlays.mos:8 ------------------------------------------------------------------------------------------------

typedef struct Tooltip {
  mos_inst inst;
  mos_str text;
  mos_node text_16;
} Tooltip;
enum { TOOLTIP_TEXT = 1 };
static void Tooltip_show(Tooltip *self, uint32_t dirty) {
#line 16 "std/ui/overlays.mos"
  if (dirty & TOOLTIP_TEXT) mos_set_str(self->text_16, MOS_AT_SLOT(0, 0), mos_str_keep(self->text));
}
#line 959 "todo.c"
static void Tooltip_update(mos_frame *f, uint32_t dirty) { Tooltip_show((Tooltip *)f, dirty); }
static void Tooltip_drop(mos_frame *f) { mos_str_drop(((Tooltip *)f)->text); }
static const mos_kind Tooltip_kind = {.name = "Tooltip", .size = sizeof(Tooltip), .update = Tooltip_update, .drop = Tooltip_drop};
static Tooltip *Tooltip_new(mos_frame *up, uint32_t pos, mos_node parent, mos_node before, mos_str text) {
  Tooltip *self = mos_frame_new(&Tooltip_kind, MOS_FRAME_INST, up, pos, parent);
  mos_frame *f = &self->inst.frame;
  self->text = text;
#line 11 "std/ui/overlays.mos"
  f->root = mos_node_new(parent, before, MOS_NODE_LAYER, &Tooltip_11);
#line 15 "std/ui/overlays.mos"
  mos_node row_15 = mos_node_new(f->root, 0, MOS_NODE_ROW, &Tooltip_15);
#line 16 "std/ui/overlays.mos"
  self->text_16 = mos_node_new(row_15, 0, MOS_NODE_TEXT, &Tooltip_16);
  Tooltip_show(self, UINT32_MAX);
  return self;
}
#line 976 "todo.c"
static void Tooltip_set_text(Tooltip *self, mos_str text) { mos_prop_str(&self->inst, &self->text, text, TOOLTIP_TEXT, 0); }

// std/ui/buttons.mos:71 ------------------------------------------------------------------------------------------------

typedef struct IconButton_events {
  void (*click)(void *cx);
} IconButton_events;
typedef struct IconButton {
  mos_inst inst;
  const IconButton_events *on;
  void *cx;
  mos_icon icon;
  mos_str label;
  mos_node icon_87;
  Tooltip *tooltip_88;
} IconButton;
enum { ICONBUTTON_ICON = 1, ICONBUTTON_LABEL = 2 };
static void IconButton_show(IconButton *self, uint32_t dirty) {
#line 79 "std/ui/buttons.mos"
  if (dirty & ICONBUTTON_LABEL) mos_set_str(self->inst.frame.root, MOS_AT_SLOT(0, 0), mos_str_keep(self->label));
#line 87 "std/ui/buttons.mos"
  if (dirty & ICONBUTTON_ICON) mos_set_icon(self->icon_87, MOS_AT_SLOT(0, 0), &self->icon);
#line 88 "std/ui/buttons.mos"
  if (dirty & ICONBUTTON_LABEL) {
    mos_walk(&self->inst.frame, 1);
    Tooltip_set_text(self->tooltip_88, mos_str_keep(self->label));
    mos_frame_update(&self->tooltip_88->inst.frame);
  }
}
#line 1006 "todo.c"
static void IconButton_update(mos_frame *f, uint32_t dirty) { IconButton_show((IconButton *)f, dirty); }
static bool IconButton_78_click(void *cx, const void *data) {
  IconButton *self = cx;
  MOS_UNUSED(data);
#line 85 "std/ui/buttons.mos"
  if (self->on && self->on->click) self->on->click(self->cx);
  return true;
}
#line 1015 "todo.c"
static const mos_handler IconButton_78_on[] = {{MOS_ON_CLICK, IconButton_78_click}};
static void IconButton_remove(mos_frame *f) {
  IconButton *self = (IconButton *)f;
  self->on = NULL;
  mos_frame_remove(&self->tooltip_88->inst.frame, false);
}
static void IconButton_drop(mos_frame *f) {
  IconButton *self = (IconButton *)f;
  mos_str_drop(self->label), IconData_drop(&self->icon);
}
static const mos_kind IconButton_kind = {.name = "IconButton", .size = sizeof(IconButton), .update = IconButton_update, .remove = IconButton_remove, .drop = IconButton_drop};
static IconButton *IconButton_new(mos_frame *up, uint32_t pos, mos_node parent, mos_node before, const IconButton_events *on, void *cx, mos_icon icon, mos_str label) {
  IconButton *self = mos_frame_new(&IconButton_kind, MOS_FRAME_INST, up, pos, parent);
  mos_frame *f = &self->inst.frame;
  self->on = on, self->cx = cx;
  self->icon = icon, self->label = label;
#line 78 "std/ui/buttons.mos"
  f->root = mos_node_new(parent, before, MOS_NODE_BOX, &IconButton_78);
  mos_node_on(f->root, IconButton_78_on, 1, self);
#line 87 "std/ui/buttons.mos"
  self->icon_87 = mos_node_new(f->root, 0, MOS_NODE_ICON, &IconButton_87);
#line 88 "std/ui/buttons.mos"
  self->tooltip_88 = Tooltip_new(f, 1, f->root, 0, mos_str_keep(self->label));
  IconButton_show(self, UINT32_MAX);
  return self;
}
#line 1042 "todo.c"
static void IconButton_set_label(IconButton *self, mos_str label) { mos_prop_str(&self->inst, &self->label, label, ICONBUTTON_LABEL, 0); }

// std/ui/basics.mos:20 -------------------------------------------------------------------------------------------------
// Each use has a constant `level`, but not the same one.

typedef struct Heading {
  mos_inst inst;
  mos_str text;
  int32_t level;
} Heading;
enum { HEADING_TEXT = 1, HEADING_LEVEL = 2 };
static void Heading_show(Heading *self, uint32_t dirty) {
  mos_node root = self->inst.frame.root;
#line 25 "std/ui/basics.mos"
  if (dirty & HEADING_TEXT) mos_set_str(root, MOS_AT_SLOT(0, 0), mos_str_keep(self->text));
  if (dirty & HEADING_LEVEL) mos_set_i32(root, MOS_AT_SLOT(0, 1), self->level);
#line 26 "std/ui/basics.mos"
  if (dirty & HEADING_LEVEL) mos_set_token(root, MOS_AT_SLOT(0, 2), self->level == 1 ? T_font_title : self->level == 2 ? T_font_heading : T_font_label);
}
#line 1062 "todo.c"
static void Heading_update(mos_frame *f, uint32_t dirty) { Heading_show((Heading *)f, dirty); }
static void Heading_drop(mos_frame *f) { mos_str_drop(((Heading *)f)->text); }
static const mos_kind Heading_kind = {.name = "Heading", .size = sizeof(Heading), .update = Heading_update, .drop = Heading_drop};
static Heading *Heading_new(mos_frame *up, uint32_t pos, mos_node parent, mos_node before, mos_str text, int32_t level) {
  Heading *self = mos_frame_new(&Heading_kind, MOS_FRAME_INST, up, pos, parent);
  self->text = text, self->level = level;
#line 25 "std/ui/basics.mos"
  self->inst.frame.root = mos_node_new(parent, before, MOS_NODE_TEXT, &Heading_24);
  Heading_show(self, UINT32_MAX);
  return self;
}
#line 1074 "todo.c"

// std/ui/basics.mos:198 ------------------------------------------------------------------------------------------------
// Used once, and everything it is given is constant.

typedef struct EmptyState {
  mos_inst inst;
  Heading *heading_209;
} EmptyState;
static void EmptyState_remove(mos_frame *f) { mos_frame_remove(&((EmptyState *)f)->heading_209->inst.frame, false); }
static const mos_kind EmptyState_kind = {.name = "EmptyState", .size = sizeof(EmptyState), .remove = EmptyState_remove};
static EmptyState *EmptyState_new(mos_frame *up, uint32_t pos, mos_node parent, mos_node before) {
  EmptyState *self = mos_frame_new(&EmptyState_kind, MOS_FRAME_INST, up, pos, parent);
  mos_frame *f = &self->inst.frame;
#line 204 "std/ui/basics.mos"
  f->root = mos_node_new(parent, before, MOS_NODE_COLUMN, &EmptyState_204);
#line 206 "std/ui/basics.mos"
  mos_node box_206 = mos_node_new(f->root, 0, MOS_NODE_BOX, &EmptyState_206);
  mos_node_new(box_206, 0, MOS_NODE_ICON, &EmptyState_206b);
#line 207 "std/ui/basics.mos"
  mos_node_new(f->root, 0, MOS_NODE_BOX, &EmptyState_207);
#line 209 "std/ui/basics.mos"
  self->heading_209 = Heading_new(f, 1, f->root, 0, MOS_STR(s_nothing), 3);
#line 210 "std/ui/basics.mos"
  mos_node_new(f->root, 0, MOS_NODE_TEXT, &EmptyState_210);
#line 211 "std/ui/basics.mos"
  mos_node_new(f->root, 0, MOS_NODE_BOX, &EmptyState_211);
  return self;
}
#line 1103 "todo.c"

// std/ui/navigation.mos:109 --------------------------------------------------------------------------------------------
// `title` is constant, and no use gives `actions`.

typedef struct Page {
  mos_inst inst;
  mos_str subtitle;
  mos_view children;
  mos_node column_117, column_122, text_124;
  Heading *heading_123;
  mos_slot slot_128;
} Page;
enum { PAGE_SUBTITLE = 1, PAGE_CHILDREN = 2 };

static mos_node Page_at(mos_frame *f, uint32_t pos, uint32_t index) {
  MOS_UNUSED(f), MOS_UNUSED(index);
  switch (pos) {
    case 3: // in Column 122, after `if` 124
    case 5: // in Column 117, after `children`
      return 0;
  }
  return MOS_END;
}
static void Page_show(Page *self, uint32_t dirty) {
  mos_frame *f = &self->inst.frame;
  if (dirty & PAGE_SUBTITLE) {
#line 124 "std/ui/navigation.mos"
    mos_walk(f, 2);
    bool branch = !mos_str_is_empty(self->subtitle);
    if (branch && !self->text_124) self->text_124 = mos_node_new(self->column_122, mos_node_after(f, 2), MOS_NODE_TEXT, &Page_124);
    if (!branch && self->text_124) mos_node_remove(self->text_124), self->text_124 = 0;
    if (branch) mos_set_str(self->text_124, MOS_AT_SLOT(0, 0), mos_str_keep(self->subtitle));
  }
#line 128 "std/ui/navigation.mos"
  if (dirty & PAGE_CHILDREN) {
    mos_walk(f, 4);
    mos_slot_change(&self->slot_128, self->children, f, 4, self->column_117);
  }
}
#line 1143 "todo.c"
static void Page_update(mos_frame *f, uint32_t dirty) { Page_show((Page *)f, dirty); }
static void Page_remove(mos_frame *f) {
  Page *self = (Page *)f;
  mos_slot_remove(&self->slot_128, false);
  mos_frame_remove(&self->heading_123->inst.frame, false);
}
static void Page_drop(mos_frame *f) {
  Page *self = (Page *)f;
  mos_view_drop(self->children), mos_str_drop(self->subtitle);
}
static const mos_kind Page_kind = {.name = "Page", .size = sizeof(Page), .update = Page_update, .remove = Page_remove, .drop = Page_drop, .at = Page_at};
static Page *Page_new(mos_frame *up, uint32_t pos, mos_node parent, mos_node before, mos_str subtitle, mos_view children) {
  Page *self = mos_frame_new(&Page_kind, MOS_FRAME_INST, up, pos, parent);
  mos_frame *f = &self->inst.frame;
  self->subtitle = subtitle, self->children = children;
#line 116 "std/ui/navigation.mos"
  f->root = mos_node_new(parent, before, MOS_NODE_COLUMN, &Page_116);
#line 118 "std/ui/navigation.mos"
  self->column_117 = mos_node_new(f->root, 0, MOS_NODE_COLUMN, &Page_117);
#line 121 "std/ui/navigation.mos"
  mos_node flow_121 = mos_node_new(self->column_117, 0, MOS_NODE_FLOW, &Page_121);
#line 122 "std/ui/navigation.mos"
  self->column_122 = mos_node_new(flow_121, 0, MOS_NODE_COLUMN, &Page_122);
#line 123 "std/ui/navigation.mos"
  self->heading_123 = Heading_new(f, 1, self->column_122, 0, MOS_STR(s_to_do), 1);
  Page_show(self, UINT32_MAX);
  return self;
}
#line 1172 "todo.c"
static void Page_set_subtitle(Page *self, mos_str subtitle) { mos_prop_str(&self->inst, &self->subtitle, subtitle, PAGE_SUBTITLE, 0); }

// std/ui/fields.mos:4 --------------------------------------------------------------------------------------------------
// `label`, `hint` and `error` are always empty.

typedef struct Field {
  mos_inst inst;
  mos_view children;
  mos_slot slot_12;
} Field;
enum { FIELD_CHILDREN = 1 };
static mos_node Field_at(mos_frame *f, uint32_t pos, uint32_t index) {
  MOS_UNUSED(f), MOS_UNUSED(index);
  return pos == 2 ? 0 : MOS_END; // in Column 10, after `children`
}
static void Field_show(Field *self, uint32_t dirty) {
#line 12 "std/ui/fields.mos"
  if (dirty & FIELD_CHILDREN) {
    mos_walk(&self->inst.frame, 1);
    mos_slot_change(&self->slot_12, self->children, &self->inst.frame, 1, self->inst.frame.root);
  }
}
#line 1195 "todo.c"
static void Field_update(mos_frame *f, uint32_t dirty) { Field_show((Field *)f, dirty); }
static void Field_remove(mos_frame *f) { mos_slot_remove(&((Field *)f)->slot_12, false); }
static void Field_drop(mos_frame *f) { mos_view_drop(((Field *)f)->children); }
static const mos_kind Field_kind = {.name = "Field", .size = sizeof(Field), .update = Field_update, .remove = Field_remove, .drop = Field_drop, .at = Field_at};
static Field *Field_new(mos_frame *up, uint32_t pos, mos_node parent, mos_node before, mos_view children) {
  Field *self = mos_frame_new(&Field_kind, MOS_FRAME_INST, up, pos, parent);
  self->children = children;
#line 10 "std/ui/fields.mos"
  self->inst.frame.root = mos_node_new(parent, before, MOS_NODE_COLUMN, &Field_10);
  Field_show(self, UINT32_MAX);
  return self;
}
#line 1208 "todo.c"

// std/ui/fields.mos:25 -------------------------------------------------------------------------------------------------
// `hide_label` is always true, and no use sets `hint`, `error`, `icon`, `input` or `children`.

typedef struct TextField_events {
  void (*change)(void *cx, mos_str value);
  void (*submit)(void *cx);
} TextField_events;
typedef struct TextField {
  mos_inst inst;
  const TextField_events *on;
  void *cx;
  mos_str label, value, placeholder;
  Field *field_42;
  mos_shows shows;
} TextField;
enum { TEXTFIELD_LABEL = 1, TEXTFIELD_VALUE = 2, TEXTFIELD_PLACEHOLDER = 4 };

// The block of `Field` 42
typedef struct TextField_42 {
  mos_shown shown;
  mos_node input_55;
} TextField_42;
static void TextField_42_show(TextField_42 *b, uint32_t dirty) {
  TextField *self = b->shown.block.self;
#line 56 "std/ui/fields.mos"
  if (dirty & TEXTFIELD_VALUE) mos_set_str(b->input_55, MOS_AT_SLOT(0, 0), mos_str_keep(self->value));
  if (dirty & TEXTFIELD_LABEL) mos_set_str(b->input_55, MOS_AT_SLOT(0, 1), mos_str_keep(self->label));
  if (dirty & TEXTFIELD_PLACEHOLDER) mos_set_str(b->input_55, MOS_AT_SLOT(0, 2), mos_str_keep(self->placeholder));
}
#line 1239 "todo.c"
static void TextField_42_update(mos_frame *f, uint32_t dirty) { TextField_42_show((TextField_42 *)f, dirty); }
static void TextField_42_remove(mos_frame *f) { mos_shown_unlink((mos_shown *)f); }
static void TextField_42_drop(mos_frame *f) { mos_shown_drop((mos_shown *)f); }
static const mos_kind TextField_42_kind = {.name = "TextField.Field", .size = sizeof(TextField_42), .update = TextField_42_update, .remove = TextField_42_remove, .drop = TextField_42_drop};

static bool TextField_43_pointer_down(void *cx, const void *data) {
  TextField *self = cx;
  MOS_UNUSED(data);
#line 52 "std/ui/fields.mos"
  mos_focus_in(&self->inst, MOS_STR(s_input));
  return true;
}
#line 1252 "todo.c"
static bool TextField_55_change(void *cx, const void *data) {
  TextField *self = cx;
#line 58 "std/ui/fields.mos"
  if (self->on && self->on->change) self->on->change(self->cx, *(const mos_str *)data);
  return true;
}
#line 1259 "todo.c"
static bool TextField_55_submit(void *cx, const void *data) {
  TextField *self = cx;
  MOS_UNUSED(data);
#line 58 "std/ui/fields.mos"
  if (self->on && self->on->submit) self->on->submit(self->cx);
  return true;
}
#line 1267 "todo.c"
static const mos_handler TextField_43_on[] = {{MOS_ON_POINTER_DOWN, TextField_43_pointer_down}};
static const mos_handler TextField_55_on[] = {{MOS_ON_CHANGE, TextField_55_change}, {MOS_ON_SUBMIT, TextField_55_submit}};

static mos_frame *TextField_42_make(void *of, mos_frame *up, uint32_t pos, mos_node parent, mos_node before);
static const mos_view_kind TextField_42_view = {mos_view_free, TextField_42_make, mos_view_same, mos_frame_visit};
static mos_frame *TextField_42_make(void *of, mos_frame *up, uint32_t pos, mos_node parent, mos_node before) {
  TextField *self = of;
  TextField_42 *b = mos_shown_new(&TextField_42_kind, (mos_view){&TextField_42_view, of}, self, &self->shows, up, pos, parent);
  mos_frame *f = &b->shown.block.frame;
#line 42 "std/ui/fields.mos"
  f->root = mos_node_new(parent, before, MOS_NODE_ROW, &TextField_43);
  mos_node_on(f->root, TextField_43_on, 1, self);
#line 56 "std/ui/fields.mos"
  b->input_55 = mos_node_new(f->root, 0, MOS_NODE_TEXT_INPUT, &TextField_55);
  mos_node_on(b->input_55, TextField_55_on, 2, self);
  TextField_42_show(b, UINT32_MAX);
  return f;
}
#line 1286 "todo.c"

static void TextField_update(mos_frame *f, uint32_t dirty) { mos_shows_changed(&((TextField *)f)->shows, dirty); }
static void TextField_remove(mos_frame *f) {
  TextField *self = (TextField *)f;
  self->on = NULL;
  mos_frame_remove(&self->field_42->inst.frame, false);
}
static void TextField_drop(mos_frame *f) {
  TextField *self = (TextField *)f;
  mos_str_drop(self->placeholder), mos_str_drop(self->value), mos_str_drop(self->label);
}
static const mos_kind TextField_kind = {.name = "TextField", .size = sizeof(TextField), .update = TextField_update, .remove = TextField_remove, .drop = TextField_drop};
static TextField *TextField_new(mos_frame *up, uint32_t pos, mos_node parent, mos_node before, const TextField_events *on, void *cx, mos_str label, mos_str value, mos_str placeholder) {
  TextField *self = mos_frame_new(&TextField_kind, MOS_FRAME_INST, up, pos, parent);
  mos_frame *f = &self->inst.frame;
  self->on = on, self->cx = cx;
  self->label = label, self->value = value, self->placeholder = placeholder;
#line 42 "std/ui/fields.mos"
  self->field_42 = Field_new(f, 0, parent, before, (mos_view){&TextField_42_view, mos_frame_keep(f)});
  f->root = self->field_42->inst.frame.root;
  return self;
}
#line 1309 "todo.c"
static void TextField_set_value(TextField *self, mos_str value) { mos_prop_str(&self->inst, &self->value, value, TEXTFIELD_VALUE, 0); }

// std/ui/fields.mos:112 ------------------------------------------------------------------------------------------------
// No use sets `hint` or `mixed`.

typedef struct Checkbox_events {
  void (*change)(void *cx, bool value);
} Checkbox_events;
typedef struct Checkbox {
  mos_inst inst;
  const Checkbox_events *on;
  void *cx;
  mos_str label;
  bool value;
  mos_node box_125, icon_133, text_137;
} Checkbox;
enum { CHECKBOX_LABEL = 1, CHECKBOX_VALUE = 2 };
static mos_node Checkbox_at(mos_frame *f, uint32_t pos, uint32_t index) {
  MOS_UNUSED(f), MOS_UNUSED(index);
  return pos == 2 ? 0 : MOS_END; // in Box 125, after `if` 130
}
static void Checkbox_show(Checkbox *self, uint32_t dirty) {
  mos_frame *f = &self->inst.frame;
#line 121 "std/ui/fields.mos"
  if (dirty & CHECKBOX_LABEL) mos_set_str(f->root, MOS_AT_SLOT(0, 0), mos_str_keep(self->label));
  if (dirty & CHECKBOX_VALUE) mos_set_enum(f->root, MOS_AT_SLOT(0, 1), self->value ? MOS_TRISTATE_ON : MOS_TRISTATE_OFF);
#line 127 "std/ui/fields.mos"
  if (dirty & CHECKBOX_VALUE) mos_set_token(self->box_125, MOS_AT_SLOT(0, 0), self->value ? T_color_accent : T_color_surface_raised);
#line 128 "std/ui/fields.mos"
  if (dirty & CHECKBOX_VALUE) mos_set_token(self->box_125, MOS_AT_SLOT(0, 1), self->value ? T_color_accent : T_color_line_strong);
#line 132 "std/ui/fields.mos"
  if (dirty & CHECKBOX_VALUE) {
    if (self->value && !self->icon_133) self->icon_133 = mos_node_new(self->box_125, mos_node_after(f, 1), MOS_NODE_ICON, &Checkbox_133);
    if (!self->value && self->icon_133) mos_node_remove(self->icon_133), self->icon_133 = 0;
  }
#line 137 "std/ui/fields.mos"
  if (dirty & CHECKBOX_LABEL) mos_set_str(self->text_137, MOS_AT_SLOT(0, 0), mos_str_keep(self->label));
}
#line 1348 "todo.c"
static void Checkbox_update(mos_frame *f, uint32_t dirty) { Checkbox_show((Checkbox *)f, dirty); }
static bool Checkbox_120_click(void *cx, const void *data) {
  Checkbox *self = cx;
  MOS_UNUSED(data);
#line 123 "std/ui/fields.mos"
  if (self->on && self->on->change) self->on->change(self->cx, !self->value);
  return true;
}
#line 1357 "todo.c"
static const mos_handler Checkbox_120_on[] = {{MOS_ON_CLICK, Checkbox_120_click}};
static void Checkbox_remove(mos_frame *f) { ((Checkbox *)f)->on = NULL; }
static void Checkbox_drop(mos_frame *f) { mos_str_drop(((Checkbox *)f)->label); }
static const mos_kind Checkbox_kind = {.name = "Checkbox", .size = sizeof(Checkbox), .update = Checkbox_update, .remove = Checkbox_remove, .drop = Checkbox_drop, .at = Checkbox_at};
static Checkbox *Checkbox_new(mos_frame *up, uint32_t pos, mos_node parent, mos_node before, const Checkbox_events *on, void *cx, mos_str label, bool value) {
  Checkbox *self = mos_frame_new(&Checkbox_kind, MOS_FRAME_INST, up, pos, parent);
  mos_frame *f = &self->inst.frame;
  self->on = on, self->cx = cx;
  self->label = label, self->value = value;
#line 121 "std/ui/fields.mos"
  f->root = mos_node_new(parent, before, MOS_NODE_ROW, &Checkbox_120);
  mos_node_on(f->root, Checkbox_120_on, 1, self);
#line 126 "std/ui/fields.mos"
  self->box_125 = mos_node_new(f->root, 0, MOS_NODE_BOX, &Checkbox_125);
#line 136 "std/ui/fields.mos"
  mos_node column_136 = mos_node_new(f->root, 0, MOS_NODE_COLUMN, &Checkbox_136);
#line 137 "std/ui/fields.mos"
  self->text_137 = mos_node_new(column_136, 0, MOS_NODE_TEXT, &Checkbox_137);
  Checkbox_show(self, UINT32_MAX);
  return self;
}
#line 1379 "todo.c"
static void Checkbox_set_label(Checkbox *self, mos_str label) { mos_prop_str(&self->inst, &self->label, label, CHECKBOX_LABEL, 0); }
static void Checkbox_set_value(Checkbox *self, bool value) {
  if (value == self->value) return;
  self->value = value;
  mos_props_changed(&self->inst, CHECKBOX_VALUE, 0);
}

// std/ui/fields.mos:196 ------------------------------------------------------------------------------------------------
// `Segments<Show>` is used once: `label`, `options` and `name` are constant.

typedef struct Segments_Show_events {
  void (*change)(void *cx, Show value);
} Segments_Show_events;
typedef struct Segments_Show {
  mos_inst inst;
  const Segments_Show_events *on;
  void *cx;
  Show value;
  mos_each for_205;
} Segments_Show;
enum { SEGMENTS_VALUE = 1 };

// `for option in options`
typedef struct Segments_Show_205 {
  mos_block block;
  Show option;
  bool chosen;
  mos_node text_214;
} Segments_Show_205;
enum { SEGMENTS_205_OPTION = 2, SEGMENTS_205_CHOSEN = 4 };
static void Segments_Show_205_show(Segments_Show_205 *b, uint32_t dirty) {
  Segments_Show *self = b->block.self;
  mos_node root = b->block.frame.root;
#line 183 "std/ui/fields.mos"
  if (dirty & (SEGMENTS_205_OPTION | SEGMENTS_VALUE)) {
    bool chosen = b->option == self->value;
    if (chosen != b->chosen) b->chosen = chosen, dirty |= SEGMENTS_205_CHOSEN;
  }
#line 184 "std/ui/fields.mos"
  if (dirty & SEGMENTS_205_OPTION) mos_set_str(root, MOS_AT_SLOT(0, 0), Show_title(b->option));
  if (dirty & SEGMENTS_205_CHOSEN) mos_set_enum(root, MOS_AT_SLOT(0, 1), b->chosen ? MOS_TRISTATE_ON : MOS_TRISTATE_OFF);
#line 210 "std/ui/fields.mos"
  if (dirty & SEGMENTS_205_CHOSEN) mos_set_token(root, MOS_AT_SLOT(0, 2), b->chosen ? T_color_text : T_color_text_muted);
#line 211 "std/ui/fields.mos"
  if (dirty & SEGMENTS_205_CHOSEN) {
    if (b->chosen) mos_set_token(root, MOS_AT_SLOT(0, 3), T_color_surface_raised);
    else mos_set_color(root, MOS_AT_SLOT(0, 3), 0);
  }
#line 212 "std/ui/fields.mos"
  if (dirty & SEGMENTS_205_CHOSEN) {
    if (b->chosen) mos_set_token(root, MOS_AT_SLOT(0, 4), T_shadow_sm);
    else mos_set_shadow(root, MOS_AT_SLOT(0, 4), &no_shadow);
  }
#line 214 "std/ui/fields.mos"
  if (dirty & SEGMENTS_205_OPTION) mos_set_str(b->text_214, MOS_AT_SLOT(0, 0), Show_title(b->option));
}
#line 1436 "todo.c"
static bool Segments_Show_207_click(void *cx, const void *data) {
  Segments_Show_205 *b = cx;
  Segments_Show *self = b->block.self;
  MOS_UNUSED(data);
#line 184 "std/ui/fields.mos"
  if (self->on && self->on->change) self->on->change(self->cx, b->option);
  return true;
}
#line 1445 "todo.c"
static const mos_handler Segments_Show_207_on[] = {{MOS_ON_CLICK, Segments_Show_207_click}};
static const mos_kind Segments_Show_205_kind = {.name = "Segments.for", .size = sizeof(Segments_Show_205)};

typedef struct Segments_Show_205_cx {
  Segments_Show *self;
  List_Show items;
  uint32_t dirty;
} Segments_Show_205_cx;
static bool Segments_Show_205_same(void *cx, uint32_t i, mos_frame *item) { return MOS_UNUSED(cx), MOS_UNUSED(i), MOS_UNUSED(item), true; }
static mos_frame *Segments_Show_205_make(void *cx, uint32_t i, mos_node before) {
  Segments_Show_205_cx *c = cx;
  Segments_Show *self = c->self;
  Segments_Show_205 *b = mos_item_new(&Segments_Show_205_kind, &self->inst.frame, 1, self->inst.frame.root, self, i);
  mos_frame *f = &b->block.frame;
  b->option = c->items->at[i];
#line 184 "std/ui/fields.mos"
  f->root = mos_node_new(f->parent, before, MOS_NODE_BOX, &Segments_207);
  mos_node_on(f->root, Segments_Show_207_on, 1, b);
#line 214 "std/ui/fields.mos"
  b->text_214 = mos_node_new(f->root, 0, MOS_NODE_TEXT, &Segments_214);
  Segments_Show_205_show(b, UINT32_MAX);
  return f;
}
#line 1469 "todo.c"
static void Segments_Show_205_set(void *cx, uint32_t i, mos_frame *f) {
  Segments_Show_205_cx *c = cx;
  Segments_Show_205 *b = (Segments_Show_205 *)f;
  uint32_t dirty = c->dirty;
  if (b->option != c->items->at[i]) b->option = c->items->at[i], dirty |= SEGMENTS_205_OPTION;
  Segments_Show_205_show(b, dirty);
}
static const mos_each_kind Segments_Show_205_each = {NULL, Segments_Show_205_same, Segments_Show_205_make, Segments_Show_205_set, MOS_AT(2, 182)};

static mos_node Segments_Show_at(mos_frame *f, uint32_t pos, uint32_t index) {
  mos_node n;
  switch (pos) {
    case 1: // in Row 204
      if ((n = mos_each_at(&((Segments_Show *)f)->for_205, index))) return n;
      MOS_FALLTHROUGH;
    case 2: return 0;
  }
  return MOS_END;
}
static void Segments_Show_show(Segments_Show *self, uint32_t dirty) {
#line 182 "std/ui/fields.mos"
  if (dirty & SEGMENTS_VALUE) {
    mos_walk(&self->inst.frame, 1);
    mos_each_update(&self->for_205, &Segments_Show_205_each, &(Segments_Show_205_cx){self, MOS_LIST_OF(List_Show, Show_all), dirty}, 3, &self->inst.frame, 1);
  }
}
#line 1496 "todo.c"
static void Segments_Show_update(mos_frame *f, uint32_t dirty) { Segments_Show_show((Segments_Show *)f, dirty); }
static void Segments_Show_remove(mos_frame *f) {
  Segments_Show *self = (Segments_Show *)f;
  self->on = NULL;
  mos_each_remove(&self->for_205, false);
}
static const mos_kind Segments_Show_kind = {.name = "Segments", .size = sizeof(Segments_Show), .update = Segments_Show_update, .remove = Segments_Show_remove, .at = Segments_Show_at};
static Segments_Show *Segments_Show_new(mos_frame *up, uint32_t pos, mos_node parent, mos_node before, const Segments_Show_events *on, void *cx, Show value) {
  Segments_Show *self = mos_frame_new(&Segments_Show_kind, MOS_FRAME_INST, up, pos, parent);
  mos_frame *f = &self->inst.frame;
  self->on = on, self->cx = cx;
  self->value = value;
#line 180 "std/ui/fields.mos"
  f->root = mos_node_new(parent, before, MOS_NODE_ROW, &Segments_204);
  Segments_Show_show(self, UINT32_MAX);
  return self;
}
#line 1514 "todo.c"
static void Segments_Show_set_value(Segments_Show *self, Show value) {
  if (value == self->value) return;
  self->value = value;
  mos_props_changed(&self->inst, SEGMENTS_VALUE, 0);
}

// std/ui/overlays.mos:196 ----------------------------------------------------------------------------------------------

typedef struct Toasts {
  mos_inst inst;
  toasts *toasts;
  mos_link link_toasts;
  mos_node layer_199, column_200;
  mos_each for_201;
} Toasts;
enum { TOASTS_TOASTS_SHOWN = 1 };
static const mos_follow Toasts_toasts_cells[] = {{TOASTS_TOASTS_SHOWN, 0}};

// `for toast in toasts.shown key toast.id`
typedef struct Toasts_201 {
  mos_block block;
  Toast toast;
  uint8_t match_207;
  mos_node icon_207, text_212, box_214, text_221;
} Toasts_201;
enum { TOASTS_201_ID = 2, TOASTS_201_TEXT = 4, TOASTS_201_TONE = 8, TOASTS_201_ACTION = 16 };

static mos_node Toasts_201_at(mos_frame *f, uint32_t pos, uint32_t index) {
  MOS_UNUSED(index);
  switch (pos) {
    case 2: return ((Toasts_201 *)f)->text_212; // in Row 202, after `match` 207
    case 4: return 0;                           // after `if` 213
  }
  return MOS_END;
}
static bool Toasts_214_click(void *cx, const void *data) {
  Toasts_201 *b = cx;
  Toasts *self = b->block.self;
  MOS_UNUSED(data);
#line 218 "std/ui/overlays.mos"
  toasts_close(self->toasts, b->toast.id);
#line 219 "std/ui/overlays.mos"
  Fn_void t1 = Fn_void_keep(b->toast.run);
  t1->call(t1);
  Fn_void_drop(t1);
  return true;
}
#line 1562 "todo.c"
static const mos_handler Toasts_214_on[] = {{MOS_ON_CLICK, Toasts_214_click}};
static void Toasts_201_show(Toasts_201 *b, uint32_t dirty) {
  mos_frame *f = &b->block.frame;
#line 203 "std/ui/overlays.mos"
  if (dirty & TOASTS_201_ACTION) mos_set_token(f->root, MOS_AT_SLOT(0, 0), mos_str_is_empty(b->toast.action) ? T_space_lg : T_space_xs);
  if (dirty & TOASTS_201_TONE) {
#line 207 "std/ui/overlays.mos"
    mos_walk(f, 1);
    uint8_t branch = 3;
    switch (b->toast.tone) {
      case TONE_SUCCESS: branch = 1; break;
      case TONE_WARNING:
      case TONE_DANGER: branch = 2; break;
    }
    if (branch != b->match_207) {
      if (b->icon_207) mos_node_remove(b->icon_207), b->icon_207 = 0;
#line 208 "std/ui/overlays.mos"
      if (branch == 1) b->icon_207 = mos_node_new(f->root, mos_node_after(f, 1), MOS_NODE_ICON, &Toasts_208);
#line 209 "std/ui/overlays.mos"
      if (branch == 2) b->icon_207 = mos_node_new(f->root, mos_node_after(f, 1), MOS_NODE_ICON, &Toasts_209);
      b->match_207 = branch;
    }
  }
#line 212 "std/ui/overlays.mos"
  if (dirty & TOASTS_201_TEXT) mos_set_str(b->text_212, MOS_AT_SLOT(0, 0), mos_str_keep(b->toast.text));
  if (dirty & TOASTS_201_ACTION) {
#line 213 "std/ui/overlays.mos"
    mos_walk(f, 3);
    bool branch = !mos_str_is_empty(b->toast.action);
    if (branch && !b->box_214) {
      b->box_214 = mos_node_new(f->root, mos_node_after(f, 3), MOS_NODE_BOX, &Toasts_214);
      mos_node_on(b->box_214, Toasts_214_on, 1, b);
#line 221 "std/ui/overlays.mos"
      b->text_221 = mos_node_new(b->box_214, 0, MOS_NODE_TEXT, &Toasts_221);
    }
    if (!branch && b->box_214) mos_node_remove(b->box_214), b->box_214 = b->text_221 = 0;
#line 221 "std/ui/overlays.mos"
    if (branch) mos_set_str(b->text_221, MOS_AT_SLOT(0, 0), mos_str_keep(b->toast.action));
  }
}
#line 1603 "todo.c"
static void Toasts_201_drop(mos_frame *f) { Toast_drop(&((Toasts_201 *)f)->toast); }
static const mos_kind Toasts_201_kind = {.name = "Toasts.for", .size = sizeof(Toasts_201), .drop = Toasts_201_drop, .at = Toasts_201_at};

typedef struct Toasts_201_cx {
  Toasts *self;
  List_Toast items;
} Toasts_201_cx;
static uint32_t Toasts_201_hash(void *cx, uint32_t i) { return mos_hash_u32((uint32_t)((Toasts_201_cx *)cx)->items->at[i].id); }
static bool Toasts_201_same(void *cx, uint32_t i, mos_frame *item) { return ((Toasts_201_cx *)cx)->items->at[i].id == ((Toasts_201 *)item)->toast.id; }
static mos_frame *Toasts_201_make(void *cx, uint32_t i, mos_node before) {
  Toasts_201_cx *c = cx;
  Toasts_201 *b = mos_item_new(&Toasts_201_kind, &c->self->inst.frame, 2, c->self->column_200, c->self, i);
  mos_frame *f = &b->block.frame;
  b->toast = Toast_copy(&c->items->at[i]);
#line 203 "std/ui/overlays.mos"
  f->root = mos_node_new(f->parent, before, MOS_NODE_ROW, &Toasts_202);
#line 212 "std/ui/overlays.mos"
  b->text_212 = mos_node_new(f->root, 0, MOS_NODE_TEXT, &Toasts_212);
  Toasts_201_show(b, UINT32_MAX);
  return f;
}
#line 1625 "todo.c"
static void Toasts_201_set(void *cx, uint32_t i, mos_frame *f) {
  Toasts_201 *b = (Toasts_201 *)f;
  const Toast *toast = &((Toasts_201_cx *)cx)->items->at[i];
  uint32_t dirty = 0;
  if (toast->id != b->toast.id) dirty |= TOASTS_201_ID;
  if (!mos_str_eq(toast->text, b->toast.text)) dirty |= TOASTS_201_TEXT;
  if (toast->tone != b->toast.tone) dirty |= TOASTS_201_TONE;
  if (!mos_str_eq(toast->action, b->toast.action)) dirty |= TOASTS_201_ACTION;
  if (!dirty && toast->run == b->toast.run) return;
  Toast_set(&b->toast, Toast_copy(toast));
  Toasts_201_show(b, dirty);
}
static const mos_each_kind Toasts_201_each = {Toasts_201_hash, Toasts_201_same, Toasts_201_make, Toasts_201_set, MOS_AT(4, 201)};

static mos_node Toasts_at(mos_frame *f, uint32_t pos, uint32_t index) {
  Toasts *self = (Toasts *)f;
  mos_node n;
  switch (pos) {
    case 0: return self->layer_199 ? self->layer_199 : MOS_END;
    case 2: // in Column 200
      if ((n = mos_each_at(&self->for_201, index))) return n;
      MOS_FALLTHROUGH;
    case 3: return 0;
  }
  return MOS_END;
}
static void Toasts_nodes(mos_frame *f, void (*each)(mos_node node)) {
  if (((Toasts *)f)->layer_199) each(((Toasts *)f)->layer_199);
}
static void Toasts_show(Toasts *self, uint32_t dirty) {
  mos_frame *f = &self->inst.frame;
  if (!(dirty & TOASTS_TOASTS_SHOWN)) return;
#line 198 "std/ui/overlays.mos"
  mos_walk(f, 0);
  bool branch = self->toasts->shown->head.count != 0;
  if (branch && !self->layer_199) {
#line 199 "std/ui/overlays.mos"
    self->layer_199 = mos_node_new(f->parent, mos_node_after(f, 0), MOS_NODE_LAYER, &Toasts_199);
#line 200 "std/ui/overlays.mos"
    self->column_200 = mos_node_new(self->layer_199, 0, MOS_NODE_COLUMN, &Toasts_200);
  }
  if (!branch && self->layer_199) {
    mos_node_remove(self->layer_199), self->layer_199 = self->column_200 = 0;
    mos_each_remove(&self->for_201, false);
  }
#line 201 "std/ui/overlays.mos"
  if (branch) mos_each_update(&self->for_201, &Toasts_201_each, &(Toasts_201_cx){self, self->toasts->shown}, self->toasts->shown->head.count, f, 2);
}
#line 1674 "todo.c"
static void Toasts_update(mos_frame *f, uint32_t dirty) { Toasts_show((Toasts *)f, dirty); }
static void Toasts_remove(mos_frame *f) {
  Toasts *self = (Toasts *)f;
  mos_each_remove(&self->for_201, false);
}
static void Toasts_drop(mos_frame *f) {
  Toasts *self = (Toasts *)f;
  mos_follow_end(&self->link_toasts), mos_frame_drop(&self->toasts->inst.frame);
}
static const mos_kind Toasts_kind = {.name = "Toasts", .size = sizeof(Toasts), .update = Toasts_update, .remove = Toasts_remove, .drop = Toasts_drop, .at = Toasts_at, .nodes = Toasts_nodes};
static Toasts *Toasts_new(mos_frame *up, uint32_t pos, mos_node parent, mos_node before) {
  Toasts *self = mos_frame_new(&Toasts_kind, MOS_FRAME_INST, up, pos, parent);
  MOS_UNUSED(before);
  self->toasts = mos_frame_keep(&toasts_use()->inst.frame);
  mos_follow_start(&self->link_toasts, &self->toasts->source, &self->inst, Toasts_toasts_cells);
  Toasts_show(self, UINT32_MAX);
  return self;
}

// examples/todo.mos:79 -------------------------------------------------------------------------------------------------

typedef struct TodoRow_events {
  void (*toggle)(void *cx);
  void (*rename)(void *cx, mos_str text);
  void (*remove)(void *cx);
} TodoRow_events;
typedef struct TodoRow {
  mos_inst inst;
  const TodoRow_events *on;
  void *cx;
  Todo todo;
  mos_str draft; // null is `none`
  uint8_t if_87;
  mos_str text_87;
  TextField *field_88;
  Checkbox *checkbox_97;
  IconButton *button_98, *button_99;
} TodoRow;
enum { TODOROW_TODO_TEXT = 1, TODOROW_TODO_DONE = 2, TODOROW_DRAFT = 4 }; // no view reads `todo.id`

static void TodoRow_88_change(void *cx, mos_str v) {
  TodoRow *self = cx;
#line 89 "examples/todo.mos"
  mos_str_set_some(&self->draft, mos_str_keep(v));
  mos_changed(&self->inst, TODOROW_DRAFT, 0);
}
#line 1719 "todo.c"
static void TodoRow_88_submit(void *cx) {
  TodoRow *self = cx;
#line 91 "examples/todo.mos"
  mos_str t1 = mos_str_keep(self->text_87);
  if (self->on && self->on->rename) self->on->rename(self->cx, t1);
  mos_str_drop(t1);
#line 92 "examples/todo.mos"
  mos_str_set_some(&self->draft, NULL);
  mos_changed(&self->inst, TODOROW_DRAFT, 0);
}
#line 1730 "todo.c"
static bool TodoRow_88_blur(void *cx, const void *data) {
  TodoRow *self = cx;
  MOS_UNUSED(data);
#line 94 "examples/todo.mos"
  mos_str_set_some(&self->draft, NULL);
  mos_changed(&self->inst, TODOROW_DRAFT, 0);
  return true;
}
#line 1739 "todo.c"
static void TodoRow_97_change(void *cx, bool value) {
  TodoRow *self = cx;
  MOS_UNUSED(value);
#line 97 "examples/todo.mos"
  if (self->on && self->on->toggle) self->on->toggle(self->cx);
}
#line 1746 "todo.c"
static void TodoRow_98_click(void *cx) {
  TodoRow *self = cx;
#line 98 "examples/todo.mos"
  mos_str_set_some(&self->draft, mos_str_keep(self->todo.text));
  mos_changed(&self->inst, TODOROW_DRAFT, 0);
}
#line 1753 "todo.c"
static void TodoRow_99_click(void *cx) {
  TodoRow *self = cx;
#line 99 "examples/todo.mos"
  if (self->on && self->on->remove) self->on->remove(self->cx);
}
#line 1759 "todo.c"
static const TextField_events TodoRow_88_on = {TodoRow_88_change, TodoRow_88_submit};
static const mos_handler TodoRow_88_root_on[] = {{MOS_ON_BLUR, TodoRow_88_blur}};
static const Checkbox_events TodoRow_97_on = {TodoRow_97_change};
static const IconButton_events TodoRow_98_on = {TodoRow_98_click}, TodoRow_99_on = {TodoRow_99_click};

static mos_node TodoRow_at(mos_frame *f, uint32_t pos, uint32_t index) {
  MOS_UNUSED(f), MOS_UNUSED(index);
  return pos == 2 ? 0 : MOS_END; // in Row 86, after `if` 87
}
static void TodoRow_if_87_remove(TodoRow *self, bool nodes) {
  if (self->if_87 == 1) {
    mos_frame_remove(&self->field_88->inst.frame, nodes), self->field_88 = NULL;
  } else if (self->if_87 == 2) {
    mos_frame_remove(&self->button_99->inst.frame, nodes), self->button_99 = NULL;
    mos_frame_remove(&self->button_98->inst.frame, nodes), self->button_98 = NULL;
    mos_frame_remove(&self->checkbox_97->inst.frame, nodes), self->checkbox_97 = NULL;
  }
  self->if_87 = 0;
}
static void TodoRow_show(TodoRow *self, uint32_t dirty) {
  mos_frame *f = &self->inst.frame;
  mos_node root = f->root;
#line 87 "examples/todo.mos"
  if (dirty & TODOROW_DRAFT) {
    mos_walk(f, 1);
    uint8_t branch = self->draft ? 1 : 2;
    if (branch != self->if_87) {
      TodoRow_if_87_remove(self, true);
      mos_node before = mos_node_after(f, 1);
      if (branch == 1) {
        mos_str_set(&self->text_87, mos_str_keep(self->draft));
#line 89 "examples/todo.mos"
        self->field_88 = TextField_new(f, 3, root, before, &TodoRow_88_on, self, MOS_STR(s_edit_item), mos_str_keep(self->text_87), MOS_EMPTY);
        mos_node_layer(self->field_88->inst.frame.root, &TodoRow_88);
        mos_node_on(self->field_88->inst.frame.root, TodoRow_88_root_on, 1, self);
      } else {
#line 97 "examples/todo.mos"
        self->checkbox_97 = Checkbox_new(f, 4, root, before, &TodoRow_97_on, self, mos_str_keep(self->todo.text), self->todo.done);
        mos_node_layer(self->checkbox_97->inst.frame.root, &TodoRow_97);
        mos_set_f32(self->checkbox_97->inst.frame.root, MOS_AT_SLOT(1, 0), self->todo.done ? 0.6 : 1.0);
#line 98 "examples/todo.mos"
        self->button_98 = IconButton_new(f, 5, root, before, &TodoRow_98_on, self, pencil, MOS_FORMAT(MOS_S(MOS_STR(s_edit)), MOS_S(self->todo.text)));
        mos_node_layer(self->button_98->inst.frame.root, &TodoRow_98);
#line 99 "examples/todo.mos"
        self->button_99 = IconButton_new(f, 6, root, before, &TodoRow_99_on, self, trash, MOS_FORMAT(MOS_S(MOS_STR(s_delete)), MOS_S(self->todo.text)));
        mos_node_layer(self->button_99->inst.frame.root, &TodoRow_98);
      }
      self->if_87 = branch;
      return;
    }
    if (branch == 1) mos_str_set(&self->text_87, mos_str_keep(self->draft));
  }
  if (self->if_87 == 1) {
#line 89 "examples/todo.mos"
    if (dirty & TODOROW_DRAFT) {
      mos_walk(f, 3);
      TextField_set_value(self->field_88, mos_str_keep(self->text_87));
      mos_frame_update(&self->field_88->inst.frame);
    }
  } else {
#line 97 "examples/todo.mos"
    if (dirty & (TODOROW_TODO_TEXT | TODOROW_TODO_DONE)) {
      mos_walk(f, 4);
      if (dirty & TODOROW_TODO_TEXT) Checkbox_set_label(self->checkbox_97, mos_str_keep(self->todo.text));
      if (dirty & TODOROW_TODO_DONE) Checkbox_set_value(self->checkbox_97, self->todo.done);
      mos_frame_update(&self->checkbox_97->inst.frame);
      if (dirty & TODOROW_TODO_DONE) mos_set_f32(self->checkbox_97->inst.frame.root, MOS_AT_SLOT(1, 0), self->todo.done ? 0.6 : 1.0);
    }
#line 98 "examples/todo.mos"
    if (dirty & TODOROW_TODO_TEXT) {
      mos_walk(f, 5);
      IconButton_set_label(self->button_98, MOS_FORMAT(MOS_S(MOS_STR(s_edit)), MOS_S(self->todo.text)));
      mos_frame_update(&self->button_98->inst.frame);
    }
#line 99 "examples/todo.mos"
    if (dirty & TODOROW_TODO_TEXT) {
      mos_walk(f, 6);
      IconButton_set_label(self->button_99, MOS_FORMAT(MOS_S(MOS_STR(s_delete)), MOS_S(self->todo.text)));
      mos_frame_update(&self->button_99->inst.frame);
    }
  }
}
#line 1842 "todo.c"
static void TodoRow_update(mos_frame *f, uint32_t dirty) { TodoRow_show((TodoRow *)f, dirty); }
static void TodoRow_remove(mos_frame *f) {
  TodoRow *self = (TodoRow *)f;
  self->on = NULL;
  TodoRow_if_87_remove(self, false);
}
static void TodoRow_drop(mos_frame *f) {
  TodoRow *self = (TodoRow *)f;
  mos_str_drop(self->text_87), mos_str_drop_some(self->draft), Todo_drop(&self->todo);
}
static const mos_kind TodoRow_kind = {.name = "TodoRow", .size = sizeof(TodoRow), .update = TodoRow_update, .remove = TodoRow_remove, .drop = TodoRow_drop, .at = TodoRow_at};
static TodoRow *TodoRow_new(mos_frame *up, uint32_t pos, mos_node parent, mos_node before, const TodoRow_events *on, void *cx, Todo todo) {
  TodoRow *self = mos_frame_new(&TodoRow_kind, MOS_FRAME_INST, up, pos, parent);
  mos_frame *f = &self->inst.frame;
  self->on = on, self->cx = cx;
  self->todo = todo;
  self->text_87 = MOS_EMPTY;
#line 86 "examples/todo.mos"
  f->root = mos_node_new(parent, before, MOS_NODE_ROW, &TodoRow_86);
  TodoRow_show(self, UINT32_MAX);
  return self;
}
#line 1865 "todo.c"
static void TodoRow_set_todo(TodoRow *self, const Todo *todo) {
  uint32_t dirty = 0;
  if (!mos_str_eq(todo->text, self->todo.text)) dirty |= TODOROW_TODO_TEXT;
  if (todo->done != self->todo.done) dirty |= TODOROW_TODO_DONE;
  if (!dirty && mos_str_eq(todo->id, self->todo.id)) return;
  Todo_set(&self->todo, Todo_copy(todo));
  mos_props_changed(&self->inst, dirty, 0);
}

// examples/todo.mos:37 -------------------------------------------------------------------------------------------------

typedef struct App {
  mos_inst inst;
  todos *todos;
  toasts *toasts;
  mos_link link_todos;
  mos_str draft;
  Show show;
  List_Todo shown;
  Page *page_55;
  mos_shows shows;
  Toasts *toasts_75;
} App;
enum { APP_DRAFT = 1, APP_SHOW = 2, APP_SHOWN = 4, APP_TODOS_ITEMS = 8, APP_TODOS_LEFT = 16 };
static const mos_follow App_todos_cells[] = {{APP_TODOS_ITEMS, APP_SHOWN}, {APP_TODOS_LEFT, 0}};

static List_Todo App_shown(App *self) {
  if (self->inst.frame.stale & APP_SHOWN) {
    self->inst.frame.stale &= ~(uint32_t)APP_SHOWN;
    mos_look(&self->link_todos);
#line 41 "examples/todo.mos"
    List_Todo value = List_Todo_new(0);
    MOS_EACH(Todo, t, self->todos->items) {
      if (Show_accepts(self->show, t)) List_Todo_push(&value, Todo_copy(t));
    }
    if (!List_Todo_eq(value, self->shown)) self->inst.frame.dirty |= APP_SHOWN;
    List_Todo_set(&self->shown, value);
  }
  return self->shown;
}
#line 1906 "todo.c"

static void App_add(App *self) {
#line 44 "examples/todo.mos"
  mos_str t1 = mos_str_trim(self->draft);
  bool t2 = mos_str_is_empty(t1);
  mos_str_drop(t1);
  if (t2) return;
#line 45 "examples/todo.mos"
  mos_str t3 = mos_str_trim(self->draft);
  todos_add(self->todos, t3);
  mos_str_drop(t3);
#line 46 "examples/todo.mos"
  mos_str_set(&self->draft, MOS_EMPTY);
  mos_changed(&self->inst, APP_DRAFT, 0);
}
#line 1922 "todo.c"
static void App_clear(App *self) {
#line 49 "examples/todo.mos"
  List_Todo before = List_Todo_keep(self->todos->items);
#line 50 "examples/todo.mos"
  todos_clear_done(self->todos);
#line 51 "examples/todo.mos"
  mos_str t1 = MOS_FORMAT(MOS_S(MOS_STR(s_cleared)), MOS_I(mos_sub_i32((int32_t)before->head.count, (int32_t)self->todos->items->head.count, MOS_AT(1, 51))), MOS_S(MOS_STR(s_cleared_done)));
  toasts_show(self->toasts, t1, TONE_NEUTRAL, MOS_EMPTY, (Fn_void)&toasts_show_run_fn);
  mos_str_drop(t1);
  List_Todo_drop(before);
}
#line 1934 "todo.c"

// `for todo in shown key todo.id`

typedef struct App_65 {
  mos_block block;
  Todo todo;
  TodoRow *row_66;
} App_65;
static void App_66_toggle(void *cx) {
  App_65 *b = cx;
  App *self = b->block.self;
#line 68 "examples/todo.mos"
  todos_toggle(self->todos, b->todo.id);
}
#line 1949 "todo.c"
static void App_66_rename(void *cx, mos_str text) {
  App_65 *b = cx;
  App *self = b->block.self;
#line 68 "examples/todo.mos"
  todos_rename(self->todos, b->todo.id, text);
}
#line 1956 "todo.c"
static void App_66_remove(void *cx) {
  App_65 *b = cx;
  App *self = b->block.self;
#line 68 "examples/todo.mos"
  todos_remove(self->todos, b->todo.id);
}
#line 1963 "todo.c"
static const TodoRow_events App_66_on = {App_66_toggle, App_66_rename, App_66_remove};

static void App_65_remove(mos_frame *f) { mos_frame_remove(&((App_65 *)f)->row_66->inst.frame, false); }
static void App_65_drop(mos_frame *f) { Todo_drop(&((App_65 *)f)->todo); }
static const mos_kind App_65_kind = {.name = "App.for", .size = sizeof(App_65), .remove = App_65_remove, .drop = App_65_drop};

// The block of `Page` 55

typedef struct App_55 {
  mos_shown shown;
  mos_node row_56;
  TextField *field_57;
  Button *button_58;
  Segments_Show *segments_60;
  uint8_t if_61;
  EmptyState *empty_62;
  mos_node column_64;
  mos_each for_65;
  mos_node row_73;
  Button *button_73;
} App_55;

typedef struct App_65_cx {
  App *self;
  App_55 *b;
  List_Todo items;
} App_65_cx;
static uint32_t App_65_hash(void *cx, uint32_t i) { return mos_str_hash(((App_65_cx *)cx)->items->at[i].id); }
static bool App_65_same(void *cx, uint32_t i, mos_frame *item) { return mos_str_eq(((App_65_cx *)cx)->items->at[i].id, ((App_65 *)item)->todo.id); }
static mos_frame *App_65_make(void *cx, uint32_t i, mos_node before) {
  App_65_cx *c = cx;
  App_65 *b = mos_item_new(&App_65_kind, &c->b->shown.block.frame, 7, c->b->column_64, c->self, i);
  mos_frame *f = &b->block.frame;
  b->todo = Todo_copy(&c->items->at[i]);
#line 66 "examples/todo.mos"
  b->row_66 = TodoRow_new(f, 0, f->parent, before, &App_66_on, b, Todo_copy(&b->todo));
  f->root = b->row_66->inst.frame.root;
  mos_node_layer(f->root, &App_66);
  return f;
}
#line 2004 "todo.c"
static void App_65_set(void *cx, uint32_t i, mos_frame *f) {
  App_65 *b = (App_65 *)f;
  const Todo *todo = &((App_65_cx *)cx)->items->at[i];
  if (Todo_eq(todo, &b->todo)) return;
  Todo_set(&b->todo, Todo_copy(todo));
#line 66 "examples/todo.mos"
  TodoRow_set_todo(b->row_66, &b->todo);
  mos_frame_update(&b->row_66->inst.frame);
}
#line 2014 "todo.c"
static const mos_each_kind App_65_each = {App_65_hash, App_65_same, App_65_make, App_65_set, MOS_AT(1, 65)};

static void App_57_change(void *cx, mos_str value) {
  App *self = cx;
#line 57 "examples/todo.mos"
  mos_str_set(&self->draft, mos_str_keep(value));
  mos_changed(&self->inst, APP_DRAFT, 0);
}
#line 2023 "todo.c"
static void App_57_submit(void *cx) {
#line 57 "examples/todo.mos"
  App_add(cx);
}
#line 2028 "todo.c"
static void App_58_click(void *cx) {
#line 58 "examples/todo.mos"
  App_add(cx);
}
#line 2033 "todo.c"
static void App_60_change(void *cx, Show value) {
  App *self = cx;
#line 60 "examples/todo.mos"
  self->show = value;
  mos_changed(&self->inst, APP_SHOW, APP_SHOWN);
}
#line 2040 "todo.c"
static void App_73_click(void *cx) {
#line 73 "examples/todo.mos"
  App_clear(cx);
}
#line 2045 "todo.c"
static const TextField_events App_57_on = {App_57_change, App_57_submit};
static const Button_events App_58_on = {App_58_click}, App_73_on = {App_73_click};
static const Segments_Show_events App_60_on = {App_60_change};

static mos_node App_55_at(mos_frame *f, uint32_t pos, uint32_t index) {
  App_55 *b = (App_55 *)f;
  mos_node n;
  switch (pos) {
    case 0: return b->row_56;
    case 5: return b->row_73 ? b->row_73 : MOS_END; // after `if` 61
    case 7: // in Column 64
      if ((n = mos_each_at(&b->for_65, index))) return n;
      MOS_FALLTHROUGH;
    case 8: return 0;
  }
  return MOS_END;
}
static void App_55_nodes(mos_frame *f, void (*each)(mos_node node)) {
  App_55 *b = (App_55 *)f;
  each(b->row_56);
  each(b->segments_60->inst.frame.root);
  each(b->if_61 == 1 ? b->empty_62->inst.frame.root : b->column_64);
  if (b->row_73) each(b->row_73);
}
static void App_55_if_61_remove(App_55 *b, bool nodes) {
  if (b->if_61 == 1) {
    mos_frame_remove(&b->empty_62->inst.frame, nodes), b->empty_62 = NULL;
  } else if (b->if_61 == 2) {
    if (nodes) mos_node_remove(b->column_64);
    b->column_64 = 0;
    mos_each_remove(&b->for_65, false);
  }
  b->if_61 = 0;
}
static void App_55_show(App_55 *b, uint32_t dirty) {
  App *self = b->shown.block.self;
  mos_frame *f = &b->shown.block.frame;
  if (dirty & APP_DRAFT) {
#line 57 "examples/todo.mos"
    mos_walk(f, 1);
    TextField_set_value(b->field_57, mos_str_keep(self->draft));
    mos_frame_update(&b->field_57->inst.frame);
#line 58 "examples/todo.mos"
    mos_str t1 = mos_str_trim(self->draft);
    mos_set_bool(b->button_58->inst.frame.root, MOS_AT_SLOT(1, 0), mos_str_is_empty(t1));
    mos_str_drop(t1);
  }
#line 60 "examples/todo.mos"
  if (dirty & APP_SHOW) {
    mos_walk(f, 3);
    Segments_Show_set_value(b->segments_60, self->show);
    mos_frame_update(&b->segments_60->inst.frame);
  }
#line 61 "examples/todo.mos"
  if (dirty & APP_SHOWN) {
    mos_walk(f, 4);
    uint8_t branch = self->shown->head.count == 0 ? 1 : 2;
    if (branch != b->if_61) {
      App_55_if_61_remove(b, true);
      mos_node before = mos_node_after(f, 4);
#line 62 "examples/todo.mos"
      if (branch == 1) b->empty_62 = EmptyState_new(f, 6, f->parent, before);
#line 64 "examples/todo.mos"
      else b->column_64 = mos_node_new(f->parent, before, MOS_NODE_COLUMN, &App_64);
      b->if_61 = branch;
    }
#line 65 "examples/todo.mos"
    if (branch == 2) {
      mos_walk(f, 7);
      List_Todo t2 = List_Todo_keep(self->shown);
      mos_each_update(&b->for_65, &App_65_each, &(App_65_cx){self, b, t2}, t2->head.count, f, 7);
      List_Todo_drop(t2);
    }
  }
#line 73 "examples/todo.mos"
  if (dirty & APP_TODOS_ITEMS) {
    mos_walk(f, 9);
    bool branch = false;
    MOS_EACH(Todo, t, self->todos->items) {
      if (t->done) {
        branch = true;
        break;
      }
    }
    if (branch && !b->row_73) {
      b->row_73 = mos_node_new(f->parent, mos_node_after(f, 9), MOS_NODE_ROW, &App_73);
      b->button_73 = Button_new(f, 11, b->row_73, 0, &App_73_on, self, mos_view_text(MOS_STR(s_clear_done)));
      mos_node_layer(b->button_73->inst.frame.root, &App_73b);
    }
    if (!branch && b->row_73) {
      mos_node_remove(b->row_73), b->row_73 = 0;
      mos_frame_remove(&b->button_73->inst.frame, false), b->button_73 = NULL;
    }
  }
}
#line 2141 "todo.c"
static void App_55_update(mos_frame *f, uint32_t dirty) { App_55_show((App_55 *)f, dirty); }
static void App_55_remove(mos_frame *f) {
  App_55 *b = (App_55 *)f;
  mos_shown_unlink(&b->shown);
  if (b->button_73) mos_frame_remove(&b->button_73->inst.frame, false);
  App_55_if_61_remove(b, false);
  mos_frame_remove(&b->segments_60->inst.frame, false);
  mos_frame_remove(&b->button_58->inst.frame, false);
  mos_frame_remove(&b->field_57->inst.frame, false);
}
static void App_55_drop(mos_frame *f) { mos_shown_drop((mos_shown *)f); }
static const mos_kind App_55_kind = {.name = "App.Page", .size = sizeof(App_55), .update = App_55_update, .remove = App_55_remove, .drop = App_55_drop, .at = App_55_at, .nodes = App_55_nodes};

static mos_frame *App_55_make(void *of, mos_frame *up, uint32_t pos, mos_node parent, mos_node before);
static const mos_view_kind App_55_view = {mos_view_free, App_55_make, mos_view_same, mos_frame_visit};
static mos_frame *App_55_make(void *of, mos_frame *up, uint32_t pos, mos_node parent, mos_node before) {
  App *self = of;
  App_55 *b = mos_shown_new(&App_55_kind, (mos_view){&App_55_view, of}, self, &self->shows, up, pos, parent);
  mos_frame *f = &b->shown.block.frame;
#line 56 "examples/todo.mos"
  b->row_56 = mos_node_new(parent, before, MOS_NODE_ROW, &App_56);
#line 57 "examples/todo.mos"
  b->field_57 = TextField_new(f, 1, b->row_56, 0, &App_57_on, self, MOS_STR(s_new_item), mos_str_keep(self->draft), MOS_STR(s_what));
  mos_node_layer(b->field_57->inst.frame.root, &App_57);
#line 58 "examples/todo.mos"
  b->button_58 = Button_new(f, 2, b->row_56, 0, &App_58_on, self, mos_view_text(MOS_STR(s_add)));
  mos_node_layer(b->button_58->inst.frame.root, &App_58);
#line 60 "examples/todo.mos"
  b->segments_60 = Segments_Show_new(f, 3, parent, before, &App_60_on, self, self->show);
  App_55_show(b, UINT32_MAX);
  return f;
}
#line 2174 "todo.c"

static mos_node App_at(mos_frame *f, uint32_t pos, uint32_t index) {
  MOS_UNUSED(f), MOS_UNUSED(index);
  return pos == 2 ? 0 : MOS_END; // in Scroll 54, after Toasts
}
static mos_str App_55_subtitle(App *self) {
#line 55 "examples/todo.mos"
  if (todos_left(self->todos) == 0) return MOS_STR(s_all_done);
  return MOS_FORMAT(MOS_I(todos_left(self->todos)), MOS_S(MOS_STR(s_left)));
}
#line 2185 "todo.c"
static void App_update(mos_frame *f, uint32_t dirty) {
  App *self = (App *)f;
  App_shown(self), dirty |= f->dirty, f->dirty = 0;
  mos_shows_changed(&self->shows, dirty);
#line 55 "examples/todo.mos"
  if (dirty & APP_TODOS_LEFT) {
    mos_walk(f, 0);
    Page_set_subtitle(self->page_55, App_55_subtitle(self));
    mos_frame_update(&self->page_55->inst.frame);
  }
}
#line 2197 "todo.c"
static void App_remove(mos_frame *f) {
  App *self = (App *)f;
  mos_frame_remove(&self->toasts_75->inst.frame, false);
  mos_frame_remove(&self->page_55->inst.frame, false);
}
static void App_drop(mos_frame *f) {
  App *self = (App *)f;
  List_Todo_drop(self->shown), mos_str_drop(self->draft);
  mos_follow_end(&self->link_todos), mos_frame_drop(&self->toasts->inst.frame), mos_frame_drop(&self->todos->inst.frame);
}
static const mos_kind App_kind = {.name = "App", .size = sizeof(App), .update = App_update, .remove = App_remove, .drop = App_drop, .at = App_at};

static mos_frame *App_open(mos_node parent) {
  App *self = mos_frame_new(&App_kind, MOS_FRAME_INST, NULL, 0, parent);
  mos_frame *f = &self->inst.frame;
  self->todos = mos_frame_keep(&todos_use()->inst.frame);
  self->toasts = mos_frame_keep(&toasts_use()->inst.frame);
  mos_follow_start(&self->link_todos, &self->todos->source, &self->inst, App_todos_cells);
  self->draft = MOS_EMPTY;
  self->show = SHOW_ALL;
  self->shown = List_Todo_new(0), f->stale = APP_SHOWN;
  App_shown(self), f->dirty = 0;
#line 54 "examples/todo.mos"
  f->root = mos_node_new(parent, 0, MOS_NODE_SCROLL, &App_54);
#line 55 "examples/todo.mos"
  self->page_55 = Page_new(f, 0, f->root, 0, App_55_subtitle(self), (mos_view){&App_55_view, mos_frame_keep(f)});
#line 75 "examples/todo.mos"
  self->toasts_75 = Toasts_new(f, 1, f->root, 0);
  return f;
}
#line 2229 "todo.c"

// Program --------------------------------------------------------------------------------------------------------------

static const char *const files[] = {"std/ui/basics.mos", "examples/todo.mos", "std/ui/fields.mos", "std/ui/buttons.mos", "std/ui/overlays.mos", "std/core/services.mos", "std/core/collections.mos"};
static const mos_window windows[] = {{.name = "App", .open = App_open}};
static const mos_app app = {
  .interface = MOS_INTERFACE, .id = "todo", .name = "todo", .title = "todo", .version = "0.1.0",
  .files = files, .constants = constants, .themes = themes, .windows = windows,
  .constant_count = sizeof constants / sizeof *constants, .theme_count = 2, .token_count = sizeof Base_tokens / sizeof *Base_tokens, .window_count = 1,
  .light_theme = 0, .dark_theme = 1, .terminal_theme = 1, .terminal_dark_theme = 1, .surface_token = 1 + T_color_surface, .settle_token = 1 + T_motion_settle,
};
int main(int argc, char **argv) { return mos_main(&app, argc, argv); }
