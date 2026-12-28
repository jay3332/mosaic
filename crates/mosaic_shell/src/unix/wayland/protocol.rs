//! What libwayland-client needs to know about the protocols: names, signatures and types of messages.
//!
//! Written by `tools/wayland.py` from the XML files of wayland and wayland-protocols, which are under the MIT license.

#![allow(dead_code)]

use super::ffi::{Interface, Message, NONE};

static WL_REGISTRY_REQUESTS: [Message; 1] = [
    Message::new(c"bind", c"usun", &[NONE, NONE, NONE, NONE]),
];
static WL_REGISTRY_EVENTS: [Message; 2] = [
    Message::new(c"global", c"usu", &[NONE, NONE, NONE]),
    Message::new(c"global_remove", c"u", &[NONE]),
];
/// `wl_registry`, version 1.
pub(super) static WL_REGISTRY: Interface = Interface::new(c"wl_registry", 1, &WL_REGISTRY_REQUESTS, &WL_REGISTRY_EVENTS);
/// Numbers of the messages of `wl_registry`.
pub(super) mod wl_registry {
    pub const BIND: u32 = 0;
    pub const ON_GLOBAL: u32 = 0;
    pub const ON_GLOBAL_REMOVE: u32 = 1;
}

static WL_CALLBACK_REQUESTS: [Message; 0] = [
];
static WL_CALLBACK_EVENTS: [Message; 1] = [
    Message::new(c"done", c"u", &[NONE]),
];
/// `wl_callback`, version 1.
pub(super) static WL_CALLBACK: Interface = Interface::new(c"wl_callback", 1, &WL_CALLBACK_REQUESTS, &WL_CALLBACK_EVENTS);
/// Numbers of the messages of `wl_callback`.
pub(super) mod wl_callback {
    pub const ON_DONE: u32 = 0;
}

static WL_COMPOSITOR_REQUESTS: [Message; 2] = [
    Message::new(c"create_surface", c"n", &[&WL_SURFACE]),
    Message::new(c"create_region", c"n", &[&WL_REGION]),
];
static WL_COMPOSITOR_EVENTS: [Message; 0] = [
];
/// `wl_compositor`, version 6.
pub(super) static WL_COMPOSITOR: Interface = Interface::new(c"wl_compositor", 6, &WL_COMPOSITOR_REQUESTS, &WL_COMPOSITOR_EVENTS);
/// Numbers of the messages of `wl_compositor`.
pub(super) mod wl_compositor {
    pub const CREATE_SURFACE: u32 = 0;
    pub const CREATE_REGION: u32 = 1;
}

static WL_SHM_POOL_REQUESTS: [Message; 3] = [
    Message::new(c"create_buffer", c"niiiiu", &[&WL_BUFFER, NONE, NONE, NONE, NONE, NONE]),
    Message::new(c"destroy", c"", &[]),
    Message::new(c"resize", c"i", &[NONE]),
];
static WL_SHM_POOL_EVENTS: [Message; 0] = [
];
/// `wl_shm_pool`, version 1.
pub(super) static WL_SHM_POOL: Interface = Interface::new(c"wl_shm_pool", 1, &WL_SHM_POOL_REQUESTS, &WL_SHM_POOL_EVENTS);
/// Numbers of the messages of `wl_shm_pool`.
pub(super) mod wl_shm_pool {
    pub const CREATE_BUFFER: u32 = 0;
    pub const DESTROY: u32 = 1;
    pub const RESIZE: u32 = 2;
}

static WL_SHM_REQUESTS: [Message; 1] = [
    Message::new(c"create_pool", c"nhi", &[&WL_SHM_POOL, NONE, NONE]),
];
static WL_SHM_EVENTS: [Message; 1] = [
    Message::new(c"format", c"u", &[NONE]),
];
/// `wl_shm`, version 1.
pub(super) static WL_SHM: Interface = Interface::new(c"wl_shm", 1, &WL_SHM_REQUESTS, &WL_SHM_EVENTS);
/// Numbers of the messages of `wl_shm`.
pub(super) mod wl_shm {
    pub const CREATE_POOL: u32 = 0;
    pub const ON_FORMAT: u32 = 0;
}

static WL_BUFFER_REQUESTS: [Message; 1] = [
    Message::new(c"destroy", c"", &[]),
];
static WL_BUFFER_EVENTS: [Message; 1] = [
    Message::new(c"release", c"", &[]),
];
/// `wl_buffer`, version 1.
pub(super) static WL_BUFFER: Interface = Interface::new(c"wl_buffer", 1, &WL_BUFFER_REQUESTS, &WL_BUFFER_EVENTS);
/// Numbers of the messages of `wl_buffer`.
pub(super) mod wl_buffer {
    pub const DESTROY: u32 = 0;
    pub const ON_RELEASE: u32 = 0;
}

static WL_DATA_OFFER_REQUESTS: [Message; 5] = [
    Message::new(c"accept", c"u?s", &[NONE, NONE]),
    Message::new(c"receive", c"sh", &[NONE, NONE]),
    Message::new(c"destroy", c"", &[]),
    Message::new(c"finish", c"3", &[]),
    Message::new(c"set_actions", c"3uu", &[NONE, NONE]),
];
static WL_DATA_OFFER_EVENTS: [Message; 3] = [
    Message::new(c"offer", c"s", &[NONE]),
    Message::new(c"source_actions", c"3u", &[NONE]),
    Message::new(c"action", c"3u", &[NONE]),
];
/// `wl_data_offer`, version 3.
pub(super) static WL_DATA_OFFER: Interface = Interface::new(c"wl_data_offer", 3, &WL_DATA_OFFER_REQUESTS, &WL_DATA_OFFER_EVENTS);
/// Numbers of the messages of `wl_data_offer`.
pub(super) mod wl_data_offer {
    pub const ACCEPT: u32 = 0;
    pub const RECEIVE: u32 = 1;
    pub const DESTROY: u32 = 2;
    pub const FINISH: u32 = 3;
    pub const SET_ACTIONS: u32 = 4;
    pub const ON_OFFER: u32 = 0;
    pub const ON_SOURCE_ACTIONS: u32 = 1;
    pub const ON_ACTION: u32 = 2;
}

static WL_DATA_SOURCE_REQUESTS: [Message; 3] = [
    Message::new(c"offer", c"s", &[NONE]),
    Message::new(c"destroy", c"", &[]),
    Message::new(c"set_actions", c"3u", &[NONE]),
];
static WL_DATA_SOURCE_EVENTS: [Message; 6] = [
    Message::new(c"target", c"?s", &[NONE]),
    Message::new(c"send", c"sh", &[NONE, NONE]),
    Message::new(c"cancelled", c"", &[]),
    Message::new(c"dnd_drop_performed", c"3", &[]),
    Message::new(c"dnd_finished", c"3", &[]),
    Message::new(c"action", c"3u", &[NONE]),
];
/// `wl_data_source`, version 3.
pub(super) static WL_DATA_SOURCE: Interface = Interface::new(c"wl_data_source", 3, &WL_DATA_SOURCE_REQUESTS, &WL_DATA_SOURCE_EVENTS);
/// Numbers of the messages of `wl_data_source`.
pub(super) mod wl_data_source {
    pub const OFFER: u32 = 0;
    pub const DESTROY: u32 = 1;
    pub const SET_ACTIONS: u32 = 2;
    pub const ON_TARGET: u32 = 0;
    pub const ON_SEND: u32 = 1;
    pub const ON_CANCELLED: u32 = 2;
    pub const ON_DND_DROP_PERFORMED: u32 = 3;
    pub const ON_DND_FINISHED: u32 = 4;
    pub const ON_ACTION: u32 = 5;
}

