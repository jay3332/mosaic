//! The shape of the pointer: named for servers that draw it, and from the user's cursor theme for the others.

use std::ffi::{CStr, c_void};

use super::Globals;
use super::ffi::{Arg, Connection, Cursors as Library, Proxy, foreign};
use super::protocol::*;
use crate::options::Cursor;

struct Picture {
    buffer: Proxy,
    size: (i32, i32),
    /// Where it points.
    hot: (i32, i32),
}

/// A theme from libwayland-cursor.
struct Theme {
    library: Library,
    theme: *mut c_void,
    surface: Proxy,
    scale: i32,
}

#[derive(Default)]
pub(super) struct Cursors {
    theme: Option<Theme>,
    /// The library is missing or has no theme.
    failed: bool,
    /// What is shown, and since which arrival of the pointer.
    shown: Option<(u32, Cursor)>,
}

impl Cursors {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn show(
        &mut self,
        c: &Connection,
        g: &Globals,
        pointer: Proxy,
        device: Option<Proxy>,
        serial: u32,
        cursor: Cursor,
        scale: f32,
    ) {
        if self.shown.replace((serial, cursor)) == Some((serial, cursor)) {
            return;
        }
        if cursor == Cursor::Hidden {
            let args = [Arg::Uint(serial), Arg::Null, Arg::Int(0), Arg::Int(0)];
            c.call(pointer, wl_pointer::SET_CURSOR, &args);
        } else if let Some(device) = device {
            let args = [Arg::Uint(serial), Arg::Uint(number(cursor))];
            c.call(device, wp_cursor_shape_device_v1::SET_SHAPE, &args);
        } else {
            self.show_from_theme(c, g, pointer, serial, cursor, scale);
        }
    }

    fn show_from_theme(
        &mut self,
        c: &Connection,
        g: &Globals,
        pointer: Proxy,
        serial: u32,
        cursor: Cursor,
        scale: f32,
    ) {
        let scale = scale.ceil() as i32;
        if self.theme.as_ref().is_some_and(|t| t.scale != scale)
            && let Some(old) = self.theme.take()
        {
            old.destroy(c);
        }
        if self.theme.is_none() && !self.failed {
            self.theme = Theme::load(c, g, scale);
            self.failed = self.theme.is_none();
        }
        let Some(theme) = &self.theme else { return };
        let Some(Picture { buffer, size, hot }) = theme.picture(cursor) else {
            return;
        };
        let surface = theme.surface;
        c.call(
            surface,
            wl_surface::ATTACH,
            &[Arg::Object(buffer), Arg::Int(0), Arg::Int(0)],
        );
        if c.version(surface) >= 3 {
            c.call(surface, wl_surface::SET_BUFFER_SCALE, &[Arg::Int(scale)]);
        }
        let all = [Arg::Int(0), Arg::Int(0), Arg::Int(size.0), Arg::Int(size.1)];
        c.call(surface, wl_surface::DAMAGE, &all);
        c.call(surface, wl_surface::COMMIT, &[]);
        let args = [
            Arg::Uint(serial),
            Arg::Object(surface),
            Arg::Int(hot.0 / scale),
            Arg::Int(hot.1 / scale),
        ];
        c.call(pointer, wl_pointer::SET_CURSOR, &args);
    }
}

impl Theme {
    fn load(c: &Connection, g: &Globals, scale: i32) -> Option<Self> {
        let library = Library::load()?;
        let size = std::env::var("XCURSOR_SIZE")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(24)
            .clamp(8, 256);
        let name = std::env::var("XCURSOR_THEME")
            .ok()
            .and_then(|n| std::ffi::CString::new(n).ok());
        let name = name.as_ref().map_or(std::ptr::null(), |n| n.as_ptr());
        // SAFETY: the name is null or a C string, and the shared memory object belongs to the open connection.
        let theme = unsafe { (library.wl_cursor_theme_load)(name, size * scale, g.shm.as_ptr()) };
        (!theme.is_null()).then(|| Self {
            library,
            theme,
            surface: c.create(
                g.compositor,
                wl_compositor::CREATE_SURFACE,
                &WL_SURFACE,
                &[Arg::New],
            ),
            scale,
        })
    }

    /// The first picture of a cursor.
    fn picture(&self, cursor: Cursor) -> Option<Picture> {
        // SAFETY: the names are C strings, and the results are checked. A theme and its pictures live until it is destroyed.
        unsafe {
            let shape = names(cursor)
                .iter()
                .map(|name| (self.library.wl_cursor_theme_get_cursor)(self.theme, name.as_ptr()))
                .find(|shape| !shape.is_null())?;
            if (*shape).image_count == 0 {
                return None;
            }
            let image = *(*shape).images;
            let buffer = (self.library.wl_cursor_image_get_buffer)(image);
            let image = &*image;
            (!buffer.is_null()).then(|| Picture {
                buffer: foreign(buffer),
                size: (image.width as i32, image.height as i32),
                hot: (image.hotspot_x as i32, image.hotspot_y as i32),
            })
        }
    }

    fn destroy(self, c: &Connection) {
        c.end(self.surface, wl_surface::DESTROY);
        // SAFETY: nothing uses the theme any more.
        unsafe { (self.library.wl_cursor_theme_destroy)(self.theme) };
    }
}

/// The number of a shape in `wp_cursor_shape_device_v1`.
fn number(cursor: Cursor) -> u32 {
    match cursor {
        Cursor::Arrow | Cursor::Hidden => 1,
        Cursor::Pointer => 4,
        Cursor::Wait => 6,
        Cursor::Crosshair => 8,
        Cursor::Text => 9,
        Cursor::Move => 13,
        Cursor::NotAllowed => 15,
        Cursor::Grab => 16,
        Cursor::Grabbing => 17,
        Cursor::ResizeHorizontal => 26,
        Cursor::ResizeVertical => 27,
        Cursor::ResizeRising => 28,
        Cursor::ResizeFalling => 29,
    }
}

/// Names in cursor themes, new and old.
pub(super) fn names(cursor: Cursor) -> &'static [&'static CStr] {
    match cursor {
        Cursor::Arrow | Cursor::Hidden => &[c"default", c"left_ptr"],
        Cursor::Pointer => &[c"pointer", c"hand2", c"hand1"],
        Cursor::Text => &[c"text", c"xterm"],
        Cursor::Grab => &[c"grab", c"openhand", c"hand1"],
        Cursor::Grabbing => &[c"grabbing", c"closedhand", c"fleur"],
        Cursor::Crosshair => &[c"crosshair", c"cross"],
        Cursor::Move => &[c"move", c"all-scroll", c"fleur"],
        Cursor::ResizeHorizontal => &[c"ew-resize", c"sb_h_double_arrow"],
        Cursor::ResizeVertical => &[c"ns-resize", c"sb_v_double_arrow"],
        Cursor::ResizeFalling => &[c"nwse-resize", c"bottom_right_corner"],
        Cursor::ResizeRising => &[c"nesw-resize", c"bottom_left_corner"],
        Cursor::NotAllowed => &[c"not-allowed", c"crossed_circle"],
        Cursor::Wait => &[c"wait", c"watch"],
    }
}
