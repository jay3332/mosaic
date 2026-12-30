//! Shows what the shell does, and says what it hears: a gradient, a pattern, the pointer, and a log of all events on standard output.
//!
//! It is also what the tests drive. These environment variables make it run by itself:
//!
//! - `PROBE_SECONDS=2`, `PROBE_FRAMES=60`: end after that long, or after that many frames.
//! - `PROBE_ANIMATE=1`: ask for a new frame all the time.
//! - `PROBE_THREAD=500`: another thread wakes the program so often, in milliseconds, and it asks for a new frame then.
//! - `PROBE_SAVE=shot.ppm`: write what was presented last when it ends. `PROBE_SAVE=shot.png` writes a PNG.
//! - `PROBE_WINDOWS=2`: open that many windows.
//! - `PROBE_SIZE=400x300`, `PROBE_FIXED=1`, `PROBE_BARE=1`, `PROBE_CLEAR=1`, `PROBE_FULL=1`, `PROBE_MAX=1`: size, not resizable, no title bar,
//!   transparent, full screen, maximized. `PROBE_SIZE=usual` is what a window has when nobody says a size.
//! - `PROBE_TITLE=text`: what the windows are called.
//! - `PROBE_AT=100,80`: where the content of the windows goes.
//! - `PROBE_TEXT=1`: act as if a text field had the focus.
//! - `PROBE_LIVE=1`: also tell assistive programs how many letters there are, in a slider and in a text that speaks for itself.
//! - `PROBE_COPY=text`, `PROBE_COPY=@file`: put text on the clipboard. `PROBE_PASTE=1`: read the clipboard.
//! - `PROBE_PRIMARY=1`: the middle button pastes what is selected, here or in another program.
//! - `PROBE_SESSION=1`: hear of sleep and of the end of the session. `PROBE_SESSION=300` also takes that long to save, in milliseconds.
//! - `PROBE_FOLDER=path`: where dialogs start.
//! - `PROBE_TOLD=1`: do what lines of standard input say: `copy text`, `select text` for the middle button of others, `selected` to read
//!   what they have selected, `offer html=<b>a</b>|text=a|png=64x48|files=/a;/b|application/x-own=@file` for the clipboard in these forms at once,
//!   where `later:500:png=64x48` makes one when it is wanted and takes 500 ms for it, `forms` for those that are there, `read png` for one of them,
//!   `title text`, `write text` into the text field, `choose title` for a dialog,
//!   `limits 300x200 400x300`, `menus` for some in the bar of the system, `menus behind` as if a dialog were in front of them, `notify title|text|button|button` for a notification, `renotify 3 title|text` for another one in the place of
//!   number 3, `withdraw 3`, `plan name 2000 title|text` and `unplan name` for one in 2000 ms, `place /chats/7` for the place of all that come
//!   after it, `awake on` and `awake off` for the screen, `whereabouts exact`, `locate exact` and `locate off` for the place of the device, or
//!   one of the letters below. `\0` stands for a zero byte. On macOS `play sleep`, `play wake` and `play logout` do what the system does. On
//!   phones these lines are addresses: `mosaic:tell/notify+title%7Ctext%0Awithdraw+1`.
//! - `PROBE_LOG=file`: write the log there, too.
//! - `PROBE_EXTERNAL=1`: don't draw, only print the window handle.
//! - `PROBE_GPU=1`: draw with a graphics processor if there is one, which needs the feature `gpu`. `PROBE_GPU=2` opens windows as if there was one.
//! - `PROBE_LOSE=n`: the graphics processor is reset before frame n.
//!
//! Android has no environment for programs. There they come from a property of the system: `adb shell setprop debug.mosaic.probe PROBE_TEXT=1;PROBE_FULL=1`.
//!
//! Keys while the shortcut key is held: C copies, V pastes, N opens a window, O, P, B and S open dialogs for several files, one file, a folder and
//! saving, F and M switch full screen and maximized, W closes, Q ends, X copies and ends at once, U opens a web page, D moves the window with the
//! pointer that is held, H minimizes, R and L change the size and its limits, G brings the first window to the front, K shows the next shape of the
//! pointer. On macOS M minimizes, because the menu has that.

#[cfg(feature = "gpu")]
use mosaic_shell::gpu::{
    Choice, Graphics, IRect, Painter,
    mosaic_paint::{self, Pixmap},
};
use mosaic_shell::*;
use std::ops::Range;
use std::sync::{Arc, Mutex};

const TILE: u32 = 16;

const SHAPES: [Cursor; 14] = [
    Cursor::Arrow,
    Cursor::Pointer,
    Cursor::Text,
    Cursor::Grab,
    Cursor::Grabbing,
    Cursor::Crosshair,
    Cursor::Move,
    Cursor::ResizeHorizontal,
    Cursor::ResizeVertical,
    Cursor::ResizeFalling,
    Cursor::ResizeRising,
    Cursor::NotAllowed,
    Cursor::Wait,
    Cursor::Hidden,
];

/// What `menus` shows.
const MENUS: &str = "menu\tFile\nitem\t0\ton\tc j\tNew note\nline\nitem\t1\toff\t\tDelete\nend
menu\tNotes\nitem\t2\ton\t\tSort\nmenu\tMore\nitem\t3\ton\tcs j\tCount\nend\nend
settings\t4\ton\tc ,\tSettings…";

#[derive(Default)]
struct Probe {
    windows: Vec<Window>,
    frames: u32,
    start: f64,
    end: Option<f64>,
    text: String,
    /// That of the next notifications.
    place: String,
    /// The part of `text` that is composed again.
    composed: Option<Range<usize>>,
    input: bool,
    save: bool,
    /// Lines of standard input that nobody has acted on yet.
    told: Arc<Mutex<Vec<String>>>,
    /// The file for the next picture from the clipboard.
    keep: Option<std::path::PathBuf>,
    /// Which of `SHAPES` the pointer has everywhere.
    shape: Option<usize>,
    #[cfg(feature = "accessibility")]
    checked: bool,
    #[cfg(feature = "gpu")]
    graphics: Option<Graphics>,
}