static WL_DATA_DEVICE_REQUESTS: [Message; 3] = [
    Message::new(c"start_drag", c"?oo?ou", &[&WL_DATA_SOURCE, &WL_SURFACE, &WL_SURFACE, NONE]),
    Message::new(c"set_selection", c"?ou", &[&WL_DATA_SOURCE, NONE]),
    Message::new(c"release", c"2", &[]),
];
static WL_DATA_DEVICE_EVENTS: [Message; 6] = [
    Message::new(c"data_offer", c"n", &[&WL_DATA_OFFER]),
    Message::new(c"enter", c"uoff?o", &[NONE, &WL_SURFACE, NONE, NONE, &WL_DATA_OFFER]),
    Message::new(c"leave", c"", &[]),
    Message::new(c"motion", c"uff", &[NONE, NONE, NONE]),
    Message::new(c"drop", c"", &[]),
    Message::new(c"selection", c"?o", &[&WL_DATA_OFFER]),
];
/// `wl_data_device`, version 3.
pub(super) static WL_DATA_DEVICE: Interface = Interface::new(c"wl_data_device", 3, &WL_DATA_DEVICE_REQUESTS, &WL_DATA_DEVICE_EVENTS);
/// Numbers of the messages of `wl_data_device`.
pub(super) mod wl_data_device {
    pub const START_DRAG: u32 = 0;
    pub const SET_SELECTION: u32 = 1;
    pub const RELEASE: u32 = 2;
    pub const ON_DATA_OFFER: u32 = 0;
    pub const ON_ENTER: u32 = 1;
    pub const ON_LEAVE: u32 = 2;
    pub const ON_MOTION: u32 = 3;
    pub const ON_DROP: u32 = 4;
    pub const ON_SELECTION: u32 = 5;
}

static WL_DATA_DEVICE_MANAGER_REQUESTS: [Message; 2] = [
    Message::new(c"create_data_source", c"n", &[&WL_DATA_SOURCE]),
    Message::new(c"get_data_device", c"no", &[&WL_DATA_DEVICE, &WL_SEAT]),
];
static WL_DATA_DEVICE_MANAGER_EVENTS: [Message; 0] = [
];
/// `wl_data_device_manager`, version 3.
pub(super) static WL_DATA_DEVICE_MANAGER: Interface = Interface::new(c"wl_data_device_manager", 3, &WL_DATA_DEVICE_MANAGER_REQUESTS, &WL_DATA_DEVICE_MANAGER_EVENTS);
/// Numbers of the messages of `wl_data_device_manager`.
pub(super) mod wl_data_device_manager {
    pub const CREATE_DATA_SOURCE: u32 = 0;
    pub const GET_DATA_DEVICE: u32 = 1;
}

static WL_SURFACE_REQUESTS: [Message; 11] = [
    Message::new(c"destroy", c"", &[]),
    Message::new(c"attach", c"?oii", &[&WL_BUFFER, NONE, NONE]),
    Message::new(c"damage", c"iiii", &[NONE, NONE, NONE, NONE]),
    Message::new(c"frame", c"n", &[&WL_CALLBACK]),
    Message::new(c"set_opaque_region", c"?o", &[&WL_REGION]),
    Message::new(c"set_input_region", c"?o", &[&WL_REGION]),
    Message::new(c"commit", c"", &[]),
    Message::new(c"set_buffer_transform", c"2i", &[NONE]),
    Message::new(c"set_buffer_scale", c"3i", &[NONE]),
    Message::new(c"damage_buffer", c"4iiii", &[NONE, NONE, NONE, NONE]),
    Message::new(c"offset", c"5ii", &[NONE, NONE]),
];
static WL_SURFACE_EVENTS: [Message; 4] = [
    Message::new(c"enter", c"o", &[&WL_OUTPUT]),
    Message::new(c"leave", c"o", &[&WL_OUTPUT]),
    Message::new(c"preferred_buffer_scale", c"6i", &[NONE]),
    Message::new(c"preferred_buffer_transform", c"6u", &[NONE]),
];
/// `wl_surface`, version 6.
pub(super) static WL_SURFACE: Interface = Interface::new(c"wl_surface", 6, &WL_SURFACE_REQUESTS, &WL_SURFACE_EVENTS);
/// Numbers of the messages of `wl_surface`.
pub(super) mod wl_surface {
    pub const DESTROY: u32 = 0;
    pub const ATTACH: u32 = 1;
    pub const DAMAGE: u32 = 2;
    pub const FRAME: u32 = 3;
    pub const SET_OPAQUE_REGION: u32 = 4;
    pub const SET_INPUT_REGION: u32 = 5;
    pub const COMMIT: u32 = 6;
    pub const SET_BUFFER_TRANSFORM: u32 = 7;
    pub const SET_BUFFER_SCALE: u32 = 8;
    pub const DAMAGE_BUFFER: u32 = 9;
    pub const OFFSET: u32 = 10;
    pub const ON_ENTER: u32 = 0;
    pub const ON_LEAVE: u32 = 1;
    pub const ON_PREFERRED_BUFFER_SCALE: u32 = 2;
    pub const ON_PREFERRED_BUFFER_TRANSFORM: u32 = 3;
}

static WL_SEAT_REQUESTS: [Message; 4] = [
    Message::new(c"get_pointer", c"n", &[&WL_POINTER]),
    Message::new(c"get_keyboard", c"n", &[&WL_KEYBOARD]),
    Message::new(c"get_touch", c"n", &[&WL_TOUCH]),
    Message::new(c"release", c"5", &[]),
];
static WL_SEAT_EVENTS: [Message; 2] = [
    Message::new(c"capabilities", c"u", &[NONE]),
    Message::new(c"name", c"2s", &[NONE]),
];
/// `wl_seat`, version 8.
pub(super) static WL_SEAT: Interface = Interface::new(c"wl_seat", 8, &WL_SEAT_REQUESTS, &WL_SEAT_EVENTS);
/// Numbers of the messages of `wl_seat`.
pub(super) mod wl_seat {
    pub const GET_POINTER: u32 = 0;
    pub const GET_KEYBOARD: u32 = 1;
    pub const GET_TOUCH: u32 = 2;
    pub const RELEASE: u32 = 3;
    pub const ON_CAPABILITIES: u32 = 0;
    pub const ON_NAME: u32 = 1;
}

static WL_POINTER_REQUESTS: [Message; 2] = [
    Message::new(c"set_cursor", c"u?oii", &[NONE, &WL_SURFACE, NONE, NONE]),
    Message::new(c"release", c"3", &[]),
];
static WL_POINTER_EVENTS: [Message; 10] = [
    Message::new(c"enter", c"uoff", &[NONE, &WL_SURFACE, NONE, NONE]),
    Message::new(c"leave", c"uo", &[NONE, &WL_SURFACE]),
    Message::new(c"motion", c"uff", &[NONE, NONE, NONE]),
    Message::new(c"button", c"uuuu", &[NONE, NONE, NONE, NONE]),
    Message::new(c"axis", c"uuf", &[NONE, NONE, NONE]),
    Message::new(c"frame", c"5", &[]),
    Message::new(c"axis_source", c"5u", &[NONE]),
    Message::new(c"axis_stop", c"5uu", &[NONE, NONE]),
    Message::new(c"axis_discrete", c"5ui", &[NONE, NONE]),
    Message::new(c"axis_value120", c"8ui", &[NONE, NONE]),
];
/// `wl_pointer`, version 8.
pub(super) static WL_POINTER: Interface = Interface::new(c"wl_pointer", 8, &WL_POINTER_REQUESTS, &WL_POINTER_EVENTS);
/// Numbers of the messages of `wl_pointer`.
pub(super) mod wl_pointer {
    pub const SET_CURSOR: u32 = 0;
    pub const RELEASE: u32 = 1;
    pub const ON_ENTER: u32 = 0;
    pub const ON_LEAVE: u32 = 1;
    pub const ON_MOTION: u32 = 2;
    pub const ON_BUTTON: u32 = 3;
    pub const ON_AXIS: u32 = 4;
    pub const ON_FRAME: u32 = 5;
    pub const ON_AXIS_SOURCE: u32 = 6;
    pub const ON_AXIS_STOP: u32 = 7;
    pub const ON_AXIS_DISCRETE: u32 = 8;
    pub const ON_AXIS_VALUE120: u32 = 9;
}

