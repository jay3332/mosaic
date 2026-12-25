//! Runs the probe with a display server of its own, plays the user, and reads what the probe says.
#![allow(dead_code)] // Each test uses a part of it.

#[cfg(target_os = "linux")]
pub mod bus;
#[cfg(target_os = "linux")]
pub mod desk;
#[cfg(target_os = "macos")]
pub mod mac;
#[cfg(target_os = "linux")]
pub mod wayland;
#[cfg(target_os = "linux")]
pub mod wayland_server;
#[cfg(target_os = "linux")]
pub mod wayland_user;
#[cfg(target_os = "linux")]
pub mod wayland_wire;
#[cfg(target_os = "linux")]
pub mod x11;

use std::io::{BufRead as _, BufReader, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

const PATIENCE: Duration = Duration::from_secs(20);

/// One at a time: several display servers at once would only make the timing of each worse.
pub fn alone() -> MutexGuard<'static, ()> {
    static LOCK: Mutex<()> = Mutex::new(());
    LOCK.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Says that a test can't run here. With `MOSAIC_ALL_TESTS=1` it fails instead, for machines that should have everything.
#[track_caller]
pub fn skipped(why: impl std::fmt::Display) {
    let all = std::env::var_os("MOSAIC_ALL_TESTS").is_some();
    assert!(!all, "skipped: {why}");
    eprintln!("skipped: {why}");
}

/// Whether these programs are installed. Says so when a test is skipped.
pub fn installed(programs: &[&str]) -> bool {
    let paths = std::env::var_os("PATH").unwrap_or_default();
    for program in programs {
        if !std::env::split_paths(&paths).any(|p| p.join(program).exists()) {
            skipped(format_args!("{program} is not installed"));
            return false;
        }
    }
    true
}

/// A new empty folder that is removed at the end.
pub struct Folder(pub PathBuf);

impl Folder {
    pub fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("mosaic-shell-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).unwrap();
        }
        Self(path)
    }

    pub fn join(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        if std::env::var_os("KEEP").is_some() {
            return;
        }
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A program with a folder as its home, and without anything of the desktop the tests run on.
pub fn isolated(program: impl AsRef<std::ffi::OsStr>, folder: &Folder) -> Command {
    let mut command = Command::new(program);
    for (name, _) in std::env::vars_os() {
        let text = name.to_string_lossy();
        let groups = [
            "XDG_",
            "XCURSOR_",
            "DBUS_",
            "AT_SPI_",
            "WAYLAND_",
            "DISPLAY",
            "XAUTHORITY",
            "XMODIFIERS",
            "DESKTOP_",
            "LANGUAGE",
            "FLATPAK_",
        ];
        if groups.iter().any(|g| text.starts_with(g)) {
            command.env_remove(name);
        }
    }
    command
        .env("HOME", &folder.0)
        .env("XDG_RUNTIME_DIR", &folder.0)
        .env("SWAYSOCK", folder.join("sway.sock"))
        .env("GSETTINGS_BACKEND", "memory")
        .env("LC_ALL", "C.UTF-8");
    command
}

/// A program that is stopped at the end.
pub struct Running(pub Child);

impl Running {
    pub fn start(command: &mut Command) -> Self {
        Self(command.stdin(Stdio::null()).spawn().unwrap())
    }

    /// Waits for the first line that it prints, when its output is a pipe.
    pub fn first_line(&mut self) -> String {
        let mut line = String::new();
        BufReader::new(self.0.stdout.take().unwrap())
            .read_line(&mut line)
            .unwrap();
        line.trim().to_owned()
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        // A chance to clean up first. A desktop needs some time for that on a busy machine, and else leaves files that keep the numbers of X servers.
        #[cfg(target_os = "linux")]
        // SAFETY: a signal to a child that hasn't been waited for.
        unsafe {
            libc::kill(self.0.id() as i32, libc::SIGTERM);
        }
        let end = Instant::now() + Duration::from_secs(3);
        while Instant::now() < end && matches!(self.0.try_wait(), Ok(None)) {
            std::thread::sleep(Duration::from_millis(5));
        }
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

type Log = Arc<(Mutex<Vec<String>>, Condvar)>;

/// The probe, and the lines it has printed.
pub struct Probe {
    pub child: Child,
    log: Log,
    /// Lines before this were asked for already.
    pub read: usize,
}

/// The probe. `cargo test` builds it with the tests, but not when it is told to run a single file.
pub fn probe_path(suffix: &str) -> PathBuf {
    let test = std::env::current_exe().unwrap();
    // How deep below `target/debug` tests are differs between versions of Cargo.
    test.ancestors()
        .map(|folder| folder.join("examples").join(format!("probe{suffix}")))
        .find(|path| path.is_file())
        .expect("build it first: cargo build -p mosaic_shell --example probe")
}

/// A test that has failed has the lock, too, when it prints the log.
fn lock(log: &Log) -> MutexGuard<'_, Vec<String>> {
    log.0
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

impl Probe {
    /// Starts it with these variables besides those of `command`.
    pub fn start(mut command: Command, variables: &[(&str, &str)]) -> Self {
        // Nothing of the session the tests run in.
        for name in [
            "WAYLAND_DISPLAY",
            "DISPLAY",
            "MOSAIC_SCALE",
            "MOSAIC_DISPLAY",
            "MOSAIC_TITLE_BAR",
        ] {
            if !command.get_envs().any(|(k, _)| k == name) {
                command.env_remove(name);
            }
        }
        command.envs(variables.iter().copied());
        Self::run(command)
    }

    /// Starts another program that says what it does.
    pub fn run(mut command: Command) -> Self {
        let mut child = command
            .stdout(Stdio::piped())
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        let log = Log::default();
        let (writer, out) = (log.clone(), child.stdout.take().unwrap());
        std::thread::spawn(move || {
            for line in BufReader::new(out).lines().map_while(Result::ok) {
                lock(&writer).push(line);
                writer.1.notify_all();
            }
        });
        Self {
            child,
            log,
            read: 0,
        }
    }

    /// Writes a line to its standard input.
    pub fn tell(&mut self, line: &str) {
        let input = self.child.stdin.as_mut().unwrap();
        writeln!(input, "{line}").unwrap();
    }

    /// Waits for the next line with all of these parts, and returns it.
    #[track_caller]
    pub fn wait_for(&mut self, parts: &[&str]) -> String {
        self.wait(parts, PATIENCE).unwrap_or_else(|| {
            panic!("no line with {parts:?} after line {}", self.read);
        })
    }

    /// The same, but gives up after a while.
    pub fn wait(&mut self, parts: &[&str], patience: Duration) -> Option<String> {
        let end = Instant::now() + patience;
        let mut log = lock(&self.log);
        let mut at = self.read;
        loop {
            while let Some(line) = log.get(at) {
                at += 1;
                if parts.iter().all(|p| line.contains(p)) {
                    self.read = at;
                    return Some(line.clone());
                }
            }
            let left = end.checked_duration_since(Instant::now())?;
            log = self.log.1.wait_timeout(log, left).unwrap().0;
        }
    }

    /// Everything so far.
    pub fn lines(&self) -> Vec<String> {
        lock(&self.log).clone()
    }

    /// Forgets what was printed.
    pub fn forget(&mut self) {
        self.read = lock(&self.log).len();
    }

    /// Waits until it ends by itself, successfully.
    #[track_caller]
    pub fn finish(mut self) -> Vec<String> {
        self.wait_for(&["end frames="]);
        let end = Instant::now() + PATIENCE;
        let status = loop {
            if let Some(status) = self.child.try_wait().unwrap() {
                break status;
            }
            assert!(Instant::now() < end, "it doesn't end");
            std::thread::sleep(Duration::from_millis(5));
        };
        assert!(status.success(), "{status}\n{}", self.lines().join("\n"));
        self.lines()
    }

    /// Waits until it has ended because the desktop is gone, and says why.
    #[track_caller]
    pub fn finish_without_a_desktop(mut self) -> String {
        let error = self.wait_for(&["error "]);
        // Nobody asks it to: only itself can end it.
        let end = Instant::now() + PATIENCE;
        while self.child.try_wait().unwrap().is_none() {
            assert!(Instant::now() < end, "it doesn't end");
            std::thread::sleep(Duration::from_millis(5));
        }
        error
    }

    /// How often the kernel has put its threads to sleep, which is how often they had woken up.
    #[cfg(target_os = "linux")]
    pub fn sleeps(&self) -> u64 {
        let tasks = std::fs::read_dir(format!("/proc/{}/task", self.child.id())).unwrap();
        tasks
            .filter_map(|task| std::fs::read_to_string(task.ok()?.path().join("status")).ok())
            .flat_map(|status| {
                status
                    .lines()
                    .filter(|l| l.contains("ctxt_switches"))
                    .filter_map(|l| l.split_whitespace().last()?.parse::<u64>().ok())
                    .collect::<Vec<_>>()
            })
            .sum()
    }
}

impl Drop for Probe {
    fn drop(&mut self) {
        if std::thread::panicking() {
            eprintln!("the program has said:\n{}", self.lines().join("\n"));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Where the content of a window is: left, top, width, height.
#[derive(Clone, Copy, Debug)]
pub struct Place(pub usize, pub usize, pub usize, pub usize);

/// Takes screenshots until the probe is there, because a frame may still be on its way.
#[track_caller]
pub fn shows_probe(screenshot: impl Fn() -> Image, place: Place, pointer: Option<(usize, usize)>) {
    let end = Instant::now() + PATIENCE;
    loop {
        let image = screenshot();
        let Some(difference) = image.difference(place, pointer) else {
            return;
        };
        if Instant::now() >= end {
            image.keep("wrong");
            panic!("{difference}");
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// A picture.
pub struct Image {
    pub width: usize,
    pub height: usize,
    pub rgb: Vec<[u8; 3]>,
}

impl Image {
    /// Writes a PPM to the folder that `MOSAIC_SCREEN` names, for people to look at. Does nothing without it.
    pub fn keep(&self, name: &str) {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let Some(folder) = std::env::var_os("MOSAIC_SCREEN") else {
            return;
        };
        let test = std::thread::current();
        let test = test.name().unwrap_or("test").replace("::", "-");
        let count = COUNT.fetch_add(1, Ordering::Relaxed);
        std::fs::create_dir_all(&folder).unwrap();
        // Cargo puts a number behind the name of the file with the tests.
        let program = std::env::current_exe().unwrap();
        let program = program.file_stem().unwrap().to_string_lossy();
        let program = program.rsplit_once('-').map_or(&*program, |p| p.0);
        let path = Path::new(&folder).join(format!("{program}-{test}-{count}-{name}.ppm"));
        let mut data = format!("P6 {} {} 255\n", self.width, self.height).into_bytes();
        data.extend(self.rgb.as_flattened());
        std::fs::write(path, data).unwrap();
    }

    /// Reads a binary PPM.
    pub fn read(path: &Path) -> Self {
        let bytes = std::fs::read(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let mut at = 0;
        let mut word = || {
            while bytes[at].is_ascii_whitespace() {
                at += 1;
            }
            let start = at;
            while !bytes[at].is_ascii_whitespace() {
                at += 1;
            }
            std::str::from_utf8(&bytes[start..at]).unwrap().to_owned()
        };
        assert_eq!(word(), "P6");
        let (width, height, max) = (word(), word(), word());
        assert_eq!(max, "255");
        let (width, height) = (width.parse().unwrap(), height.parse().unwrap());
        let rgb: Vec<_> = bytes[at + 1..].as_chunks::<3>().0.to_vec();
        assert_eq!(rgb.len(), width * height);
        Self { width, height, rgb }
    }

    /// Reads a BMP without compression and with 24 or 32 bits for each pixel.
    pub fn read_bmp(path: &Path) -> Self {
        let bytes = std::fs::read(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let word = |i: usize| i32::from_le_bytes(bytes[i..i + 4].try_into().unwrap());
        assert_eq!(&bytes[..2], b"BM");
        let (start, width, height) = (word(10) as usize, word(18) as usize, word(22));
        let step = usize::from(u16::from_le_bytes([bytes[28], bytes[29]])) / 8;
        assert!(step == 3 || step == 4, "{step} bytes for each pixel");
        let line = (width * step).next_multiple_of(4);
        let upward = height > 0;
        let height = height.unsigned_abs() as usize;
        let mut rgb = Vec::with_capacity(width * height);
        for y in 0..height {
            let row = if upward { height - 1 - y } else { y };
            let row = &bytes[start + row * line..][..width * step];
            rgb.extend(row.chunks_exact(step).map(|p| [p[2], p[1], p[0]]));
        }
        Self { width, height, rgb }
    }

    pub fn at(&self, x: usize, y: usize) -> [u8; 3] {
        assert!(
            x < self.width && y < self.height,
            "{x}, {y} is outside {}x{}",
            self.width,
            self.height
        );
        self.rgb[y * self.width + x]
    }

    /// The left and top of the content of a probe with this size, if all of it can be seen and every pixel is right, except near a pointer.
    pub fn find_probe(
        &self,
        width: usize,
        height: usize,
        pointer: Option<(usize, usize)>,
    ) -> Option<(usize, usize)> {
        let near = |a: [u8; 3], b: [u8; 3]| a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= 1);
        // A pointer covers at most one of them.
        let marks = [
            (0, 0),
            (width - 1, 0),
            (0, height - 1),
            (width - 1, height - 1),
        ];
        let marks = marks.map(|(x, y)| (x, y, color(x, y, width, height)));
        for top in 0..(self.height + 1).saturating_sub(height) {
            for left in 0..(self.width + 1).saturating_sub(width) {
                let is = |m: &&(usize, usize, [u8; 3])| near(self.at(left + m.0, top + m.1), m.2);
                if marks.iter().filter(is).count() < 3 {
                    continue;
                }
                let inside = |p: &(usize, usize)| p.0 >= left && p.1 >= top;
                let pointer = pointer.filter(inside).map(|p| (p.0 - left, p.1 - top));
                let place = Place(left, top, width, height);
                if self.difference(place, pointer).is_none() {
                    return Some((left, top));
                }
            }
        }
        None
    }

    /// The first difference between the picture of a probe with this size and what is at this place, except near a pointer. Allows the
    /// rounding of converters.
    pub fn difference(&self, place: Place, pointer: Option<(usize, usize)>) -> Option<String> {
        let Place(left, top, width, height) = place;
        for y in 0..height {
            for x in 0..width {
                if pointer.is_some_and(|p| p.0.abs_diff(x) <= 32 && p.1.abs_diff(y) <= 32) {
                    continue;
                }
                let (is, wanted) = (self.at(left + x, top + y), color(x, y, width, height));
                if is.iter().zip(wanted).any(|(a, b)| a.abs_diff(b) > 1) {
                    return Some(format!(
                        "{is:?} instead of {wanted:?} at {x}, {y} of {place:?}"
                    ));
                }
            }
        }
        None
    }
}

/// What the probe draws. The same as `color` there.
pub fn color(x: usize, y: usize, width: usize, height: usize) -> [u8; 3] {
    let level = |v: usize, n: usize| (v * 255 / n.max(1)) as u8;
    let checked = (x / 16 + y / 16).is_multiple_of(2);
    [
        level(x, width),
        level(y, height),
        if checked { 200 } else { 120 },
    ]
}

/// Runs a program and returns what it prints.
#[track_caller]
pub fn output(command: &mut Command) -> String {
    let result = command.stdin(Stdio::null()).output().unwrap();
    assert!(
        result.status.success(),
        "{command:?}: {}",
        String::from_utf8_lossy(&result.stderr)
    );
    String::from_utf8_lossy(&result.stdout).into_owned()
}

/// Repeats until something is true.
#[track_caller]
pub fn until(what: &str, mut is: impl FnMut() -> bool) {
    let end = Instant::now() + PATIENCE;
    while !is() {
        assert!(Instant::now() < end, "never happened: {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}