struct Window {
    id: WindowId,
    pointer: Option<Point>,
    down: bool,
    drawn: Option<PxRect>,
    shown: Vec<u32>,
    size: (u32, u32),
    format: PixelFormat,
    cursor: Cursor,
    /// What the window shows without the pointer.
    #[cfg(feature = "gpu")]
    picture: Option<mosaic_paint::Image>,
    /// How often the graphics processor has painted it.
    #[cfg(feature = "gpu")]
    painted: u32,
}

#[cfg(not(target_os = "android"))]
fn variable(name: &str) -> Option<String> {
    std::env::var(name).ok()
}

#[cfg(target_os = "android")]
fn variable(name: &str) -> Option<String> {
    use std::ffi::{CStr, c_char, c_int};
    unsafe extern "C" {
        fn __system_property_get(name: *const c_char, value: *mut c_char) -> c_int;
    }
    const MOST: usize = 92;
    let mut value = [0; MOST];
    // SAFETY: the name ends with zero, and there is room for the longest value, which does, too.
    let value = unsafe {
        __system_property_get(c"debug.mosaic.probe".as_ptr(), value.as_mut_ptr());
        CStr::from_ptr(value.as_ptr())
    };
    let value = value.to_str().ok()?;
    let mut pairs = value.split(';').filter_map(|pair| pair.split_once('='));
    pairs.find(|p| p.0 == name).map(|p| p.1.to_owned())
}

fn flag(name: &str) -> bool {
    variable(name).is_some_and(|v| v != "0")
}

fn number(name: &str) -> Option<f64> {
    variable(name)?.parse().ok()
}

/// `400x300`.
fn size(text: &str) -> Option<Size> {
    let (width, height) = text.split_once('x')?;
    Some(Size::new(width.parse().ok()?, height.parse().ok()?))
}

macro_rules! log {
    ($($t:tt)*) => { say(&format!($($t)*)) };
}

fn form(name: &str) -> Form {
    match name {
        "text" => Form::Text,
        "html" => Form::Html,
        "png" => Form::Png,
        "files" => Form::Files,
        other => Form::Other(other.to_owned()),
    }
}

/// A form and its content: `text=a`, or `later:500:text=a`.
fn offer(what: &str) -> Offer {
    if let Some(rest) = what.strip_prefix("later:") {
        let (pause, rest) = rest.split_once(':').unwrap();
        let pause = std::time::Duration::from_millis(pause.parse().unwrap());
        let (window, rest) = (std::thread::current().id(), rest.to_owned());
        let name = rest.split('=').next().unwrap().to_owned();
        return Offer::later(form(&name), move || {
            let here = std::thread::current().id() == window;
            let place = if here { "the" } else { "another" };
            log!("makes {name} on {place} thread");
            std::thread::sleep(pause);
            Some(content(&rest))
        });
    }
    content(what).into()
}

fn content(what: &str) -> Content {
    let (name, value) = what.split_once('=').unwrap();
    let bytes = || match value.strip_prefix('@') {
        Some(file) => std::fs::read(file).unwrap(),
        None => value.as_bytes().to_vec(),
    };
    let text = || String::from_utf8(bytes()).unwrap();
    match form(name) {
        Form::Text => Content::Text(text()),
        Form::Html => Content::Html(text()),
        Form::Png => Content::Png(size(value).map_or_else(bytes, picture)),
        Form::Files => Content::Files(value.split(';').map(Into::into).collect()),
        Form::Other(name) => Content::Other(name, bytes()),
    }
}

/// A PNG with the pattern of the windows.
fn picture(size: Size) -> Vec<u8> {
    let (width, height) = (size.width as u32, size.height as u32);
    let color = |i| color(i % width, i / width, width, height);
    let rgb: Vec<u8> = (0..width * height).flat_map(color).collect();
    let mut png = Vec::new();
    write_png(&mut png, width, height, &rgb).unwrap();
    png
}

/// A number that says whether two programs have the same bytes, as `Arrays.hashCode` in Java.
fn sum(bytes: &[u8]) -> u32 {
    let add = |sum: u32, &b: &u8| sum.wrapping_mul(31).wrapping_add(b as i8 as u32);
    bytes.iter().fold(1, add)
}

#[cfg(not(target_os = "android"))]
fn say(line: &str) {
    use std::io::Write as _;
    let mut out = std::io::stdout().lock();
    // Nobody may be listening.
    let _ = writeln!(out, "{line}");
    let _ = out.flush();
    if let Some(path) = variable("PROBE_LOG") {
        let file = std::fs::File::options()
            .append(true)
            .create(true)
            .open(path);
        let _ = file.and_then(|mut f| writeln!(f, "{line}"));
    }
}

/// To the log of the system: `adb logcat -s Probe`. The function of the system for this drops lines while the log is busy, and doesn't say so.
/// This waits instead, because tests read them.
#[cfg(target_os = "android")]
fn say(line: &str) {
    use std::os::unix::net::UnixDatagram;
    use std::time::SystemTime;
    const MAIN: u8 = 0;
    const INFO: u8 = 4;
    let now = SystemTime::UNIX_EPOCH.elapsed().unwrap_or_default();
    // The log, two bytes for the number of the thread, the time, the priority, the tag and the text.
    let mut message = vec![MAIN, 0, 0];
    message.extend((now.as_secs() as u32).to_le_bytes());
    message.extend(now.subsec_nanos().to_le_bytes());
    message.push(INFO);
    message.extend(b"Probe\0");
    message.extend(line.as_bytes());
    message.push(0);
    let _ = UnixDatagram::unbound().and_then(|s| s.send_to(&message, "/dev/socket/logdw"));
}