static WL_KEYBOARD_REQUESTS: [Message; 1] = [
    Message::new(c"release", c"3", &[]),
];
static WL_KEYBOARD_EVENTS: [Message; 6] = [
    Message::new(c"keymap", c"uhu", &[NONE, NONE, NONE]),
    Message::new(c"enter", c"uoa", &[NONE, &WL_SURFACE, NONE]),
    Message::new(c"leave", c"uo", &[NONE, &WL_SURFACE]),
    Message::new(c"key", c"uuuu", &[NONE, NONE, NONE, NONE]),
    Message::new(c"modifiers", c"uuuuu", &[NONE, NONE, NONE, NONE, NONE]),
    Message::new(c"repeat_info", c"4ii", &[NONE, NONE]),
];
/// `wl_keyboard`, version 8.
pub(super) static WL_KEYBOARD: Interface = Interface::new(c"wl_keyboard", 8, &WL_KEYBOARD_REQUESTS, &WL_KEYBOARD_EVENTS);
/// Numbers of the messages of `wl_keyboard`.
pub(super) mod wl_keyboard {
    pub const RELEASE: u32 = 0;
    pub const ON_KEYMAP: u32 = 0;
    pub const ON_ENTER: u32 = 1;
    pub const ON_LEAVE: u32 = 2;
    pub const ON_KEY: u32 = 3;
    pub const ON_MODIFIERS: u32 = 4;
    pub const ON_REPEAT_INFO: u32 = 5;
}

static WL_TOUCH_REQUESTS: [Message; 1] = [
    Message::new(c"release", c"3", &[]),
];
static WL_TOUCH_EVENTS: [Message; 7] = [
    Message::new(c"down", c"uuoiff", &[NONE, NONE, &WL_SURFACE, NONE, NONE, NONE]),
    Message::new(c"up", c"uui", &[NONE, NONE, NONE]),
    Message::new(c"motion", c"uiff", &[NONE, NONE, NONE, NONE]),
    Message::new(c"frame", c"", &[]),
    Message::new(c"cancel", c"", &[]),
    Message::new(c"shape", c"6iff", &[NONE, NONE, NONE]),
    Message::new(c"orientation", c"6if", &[NONE, NONE]),
];
/// `wl_touch`, version 8.
pub(super) static WL_TOUCH: Interface = Interface::new(c"wl_touch", 8, &WL_TOUCH_REQUESTS, &WL_TOUCH_EVENTS);
/// Numbers of the messages of `wl_touch`.
pub(super) mod wl_touch {
    pub const RELEASE: u32 = 0;
    pub const ON_DOWN: u32 = 0;
    pub const ON_UP: u32 = 1;
    pub const ON_MOTION: u32 = 2;
    pub const ON_FRAME: u32 = 3;
    pub const ON_CANCEL: u32 = 4;
    pub const ON_SHAPE: u32 = 5;
    pub const ON_ORIENTATION: u32 = 6;
}

static WL_OUTPUT_REQUESTS: [Message; 1] = [
    Message::new(c"release", c"3", &[]),
];
static WL_OUTPUT_EVENTS: [Message; 4] = [
    Message::new(c"geometry", c"iiiiissi", &[NONE, NONE, NONE, NONE, NONE, NONE, NONE, NONE]),
    Message::new(c"mode", c"uiii", &[NONE, NONE, NONE, NONE]),
    Message::new(c"done", c"2", &[]),
    Message::new(c"scale", c"2i", &[NONE]),
];
/// `wl_output`, version 3.
pub(super) static WL_OUTPUT: Interface = Interface::new(c"wl_output", 3, &WL_OUTPUT_REQUESTS, &WL_OUTPUT_EVENTS);
/// Numbers of the messages of `wl_output`.
pub(super) mod wl_output {
    pub const RELEASE: u32 = 0;
    pub const ON_GEOMETRY: u32 = 0;
    pub const ON_MODE: u32 = 1;
    pub const ON_DONE: u32 = 2;
    pub const ON_SCALE: u32 = 3;
}

static WL_REGION_REQUESTS: [Message; 3] = [
    Message::new(c"destroy", c"", &[]),
    Message::new(c"add", c"iiii", &[NONE, NONE, NONE, NONE]),
    Message::new(c"subtract", c"iiii", &[NONE, NONE, NONE, NONE]),
];
static WL_REGION_EVENTS: [Message; 0] = [
];
/// `wl_region`, version 1.
pub(super) static WL_REGION: Interface = Interface::new(c"wl_region", 1, &WL_REGION_REQUESTS, &WL_REGION_EVENTS);
/// Numbers of the messages of `wl_region`.
pub(super) mod wl_region {
    pub const DESTROY: u32 = 0;
    pub const ADD: u32 = 1;
    pub const SUBTRACT: u32 = 2;
}

static WL_SUBCOMPOSITOR_REQUESTS: [Message; 2] = [
    Message::new(c"destroy", c"", &[]),
    Message::new(c"get_subsurface", c"noo", &[&WL_SUBSURFACE, &WL_SURFACE, &WL_SURFACE]),
];
static WL_SUBCOMPOSITOR_EVENTS: [Message; 0] = [
];
/// `wl_subcompositor`, version 1.
pub(super) static WL_SUBCOMPOSITOR: Interface = Interface::new(c"wl_subcompositor", 1, &WL_SUBCOMPOSITOR_REQUESTS, &WL_SUBCOMPOSITOR_EVENTS);
/// Numbers of the messages of `wl_subcompositor`.
pub(super) mod wl_subcompositor {
    pub const DESTROY: u32 = 0;
    pub const GET_SUBSURFACE: u32 = 1;
}

static WL_SUBSURFACE_REQUESTS: [Message; 6] = [
    Message::new(c"destroy", c"", &[]),
    Message::new(c"set_position", c"ii", &[NONE, NONE]),
    Message::new(c"place_above", c"o", &[&WL_SURFACE]),
    Message::new(c"place_below", c"o", &[&WL_SURFACE]),
    Message::new(c"set_sync", c"", &[]),
    Message::new(c"set_desync", c"", &[]),
];
static WL_SUBSURFACE_EVENTS: [Message; 0] = [
];
/// `wl_subsurface`, version 1.
pub(super) static WL_SUBSURFACE: Interface = Interface::new(c"wl_subsurface", 1, &WL_SUBSURFACE_REQUESTS, &WL_SUBSURFACE_EVENTS);
/// Numbers of the messages of `wl_subsurface`.
pub(super) mod wl_subsurface {
    pub const DESTROY: u32 = 0;
    pub const SET_POSITION: u32 = 1;
    pub const PLACE_ABOVE: u32 = 2;
    pub const PLACE_BELOW: u32 = 3;
    pub const SET_SYNC: u32 = 4;
    pub const SET_DESYNC: u32 = 5;
}

