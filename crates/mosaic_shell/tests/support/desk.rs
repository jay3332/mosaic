//! GNOME and KDE, the desktops that people have, without a display. `desk.py` is their user.

use std::fs::File;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::{ChildStdin, ChildStdout, Command, Stdio};

use super::*;

/// The pixels of each display. All scales up to 2 divide them.
pub const SCREEN: (u32, u32) = (1920, 1200);

/// Where a display is, in logical pixels, and its scale.
#[derive(Clone, Copy, Debug)]
pub struct Display {
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
    pub scale: f64,
}

/// Where the content of a window is: the display, and left and top in its pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Found {
    pub display: usize,
    pub left: usize,
    pub top: usize,
}

/// A desktop with message buses, folders and settings of its own, and a person who uses it.
pub struct Desk {
    pub folder: Folder,
    pub displays: Vec<Display>,
    /// Where the pointer is on the desktop. It isn't in pictures, but the probe paints a dot there.
    pointer: Option<(f64, f64)>,
    /// What programs find in `XDG_CURRENT_DESKTOP`.
    desktop: &'static str,
    person: Person,
    /// The last ones end first.
    running: Vec<Running>,
}

/// How a pointer looks.
#[derive(Clone, PartialEq)]
pub struct Shape(Vec<[bool; 64]>);

impl Shape {
    /// Whether it is the same picture. What is behind its soft edges decides about some pixels.
    pub fn is_like(&self, other: &Self) -> bool {
        let pixels = |s: &Self| s.0.iter().flatten().filter(|p| **p).count();
        let pairs = self.0.iter().flatten().zip(other.0.iter().flatten());
        let different = pairs.filter(|(a, b)| a != b).count();
        different * 5 < pixels(self) + pixels(other)
    }

    /// How many pixels wide and high it is.
    pub fn size(&self) -> (usize, usize) {
        let columns = (0..64).filter(|x| self.0.iter().any(|row| row[*x]));
        let rows = self.0.iter().filter(|row| row.contains(&true));
        (columns.count(), rows.count())
    }
}

impl std::fmt::Debug for Shape {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for row in self.0.iter().filter(|row| row.contains(&true)) {
            let row: String = row.iter().map(|p| if *p { '#' } else { '.' }).collect();
            write!(f, "\n{row}")?;
        }
        Ok(())
    }
}

/// What isn't the same in every KDE.
#[derive(Default)]
pub struct Kde<'a> {
    /// The scale of the pixels that programs of X11 get, if there is a server for them.
    pub x_scale: Option<f64>,
    /// Names of files in the folder with settings, and what is in them.
    pub settings: &'a [(&'a str, &'a str)],
    /// The program that KWin starts for composing text.
    pub input_method: Option<&'a str>,
}

/// `desk.py` while it runs.
struct Person {
    _process: Running,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
}

impl Person {
    fn start(mut command: Command) -> Self {
        command.stdin(Stdio::piped()).stdout(Stdio::piped());
        let mut child = command.spawn().unwrap();
        Self {
            input: child.stdin.take().unwrap(),
            output: BufReader::new(child.stdout.take().unwrap()),
            _process: Running(child),
        }
    }

    /// The next line that it says. It never waits forever.
    fn listen(&mut self) -> String {
        let mut line = String::new();
        self.output.read_line(&mut line).unwrap();
        line.trim().to_owned()
    }
}

/// Numbers of buttons in Linux.
pub const LEFT: u32 = 0x110;
pub const RIGHT: u32 = 0x111;
pub const MIDDLE: u32 = 0x112;

const SOCKET: &str = "wayland-desk";
/// The file with the name of the X server's display, and its password.
const DISPLAY: &str = "display";
/// The first free name, which sway takes.
const SWAY: &str = "wayland-1";

/// A program that is named by a variable, or the usual one.
fn program(variable: &str, usual: &str) -> PathBuf {
    std::env::var_os(variable).map_or_else(|| usual.into(), PathBuf::from)
}

fn exists(program: &Path) -> bool {
    if program.is_absolute() {
        return program.exists() || {
            left_out(format_args!("there is no {}", program.display()));
            false
        };
    }
    installed(&[program.to_str().unwrap()])
}

fn script() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/support/desk.py")
}

/// A program of one of these desktops, with its settings in files of the folder.
fn part_of(desktop: &str, program: impl AsRef<std::ffi::OsStr>, folder: &Folder) -> Command {
    let mut command = isolated(program, folder);
    let bus = |name| format!("unix:path={}", folder.join(name).display());
    command
        .env("XDG_CONFIG_HOME", folder.join("config"))
        .env("XDG_CACHE_HOME", folder.join("cache"))
        .env("XDG_DATA_HOME", folder.join("data"))
        .env("XDG_STATE_HOME", folder.join("state"))
        .env("XDG_SESSION_TYPE", "wayland")
        .env("XDG_CURRENT_DESKTOP", desktop)
        .env("DBUS_SESSION_BUS_ADDRESS", bus("bus"))
        .env("DBUS_SYSTEM_BUS_ADDRESS", bus("system"))
        // Settings in a file, so that a program hears when another one changes them.
        .env("GSETTINGS_BACKEND", "keyfile");
    command
}