/// The color at a place: a gradient with a checked pattern, exact so that tests can compare it.
fn color(x: u32, y: u32, width: u32, height: u32) -> [u8; 3] {
    let level = |v: u32, n: u32| (v * 255 / n.max(1)) as u8;
    let checked = (x / TILE + y / TILE).is_multiple_of(2);
    [
        level(x, width),
        level(y, height),
        if checked { 200 } else { 120 },
    ]
}

fn pack([r, g, b]: [u8; 3], alpha: u8, format: PixelFormat) -> u32 {
    let part = |c: u8| (u32::from(c) * u32::from(alpha) + 127) / 255;
    let (r, g, b, a) = (part(r), part(g), part(b), u32::from(alpha));
    match format {
        PixelFormat::Bgra => a << 24 | r << 16 | g << 8 | b,
        PixelFormat::Rgba => a << 24 | b << 16 | g << 8 | r,
    }
}

impl Probe {
    fn open(&mut self, cx: &mut Shell) {
        let size = variable("PROBE_SIZE").and_then(|given| match given.as_str() {
            "usual" => Some(WindowOptions::default().size),
            given => size(given),
        });
        let options = WindowOptions {
            title: variable("PROBE_TITLE")
                .unwrap_or_else(|| format!("Probe {}", self.windows.len() + 1)),
            size: size.unwrap_or(Size::new(480.0, 320.0)),
            position: variable("PROBE_AT").and_then(|at| {
                let (x, y) = at.split_once(',')?;
                Some(Point::new(x.parse().ok()?, y.parse().ok()?))
            }),
            min_size: Some(Size::new(120.0, 80.0)),
            resizable: !flag("PROBE_FIXED"),
            decorations: !flag("PROBE_BARE"),
            transparent: flag("PROBE_CLEAR"),
            fullscreen: flag("PROBE_FULL"),
            maximized: flag("PROBE_MAX"),
            icon: Some(Icon {
                width: 32,
                height: 32,
                rgba: (0..32 * 32)
                    .flat_map(|i| {
                        let [r, g, b] = color(i % 32, i / 32, 32, 32);
                        [r, g, b, 255]
                    })
                    .collect(),
            }),
            presentation: if flag("PROBE_EXTERNAL") {
                Presentation::External
            } else {
                Presentation::Pixels
            },
            ..WindowOptions::default()
        };
        #[cfg(feature = "gpu")]
        let opened = match &mut self.graphics {
            Some(_) if number("PROBE_GPU") == Some(2.0) => cx.open_window(WindowOptions {
                presentation: Presentation::External,
                ..options
            }),
            Some(graphics) => graphics.open_window(cx, options),
            None => cx.open_window(options),
        };
        #[cfg(not(feature = "gpu"))]
        let opened = cx.open_window(options);
        match opened {
            Ok(id) => {
                log!("open {} {:?}", id.0, cx.metrics(id));
                self.windows.push(Window {
                    id,
                    pointer: None,
                    down: false,
                    drawn: None,
                    shown: Vec::new(),
                    size: (0, 0),
                    format: PixelFormat::Bgra,
                    cursor: Cursor::Arrow,
                    #[cfg(feature = "gpu")]
                    picture: None,
                    #[cfg(feature = "gpu")]
                    painted: 0,
                });
                cx.request_frame(id);
                if self.input {
                    self.field(cx, id);
                }
            }
            Err(error) => log!("error {error}"),
        }
    }

    /// `title|text|a button|…`
    fn notification(&self, text: &str) -> Notification {
        let mut parts = text.split('|').map(|part| part.replace("\\n", "\n"));
        Notification {
            title: parts.next().unwrap_or_default(),
            text: parts.next().unwrap_or_default(),
            actions: parts.collect(),
            place: self.place.clone(),
        }
    }

    fn field(&self, cx: &mut Shell, id: WindowId) {
        let end = self.text.len();
        let top = cx.metrics(id).safe_area.top;
        let input = TextInput {
            caret: Rect::new(20.0, top + 30.0, 1.0, 18.0),
            text: self.text.clone(),
            selection: (end, end),
            ..TextInput::default()
        };
        cx.set_text_input(id, self.input.then_some(input));
        self.describe(cx, id);
    }

    /// Tells assistive programs what is new.
    #[cfg(feature = "accessibility")]
    fn describe(&self, cx: &mut Shell, id: WindowId) {
        let metrics = cx.metrics(id);
        cx.update_accessibility(id, || tree(metrics, self.checked, &self.text));
    }

    #[cfg(not(feature = "accessibility"))]
    fn describe(&self, _: &mut Shell, _: WindowId) {}

    #[cfg(feature = "accessibility")]
    fn act(&mut self, cx: &mut Shell, id: WindowId, request: &accesskit::ActionRequest) {
        match (request.action, request.target_node.0, &request.data) {
            (accesskit::Action::Click, 3, _) => self.checked = !self.checked,
            (accesskit::Action::SetValue, 4, Some(accesskit::ActionData::Value(text))) => {
                self.text = text.to_string()
            }
            _ => {}
        }
        self.describe(cx, id);
    }