static XDG_WM_BASE_REQUESTS: [Message; 4] = [
    Message::new(c"destroy", c"", &[]),
    Message::new(c"create_positioner", c"n", &[NONE]),
    Message::new(c"get_xdg_surface", c"no", &[&XDG_SURFACE, &WL_SURFACE]),
    Message::new(c"pong", c"u", &[NONE]),
];
static XDG_WM_BASE_EVENTS: [Message; 1] = [
    Message::new(c"ping", c"u", &[NONE]),
];
/// `xdg_wm_base`, version 6.
pub(super) static XDG_WM_BASE: Interface = Interface::new(c"xdg_wm_base", 6, &XDG_WM_BASE_REQUESTS, &XDG_WM_BASE_EVENTS);
/// Numbers of the messages of `xdg_wm_base`.
pub(super) mod xdg_wm_base {
    pub const DESTROY: u32 = 0;
    pub const CREATE_POSITIONER: u32 = 1;
    pub const GET_XDG_SURFACE: u32 = 2;
    pub const PONG: u32 = 3;
    pub const ON_PING: u32 = 0;
}

static XDG_SURFACE_REQUESTS: [Message; 5] = [
    Message::new(c"destroy", c"", &[]),
    Message::new(c"get_toplevel", c"n", &[&XDG_TOPLEVEL]),
    Message::new(c"get_popup", c"n?oo", &[NONE, &XDG_SURFACE, NONE]),
    Message::new(c"set_window_geometry", c"iiii", &[NONE, NONE, NONE, NONE]),
    Message::new(c"ack_configure", c"u", &[NONE]),
];
static XDG_SURFACE_EVENTS: [Message; 1] = [
    Message::new(c"configure", c"u", &[NONE]),
];
/// `xdg_surface`, version 6.
pub(super) static XDG_SURFACE: Interface = Interface::new(c"xdg_surface", 6, &XDG_SURFACE_REQUESTS, &XDG_SURFACE_EVENTS);
/// Numbers of the messages of `xdg_surface`.
pub(super) mod xdg_surface {
    pub const DESTROY: u32 = 0;
    pub const GET_TOPLEVEL: u32 = 1;
    pub const GET_POPUP: u32 = 2;
    pub const SET_WINDOW_GEOMETRY: u32 = 3;
    pub const ACK_CONFIGURE: u32 = 4;
    pub const ON_CONFIGURE: u32 = 0;
}

static XDG_TOPLEVEL_REQUESTS: [Message; 14] = [
    Message::new(c"destroy", c"", &[]),
    Message::new(c"set_parent", c"?o", &[&XDG_TOPLEVEL]),
    Message::new(c"set_title", c"s", &[NONE]),
    Message::new(c"set_app_id", c"s", &[NONE]),
    Message::new(c"show_window_menu", c"ouii", &[&WL_SEAT, NONE, NONE, NONE]),
    Message::new(c"move", c"ou", &[&WL_SEAT, NONE]),
    Message::new(c"resize", c"ouu", &[&WL_SEAT, NONE, NONE]),
    Message::new(c"set_max_size", c"ii", &[NONE, NONE]),
    Message::new(c"set_min_size", c"ii", &[NONE, NONE]),
    Message::new(c"set_maximized", c"", &[]),
    Message::new(c"unset_maximized", c"", &[]),
    Message::new(c"set_fullscreen", c"?o", &[&WL_OUTPUT]),
    Message::new(c"unset_fullscreen", c"", &[]),
    Message::new(c"set_minimized", c"", &[]),
];
static XDG_TOPLEVEL_EVENTS: [Message; 4] = [
    Message::new(c"configure", c"iia", &[NONE, NONE, NONE]),
    Message::new(c"close", c"", &[]),
    Message::new(c"configure_bounds", c"4ii", &[NONE, NONE]),
    Message::new(c"wm_capabilities", c"5a", &[NONE]),
];
/// `xdg_toplevel`, version 6.
pub(super) static XDG_TOPLEVEL: Interface = Interface::new(c"xdg_toplevel", 6, &XDG_TOPLEVEL_REQUESTS, &XDG_TOPLEVEL_EVENTS);
/// Numbers of the messages of `xdg_toplevel`.
pub(super) mod xdg_toplevel {
    pub const DESTROY: u32 = 0;
    pub const SET_PARENT: u32 = 1;
    pub const SET_TITLE: u32 = 2;
    pub const SET_APP_ID: u32 = 3;
    pub const SHOW_WINDOW_MENU: u32 = 4;
    pub const MOVE: u32 = 5;
    pub const RESIZE: u32 = 6;
    pub const SET_MAX_SIZE: u32 = 7;
    pub const SET_MIN_SIZE: u32 = 8;
    pub const SET_MAXIMIZED: u32 = 9;
    pub const UNSET_MAXIMIZED: u32 = 10;
    pub const SET_FULLSCREEN: u32 = 11;
    pub const UNSET_FULLSCREEN: u32 = 12;
    pub const SET_MINIMIZED: u32 = 13;
    pub const ON_CONFIGURE: u32 = 0;
    pub const ON_CLOSE: u32 = 1;
    pub const ON_CONFIGURE_BOUNDS: u32 = 2;
    pub const ON_WM_CAPABILITIES: u32 = 3;
}

static ZXDG_DECORATION_MANAGER_V1_REQUESTS: [Message; 2] = [
    Message::new(c"destroy", c"", &[]),
    Message::new(c"get_toplevel_decoration", c"no", &[&ZXDG_TOPLEVEL_DECORATION_V1, &XDG_TOPLEVEL]),
];
static ZXDG_DECORATION_MANAGER_V1_EVENTS: [Message; 0] = [
];
/// `zxdg_decoration_manager_v1`, version 1.
pub(super) static ZXDG_DECORATION_MANAGER_V1: Interface = Interface::new(c"zxdg_decoration_manager_v1", 1, &ZXDG_DECORATION_MANAGER_V1_REQUESTS, &ZXDG_DECORATION_MANAGER_V1_EVENTS);
/// Numbers of the messages of `zxdg_decoration_manager_v1`.
pub(super) mod zxdg_decoration_manager_v1 {
    pub const DESTROY: u32 = 0;
    pub const GET_TOPLEVEL_DECORATION: u32 = 1;
}

static ZXDG_TOPLEVEL_DECORATION_V1_REQUESTS: [Message; 3] = [
    Message::new(c"destroy", c"", &[]),
    Message::new(c"set_mode", c"u", &[NONE]),
    Message::new(c"unset_mode", c"", &[]),
];
static ZXDG_TOPLEVEL_DECORATION_V1_EVENTS: [Message; 1] = [
    Message::new(c"configure", c"u", &[NONE]),
];
/// `zxdg_toplevel_decoration_v1`, version 1.
pub(super) static ZXDG_TOPLEVEL_DECORATION_V1: Interface = Interface::new(c"zxdg_toplevel_decoration_v1", 1, &ZXDG_TOPLEVEL_DECORATION_V1_REQUESTS, &ZXDG_TOPLEVEL_DECORATION_V1_EVENTS);
/// Numbers of the messages of `zxdg_toplevel_decoration_v1`.
pub(super) mod zxdg_toplevel_decoration_v1 {
    pub const DESTROY: u32 = 0;
    pub const SET_MODE: u32 = 1;
    pub const UNSET_MODE: u32 = 2;
    pub const ON_CONFIGURE: u32 = 0;
}

