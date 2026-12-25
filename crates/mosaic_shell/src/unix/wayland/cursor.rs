//! The shape of the pointer: named for servers that draw it, and from the user's cursor theme for the others.

use std::ffi::{CStr, CString, c_void};
use std::path::{Path, PathBuf};

use super::Globals;
use super::ffi::{Arg, Connection, Cursors as Library, Proxy, foreign};
use super::protocol::*;
use crate::options::Cursor;
use crate::platform::settings::Style;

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
    /// In logical pixels.
    size: i32,
    scale: i32,
}

#[derive(Default)]
pub(super) struct Cursors {
    theme: Option<Theme>,
    /// The library is missing or has no theme.
    failed: bool,
    /// What the desktop's settings say, for programs that don't get it from their environment.
    name: Option<String>,
    size: Option<u32>,
    /// What is shown at which scale, and since which arrival of the pointer.
    shown: Option<(u32, Cursor, i32)>,
}

impl Cursors {
    /// Uses the theme that the user has chosen. True if it is another one than before.
    pub(super) fn follow(&mut self, c: &Connection, style: &Style) -> bool {
        if (&self.name, self.size) == (&style.cursor_theme, style.cursor_size) {
            return false;
        }
        (self.name, self.size) = (style.cursor_theme.clone(), style.cursor_size);
        if let Some(old) = self.theme.take() {
            old.destroy(c);
        }
        (self.failed, self.shown) = (false, None);
        true
    }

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
        let show = Some((serial, cursor, scale.ceil() as i32));
        if std::mem::replace(&mut self.shown, show) == show {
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
            self.theme = Theme::load(c, g, self.name.as_deref(), self.size, scale);
            self.failed = self.theme.is_none();
        }
        let Some(theme) = &self.theme else { return };
        let Some(Picture { buffer, size, hot }) = theme.picture(cursor) else {
            return;
        };
        let scale = fitting_scale(size, theme.size, scale);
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
    fn load(
        c: &Connection,
        g: &Globals,
        name: Option<&str>,
        size: Option<u32>,
        scale: i32,
    ) -> Option<Self> {
        let library = Library::load()?;
        // KDE sets the variables for every program, GNOME for none.
        let get = |variable| std::env::var(variable).ok().filter(|v| !v.is_empty());
        let size = get("XCURSOR_SIZE").and_then(|s| s.parse().ok()).or(size);
        let size = size.unwrap_or(24).clamp(8, 256) as i32;
        let name = get("XCURSOR_THEME").or(name.map(str::to_owned));
        let folders = theme_folders();
        let mut names = name.into_iter().chain(["default".into()]);
        let name = CString::new(names.find(|n| is_sound(n, &folders))?).ok()?;
        // SAFETY: the name is a C string, and the shared memory object belongs to the open connection.
        let theme =
            unsafe { (library.wl_cursor_theme_load)(name.as_ptr(), size * scale, g.shm.as_ptr()) };
        (!theme.is_null()).then(|| Self {
            library,
            theme,
            surface: c.create(
                g.compositor,
                wl_compositor::CREATE_SURFACE,
                &WL_SURFACE,
                &[Arg::New],
            ),
            size,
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

/// Where libwayland-cursor looks for themes.
fn theme_folders() -> Vec<PathBuf> {
    let path = std::env::var("XCURSOR_PATH").unwrap_or_else(|_| {
        let data = std::env::var("XDG_DATA_HOME").ok();
        let data = data.filter(|d| d.starts_with('/'));
        let data = data.as_deref().unwrap_or("~/.local/share");
        format!(
            "{data}/icons:~/.icons:/usr/share/icons:/usr/share/pixmaps:~/.cursors:/usr/share/cursors/xorg-x11"
        )
    });
    let home = std::env::var_os("HOME").unwrap_or_default();
    let folder = |f: &str| match f.strip_prefix("~/") {
        Some(rest) => Path::new(&home).join(rest),
        None => f.into(),
    };
    path.split(':').map(folder).collect()
}

/// Whether libwayland-cursor can load a theme. Before version 1.23 it follows themes that inherit from each other until the stack is full.
fn is_sound(theme: &str, folders: &[PathBuf]) -> bool {
    let ends = |theme| ends(theme, folders, &mut Vec::new());
    let has_pictures = |f: &PathBuf| f.join(theme).join("cursors").is_dir();
    // It takes the default theme for one without pictures.
    ends(theme) && (folders.iter().any(has_pictures) || ends("default"))
}

/// Whether what a theme inherits from comes to an end. `above` are the themes that have led here.
fn ends(theme: &str, folders: &[PathBuf], above: &mut Vec<String>) -> bool {
    if above.iter().any(|a| a == theme) {
        return false;
    }
    let inherits = |folder: &PathBuf| {
        let index = std::fs::read(folder.join(theme).join("index.theme")).ok()?;
        let index = String::from_utf8_lossy(&index);
        let line = index.lines().find_map(|l| l.strip_prefix("Inherits"))?;
        Some(line.trim_start().strip_prefix('=')?.to_owned())
    };
    let Some(next) = folders.iter().find_map(inherits) else {
        return true;
    };
    above.push(theme.to_owned());
    let mut names = next.split([',', ';', ':', ' ', '\t']);
    let all = names.all(|name| name.is_empty() || ends(name, folders, above));
    above.pop();
    all
}

/// The scale at which a picture is shown. A theme may not have one that is large enough, and the server ends programs whose picture can't be
/// divided by its scale.
fn fitting_scale((width, height): (i32, i32), size: i32, scale: i32) -> i32 {
    let fits = |s: &i32| width % s == 0 && height % s == 0 && width.max(height) / s * 3 >= size * 2;
    (1..=scale).rev().find(fits).unwrap_or(1)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_that_are_too_small_are_not_made_smaller() {
        assert_eq!(fitting_scale((48, 48), 24, 2), 2);
        // Breeze has more space around it.
        assert_eq!(fitting_scale((64, 64), 24, 2), 2);
        // The theme has only one size.
        assert_eq!(fitting_scale((24, 24), 24, 2), 1);
        assert_eq!(fitting_scale((64, 64), 24, 3), 2);
        assert_eq!(fitting_scale((25, 25), 24, 2), 1);
        // A caret is narrow.
        assert_eq!(fitting_scale((10, 48), 24, 2), 2);
    }
}