    fn shortcut(&mut self, cx: &mut Shell, id: WindowId, key: &str) {
        let state = cx.window_state(id);
        let dialog = |kind| Dialog {
            kind,
            title: "Probe".into(),
            filters: vec![("Pictures".into(), vec!["png".into(), "ppm".into()])],
            name: "probe.png".into(),
            folder: variable("PROBE_FOLDER").map(Into::into),
        };
        match key {
            "c" => cx.write_clipboard(&format!("copied {}", self.text)),
            "x" => {
                cx.write_clipboard(&format!("last {}", self.text));
                self.quit(cx);
            }
            "v" => log!("paste {:?}", cx.read_clipboard()),
            "n" => self.open(cx),
            "o" => log!(
                "dialog {:?}",
                cx.open_dialog(Some(id), dialog(DialogKind::OpenMany))
            ),
            "p" => log!(
                "dialog {:?}",
                cx.open_dialog(Some(id), dialog(DialogKind::Open))
            ),
            "b" => log!(
                "dialog {:?}",
                cx.open_dialog(Some(id), dialog(DialogKind::Folder))
            ),
            "s" => log!(
                "dialog {:?}",
                cx.open_dialog(Some(id), dialog(DialogKind::Save))
            ),
            "f" => cx.set_fullscreen(id, !state.fullscreen),
            "m" => cx.set_maximized(id, !state.maximized),
            "h" => cx.minimize(id),
            "t" => cx.set_title(id, "Probe with another title"),
            "r" => cx.set_size(id, Size::new(300.0, 200.0)),
            "w" => self.close(cx, id),
            "u" => log!("url {}", cx.open_url("https://example.org/")),
            "d" => cx.start_move(id),
            "g" => self
                .windows
                .first()
                .iter()
                .for_each(|w| cx.focus_window(w.id)),
            "k" => {
                let next = self.shape.map_or(0, |i| (i + 1) % SHAPES.len());
                self.shape = Some(next);
                log!("shape {:?}", SHAPES[next]);
                cx.set_cursor(id, SHAPES[next]);
            }
            "l" => cx.set_limits(
                id,
                Some(Size::new(200.0, 150.0)),
                Some(Size::new(600.0, 400.0)),
            ),
            "e" => cx.start_resize(id, Edge::BottomRight),
            "i" => {
                self.input = !self.input;
                self.field(cx, id);
            }
            "q" => self.quit(cx),
            _ => {}
        }
    }

    /// Does what a line of standard input says.
    fn obey(&mut self, cx: &mut Shell, line: &str) {
        let Some(id) = self.windows.first().map(|w| w.id) else {
            return;
        };
        let (word, rest) = line.split_once(' ').unwrap_or((line, ""));
        let text = rest.replace("\\0", "\0");
        match word {
            "copy" => cx.write_clipboard(&text),
            "select" => cx.write_primary_selection(&text),
            "selected" => log!("paste {:?}", cx.read_primary_selection()),
            "offer" => cx.offer_clipboard(text.split('|').map(offer).collect()),
            "forms" => log!("forms {:?}", cx.clipboard_forms()),
            "read" => log!("read {:?}", cx.read_clipboard_as(form(rest))),
            // Where the next picture goes that is read.
            "keep" => self.keep = Some(rest.into()),
            "title" => cx.set_title(id, &text),
            // `notify title|text|a button|…`
            "notify" => {
                log!(
                    "notify {:?}",
                    cx.show_notification(self.notification(&text))
                );
            }
            // The same behind its number.
            "renotify" => {
                let (request, text) = text.split_once(' ').unwrap();
                let request = RequestId(request.parse().unwrap());
                cx.replace_notification(request, self.notification(text));
            }
            // `whereabouts rough` or `whereabouts exact` asks, and `locate` with the same or `off` measures.
            "whereabouts" => cx.ask_location(rest == "exact", "Shows it"),
            "locate" => cx.locate((rest != "off").then_some(rest == "exact")),
            // `place /chats/7`, for all notifications after it.
            "place" => self.place = rest.into(),
            // `awake on`, `awake off`
            "awake" => cx.keep_awake(rest == "on"),
            #[cfg(target_os = "macos")]
            "play" => play(rest),
            // `menus behind` a dialog, or `menus elsewhere`, of a window that isn't in front.
            "menus" => cx.set_menus(
                &mosaic_shell::MenuEntry::read(MENUS, text == "behind"),
                (text != "elsewhere").then_some(id),
            ),
            // `plan name 2000 title|text`, in so many ms.
            "plan" => {
                let mut parts = text.splitn(3, ' ');
                let (name, ms) = (parts.next().unwrap(), parts.next().unwrap());
                let at = std::time::SystemTime::now()
                    + std::time::Duration::from_millis(ms.parse().unwrap());
                let new = self.notification(parts.next().unwrap_or_default());
                log!("plan {:?}", cx.plan_notification(name, at, new));
            }
            "unplan" => cx.withdraw_planned(rest),
            "withdraw" => cx.withdraw_notification(RequestId(rest.parse().unwrap())),
            // Many of them at once.
            "titles" => {
                (0..rest.parse().unwrap()).for_each(|i: u32| cx.set_title(id, &format!("{i}")))
            }
            "write" => {
                self.text = text;
                self.field(cx, id);
            }
            "choose" => {
                let dialog = Dialog {
                    title: text,
                    ..Dialog::default()
                };
                log!("dialog {:?}", cx.open_dialog(Some(id), dialog));
            }
            "limits" => {
                let mut sizes = rest.split(' ').map(size);
                cx.set_limits(id, sizes.next().flatten(), sizes.next().flatten());
            }
            letter => self.shortcut(cx, id, letter),
        }
        log!("done {line}");
    }

    fn close(&mut self, cx: &mut Shell, id: WindowId) {
        log!("closed {}", id.0);
        if self.windows.len() > 1 {
            #[cfg(feature = "gpu")]
            if let Some(graphics) = &mut self.graphics {
                graphics.close(id);
            }
            cx.close_window(id);
            self.windows.retain(|w| w.id != id);
        } else {
            self.quit(cx);
        }
    }

    fn quit(&mut self, cx: &mut Shell) {
        let seconds = (cx.now() - self.start) / 1000.0;
        log!("end frames={} seconds={seconds:.3}", self.frames);
        if let (Some(path), Some(w)) = (variable("PROBE_SAVE"), self.windows.first()) {
            let result = save(&path, w);
            log!("saved {path} {}x{} {result:?}", w.size.0, w.size.1);
        }
        cx.quit();
    }
}