static WP_VIEWPORTER_REQUESTS: [Message; 2] = [
    Message::new(c"destroy", c"", &[]),
    Message::new(c"get_viewport", c"no", &[&WP_VIEWPORT, &WL_SURFACE]),
];
static WP_VIEWPORTER_EVENTS: [Message; 0] = [
];
/// `wp_viewporter`, version 1.
pub(super) static WP_VIEWPORTER: Interface = Interface::new(c"wp_viewporter", 1, &WP_VIEWPORTER_REQUESTS, &WP_VIEWPORTER_EVENTS);
/// Numbers of the messages of `wp_viewporter`.
pub(super) mod wp_viewporter {
    pub const DESTROY: u32 = 0;
    pub const GET_VIEWPORT: u32 = 1;
}

static WP_VIEWPORT_REQUESTS: [Message; 3] = [
    Message::new(c"destroy", c"", &[]),
    Message::new(c"set_source", c"ffff", &[NONE, NONE, NONE, NONE]),
    Message::new(c"set_destination", c"ii", &[NONE, NONE]),
];
static WP_VIEWPORT_EVENTS: [Message; 0] = [
];
/// `wp_viewport`, version 1.
pub(super) static WP_VIEWPORT: Interface = Interface::new(c"wp_viewport", 1, &WP_VIEWPORT_REQUESTS, &WP_VIEWPORT_EVENTS);
/// Numbers of the messages of `wp_viewport`.
pub(super) mod wp_viewport {
    pub const DESTROY: u32 = 0;
    pub const SET_SOURCE: u32 = 1;
    pub const SET_DESTINATION: u32 = 2;
}

static WP_FRACTIONAL_SCALE_MANAGER_V1_REQUESTS: [Message; 2] = [
    Message::new(c"destroy", c"", &[]),
    Message::new(c"get_fractional_scale", c"no", &[&WP_FRACTIONAL_SCALE_V1, &WL_SURFACE]),
];
static WP_FRACTIONAL_SCALE_MANAGER_V1_EVENTS: [Message; 0] = [
];
/// `wp_fractional_scale_manager_v1`, version 1.
pub(super) static WP_FRACTIONAL_SCALE_MANAGER_V1: Interface = Interface::new(c"wp_fractional_scale_manager_v1", 1, &WP_FRACTIONAL_SCALE_MANAGER_V1_REQUESTS, &WP_FRACTIONAL_SCALE_MANAGER_V1_EVENTS);
/// Numbers of the messages of `wp_fractional_scale_manager_v1`.
pub(super) mod wp_fractional_scale_manager_v1 {
    pub const DESTROY: u32 = 0;
    pub const GET_FRACTIONAL_SCALE: u32 = 1;
}

static WP_FRACTIONAL_SCALE_V1_REQUESTS: [Message; 1] = [
    Message::new(c"destroy", c"", &[]),
];
static WP_FRACTIONAL_SCALE_V1_EVENTS: [Message; 1] = [
    Message::new(c"preferred_scale", c"u", &[NONE]),
];
/// `wp_fractional_scale_v1`, version 1.
pub(super) static WP_FRACTIONAL_SCALE_V1: Interface = Interface::new(c"wp_fractional_scale_v1", 1, &WP_FRACTIONAL_SCALE_V1_REQUESTS, &WP_FRACTIONAL_SCALE_V1_EVENTS);
/// Numbers of the messages of `wp_fractional_scale_v1`.
pub(super) mod wp_fractional_scale_v1 {
    pub const DESTROY: u32 = 0;
    pub const ON_PREFERRED_SCALE: u32 = 0;
}

static WP_CURSOR_SHAPE_MANAGER_V1_REQUESTS: [Message; 3] = [
    Message::new(c"destroy", c"", &[]),
    Message::new(c"get_pointer", c"no", &[&WP_CURSOR_SHAPE_DEVICE_V1, &WL_POINTER]),
    Message::new(c"get_tablet_tool_v2", c"no", &[&WP_CURSOR_SHAPE_DEVICE_V1, &ZWP_TABLET_TOOL_V2]),
];
static WP_CURSOR_SHAPE_MANAGER_V1_EVENTS: [Message; 0] = [
];
/// `wp_cursor_shape_manager_v1`, version 1.
pub(super) static WP_CURSOR_SHAPE_MANAGER_V1: Interface = Interface::new(c"wp_cursor_shape_manager_v1", 1, &WP_CURSOR_SHAPE_MANAGER_V1_REQUESTS, &WP_CURSOR_SHAPE_MANAGER_V1_EVENTS);
/// Numbers of the messages of `wp_cursor_shape_manager_v1`.
pub(super) mod wp_cursor_shape_manager_v1 {
    pub const DESTROY: u32 = 0;
    pub const GET_POINTER: u32 = 1;
    pub const GET_TABLET_TOOL_V2: u32 = 2;
}

static WP_CURSOR_SHAPE_DEVICE_V1_REQUESTS: [Message; 2] = [
    Message::new(c"destroy", c"", &[]),
    Message::new(c"set_shape", c"uu", &[NONE, NONE]),
];
static WP_CURSOR_SHAPE_DEVICE_V1_EVENTS: [Message; 0] = [
];
/// `wp_cursor_shape_device_v1`, version 1.
pub(super) static WP_CURSOR_SHAPE_DEVICE_V1: Interface = Interface::new(c"wp_cursor_shape_device_v1", 1, &WP_CURSOR_SHAPE_DEVICE_V1_REQUESTS, &WP_CURSOR_SHAPE_DEVICE_V1_EVENTS);
/// Numbers of the messages of `wp_cursor_shape_device_v1`.
pub(super) mod wp_cursor_shape_device_v1 {
    pub const DESTROY: u32 = 0;
    pub const SET_SHAPE: u32 = 1;
}

static ZWP_TEXT_INPUT_V3_REQUESTS: [Message; 8] = [
    Message::new(c"destroy", c"", &[]),
    Message::new(c"enable", c"", &[]),
    Message::new(c"disable", c"", &[]),
    Message::new(c"set_surrounding_text", c"sii", &[NONE, NONE, NONE]),
    Message::new(c"set_text_change_cause", c"u", &[NONE]),
    Message::new(c"set_content_type", c"uu", &[NONE, NONE]),
    Message::new(c"set_cursor_rectangle", c"iiii", &[NONE, NONE, NONE, NONE]),
    Message::new(c"commit", c"", &[]),
];
static ZWP_TEXT_INPUT_V3_EVENTS: [Message; 6] = [
    Message::new(c"enter", c"o", &[&WL_SURFACE]),
    Message::new(c"leave", c"o", &[&WL_SURFACE]),
    Message::new(c"preedit_string", c"?sii", &[NONE, NONE, NONE]),
    Message::new(c"commit_string", c"?s", &[NONE]),
    Message::new(c"delete_surrounding_text", c"uu", &[NONE, NONE]),
    Message::new(c"done", c"u", &[NONE]),
];
/// `zwp_text_input_v3`, version 1.
pub(super) static ZWP_TEXT_INPUT_V3: Interface = Interface::new(c"zwp_text_input_v3", 1, &ZWP_TEXT_INPUT_V3_REQUESTS, &ZWP_TEXT_INPUT_V3_EVENTS);
/// Numbers of the messages of `zwp_text_input_v3`.
pub(super) mod zwp_text_input_v3 {
    pub const DESTROY: u32 = 0;
    pub const ENABLE: u32 = 1;
    pub const DISABLE: u32 = 2;
    pub const SET_SURROUNDING_TEXT: u32 = 3;
    pub const SET_TEXT_CHANGE_CAUSE: u32 = 4;
    pub const SET_CONTENT_TYPE: u32 = 5;
    pub const SET_CURSOR_RECTANGLE: u32 = 6;
    pub const COMMIT: u32 = 7;
    pub const ON_ENTER: u32 = 0;
    pub const ON_LEAVE: u32 = 1;
    pub const ON_PREEDIT_STRING: u32 = 2;
    pub const ON_COMMIT_STRING: u32 = 3;
    pub const ON_DELETE_SURROUNDING_TEXT: u32 = 4;
    pub const ON_DONE: u32 = 5;
}

