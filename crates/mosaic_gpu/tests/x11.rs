//! Painting in a window of an X server without a display, which is skipped where there is none.
#![cfg(target_os = "linux")]

#[allow(dead_code)]
mod common;

use std::ffi::{CStr, c_char, c_int, c_uint, c_ulong, c_void};
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::ptr::NonNull;
use std::sync::atomic::AtomicBool;

use common::compare;
use mosaic_gpu::{Gpu, Prepared, Window};
use mosaic_paint::{Color, IRect, Painter, Pixmap, RRect, Rect, Renderer};
use raw_window_handle::{RawDisplayHandle, RawWindowHandle, XlibDisplayHandle, XlibWindowHandle};

/// The start of what `XGetImage` returns.
#[repr(C)]
struct Picture {
    size: [c_int; 2],
    offset: c_int,
    format: c_int,
    data: *const u8,
    order: [c_int; 5],
    stride: c_int,
    bits: c_int,
}

/// Declares functions of the library, which is only there if the test isn't skipped.
macro_rules! xlib {
    ($($name:ident($($arg:ty),*) $(-> $result:ty)?;)*) => {
        #[allow(non_snake_case)]
        struct Xlib {
            $($name: unsafe extern "C" fn($($arg),*) $(-> $result)?,)*
        }

        impl Xlib {
            fn load() -> Option<Self> {
                // SAFETY: the name ends with a zero byte.
                let library = unsafe { libc::dlopen(c"libX11.so.6".as_ptr(), libc::RTLD_NOW) };
                let find = |name: &CStr| {
                    // SAFETY: the library stays open, and the name ends with a zero byte.
                    NonNull::new(unsafe { libc::dlsym(library, name.as_ptr()) })
                };
                if library.is_null() {
                    return None;
                }
                Some(Self {
                    $($name: {
                        let name = concat!(stringify!($name), "\0");
                        let found = find(CStr::from_bytes_with_nul(name.as_bytes()).ok()?)?;
                        // SAFETY: that is how Xlib declares the function.
                        unsafe { std::mem::transmute::<NonNull<c_void>, unsafe extern "C" fn($($arg),*) $(-> $result)?>(found) }
                    },)*
                })
            }
        }
    };
}

xlib! {
    XOpenDisplay(*const c_char) -> *mut c_void;
    XDefaultRootWindow(*mut c_void) -> c_ulong;
    XCreateSimpleWindow(*mut c_void, c_ulong, c_int, c_int, c_uint, c_uint, c_uint, c_ulong, c_ulong) -> c_ulong;
    XMapWindow(*mut c_void, c_ulong) -> c_int;
    XResizeWindow(*mut c_void, c_ulong, c_uint, c_uint) -> c_int;
    XSync(*mut c_void, c_int) -> c_int;
    XGetImage(*mut c_void, c_ulong, c_int, c_int, c_uint, c_uint, c_ulong, c_int) -> *const Picture;
}

struct Server(Child);

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

struct Desktop {
    x: Xlib,
    /// For `DISPLAY`.
    name: String,
    display: *mut c_void,
    window: c_ulong,
    _server: Server,
}

impl Desktop {
    fn start(width: u32, height: u32) -> Option<Self> {
        let x = Xlib::load()?;
        let mut server = Command::new("Xvfb")
            .args(["-displayfd", "1", "-screen", "0", "800x600x24"])
            .args(["-noreset", "-nolisten", "tcp"])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let mut line = String::new();
        BufReader::new(server.stdout.take()?)
            .read_line(&mut line)
            .ok()?;
        let server = Server(server);
        let name = format!(":{}\0", line.trim());
        // SAFETY: the name ends with a zero byte.
        let display = unsafe { (x.XOpenDisplay)(name.as_ptr().cast()) };
        let name = name.trim_end_matches('\0').into();
        if display.is_null() {
            return None;
        }
        // SAFETY: the display is open.
        let window = unsafe {
            let root = (x.XDefaultRootWindow)(display);
            let window =
                (x.XCreateSimpleWindow)(display, root, 0, 0, width, height, 0, 0, 0x0012_3456);
            (x.XMapWindow)(display, window);
            (x.XSync)(display, 0);
            window
        };
        Some(Self {
            x,
            name,
            display,
            window,
            _server: server,
        })
    }