#[cfg(feature = "gpu")]
impl Window {
    /// The same as with pixels.
    fn paint(
        &mut self,
        cx: &mut Shell,
        graphics: &mut Graphics,
        target: &Target<'_>,
        frame: u32,
    ) -> Damage {
        let (width, height) = (target.width, target.height);
        let radius = (8.0 * target.scale) as i32;
        let dot = self.pointer.map(|p| {
            let (x, y) = ((p.x * target.scale) as i32, (p.y * target.scale) as i32);
            PxRect::new(x - radius, y - radius, 2 * radius + 1, 2 * radius + 1)
        });
        let mut changed = self.drawn.map_or(Damage::NONE, Damage::rect);
        dot.iter().for_each(|&r| changed.add(r));
        let animate = flag("PROBE_ANIMATE");
        if animate {
            changed.add(PxRect::new(0, 0, width as i32, 4));
        }
        if self.size != (width, height) {
            changed = Damage::ALL;
            self.picture = None;
        }
        let alpha = if flag("PROBE_CLEAR") { 128 } else { 255 };
        let picture = self.picture.get_or_insert_with(|| {
            let color = |i| color(i % width, i / width, width, height);
            let pixels = (0..width * height).map(|i| pack(color(i), alpha, PixelFormat::Rgba));
            mosaic_paint::Image::new(Pixmap::from_pixels(width, height, pixels.collect()).unwrap())
        });
        let down = self.down;
        let id = self.id;
        let shown = graphics.paint(cx, id, target, &changed, &mut |p| {
            let pixels = |r: IRect| {
                let (x, y) = (r.left as f32, r.top as f32);
                mosaic_paint::Rect::new(x, y, r.width() as f32, r.height() as f32)
            };
            let all = IRect::new(0, 0, width as i32, height as i32);
            p.image(picture, pixels(all), 1.0);
            if let Some(d) = dot {
                for y in -radius..=radius {
                    let x = ((radius * radius - y * y) as f32).sqrt() as i32;
                    let line = IRect::new(d.x + radius - x, d.y + radius + y, 2 * x + 1, 1);
                    let color = if down { 0xff0000ff } else { 0xffffffff };
                    p.fill_rect(pixels(line), mosaic_paint::Color::hex(color));
                }
            }
            if animate {
                let gray = frame as u8;
                let bar = IRect::new(0, 0, width as i32, 4);
                let gray = mosaic_paint::Color::rgb(gray, gray, gray);
                p.fill_rect(pixels(bar), gray);
            }
        });
        if let Some(reason) = graphics.refused() {
            log!("gpu refused: {reason}");
        } else if self.painted < 3 || flag("PROBE_LOG_FRAMES") {
            self.painted += 1;
            let name = graphics.name().unwrap_or_default();
            log!("gpu {name} {:?}", graphics.stats());
        }
        self.drawn = dot;
        self.size = (width, height);
        shown
    }
}

impl App for Probe {
    fn start(&mut self, cx: &mut Shell) {
        self.start = cx.now();
        #[cfg(feature = "gpu")]
        if flag("PROBE_GPU") {
            self.graphics = Some(Graphics::new(Choice::Best));
        }
        self.input = flag("PROBE_TEXT");
        self.save = variable("PROBE_SAVE").is_some();
        log!("start {:?}", cx.appearance());
        cx.hear_places();
        if flag("PROBE_SESSION") {
            cx.watch_session();
        }
        for _ in 0..number("PROBE_WINDOWS").unwrap_or(1.0) as u32 {
            self.open(cx);
        }
        if let Some(seconds) = number("PROBE_SECONDS") {
            self.end = Some(self.start + seconds * 1000.0);
            cx.wake_at(self.end);
        }
        if let Some(text) = variable("PROBE_COPY") {
            let file = text.strip_prefix('@').map(std::fs::read_to_string);
            cx.write_clipboard(&file.and_then(Result::ok).unwrap_or(text));
        }
        if flag("PROBE_PASTE") {
            log!("paste {:?}", cx.read_clipboard());
        }
        if flag("PROBE_TOLD") {
            let (told, waker) = (self.told.clone(), cx.waker());
            std::thread::spawn(move || {
                for line in std::io::stdin().lines().map_while(Result::ok) {
                    told.lock().unwrap().push(line);
                    waker.wake();
                }
            });
        }
        if let Some(ms) = number("PROBE_THREAD") {
            let waker = cx.waker();
            std::thread::spawn(move || {
                loop {
                    std::thread::sleep(std::time::Duration::from_millis(ms as u64));
                    waker.wake();
                }
            });
        }
    }

    fn event(&mut self, cx: &mut Shell, id: WindowId, event: Event) {
        log!("event {} {event:?}", id.0);
        let Some(w) = self.windows.iter_mut().find(|w| w.id == id) else {
            return;
        };
        match event {
            Event::CloseRequested => self.close(cx, id),
            Event::Pointer(p) => {
                w.pointer = (p.phase != PointerPhase::Leave).then_some(p.position);
                w.down = p.buttons.any();
                let size = cx.metrics(id).size;
                let cursor = match p.position {
                    p if p.x > size.width - 12.0 && p.y > size.height - 12.0 => {
                        Cursor::ResizeFalling
                    }
                    p if p.x < size.width / 2.0 => Cursor::Arrow,
                    _ => Cursor::Pointer,
                };
                if cursor != w.cursor && self.shape.is_none() {
                    w.cursor = cursor;
                    cx.set_cursor(id, cursor);
                }
                cx.request_frame(id);
                if p.phase == PointerPhase::Down
                    && p.button == Some(Button::Middle)
                    && flag("PROBE_PRIMARY")
                {
                    log!("paste {:?}", cx.read_primary_selection());
                }
                if p.phase == PointerPhase::Down && self.input {
                    // Saying it again brings back a keyboard that was put away.
                    self.field(cx, id);
                }
            }
            Event::Key(k) if k.pressed && k.shortcut => {
                let key = k.character.clone();
                self.shortcut(cx, id, &key);
            }
            // Android leaves it to the program what going back means. There is nowhere to go here.
            Event::Key(k) if k.pressed && k.named == NamedKey::Back => self.close(cx, id),
            Event::Key(k) if k.pressed && self.input => {
                match k.named {
                    NamedKey::Backspace => drop(self.text.pop()),
                    NamedKey::Enter => self.text.push('\n'),
                    _ => self.text.push_str(&k.text),
                }
                log!("text {:?}", self.text);
                self.field(cx, id);
            }
            Event::Ime(Ime::Preedit { text, replace, .. }) => {
                self.composed = replace.filter(|_| !text.is_empty());
            }
            Event::Ime(Ime::Commit { text, replace }) => {
                let end = self.text.len();
                let range = replace.or(self.composed.take()).unwrap_or(end..end);
                self.text.replace_range(range, &text);
                log!("text {:?}", self.text);
                self.field(cx, id);
            }
            #[cfg(feature = "accessibility")]
            Event::Accessibility(request) => self.act(cx, id, &request),
            Event::Resized(_) => self.describe(cx, id),
            _ => {}
        }
    }