static ZWP_TEXT_INPUT_MANAGER_V3_REQUESTS: [Message; 2] = [
    Message::new(c"destroy", c"", &[]),
    Message::new(c"get_text_input", c"no", &[&ZWP_TEXT_INPUT_V3, &WL_SEAT]),
];
static ZWP_TEXT_INPUT_MANAGER_V3_EVENTS: [Message; 0] = [
];
/// `zwp_text_input_manager_v3`, version 1.
pub(super) static ZWP_TEXT_INPUT_MANAGER_V3: Interface = Interface::new(c"zwp_text_input_manager_v3", 1, &ZWP_TEXT_INPUT_MANAGER_V3_REQUESTS, &ZWP_TEXT_INPUT_MANAGER_V3_EVENTS);
/// Numbers of the messages of `zwp_text_input_manager_v3`.
pub(super) mod zwp_text_input_manager_v3 {
    pub const DESTROY: u32 = 0;
    pub const GET_TEXT_INPUT: u32 = 1;
}

static ZWP_TABLET_MANAGER_V2_REQUESTS: [Message; 2] = [
    Message::new(c"get_tablet_seat", c"no", &[&ZWP_TABLET_SEAT_V2, &WL_SEAT]),
    Message::new(c"destroy", c"", &[]),
];
static ZWP_TABLET_MANAGER_V2_EVENTS: [Message; 0] = [
];
/// `zwp_tablet_manager_v2`, version 1.
pub(super) static ZWP_TABLET_MANAGER_V2: Interface = Interface::new(c"zwp_tablet_manager_v2", 1, &ZWP_TABLET_MANAGER_V2_REQUESTS, &ZWP_TABLET_MANAGER_V2_EVENTS);
/// Numbers of the messages of `zwp_tablet_manager_v2`.
pub(super) mod zwp_tablet_manager_v2 {
    pub const GET_TABLET_SEAT: u32 = 0;
    pub const DESTROY: u32 = 1;
}

static ZWP_TABLET_SEAT_V2_REQUESTS: [Message; 1] = [
    Message::new(c"destroy", c"", &[]),
];
static ZWP_TABLET_SEAT_V2_EVENTS: [Message; 3] = [
    Message::new(c"tablet_added", c"n", &[&ZWP_TABLET_V2]),
    Message::new(c"tool_added", c"n", &[&ZWP_TABLET_TOOL_V2]),
    Message::new(c"pad_added", c"n", &[&ZWP_TABLET_PAD_V2]),
];
/// `zwp_tablet_seat_v2`, version 1.
pub(super) static ZWP_TABLET_SEAT_V2: Interface = Interface::new(c"zwp_tablet_seat_v2", 1, &ZWP_TABLET_SEAT_V2_REQUESTS, &ZWP_TABLET_SEAT_V2_EVENTS);
/// Numbers of the messages of `zwp_tablet_seat_v2`.
pub(super) mod zwp_tablet_seat_v2 {
    pub const DESTROY: u32 = 0;
    pub const ON_TABLET_ADDED: u32 = 0;
    pub const ON_TOOL_ADDED: u32 = 1;
    pub const ON_PAD_ADDED: u32 = 2;
}

static ZWP_TABLET_TOOL_V2_REQUESTS: [Message; 2] = [
    Message::new(c"set_cursor", c"u?oii", &[NONE, &WL_SURFACE, NONE, NONE]),
    Message::new(c"destroy", c"", &[]),
];
static ZWP_TABLET_TOOL_V2_EVENTS: [Message; 19] = [
    Message::new(c"type", c"u", &[NONE]),
    Message::new(c"hardware_serial", c"uu", &[NONE, NONE]),
    Message::new(c"hardware_id_wacom", c"uu", &[NONE, NONE]),
    Message::new(c"capability", c"u", &[NONE]),
    Message::new(c"done", c"", &[]),
    Message::new(c"removed", c"", &[]),
    Message::new(c"proximity_in", c"uoo", &[NONE, &ZWP_TABLET_V2, &WL_SURFACE]),
    Message::new(c"proximity_out", c"", &[]),
    Message::new(c"down", c"u", &[NONE]),
    Message::new(c"up", c"", &[]),
    Message::new(c"motion", c"ff", &[NONE, NONE]),
    Message::new(c"pressure", c"u", &[NONE]),
    Message::new(c"distance", c"u", &[NONE]),
    Message::new(c"tilt", c"ff", &[NONE, NONE]),
    Message::new(c"rotation", c"f", &[NONE]),
    Message::new(c"slider", c"i", &[NONE]),
    Message::new(c"wheel", c"fi", &[NONE, NONE]),
    Message::new(c"button", c"uuu", &[NONE, NONE, NONE]),
    Message::new(c"frame", c"u", &[NONE]),
];
/// `zwp_tablet_tool_v2`, version 1.
pub(super) static ZWP_TABLET_TOOL_V2: Interface = Interface::new(c"zwp_tablet_tool_v2", 1, &ZWP_TABLET_TOOL_V2_REQUESTS, &ZWP_TABLET_TOOL_V2_EVENTS);
/// Numbers of the messages of `zwp_tablet_tool_v2`.
pub(super) mod zwp_tablet_tool_v2 {
    pub const SET_CURSOR: u32 = 0;
    pub const DESTROY: u32 = 1;
    pub const ON_TYPE: u32 = 0;
    pub const ON_HARDWARE_SERIAL: u32 = 1;
    pub const ON_HARDWARE_ID_WACOM: u32 = 2;
    pub const ON_CAPABILITY: u32 = 3;
    pub const ON_DONE: u32 = 4;
    pub const ON_REMOVED: u32 = 5;
    pub const ON_PROXIMITY_IN: u32 = 6;
    pub const ON_PROXIMITY_OUT: u32 = 7;
    pub const ON_DOWN: u32 = 8;
    pub const ON_UP: u32 = 9;
    pub const ON_MOTION: u32 = 10;
    pub const ON_PRESSURE: u32 = 11;
    pub const ON_DISTANCE: u32 = 12;
    pub const ON_TILT: u32 = 13;
    pub const ON_ROTATION: u32 = 14;
    pub const ON_SLIDER: u32 = 15;
    pub const ON_WHEEL: u32 = 16;
    pub const ON_BUTTON: u32 = 17;
    pub const ON_FRAME: u32 = 18;
}

static ZWP_TABLET_V2_REQUESTS: [Message; 1] = [
    Message::new(c"destroy", c"", &[]),
];
static ZWP_TABLET_V2_EVENTS: [Message; 5] = [
    Message::new(c"name", c"s", &[NONE]),
    Message::new(c"id", c"uu", &[NONE, NONE]),
    Message::new(c"path", c"s", &[NONE]),
    Message::new(c"done", c"", &[]),
    Message::new(c"removed", c"", &[]),
];
/// `zwp_tablet_v2`, version 1.
pub(super) static ZWP_TABLET_V2: Interface = Interface::new(c"zwp_tablet_v2", 1, &ZWP_TABLET_V2_REQUESTS, &ZWP_TABLET_V2_EVENTS);
/// Numbers of the messages of `zwp_tablet_v2`.
pub(super) mod zwp_tablet_v2 {
    pub const DESTROY: u32 = 0;
    pub const ON_NAME: u32 = 0;
    pub const ON_ID: u32 = 1;
    pub const ON_PATH: u32 = 2;
    pub const ON_DONE: u32 = 3;
    pub const ON_REMOVED: u32 = 4;
}