impl Desk {
    /// Buses and folders.
    fn begin(name: &str) -> (Folder, Vec<Running>) {
        let folder = Folder::new(name);
        for name in ["config/glib-2.0/settings", "cache", "data", "state"] {
            std::fs::create_dir_all(folder.join(name)).unwrap();
        }
        let (session, _) = bus::start(&folder);
        // Programs of the desktop want to talk to the one of the system, too. Nobody is there who answers.
        let (system, _) = bus::start_as(&folder, "system");
        (folder, vec![system, session])
    }

    /// GNOME's shell with displays of these scales, next to each other.
    pub fn gnome(name: &str, scales: &[f64]) -> Option<Self> {
        Self::gnome_with(name, scales, "")
    }

    /// The same with more settings, as they are in GLib's file.
    pub fn gnome_with(name: &str, scales: &[f64], more: &str) -> Option<Self> {
        let shell = program("MOSAIC_GNOME_SHELL", "gnome-shell");
        if !exists(&shell) || !installed(&["dbus-daemon", "pipewire"]) {
            return None;
        }
        let python = bus::python_for(&script(), &["gnome"])?;
        let (folder, mut running) = Self::begin(name);
        // The pointer of a test begins in a corner, and must not open the overview when it leaves.
        let settings = "\
             [org/gnome/mutter]\nexperimental-features=['scale-monitor-framebuffer']\n\n\
             [org/gnome/shell]\nwelcome-dialog-last-shown-version='999'\n\n\
             [org/gnome/desktop/interface]\nenable-animations=false\nenable-hot-corners=false\n\n\
             [org/gnome/desktop/notifications]\nshow-banners=false\n\n";
        let settings = format!("{settings}{more}");
        std::fs::write(folder.join("config/glib-2.0/settings/keyfile"), settings).unwrap();
        // As if the probe was installed. Before version 50, a click on a notification only lets the windows of such programs have the focus.
        let programs = folder.join("data/applications");
        std::fs::create_dir_all(&programs).unwrap();
        let entry = "[Desktop Entry]\nType=Application\nName=Probe\nExec=true\n";
        std::fs::write(programs.join("org.mosaic.Probe.desktop"), entry).unwrap();
        // Mutter knows a finger's place only as one in a recording of a display, and those go through PipeWire.
        running.push(start(&folder, &mut part_of("GNOME", "pipewire", &folder)));
        until("PipeWire starts", || folder.join("pipewire-0").exists());
        let mut command = part_of("GNOME", shell, &folder);
        command.args(["--headless", "--wayland", "--wayland-display", SOCKET]);
        for _ in scales {
            command.arg(format!("--virtual-monitor={}x{}", SCREEN.0, SCREEN.1));
        }
        running.push(start(&folder, &mut command));
        // Until then something invisible is above all windows.
        waits_for(&folder, "gnome-shell", "GNOME Shell started");
        Some(Self::with(folder, running, &python, "GNOME", scales))
    }

    /// KDE's KWin with displays of these scales, next to each other.
    pub fn kde(name: &str, scales: &[f64]) -> Option<Self> {
        Self::kde_as(name, scales, &Kde::default())
    }

    /// The same with an X server, which programs of X11 are shown with. They get the pixels of a display with `x_scale`.
    pub fn kde_with(name: &str, scales: &[f64], x_scale: Option<f64>) -> Option<Self> {
        let setup = Kde {
            x_scale,
            ..Kde::default()
        };
        Self::kde_as(name, scales, &setup)
    }