    fn frame(&mut self, cx: &mut Shell, id: WindowId, mut target: Target<'_>) -> Damage {
        self.frames += 1;
        let frames = number("PROBE_FRAMES");
        if frames.is_some_and(|n| f64::from(self.frames) >= n) {
            // After this frame has been shown.
            self.end = Some(cx.now());
            cx.wake_at(self.end);
        } else if flag("PROBE_ANIMATE") {
            cx.request_frame(id);
        }
        let Some(w) = self.windows.iter_mut().find(|w| w.id == id) else {
            return Damage::NONE;
        };
        let (width, height) = (target.width, target.height);
        if self.frames <= 3 || flag("PROBE_LOG_FRAMES") {
            log!(
                "frame {} {width}x{height} stride={} age={} scale={} now={:.3} time={:.3}",
                id.0,
                target.stride,
                target.age,
                target.scale,
                cx.now() - self.start,
                target.time - self.start
            );
        }
        #[cfg(feature = "gpu")]
        if let Some(graphics) = &mut self.graphics
            && target.pixels.is_empty()
        {
            if number("PROBE_LOSE") == Some(f64::from(self.frames)) {
                graphics.lose();
            }
            return w.paint(cx, graphics, &target, self.frames);
        }
        if target.pixels.is_empty() {
            log!("raw {:?}", cx.raw_window(id));
            return Damage::NONE;
        }
        // Where the pointer was and is.
        let radius = (8.0 * target.scale) as i32;
        let dot = w.pointer.map(|p| {
            let (x, y) = ((p.x * target.scale) as i32, (p.y * target.scale) as i32);
            PxRect::new(x - radius, y - radius, 2 * radius + 1, 2 * radius + 1)
        });
        let up_to_date = target.catch_up() && w.size == (width, height);
        let mut damage = if up_to_date {
            let mut damage = w.drawn.map_or(Damage::NONE, Damage::rect);
            dot.iter().for_each(|&r| damage.add(r));
            damage
        } else {
            Damage::ALL
        };
        let animate = flag("PROBE_ANIMATE");
        if animate {
            // A bar at the top that changes with every frame.
            damage.add(PxRect::new(0, 0, width as i32, 4));
        }
        let alpha = if flag("PROBE_CLEAR") { 128 } else { 255 };
        let format = target.format;
        for r in damage.clipped(width, height).rects() {
            for y in r.y..r.y + r.height {
                let row = target.row(y as u32);
                for x in r.x..r.x + r.width {
                    let inside = dot.is_some_and(|d| {
                        let (dx, dy) = (x - d.x - radius, y - d.y - radius);
                        dx * dx + dy * dy <= radius * radius
                    });
                    let bar = animate && y < 4;
                    row[x as usize] = if bar {
                        pack([self.frames as u8; 3], 255, format)
                    } else if inside {
                        pack(
                            if w.down { [255, 0, 0] } else { [255, 255, 255] },
                            255,
                            format,
                        )
                    } else {
                        pack(color(x as u32, y as u32, width, height), alpha, format)
                    };
                }
            }
        }
        w.drawn = dot;
        w.size = (width, height);
        w.format = format;
        if self.save {
            w.shown.clear();
            for y in 0..height {
                w.shown.extend_from_slice(target.row(y));
            }
        }
        damage
    }

    /// A block for each letter that fits, because the probe has no fonts.
    fn title(&mut self, title: &str, dark: bool, mut target: Target<'_>) {
        let s = target.scale;
        let place = |v: f32| (v * s) as u32;
        let color = if dark { 0xffff_ffff } else { 0xff00_0000 };
        let top = target.height / 2 - place(5.0);
        for (i, letter) in title.chars().enumerate() {
            let left = place(8.0 * i as f32);
            let right = left + place(6.0);
            if right > target.width {
                break;
            }
            if letter != ' ' {
                for y in top..top + place(10.0) {
                    target.row(y)[left as usize..right as usize].fill(color);
                }
            }
        }
    }

    fn wake(&mut self, cx: &mut Shell) {
        log!("wake {:.1}", cx.now() - self.start);
        #[cfg(feature = "gpu")]
        if let Some(graphics) = &mut self.graphics {
            graphics.wake(cx);
        }
        let told = std::mem::take(&mut *self.told.lock().unwrap());
        for line in told {
            self.obey(cx, &line);
        }
        if flag("PROBE_THREAD") {
            self.windows.iter().for_each(|w| cx.request_frame(w.id));
        }
        if self.end.is_some_and(|end| end <= cx.now()) {
            self.quit(cx);
        }
    }