    fn resize(&self, width: u32, height: u32) {
        // SAFETY: display and window exist.
        unsafe {
            (self.x.XResizeWindow)(self.display, self.window, width, height);
            (self.x.XSync)(self.display, 0);
        }
    }

    /// What the window shows, as opaque pixels.
    fn look(&self, width: u32, height: u32) -> Pixmap {
        // SAFETY: display and window exist, and the picture has as many rows as were asked for.
        let rows = unsafe {
            (self.x.XSync)(self.display, 0);
            let all = c_ulong::MAX;
            let p = (self.x.XGetImage)(self.display, self.window, 0, 0, width, height, all, 2);
            assert!(!p.is_null());
            assert_eq!((*p).bits, 32);
            std::slice::from_raw_parts((*p).data, (*p).stride as usize * height as usize)
        };
        let stride = rows.len() / height as usize;
        let pixels = rows.chunks_exact(stride).flat_map(|row| {
            let row = row.as_chunks::<4>().0.iter().take(width as usize);
            row.map(|p| u32::from_le_bytes([p[2], p[1], p[0], 255]))
        });
        Pixmap::from_pixels(width, height, pixels.collect()).unwrap()
    }
}

/// Something that isn't the same anywhere, on a picture of any size.
fn draw(width: u32, height: u32, at: f32, p: &mut dyn Painter) {
    let all = Rect::new(0.0, 0.0, width as f32, height as f32);
    p.fill_rect(all, Color::rgb(240, 240, 250));
    p.fill_rrect(
        &RRect::uniform(Rect::new(10.0, 8.0, 60.0, 40.0), 9.0),
        &Color::rgb(30, 90, 200).into(),
    );
    p.fill_rect(
        Rect::new(all.right - 20.0, all.bottom - 10.0, 20.0, 10.0),
        Color::rgb(200, 0, 0),
    );
    p.fill_rrect(
        &RRect::circle(mosaic_paint::Point::new(at, 70.0), 8.0),
        &Color::BLACK.into(),
    );
}

/// What `size` pixels show of a picture, with black around it.
fn right(size: (u32, u32), picture: (u32, u32), at: f32) -> Pixmap {
    let mut out = Pixmap::new(size.0, size.1);
    let area = IRect::new(0, 0, picture.0 as i32, picture.1 as i32);
    let all = out.bounds();
    let mut renderer = Renderer::new();
    let mut canvas = renderer.paint(&mut out, all);
    canvas.fill_rect(all.into(), Color::BLACK);
    canvas.clip_rrect(&Rect::from(area).into());
    draw(picture.0, picture.1, at, &mut canvas);
    drop(canvas);
    out
}

/// What the context does after a reset: 0x8252 is `GL_LOSE_CONTEXT_ON_RESET`, and 0x8261 that nobody hears of it.
fn reset_strategy(gpu: &Gpu) -> c_int {
    assert!(gpu.make_current());
    let get = NonNull::new(gpu.find(c"glGetIntegerv").cast_mut()).unwrap();
    let mut strategy = 0;
    // SAFETY: the function with this name has this type, the context is current, and there is room for a number.
    unsafe {
        let get: unsafe extern "system" fn(c_uint, *mut c_int) = std::mem::transmute(get);
        get(0x8256, &raw mut strategy);
    }
    strategy
}