static ZWP_TABLET_PAD_RING_V2_REQUESTS: [Message; 2] = [
    Message::new(c"set_feedback", c"su", &[NONE, NONE]),
    Message::new(c"destroy", c"", &[]),
];
static ZWP_TABLET_PAD_RING_V2_EVENTS: [Message; 4] = [
    Message::new(c"source", c"u", &[NONE]),
    Message::new(c"angle", c"f", &[NONE]),
    Message::new(c"stop", c"", &[]),
    Message::new(c"frame", c"u", &[NONE]),
];
/// `zwp_tablet_pad_ring_v2`, version 1.
pub(super) static ZWP_TABLET_PAD_RING_V2: Interface = Interface::new(c"zwp_tablet_pad_ring_v2", 1, &ZWP_TABLET_PAD_RING_V2_REQUESTS, &ZWP_TABLET_PAD_RING_V2_EVENTS);
/// Numbers of the messages of `zwp_tablet_pad_ring_v2`.
pub(super) mod zwp_tablet_pad_ring_v2 {
    pub const SET_FEEDBACK: u32 = 0;
    pub const DESTROY: u32 = 1;
    pub const ON_SOURCE: u32 = 0;
    pub const ON_ANGLE: u32 = 1;
    pub const ON_STOP: u32 = 2;
    pub const ON_FRAME: u32 = 3;
}

static ZWP_TABLET_PAD_STRIP_V2_REQUESTS: [Message; 2] = [
    Message::new(c"set_feedback", c"su", &[NONE, NONE]),
    Message::new(c"destroy", c"", &[]),
];
static ZWP_TABLET_PAD_STRIP_V2_EVENTS: [Message; 4] = [
    Message::new(c"source", c"u", &[NONE]),
    Message::new(c"position", c"u", &[NONE]),
    Message::new(c"stop", c"", &[]),
    Message::new(c"frame", c"u", &[NONE]),
];
/// `zwp_tablet_pad_strip_v2`, version 1.
pub(super) static ZWP_TABLET_PAD_STRIP_V2: Interface = Interface::new(c"zwp_tablet_pad_strip_v2", 1, &ZWP_TABLET_PAD_STRIP_V2_REQUESTS, &ZWP_TABLET_PAD_STRIP_V2_EVENTS);
/// Numbers of the messages of `zwp_tablet_pad_strip_v2`.
pub(super) mod zwp_tablet_pad_strip_v2 {
    pub const SET_FEEDBACK: u32 = 0;
    pub const DESTROY: u32 = 1;
    pub const ON_SOURCE: u32 = 0;
    pub const ON_POSITION: u32 = 1;
    pub const ON_STOP: u32 = 2;
    pub const ON_FRAME: u32 = 3;
}

static ZWP_TABLET_PAD_GROUP_V2_REQUESTS: [Message; 1] = [
    Message::new(c"destroy", c"", &[]),
];
static ZWP_TABLET_PAD_GROUP_V2_EVENTS: [Message; 6] = [
    Message::new(c"buttons", c"a", &[NONE]),
    Message::new(c"ring", c"n", &[&ZWP_TABLET_PAD_RING_V2]),
    Message::new(c"strip", c"n", &[&ZWP_TABLET_PAD_STRIP_V2]),
    Message::new(c"modes", c"u", &[NONE]),
    Message::new(c"done", c"", &[]),
    Message::new(c"mode_switch", c"uuu", &[NONE, NONE, NONE]),
];
/// `zwp_tablet_pad_group_v2`, version 1.
pub(super) static ZWP_TABLET_PAD_GROUP_V2: Interface = Interface::new(c"zwp_tablet_pad_group_v2", 1, &ZWP_TABLET_PAD_GROUP_V2_REQUESTS, &ZWP_TABLET_PAD_GROUP_V2_EVENTS);
/// Numbers of the messages of `zwp_tablet_pad_group_v2`.
pub(super) mod zwp_tablet_pad_group_v2 {
    pub const DESTROY: u32 = 0;
    pub const ON_BUTTONS: u32 = 0;
    pub const ON_RING: u32 = 1;
    pub const ON_STRIP: u32 = 2;
    pub const ON_MODES: u32 = 3;
    pub const ON_DONE: u32 = 4;
    pub const ON_MODE_SWITCH: u32 = 5;
}

static ZWP_TABLET_PAD_V2_REQUESTS: [Message; 2] = [
    Message::new(c"set_feedback", c"usu", &[NONE, NONE, NONE]),
    Message::new(c"destroy", c"", &[]),
];
static ZWP_TABLET_PAD_V2_EVENTS: [Message; 8] = [
    Message::new(c"group", c"n", &[&ZWP_TABLET_PAD_GROUP_V2]),
    Message::new(c"path", c"s", &[NONE]),
    Message::new(c"buttons", c"u", &[NONE]),
    Message::new(c"done", c"", &[]),
    Message::new(c"button", c"uuu", &[NONE, NONE, NONE]),
    Message::new(c"enter", c"uoo", &[NONE, &ZWP_TABLET_V2, &WL_SURFACE]),
    Message::new(c"leave", c"uo", &[NONE, &WL_SURFACE]),
    Message::new(c"removed", c"", &[]),
];
/// `zwp_tablet_pad_v2`, version 1.
pub(super) static ZWP_TABLET_PAD_V2: Interface = Interface::new(c"zwp_tablet_pad_v2", 1, &ZWP_TABLET_PAD_V2_REQUESTS, &ZWP_TABLET_PAD_V2_EVENTS);
/// Numbers of the messages of `zwp_tablet_pad_v2`.
pub(super) mod zwp_tablet_pad_v2 {
    pub const SET_FEEDBACK: u32 = 0;
    pub const DESTROY: u32 = 1;
    pub const ON_GROUP: u32 = 0;
    pub const ON_PATH: u32 = 1;
    pub const ON_BUTTONS: u32 = 2;
    pub const ON_DONE: u32 = 3;
    pub const ON_BUTTON: u32 = 4;
    pub const ON_ENTER: u32 = 5;
    pub const ON_LEAVE: u32 = 6;
    pub const ON_REMOVED: u32 = 7;
}

static XDG_ACTIVATION_V1_REQUESTS: [Message; 3] = [
    Message::new(c"destroy", c"", &[]),
    Message::new(c"get_activation_token", c"n", &[&XDG_ACTIVATION_TOKEN_V1]),
    Message::new(c"activate", c"so", &[NONE, &WL_SURFACE]),
];
static XDG_ACTIVATION_V1_EVENTS: [Message; 0] = [
];
/// `xdg_activation_v1`, version 1.
pub(super) static XDG_ACTIVATION_V1: Interface = Interface::new(c"xdg_activation_v1", 1, &XDG_ACTIVATION_V1_REQUESTS, &XDG_ACTIVATION_V1_EVENTS);
/// Numbers of the messages of `xdg_activation_v1`.
pub(super) mod xdg_activation_v1 {
    pub const DESTROY: u32 = 0;
    pub const GET_ACTIVATION_TOKEN: u32 = 1;
    pub const ACTIVATE: u32 = 2;
}