    fn notice(&mut self, cx: &mut Shell, notice: Notice) {
        log!("notice {notice:?}");
        match notice {
            Notice::Appearance => log!("appearance {:?}", cx.appearance()),
            Notice::ClipboardContent(_, Some(Content::Png(bytes) | Content::Other(_, bytes))) => {
                log!("content {} bytes, sum {}", bytes.len(), sum(&bytes));
                if let Some(file) = self.keep.take() {
                    std::fs::write(file, bytes).unwrap();
                    log!("kept");
                }
            }
            // Nothing prints a place by itself, so this one says it.
            Notice::Location(Ok(at)) => {
                log!("place {} {} {}", at.latitude, at.longitude, at.accuracy);
            }
            // Into the text field, where tests see it that can't read the log.
            Notice::Open(addresses) => {
                // Phones have no standard input, so there these come as addresses.
                if let Some(line) = addresses[0].strip_prefix("mosaic:tell/") {
                    let line = line.replace('+', " ").replace("%7C", "|");
                    let line = line.replace("%3C", "<").replace("%3E", ">");
                    line.split("%0A").for_each(|line| self.obey(cx, line));
                    return;
                }
                self.text = addresses.join(" ");
                self.windows.iter().for_each(|w| self.describe(cx, w.id));
            }
            Notice::Place(place) => {
                self.text = place;
                for w in &self.windows {
                    self.describe(cx, w.id);
                    cx.focus_window(w.id);
                }
            }
            Notice::Sleep | Notice::Ending => {
                let long = number("PROBE_SESSION").unwrap_or_default();
                std::thread::sleep(std::time::Duration::from_millis(long as u64));
                // Whatever happens, asking for something is harmless.
                self.windows
                    .iter()
                    .for_each(|w| cx.set_title(w.id, "Saved"));
                log!("saved");
            }
            Notice::Notification(_, NotificationEvent::Clicked | NotificationEvent::Action(_)) => {
                self.windows
                    .first()
                    .iter()
                    .for_each(|w| cx.focus_window(w.id));
            }
            _ => {}
        }
    }

    #[cfg(feature = "accessibility")]
    fn accessibility(&mut self, cx: &mut Shell, id: WindowId) -> Option<accesskit::TreeUpdate> {
        log!("accessibility {}", id.0);
        Some(tree(cx.metrics(id), self.checked, &self.text))
    }
}

/// Does what the system does when the computer sleeps, when it wakes up, and when the user logs out: nobody else can do that to one program.
#[cfg(target_os = "macos")]
fn play(what: &str) {
    use objc2::rc::Retained;
    use objc2::runtime::AnyObject;
    use objc2::{class, msg_send, msg_send_id};
    use objc2_app_kit::{
        NSWorkspace, NSWorkspaceDidWakeNotification, NSWorkspaceWillSleepNotification,
    };
    // SAFETY: the methods have these types.
    unsafe {
        let name = match what {
            "sleep" => NSWorkspaceWillSleepNotification,
            "wake" => NSWorkspaceDidWakeNotification,
            _ => {
                let word = |word: &[u8; 4]| u32::from_be_bytes(*word);
                let own = std::process::id() as i32;
                let target: Retained<AnyObject> = msg_send_id![class!(NSAppleEventDescriptor), descriptorWithProcessIdentifier: own];
                let event: Retained<AnyObject> = msg_send_id![
                    class!(NSAppleEventDescriptor),
                    appleEventWithEventClass: word(b"aevt"),
                    eventID: word(b"quit"),
                    targetDescriptor: &*target,
                    returnID: -1i16,
                    transactionID: 0i32
                ];
                let logout: Retained<AnyObject> = msg_send_id![class!(NSAppleEventDescriptor), descriptorWithEnumCode: word(b"logo")];
                let _: () =
                    msg_send![&event, setAttributeDescriptor: &*logout, forKeyword: word(b"why?")];
                const NO_REPLY: usize = 1;
                // Not now, because the system wouldn't do that in the middle of the program either.
                let send = block2::RcBlock::new(move || {
                    let nothing = std::ptr::null_mut::<*mut AnyObject>();
                    let sent: Option<Retained<AnyObject>> = msg_send_id![&event, sendEventWithOptions: NO_REPLY, timeout: 5.0f64, error: nothing];
                    log!("played {}", sent.is_some());
                });
                let main: Retained<AnyObject> = msg_send_id![class!(NSRunLoop), mainRunLoop];
                let _: () = msg_send![&main, performBlock: &*send];
                return;
            }
        };
        let center = NSWorkspace::sharedWorkspace().notificationCenter();
        center.postNotificationName_object(name, None);
    }
}