    pub fn kde_as(name: &str, scales: &[f64], setup: &Kde) -> Option<Self> {
        let kwin = program("MOSAIC_KWIN", "kwin_wayland");
        if !exists(&kwin) || !installed(&["dbus-daemon"]) {
            return None;
        }
        let python = bus::python_for(&script(), &["kde"])?;
        let (folder, mut running) = Self::begin(name);
        std::fs::write(
            folder.join("config/kdeglobals"),
            "[KDE]\nAnimationDurationFactor=0\n",
        )
        .unwrap();
        // Else the title bar's theme cuts off the lower corners of windows, too.
        let square = "[Common]\nRoundedCorners=false\n";
        std::fs::write(folder.join("config/breezerc"), square).unwrap();
        for (file, text) in setup.settings {
            let file = folder.join("config").join(file);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, text).unwrap();
        }
        // The installed one has a capability, for which a container may not have the permission. A copy has none.
        let kwin = which(&kwin);
        let copy = folder.join("kwin_wayland");
        std::fs::copy(kwin, &copy).unwrap();
        // Without a graphics device KWin 6 paints, but takes no pictures. In sway, sway can take them.
        let version = version(&mut part_of("KDE", &copy, &folder));
        let nested = ((6, 4)..(6, 8)).contains(&version);
        if nested && !installed(&["sway", "swaymsg", "grim"]) {
            return None;
        }
        // Older ones have no fractional scales there, and newer ones don't paint there.
        if version.0 >= 6 && !nested && !Path::new("/dev/dri").exists() {
            let (major, minor) = version;
            left_out(format_args!(
                "KWin {major}.{minor} takes no pictures without a graphics device"
            ));
            return None;
        }
        let mut command = part_of("KDE", copy, &folder);
        if let Some(scale) = setup.x_scale {
            let settings = format!("[Xwayland]\nScale={scale}\n");
            std::fs::write(folder.join("config/kwinrc"), settings).unwrap();
            // Without a graphics device it only runs with pictures in shared memory.
            let server = which(Path::new("Xwayland"));
            let script = format!("#!/bin/sh\nexec {} \"$@\" -shm\n", server.display());
            let programs = folder.join("bin");
            std::fs::create_dir(&programs).unwrap();
            // The tests say the scale to programs with `xrdb`. What KWin starts and doesn't wait for does that too, and would
            // write an older one over it: `kcminit` for each scale, and Ubuntu's `Xwayland-session.d/00-xrdb`.
            let nothing = "#!/bin/sh\n".to_owned();
            for (name, script) in [("Xwayland", script), ("xrdb", nothing)] {
                std::fs::write(programs.join(name), script).unwrap();
                let all = std::fs::Permissions::from_mode(0o755);
                std::fs::set_permissions(programs.join(name), all).unwrap();
            }
            let paths = std::env::var_os("PATH").unwrap_or_default();
            let paths = std::iter::once(programs).chain(std::env::split_paths(&paths));
            command
                .env("PATH", std::env::join_paths(paths).unwrap())
                .arg("--xwayland");
        }
        if nested {
            running.push(sway(&folder, scales.len()));
            command.args(["--wayland-display", SWAY]);
        } else {
            command.arg("--virtual");
        }
        command
            .args(["--no-lockscreen", "--no-global-shortcuts"])
            .args(["--socket", SOCKET])
            .args(["--width", &SCREEN.0.to_string()])
            .args(["--height", &SCREEN.1.to_string()])
            .args(["--output-count", &scales.len().to_string()])
            // Else only programs that say so in their `.desktop` file may play the user and take pictures.
            .env("KWIN_WAYLAND_NO_PERMISSION_CHECKS", "1")
            .env("KWIN_SCREENSHOT_NO_PERMISSION_CHECKS", "1");
        if let Some(program) = setup.input_method {
            command.args(["--inputmethod", program]);
        }
        if setup.x_scale.is_some() {
            // It says to the programs that it starts where the X server is.
            let file = folder.join(DISPLAY);
            command.arg(format!(
                "sh -c 'echo $DISPLAY $XAUTHORITY > {}'",
                file.display()
            ));
        }
        running.push(start(&folder, &mut command));
        Some(Self::with(folder, running, &python, "KDE", scales))
    }

    fn with(
        folder: Folder,
        running: Vec<Running>,
        python: &str,
        desktop: &'static str,
        scales: &[f64],
    ) -> Self {
        until("the desktop starts", || folder.join(SOCKET).exists());
        let mut command = part_of(desktop, python, &folder);
        command
            .arg(script())
            .arg(desktop.to_lowercase())
            .env("WAYLAND_DISPLAY", SOCKET);
        if folder.join(SWAY).exists() {
            command
                .env("DESK_SWAY", SWAY)
                .env("DESK_WIDTH", SCREEN.0.to_string());
        }
        let mut person = Person::start(command);
        assert_eq!(person.listen(), "ready");
        let mut desk = Self {
            folder,
            displays: Vec::new(),
            pointer: None,
            desktop,
            person,
            running,
        };
        desk.set_scales(scales);
        desk
    }

    pub fn command(&self, program: impl AsRef<std::ffi::OsStr>) -> Command {
        let mut command = part_of(self.desktop, program, &self.folder);
        command.env("WAYLAND_DISPLAY", SOCKET);
        command
    }

    /// Keeps a program of the desktop running until the end.
    pub fn run(&mut self, command: &mut Command) {
        self.running.push(start(&self.folder, command));
    }

    /// A portal that answers with these preferences. `set` lines change them later.
    pub fn portal(&mut self, preferences: &[&str]) -> Probe {
        let script = script().with_file_name("portal.py");
        let python = bus::python(&script).unwrap();
        let mut command = self.command(python);
        command.arg(script);
        let mut portal = Probe::run(command);
        portal.wait_for(&["ready"]);
        for preference in preferences {
            portal.tell(&format!("set {preference}"));
        }
        portal
    }

    /// GNOME's service for notifications, which the message bus starts in a real session. False when it isn't installed.
    pub fn show_notifications(&mut self) -> bool {
        let shell = which(&program("MOSAIC_GNOME_SHELL", "gnome-shell"));
        let service = "share/gnome-shell/org.gnome.Shell.Notifications";
        let service = shell.ancestors().nth(2).unwrap().join(service);
        if !installed(&["gjs"]) || !exists(&service) {
            return false;
        }
        let mut command = self.command("gjs");
        command.arg("-m").arg(service);
        self.run(&mut command);
        true
    }

    /// A program of X11.
    pub fn x11_command(&self, program: impl AsRef<std::ffi::OsStr>) -> Command {
        let mut said = String::new();
        until("the X server starts", || {
            let log = log(&self.folder, "gnome-shell");
            if let Ok(log) = std::fs::read(log) {
                let log = String::from_utf8_lossy(&log);
                let display = log.split("Using public X11 display ").nth(1);
                let display = display.and_then(|d| d.split(',').next());
                let files = std::fs::read_dir(&self.folder.0).unwrap();
                let mut files = files.map(|f| f.unwrap().path());
                let password = files.find(|f| f.to_string_lossy().contains(".mutter-Xwaylandauth"));
                if let (Some(display), Some(password)) = (display, password) {
                    said = format!("{display} {}", password.display());
                }
            } else {
                said = std::fs::read_to_string(self.folder.join(DISPLAY)).unwrap_or_default();
            }
            !said.is_empty()
        });
        let mut words = said.split_whitespace();
        let mut command = self.command(program);
        command
            .env_remove("WAYLAND_DISPLAY")
            .env("DISPLAY", words.next().unwrap())
            .env("XAUTHORITY", words.next().unwrap_or_default());
        command
    }

    /// Starts the probe, and waits until its window is on a display.
    pub fn probe(&self, variables: &[(&str, &str)]) -> Probe {
        let mut probe = Probe::start(self.command(probe_path("")), variables);
        probe.wait_for(&["frame 1 "]);
        probe
    }

    /// Tells the person what to do, and returns what they say.
    #[track_caller]
    pub fn ask(&mut self, words: &str) -> String {
        writeln!(self.person.input, "{words}").unwrap();
        let answer = self.person.listen();
        let Some(answer) = answer.strip_prefix("done") else {
            panic!("{words}: {answer}");
        };
        answer.trim().to_owned()
    }

    /// Changes the scales of the displays, as in the settings of the desktop. One of 0 turns a display off.
    #[track_caller]
    pub fn set_scales(&mut self, scales: &[f64]) {
        let scales: Vec<_> = scales.iter().map(f64::to_string).collect();
        let answer = self.ask(&format!("displays {}", scales.join(" ")));
        let numbers: Vec<f64> = answer
            .split(' ')
            .map(|word| word.parse().unwrap())
            .collect();
        let display = |n: &[f64; 5]| Display {
            left: n[0],
            top: n[1],
            width: n[2],
            height: n[3],
            scale: n[4],
        };
        self.displays = numbers.as_chunks().0.iter().map(display).collect();
        self.away();
    }

    /// Moves the pointer into the last corner, where nothing happens.
    pub fn away(&mut self) {
        let on = |d: &&Display| d.scale > 0.0;
        let last = *self.displays.iter().rfind(on).unwrap();
        self.point(last.left + last.width - 1.0, last.top + last.height - 1.0);
    }

    pub fn picture(&mut self, display: usize) -> Image {
        let file = self.folder.join("picture.ppm");
        self.ask(&format!("picture {display} {}", file.display()));
        Image::read(&file)
    }

    /// Which pixels of the pointer are black, on the first display, from 32 above it to 32 below it.
    #[track_caller]
    pub fn shape_of_pointer(&mut self) -> Shape {
        let mut last = Shape(Vec::new());
        until("the pointer stays the same", || {
            let shape = self.pointer_now();
            let same = shape == last && shape.0.iter().flatten().any(|p| *p);
            last = shape;
            same
        });
        last
    }

    fn pointer_now(&mut self) -> Shape {
        let file = self.folder.join("pointer.ppm");
        self.ask(&format!("pointer {}", file.display()));
        let (with, without) = (Image::read(&file), self.picture(0));
        let (x, y) = self.pointer.unwrap();
        let scale = self.displays[0].scale;
        let (x, y) = ((x * scale) as usize, (y * scale) as usize);
        let is_black = |dx: usize, dy: usize| {
            let (x, y) = ((x + dx).wrapping_sub(32), (y + dy).wrapping_sub(32));
            x < with.width
                && y < with.height
                && with.at(x, y) != without.at(x, y)
                && with.at(x, y).iter().all(|v| *v < 40)
        };
        let row = |dy| std::array::from_fn(|dx| is_black(dx, dy));
        Shape((0..64).map(row).collect())
    }

    /// Waits until the probe's window stays somewhere, with content of this size in logical pixels that is exact in those of the display.
    #[track_caller]
    pub fn find(&mut self, width: f64, height: f64) -> Found {
        let end = Instant::now() + PATIENCE;
        // Windows still move after a change of their display, and are exact on the way, too.
        let mut before = None;
        loop {
            let last = Instant::now() >= end;
            let mut now = None;
            for display in 0..self.displays.len() {
                let on = self.displays[display];
                if on.scale == 0.0 {
                    continue;
                }
                let image = self.picture(display);
                let pixels = |v: f64| (v * on.scale).round() as usize;
                let pointer = self
                    .pointer
                    .filter(|p| p.0 >= on.left && p.1 >= on.top)
                    .map(|p| (pixels(p.0 - on.left), pixels(p.1 - on.top)));
                let place = image.find_probe(pixels(width), pixels(height), pointer);
                if let Some((left, top)) = place {
                    now = Some(Found { display, left, top });
                    break;
                }
                if last {
                    image.keep(&format!("wrong-{display}"));
                }
            }
            if let Some(found) = now.filter(|_| now == before) {
                return found;
            }
            before = now;
            assert!(!last, "no exact picture with {width}x{height} that stays");
            // GNOME says where the pointer is in a window that changed below it once it moves, as every hand does.
            if now.is_none()
                && let Some((x, y)) = self.pointer
            {
                self.point(x - 1.0, y);
                self.point(x, y);
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// Waits until a window of another program shows this color, and returns a place in its upper left corner, on the desktop.
    #[track_caller]
    pub fn find_color(&mut self, color: [u8; 3]) -> (f64, f64) {
        let end = Instant::now() + PATIENCE;
        loop {
            let last = Instant::now() >= end;
            for display in 0..self.displays.len() {
                let image = self.picture(display);
                if last {
                    image.keep(&format!("wrong-{display}"));
                }
                if let Some(first) = image.rgb.iter().position(|c| *c == color) {
                    let on = self.displays[display];
                    let inside = |pixel: usize| pixel as f64 / on.scale + 10.0;
                    let (x, y) = (first % image.width, first / image.width);
                    return (on.left + inside(x), on.top + inside(y));
                }
            }
            assert!(!last, "nothing shows {color:?}");
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// Moves the pointer to a place in the content of a window, in its own logical pixels.
    pub fn point_in(&mut self, window: Found, x: f64, y: f64) {
        let (x, y) = self.global(window, x, y);
        self.point(x, y);
    }

    /// Where a place in a window is on the desktop.
    pub fn global(&self, window: Found, x: f64, y: f64) -> (f64, f64) {
        let display = self.displays[window.display];
        let place = |start: f64, pixels: usize, at: f64| start + pixels as f64 / display.scale + at;
        (
            place(display.left, window.left, x),
            place(display.top, window.top, y),
        )
    }

    pub fn point(&mut self, x: f64, y: f64) {
        self.ask(&format!("point {x} {y}"));
        self.pointer = Some((x, y));
        pause();
    }

    /// Presses or releases a button, by its number in Linux.
    pub fn button(&mut self, button: u32, down: bool) {
        self.ask(&format!("button {button} {}", u32::from(down)));
        pause();
    }

    pub fn click(&mut self) {
        self.button(LEFT, true);
        self.button(LEFT, false);
    }

    /// Moves the pointer with the button held down, in several steps.
    pub fn drag(&mut self, from: (f64, f64), to: (f64, f64)) {
        self.point(from.0, from.1);
        self.button(LEFT, true);
        // KWin counts from where the pointer is when the program asks to move or resize.
        std::thread::sleep(Duration::from_millis(200));
        const STEPS: u32 = 8;
        for step in 1..=STEPS {
            let part = |from: f64, to: f64| from + (to - from) * f64::from(step) / f64::from(STEPS);
            self.point(part(from.0, to.0), part(from.1, to.1));
        }
        // KWin forgets the last step if the window is still drawing the one before.
        std::thread::sleep(Duration::from_millis(200));
        self.button(LEFT, false);
    }

    /// Presses or releases a key, by its number in Linux.
    pub fn key(&mut self, code: u32, down: bool) {
        self.ask(&format!("key {code} {}", u32::from(down)));
        pause();
    }

    pub fn tap(&mut self, code: u32) {
        self.key(code, true);
        self.key(code, false);
    }

    /// Presses a key while another is held.
    pub fn chord(&mut self, modifier: u32, code: u32) {
        self.key(modifier, true);
        self.tap(code);
        self.key(modifier, false);
    }

    /// Turns the wheel by whole notches.
    pub fn wheel(&mut self, notches: i32) {
        self.ask(&format!("wheel {notches}"));
        pause();
    }

    /// Moves two fingers on a trackpad, and lifts them.
    pub fn swipe(&mut self, steps: &[f64]) {
        for step in steps {
            self.ask(&format!("swipe {step}"));
            pause();
        }
        self.ask("lift");
        pause();
    }

    /// Puts a finger on the screen or moves it there, or takes it away.
    pub fn finger(&mut self, finger: u32, place: Option<(f64, f64)>) {
        let place = place.map_or(String::new(), |(x, y)| format!(" {x} {y}"));
        self.ask(&format!("finger {finger}{place}"));
        pause();
    }
}

impl Drop for Desk {
    fn drop(&mut self) {
        while self.running.pop().is_some() {}
    }
}

fn pause() {
    std::thread::sleep(Duration::from_millis(20));
}

/// Starts a program that belongs to the desktop. What it says is in a file that `KEEP=1` keeps.
fn start(folder: &Folder, command: &mut Command) -> Running {
    let name = Path::new(command.get_program()).file_name().unwrap();
    let log = File::create(log(folder, &name.to_string_lossy())).unwrap();
    command.stderr(log.try_clone().unwrap()).stdout(log);
    Running::start(command)
}

fn log(folder: &Folder, program: &str) -> PathBuf {
    folder.join(&format!("{program}.log"))
}

/// Waits until a program of the desktop says something, and shows what it said when it doesn't.
#[track_caller]
fn waits_for(folder: &Folder, program: &str, words: &str) {
    // A whole desktop starts slowly on a busy machine.
    let end = Instant::now() + PATIENCE * 3;
    loop {
        let said = std::fs::read(log(folder, program)).unwrap();
        let said = String::from_utf8_lossy(&said);
        if said.contains(words) {
            return;
        }
        if Instant::now() >= end {
            let lines: Vec<_> = said.lines().collect();
            let last = &lines[lines.len().saturating_sub(15)..];
            panic!("{program} never said {words:?}, but\n{}", last.join("\n"));
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// The first two numbers of a program's version.
fn version(program: &mut Command) -> (u32, u32) {
    let said = output(program.arg("--version"));
    let numbers = said.split_whitespace().last().unwrap_or_default();
    let mut numbers = numbers.split('.').map(str::parse);
    let (Some(Ok(major)), Some(Ok(minor))) = (numbers.next(), numbers.next()) else {
        panic!("no version: {said}");
    };
    (major, minor)
}

/// Sway with this many displays, for a window on each of them.
fn sway(folder: &Folder, displays: usize) -> Running {
    let mut config = String::from("xwayland disable\ndefault_border none\n");
    for i in 0..displays {
        let (name, place) = (i + 1, i as u32 * SCREEN.0 * 2);
        let (width, height) = SCREEN;
        config += &format!(
            "output HEADLESS-{name} mode {width}x{height} position {place} 0\n\
             workspace {name} output HEADLESS-{name}\n\
             for_window [title=\"WL-{i}\"] move to workspace {name}\n",
        );
    }
    let file = folder.join("sway.conf");
    std::fs::write(&file, config).unwrap();
    let mut command = part_of("sway", "sway", folder);
    command
        .arg("-c")
        .arg(file)
        .env("WLR_BACKENDS", "headless")
        .env("WLR_HEADLESS_OUTPUTS", displays.to_string())
        .env("WLR_RENDERER", "pixman")
        .env("WLR_LIBINPUT_NO_DEVICES", "1");
    let sway = start(folder, &mut command);
    until("sway starts", || {
        folder.join(SWAY).exists() && folder.join("sway.sock").exists()
    });
    sway
}

/// The file of a program.
fn which(program: &Path) -> PathBuf {
    if program.is_absolute() {
        return program.to_owned();
    }
    let paths = std::env::var_os("PATH").unwrap_or_default();
    let found = std::env::split_paths(&paths).map(|p| p.join(program));
    found.into_iter().find(|p| p.exists()).unwrap()
}

/// Clicks and types in the window of a probe, which has to have the focus.
#[track_caller]
pub fn hears_its_user(desk: &mut Desk, probe: &mut Probe, window: Found) {
    desk.point_in(window, 50.0, 60.0);
    hears_pointer_at(probe, 50.0, 60.0);
    desk.click();
    probe.wait_for(&["phase: Down", "button: Some(Primary), buttons: Buttons(1)"]);
    probe.wait_for(&["phase: Up", "buttons: Buttons(0)"]);
    const A: u32 = 30;
    desk.tap(A);
    probe.wait_for(&["Key", "pressed: true", r#"text: "a", physical: KeyA"#]);
    probe.wait_for(&["Key", "pressed: false", "physical: KeyA"]);
    let mut touches = |place: (f64, f64), phase: &str| {
        desk.finger(1, Some(desk.global(window, place.0, place.1)));
        let line = probe.wait_for(&["kind: Touch", &format!("phase: {phase}")]);
        // Xwayland says it in parts of the display.
        let far = |name, wanted: f64| (number(&line, name) - wanted).abs() > 0.05;
        assert!(!far("x: ", place.0) && !far("y: ", place.1), "{line}");
    };
    touches((100.0, 120.0), "Down");
    touches((110.0, 130.0), "Move");
    desk.finger(1, None);
    probe.wait_for(&["kind: Touch", "phase: Up"]);
}

/// Moves the pointer over a window, and out of it again.
#[track_caller]
fn points_exactly(desk: &mut Desk, probe: &mut Probe, window: Found) {
    probe.forget();
    desk.point_in(window, 31.0, 47.0);
    desk.point_in(window, 300.0, 200.0);
    hears_pointer_at(probe, 300.0, 200.0);
    desk.away();
}

/// Waits until the pointer is there. Other places come before, and some twice.
#[track_caller]
fn hears_pointer_at(probe: &mut Probe, left: f64, top: f64) {
    loop {
        let line = probe.wait_for(&["phase: Move"]);
        let (x, y) = (number(&line, "x: "), number(&line, "y: "));
        // A pointer is on a whole pixel of the display.
        if (x - left).abs() < 1.0 && (y - top).abs() < 1.0 {
            break;
        }
    }
}

/// What a line of the probe says after the first of these names.
fn number(line: &str, name: &str) -> f64 {
    let rest = line.split(name).nth(1).unwrap();
    let end = rest.find([',', ' ']).unwrap();
    rest[..end].parse().unwrap()
}

/// Changes the scale while a window is open, and opens another one at each scale.
#[track_caller]
pub fn is_exact_at_every_scale(desk: &mut Desk) {
    let mut probe = desk.probe(&[]);
    desk.find(480.0, 320.0);
    for scale in [1.25, 1.5, 2.0, 1.0] {
        desk.set_scales(&[scale]);
        let parts = &["Resized", "width: 480.0, height: 3", &says(scale)];
        let mut line = probe.wait_for(parts);
        // KWin 6 may ask for a row more first, and take it back at once.
        while let Some(later) = probe.wait(parts, Duration::from_millis(200)) {
            line = later;
        }
        // KWin 6 puts the title bar on whole pixels, and asks for a little less height below it.
        let height = number(&line, "height: ");
        assert!((319.0..=320.0).contains(&height), "{line}");
        // KWin 6 squeezes a row away where that isn't a whole pixel, when it paints without a graphics device.
        if (height * scale).fract() == 0.0 {
            let window = desk.find(480.0, height);
            points_exactly(desk, &mut probe, window);
        }
        let new = desk.probe(&[("PROBE_SIZE", "401x203"), ("PROBE_LOG_FRAMES", "1")]);
        // At a fraction it takes a size near that, so that it is as sharp at every place.
        let lines = new.lines();
        let mut lines = lines.iter().filter(|l| l.contains("Resized"));
        let line = lines.rfind(|l| l.contains(&says(scale))).unwrap();
        let (width, height) = (number(line, "width: "), number(line, "height: "));
        assert!((width - 401.0).abs() <= 2.0 && (height - 203.0).abs() <= 3.0);
        let whole = |v: f64| (v * scale).fract() == 0.0;
        assert!(whole(width) && whole(height), "{line}");
        desk.find(width, height);
        // Already the first picture was right.
        let lines = new.lines();
        let mut frames = lines.iter().filter(|l| l.starts_with("frame "));
        let right = format!("scale={scale} ");
        assert!(frames.all(|l| l.contains(&right)), "{lines:?}");
        probe.forget();
    }
}

/// A scale as the probe prints it.
fn says(scale: f64) -> String {
    format!("scale: {scale:?}")
}

/// Turns off the display that a window is on, and then on again.
#[track_caller]
pub fn survives_without_its_display(desk: &mut Desk) {
    if desk.folder.join(SWAY).exists() {
        left_out("KWin can't turn off a display that is a window");
        return;
    }
    let scales: Vec<f64> = desk.displays.iter().map(|d| d.scale).collect();
    let mut probe = desk.probe(&[]);
    let window = desk.find(480.0, 320.0);
    let other = 1 - window.display;
    let mut left = scales.clone();
    left[window.display] = 0.0;
    desk.set_scales(&left);
    probe.wait_for(&["Resized", &says(scales[other])]);
    let moved = desk.find(480.0, 320.0);
    assert_eq!(moved.display, other);
    points_exactly(desk, &mut probe, moved);
    desk.set_scales(&scales);
    let back = desk.find(480.0, 320.0);
    points_exactly(desk, &mut probe, back);
}

/// Fills the screen with a window, maximizes it, and hides it, with the probe's keys.
#[track_caller]
pub fn fills_the_screen_and_hides(desk: &mut Desk, bars: f64) {
    const CONTROL: u32 = 29;
    const F: u32 = 33;
    const M: u32 = 50;
    const H: u32 = 35;
    let mut probe = desk.probe(&[]);
    let start = desk.find(480.0, 320.0);
    let (width, height) = (f64::from(SCREEN.0), f64::from(SCREEN.1));
    desk.chord(CONTROL, F);
    probe.wait_for(&["State", "maximized: false, fullscreen: true"]);
    desk.find(width, height);
    desk.chord(CONTROL, F);
    probe.wait_for(&["State", "fullscreen: false"]);
    assert_eq!(desk.find(480.0, 320.0), start);
    desk.chord(CONTROL, M);
    probe.wait_for(&["State", "maximized: true, fullscreen: false"]);
    let large = desk.find(width, height - bars);
    desk.chord(CONTROL, F);
    probe.wait_for(&["State", "fullscreen: true"]);
    desk.find(width, height);
    desk.chord(CONTROL, F);
    probe.wait_for(&["State", "maximized: true, fullscreen: false"]);
    assert_eq!(desk.find(width, height - bars), large);
    desk.chord(CONTROL, M);
    probe.wait_for(&["State", "maximized: false"]);
    assert_eq!(desk.find(480.0, 320.0), start);
    desk.away();
    let mut busy = desk.probe(&[("PROBE_ANIMATE", "1"), ("PROBE_LOG_FRAMES", "1")]);
    desk.chord(CONTROL, H);
    probe.wait_for(&["Focus(true)"]);
    // Both are quiet now: one has nothing to do, and the other can't be seen.
    std::thread::sleep(Duration::from_millis(500));
    busy.forget();
    let before = (probe.sleeps(), busy.sleeps());
    std::thread::sleep(Duration::from_secs(2));
    let woken = (probe.sleeps() - before.0, busy.sleeps() - before.1);
    assert!(woken.0 <= 8 && woken.1 <= 8, "woken up {woken:?} times");
    let frame = busy.wait(&["frame 1 "], Duration::ZERO);
    assert_eq!(frame, None);
}

/// Drags a window by its title bar from one display to the other.
#[track_caller]
pub fn moves_to_the_other_display(desk: &mut Desk) {
    let mut probe = desk.probe(&[]);
    let window = desk.find(480.0, 320.0);
    let from = desk.global(window, 200.0, -18.0);
    let target = 1 - window.display;
    let there = desk.displays[target];
    let to = (there.left + 500.0, there.top + 300.0);
    // Half of it is on each display. Where it lies the picture has the pixels of one of them.
    let border = if target == 0 { there.width } else { there.left };
    // Nearer to the edge GNOME would put it on the half of the display.
    let half = (border - 100.0, to.1);
    desk.drag(from, half);
    until("a half is sharp", || {
        // GNOME takes the larger scale, and KDE that of the display with the middle of the window.
        let lines = probe.lines();
        let line = lines.iter().rfind(|l| l.contains("Resized")).unwrap();
        let scale = number(line, "scale: ");
        let mut displays = desk.displays.iter();
        let sharp = displays.position(|d| d.scale == scale).unwrap();
        let on = desk.displays[sharp];
        let image = desk.picture(sharp);
        let pixels = |v: f64| (v * on.scale).round() as i64;
        let (left, top) = (half.0 - 200.0 - on.left, half.1 + 18.0 - on.top);
        let (left, top) = (pixels(left), pixels(top));
        // Every seventh pixel, a little away from the border.
        let places = (8..pixels(320.0) - 8).step_by(7);
        let places = places.flat_map(|y| (0..pixels(480.0)).step_by(7).map(move |x| (x, y)));
        let seen = |x: i64| (4..image.width as i64 - 4).contains(&(left + x));
        let mut count = 0;
        let right = places.filter(|p| seen(p.0)).all(|(x, y)| {
            count += 1;
            let is = image.at((left + x) as usize, (top + y) as usize);
            let wanted = color(
                x as usize,
                y as usize,
                pixels(480.0) as usize,
                pixels(320.0) as usize,
            );
            is.iter().zip(wanted).all(|(a, b)| a.abs_diff(b) <= 1)
        });
        right && count > 1000
    });
    desk.drag(half, to);
    let moved = desk.find(480.0, 320.0);
    assert_eq!(moved.display, target);
    probe.wait_for(&["Resized", &says(there.scale)]);
    let place = desk.global(moved, 200.0, -18.0);
    let near = (place.0 - to.0).abs() <= 1.0 && (place.1 - to.1).abs() <= 1.0;
    assert!(near, "{place:?} instead of {to:?}");
    points_exactly(desk, &mut probe, moved);
}

/// The probe as a program of X11, with the size that the settings of the desktop give it.
#[track_caller]
pub fn x11_works(desk: &mut Desk, scale: f64) {
    if scale != 1.0 {
        // KDE's settings say it there.
        let mut command = desk.x11_command("xrdb");
        command.arg("-merge").stdin(Stdio::piped());
        let mut xrdb = command.spawn().unwrap();
        let resources = format!("Xft.dpi: {}\n", 96.0 * scale);
        let mut input = xrdb.stdin.take().unwrap();
        input.write_all(resources.as_bytes()).unwrap();
        drop(input);
        assert!(xrdb.wait().unwrap().success());
    }
    let frames = [("PROBE_LOG_FRAMES", "1")];
    let mut probe = Probe::start(desk.x11_command(probe_path("")), &frames);
    probe.wait_for(&["frame 1 ", &format!("scale={scale} ")]);
    // The X server doesn't tell programs that the pointer leaves for a window of Wayland or the desktop, `xev` neither.
    // So it stays in the window from here on. Before, the server thinks that it is in the middle of the display.
    let display = desk.displays[0];
    desk.point(display.width / 2.0, display.height / 2.0);
    let window = desk.find(480.0, 320.0);
    probe.forget();
    hears_its_user(desk, &mut probe, window);
    const CONTROL: u32 = 29;
    const M: u32 = 50;
    probe.forget();
    desk.chord(CONTROL, M);
    probe.wait_for(&["State", "maximized: true"]);
    probe.wait_for(&["Resized", &format!("width: {:?}", desk.displays[0].width)]);
    desk.chord(CONTROL, M);
    probe.wait_for(&["State", "maximized: false"]);
    desk.point_in(window, 300.0, 200.0);
    assert_eq!(desk.find(480.0, 320.0), window);
}