static XDG_ACTIVATION_TOKEN_V1_REQUESTS: [Message; 5] = [
    Message::new(c"set_serial", c"uo", &[NONE, &WL_SEAT]),
    Message::new(c"set_app_id", c"s", &[NONE]),
    Message::new(c"set_surface", c"o", &[&WL_SURFACE]),
    Message::new(c"commit", c"", &[]),
    Message::new(c"destroy", c"", &[]),
];
static XDG_ACTIVATION_TOKEN_V1_EVENTS: [Message; 1] = [
    Message::new(c"done", c"s", &[NONE]),
];
/// `xdg_activation_token_v1`, version 1.
pub(super) static XDG_ACTIVATION_TOKEN_V1: Interface = Interface::new(c"xdg_activation_token_v1", 1, &XDG_ACTIVATION_TOKEN_V1_REQUESTS, &XDG_ACTIVATION_TOKEN_V1_EVENTS);
/// Numbers of the messages of `xdg_activation_token_v1`.
pub(super) mod xdg_activation_token_v1 {
    pub const SET_SERIAL: u32 = 0;
    pub const SET_APP_ID: u32 = 1;
    pub const SET_SURFACE: u32 = 2;
    pub const COMMIT: u32 = 3;
    pub const DESTROY: u32 = 4;
    pub const ON_DONE: u32 = 0;
}

static ZXDG_EXPORTER_V2_REQUESTS: [Message; 2] = [
    Message::new(c"destroy", c"", &[]),
    Message::new(c"export_toplevel", c"no", &[&ZXDG_EXPORTED_V2, &WL_SURFACE]),
];
static ZXDG_EXPORTER_V2_EVENTS: [Message; 0] = [
];
/// `zxdg_exporter_v2`, version 1.
pub(super) static ZXDG_EXPORTER_V2: Interface = Interface::new(c"zxdg_exporter_v2", 1, &ZXDG_EXPORTER_V2_REQUESTS, &ZXDG_EXPORTER_V2_EVENTS);
/// Numbers of the messages of `zxdg_exporter_v2`.
pub(super) mod zxdg_exporter_v2 {
    pub const DESTROY: u32 = 0;
    pub const EXPORT_TOPLEVEL: u32 = 1;
}

static ZXDG_EXPORTED_V2_REQUESTS: [Message; 1] = [
    Message::new(c"destroy", c"", &[]),
];
static ZXDG_EXPORTED_V2_EVENTS: [Message; 1] = [
    Message::new(c"handle", c"s", &[NONE]),
];
/// `zxdg_exported_v2`, version 1.
pub(super) static ZXDG_EXPORTED_V2: Interface = Interface::new(c"zxdg_exported_v2", 1, &ZXDG_EXPORTED_V2_REQUESTS, &ZXDG_EXPORTED_V2_EVENTS);
/// Numbers of the messages of `zxdg_exported_v2`.
pub(super) mod zxdg_exported_v2 {
    pub const DESTROY: u32 = 0;
    pub const ON_HANDLE: u32 = 0;
}

static ZWP_PRIMARY_SELECTION_DEVICE_MANAGER_V1_REQUESTS: [Message; 3] = [
    Message::new(c"create_source", c"n", &[&ZWP_PRIMARY_SELECTION_SOURCE_V1]),
    Message::new(c"get_device", c"no", &[&ZWP_PRIMARY_SELECTION_DEVICE_V1, &WL_SEAT]),
    Message::new(c"destroy", c"", &[]),
];
static ZWP_PRIMARY_SELECTION_DEVICE_MANAGER_V1_EVENTS: [Message; 0] = [
];
/// `zwp_primary_selection_device_manager_v1`, version 1.
pub(super) static ZWP_PRIMARY_SELECTION_DEVICE_MANAGER_V1: Interface = Interface::new(c"zwp_primary_selection_device_manager_v1", 1, &ZWP_PRIMARY_SELECTION_DEVICE_MANAGER_V1_REQUESTS, &ZWP_PRIMARY_SELECTION_DEVICE_MANAGER_V1_EVENTS);
/// Numbers of the messages of `zwp_primary_selection_device_manager_v1`.
pub(super) mod zwp_primary_selection_device_manager_v1 {
    pub const CREATE_SOURCE: u32 = 0;
    pub const GET_DEVICE: u32 = 1;
    pub const DESTROY: u32 = 2;
}

static ZWP_PRIMARY_SELECTION_DEVICE_V1_REQUESTS: [Message; 2] = [
    Message::new(c"set_selection", c"?ou", &[&ZWP_PRIMARY_SELECTION_SOURCE_V1, NONE]),
    Message::new(c"destroy", c"", &[]),
];
static ZWP_PRIMARY_SELECTION_DEVICE_V1_EVENTS: [Message; 2] = [
    Message::new(c"data_offer", c"n", &[&ZWP_PRIMARY_SELECTION_OFFER_V1]),
    Message::new(c"selection", c"?o", &[&ZWP_PRIMARY_SELECTION_OFFER_V1]),
];
/// `zwp_primary_selection_device_v1`, version 1.
pub(super) static ZWP_PRIMARY_SELECTION_DEVICE_V1: Interface = Interface::new(c"zwp_primary_selection_device_v1", 1, &ZWP_PRIMARY_SELECTION_DEVICE_V1_REQUESTS, &ZWP_PRIMARY_SELECTION_DEVICE_V1_EVENTS);
/// Numbers of the messages of `zwp_primary_selection_device_v1`.
pub(super) mod zwp_primary_selection_device_v1 {
    pub const SET_SELECTION: u32 = 0;
    pub const DESTROY: u32 = 1;
    pub const ON_DATA_OFFER: u32 = 0;
    pub const ON_SELECTION: u32 = 1;
}

static ZWP_PRIMARY_SELECTION_OFFER_V1_REQUESTS: [Message; 2] = [
    Message::new(c"receive", c"sh", &[NONE, NONE]),
    Message::new(c"destroy", c"", &[]),
];
static ZWP_PRIMARY_SELECTION_OFFER_V1_EVENTS: [Message; 1] = [
    Message::new(c"offer", c"s", &[NONE]),
];
/// `zwp_primary_selection_offer_v1`, version 1.
pub(super) static ZWP_PRIMARY_SELECTION_OFFER_V1: Interface = Interface::new(c"zwp_primary_selection_offer_v1", 1, &ZWP_PRIMARY_SELECTION_OFFER_V1_REQUESTS, &ZWP_PRIMARY_SELECTION_OFFER_V1_EVENTS);
/// Numbers of the messages of `zwp_primary_selection_offer_v1`.
pub(super) mod zwp_primary_selection_offer_v1 {
    pub const RECEIVE: u32 = 0;
    pub const DESTROY: u32 = 1;
    pub const ON_OFFER: u32 = 0;
}

static ZWP_PRIMARY_SELECTION_SOURCE_V1_REQUESTS: [Message; 2] = [
    Message::new(c"offer", c"s", &[NONE]),
    Message::new(c"destroy", c"", &[]),
];
static ZWP_PRIMARY_SELECTION_SOURCE_V1_EVENTS: [Message; 2] = [
    Message::new(c"send", c"sh", &[NONE, NONE]),
    Message::new(c"cancelled", c"", &[]),
];
/// `zwp_primary_selection_source_v1`, version 1.
pub(super) static ZWP_PRIMARY_SELECTION_SOURCE_V1: Interface = Interface::new(c"zwp_primary_selection_source_v1", 1, &ZWP_PRIMARY_SELECTION_SOURCE_V1_REQUESTS, &ZWP_PRIMARY_SELECTION_SOURCE_V1_EVENTS);
/// Numbers of the messages of `zwp_primary_selection_source_v1`.
pub(super) mod zwp_primary_selection_source_v1 {
    pub const OFFER: u32 = 0;
    pub const DESTROY: u32 = 1;
    pub const ON_SEND: u32 = 0;
    pub const ON_CANCELLED: u32 = 1;
}