/// What assistive programs see: a button, a box to check, and a text field with what was typed.
#[cfg(feature = "accessibility")]
fn tree(metrics: Metrics, checked: bool, text: &str) -> accesskit::TreeUpdate {
    use accesskit::{
        Action, Node, NodeId, Rect, Role, TextPosition, TextSelection, TreeId, TreeInfo, TreeUpdate,
    };
    // Where nothing of the system is above it.
    let top = f64::from(metrics.safe_area.top * metrics.scale).round();
    let bounds = |x, y, right, bottom| Rect::new(x, top + y, right, top + bottom);
    let mut root = Node::new(Role::Window);
    root.set_label("Probe");
    root.set_children([NodeId(2), NodeId(3), NodeId(4)]);
    root.set_bounds(Rect::new(
        0.0,
        0.0,
        metrics.width.into(),
        metrics.height.into(),
    ));
    let mut button = Node::new(Role::Button);
    button.set_label("Press me");
    button.set_bounds(bounds(10.0, 10.0, 110.0, 40.0));
    button.add_action(Action::Click);
    button.add_action(Action::Focus);
    let mut check = Node::new(Role::CheckBox);
    check.set_label("Check me");
    check.set_toggled(checked.into());
    check.set_bounds(bounds(10.0, 50.0, 110.0, 80.0));
    check.add_action(Action::Click);
    let mut field = Node::new(Role::TextInput);
    field.set_label("Text");
    field.set_value(text);
    field.set_children([NodeId(5)]);
    field.set_bounds(bounds(10.0, 90.0, 310.0, 110.0));
    field.add_action(Action::Focus);
    field.add_action(Action::SetValue);
    field.add_action(Action::SetTextSelection);
    let caret = TextPosition {
        node: NodeId(5),
        character_index: text.chars().count(),
    };
    field.set_text_selection(TextSelection {
        anchor: caret,
        focus: caret,
    });
    // Every character is 10 wide.
    let mut run = Node::new(Role::TextRun);
    let count = text.chars().count();
    run.set_value(text);
    run.set_character_lengths(text.chars().map(|c| c.len_utf8() as u8).collect::<Vec<_>>());
    run.set_character_positions((0..count).map(|i| i as f32 * 10.0).collect::<Vec<_>>());
    run.set_character_widths(vec![10.0; count]);
    let mut space = true;
    let starts = text.chars().enumerate().filter_map(|(i, c)| {
        let start = space && c != ' ';
        space = c == ' ';
        start.then_some(i as u8)
    });
    run.set_word_starts(starts.collect::<Vec<_>>());
    run.set_bounds(bounds(10.0, 90.0, 10.0 + 10.0 * count as f64, 110.0));
    run.set_text_direction(accesskit::TextDirection::LeftToRight);
    let mut nodes = vec![
        (NodeId(2), button),
        (NodeId(3), check),
        (NodeId(4), field),
        (NodeId(5), run),
    ];
    if flag("PROBE_LIVE") {
        let mut news = Node::new(Role::Label);
        news.set_value(format!("{count} letters"));
        news.set_live(accesskit::Live::Polite);
        news.set_bounds(bounds(10.0, 120.0, 110.0, 140.0));
        let mut slider = Node::new(Role::Slider);
        slider.set_label("Letters");
        slider.set_numeric_value(count as f64);
        slider.set_min_numeric_value(0.0);
        slider.set_max_numeric_value(10.0);
        slider.set_numeric_value_step(1.0);
        slider.set_bounds(bounds(10.0, 150.0, 110.0, 170.0));
        slider.add_action(Action::SetValue);
        slider.add_action(Action::Increment);
        root.push_child(NodeId(6));
        root.push_child(NodeId(7));
        nodes.extend([(NodeId(6), news), (NodeId(7), slider)]);
    }
    nodes.push((NodeId(1), root));
    TreeUpdate {
        nodes,
        tree: Some(TreeInfo::new(NodeId(1))),
        tree_id: TreeId::ROOT,
        focus: NodeId(if text.is_empty() && !flag("PROBE_TEXT") {
            2
        } else {
            4
        }),
    }
}

fn save(path: &str, w: &Window) -> std::io::Result<()> {
    use std::io::Write as _;
    let rgb = w.shown.iter().flat_map(|&p| {
        let [a, b, c, _] = p.to_le_bytes();
        match w.format {
            PixelFormat::Bgra => [c, b, a],
            PixelFormat::Rgba => [a, b, c],
        }
    });
    let mut file = std::io::BufWriter::new(std::fs::File::create(path)?);
    let (width, height) = w.size;
    if path.ends_with(".png") {
        write_png(&mut file, width, height, &rgb.collect::<Vec<u8>>())?;
    } else {
        writeln!(file, "P6 {width} {height} 255")?;
        file.write_all(&rgb.collect::<Vec<u8>>())?;
    }
    file.flush()
}

/// A PNG without compression.
fn write_png(
    out: &mut impl std::io::Write,
    width: u32,
    height: u32,
    rgb: &[u8],
) -> std::io::Result<()> {
    out.write_all(b"\x89PNG\r\n\x1a\n")?;
    let mut chunk = |name: &[u8; 4], data: &[u8]| -> std::io::Result<()> {
        out.write_all(&(data.len() as u32).to_be_bytes())?;
        let mut crc = !0u32;
        for &b in name.iter().chain(data) {
            crc ^= u32::from(b);
            for _ in 0..8 {
                crc = (crc >> 1) ^ (0xedb8_8320 & (crc & 1).wrapping_neg());
            }
        }
        out.write_all(name)?;
        out.write_all(data)?;
        out.write_all(&(!crc).to_be_bytes())
    };
    let mut raw = Vec::new();
    for row in rgb.chunks(width.max(1) as usize * 3) {
        raw.push(0);
        raw.extend_from_slice(row);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for &v in &raw {
        a = (a + u32::from(v)) % 65521;
        b = (b + a) % 65521;
    }
    let mut data = vec![0x78, 1];
    let count = raw.chunks(65535).count();
    for (i, part) in raw.chunks(65535).enumerate() {
        data.push(u8::from(i + 1 == count));
        data.extend_from_slice(&(part.len() as u16).to_le_bytes());
        data.extend_from_slice(&(!(part.len() as u16)).to_le_bytes());
        data.extend_from_slice(part);
    }
    data.extend_from_slice(&(b << 16 | a).to_be_bytes());
    let mut header = Vec::new();
    header.extend_from_slice(&width.to_be_bytes());
    header.extend_from_slice(&height.to_be_bytes());
    header.extend_from_slice(&[8, 2, 0, 0, 0]);
    chunk(b"IHDR", &header)?;
    chunk(b"IDAT", &data)?;
    chunk(b"IEND", &[])?;
    Ok(())
}

fn main() {
    let options = Options {
        id: "org.mosaic.Probe".into(),
        name: "Probe".into(),
        primary_selection: flag("PROBE_PRIMARY"),
        ..Options::default()
    };
    if let Err(error) = run(options, Probe::default()) {
        log!("error {error}");
        std::process::exit(1);
    }
}

android_main!(main);