#[test]
fn a_window_that_is_resized_early() {
    let (mut width, mut height) = (300, 200);
    let Some(desktop) = Desktop::start(width, height) else {
        eprintln!("skipped: no X server");
        return;
    };
    let display = NonNull::new(desktop.display);
    let display = RawDisplayHandle::Xlib(XlibDisplayHandle::new(display, 0));
    let handle = RawWindowHandle::Xlib(XlibWindowHandle::new(desktop.window));
    // SAFETY: display and window exist until the end of the test.
    let gpu = match unsafe { Gpu::new(display, handle) } {
        Ok(gpu) => gpu,
        Err(reason) => return eprintln!("skipped: {reason}"),
    };
    let driver = gpu.info().driver;
    eprintln!("painted by {driver}");
    if driver.contains("Mesa") {
        // It can tell when it was reset. Others may not know how.
        assert_eq!(reset_strategy(&gpu), 0x8252);
    }
    // SAFETY: as above, and nothing else paints there.
    let mut window = unsafe { Window::new(&gpu, handle, width, height) }.unwrap();
    let mut real = (width, height);
    let mut before = 20.0;
    for i in 0..60_u32 {
        let at = 20.0 + (i * 3 % 50) as f32;
        match i {
            // The program doesn't know of these yet.
            10 | 11 => real = (340, 260),
            20 => real = (250, 150),
            30 => real = (301, 149),
            40 => real = (300, 200),
            50 => real = (90, 400),
            // Now it does.
            15 | 25 | 35 | 45 | 55 => (width, height) = real,
            _ => {}
        }
        desktop.resize(real.0, real.1);
        let dirty = [before, at].map(|x| IRect::new(x as i32 - 9, 60, 18, 20));
        before = at;
        let stats = window.paint(width, height, &dirty, &mut |p| draw(width, height, at, p));
        assert!(!stats.unwrap().is_empty());
        let error = gpu.with_renderer(|r| r.device().check()).unwrap();
        assert_eq!(error, None);
        let d = compare(
            &right(real, (width, height), at),
            &desktop.look(real.0, real.1),
        );
        assert!(d.mean < 0.2 && d.flat <= 2, "{i}: {real:?} {d:?}");
    }
}

/// OpenGL that isn't ES paints on another buffer of the window, or on none, if nobody chooses. It is used where a driver has no OpenGL ES 3.0, which Mesa
/// can be told, but only before it starts: so this is a program of its own.
#[test]
fn a_window_without_es() {
    let out = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "a_window_that_is_resized_early", "--nocapture"])
        .env("MESA_GLES_VERSION_OVERRIDE", "2.0")
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&out.stderr);
    eprint!("{said}");
    assert!(out.status.success(), "nothing or the wrong thing is shown");
}

/// What another thread prepares is for the driver that paints in windows here. On a computer with two graphics processors, the
/// one that needs no server may be the other one.
#[test]
fn what_is_prepared_fits_the_windows() {
    let Some(desktop) = Desktop::start(100, 100) else {
        eprintln!("skipped: no X server");
        return;
    };
    let display = NonNull::new(desktop.display);
    let display = RawDisplayHandle::Xlib(XlibDisplayHandle::new(display, 0));
    let handle = RawWindowHandle::Xlib(XlibWindowHandle::new(desktop.window));
    // SAFETY: display and window exist until the end of the test.
    let gpu = match unsafe { Gpu::new(display, handle) } {
        Ok(gpu) => gpu,
        Err(reason) => return eprintln!("skipped: {reason}"),
    };
    // The environment is the same for all threads, so this needs a process.
    let out = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "says_what_is_prepared",
            "--ignored",
            "--nocapture",
        ])
        .env("DISPLAY", &desktop.name)
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&out.stdout);
    let wanted = format!("prepared by {}", gpu.info().driver);
    assert!(said.contains(&wanted), "{wanted}: {said}");
}

#[test]
#[ignore = "a part of the test above"]
fn says_what_is_prepared() {
    let server = Some(mosaic_gpu::Server::X11);
    let prepared = Prepared::new(server, true, &AtomicBool::new(false));
    println!("prepared by {}", prepared.unwrap().info().driver);
}
