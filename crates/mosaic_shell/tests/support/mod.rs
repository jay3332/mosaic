//! Runs the probe with a display server of its own, plays the user, and reads what the probe says.
#![allow(dead_code)] // Each test uses a part of it.

#[cfg(target_os = "linux")]
pub mod wayland;

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

const PATIENCE: Duration = Duration::from_secs(20);

/// One at a time: several display servers at once would only make the timing of each worse.
pub fn alone() -> MutexGuard<'static, ()> {
    static LOCK: Mutex<()> = Mutex::new(());
    LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Whether these programs are installed. Says so when a test is skipped.
pub fn installed(programs: &[&str]) -> bool {
    let paths = std::env::var_os("PATH").unwrap_or_default();
    for program in programs {
        if !std::env::split_paths(&paths).any(|p| p.join(program).exists()) {
            eprintln!("skipped: {program} is not installed");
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
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A program that is stopped at the end.
pub struct Running(pub Child);

impl Running {
    pub fn start(command: &mut Command) -> Self {
        Self(command.stdin(Stdio::null()).spawn().unwrap())
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        // A chance to clean up first.
        #[cfg(unix)]
        // SAFETY: a signal to a child that hasn't been waited for.
        unsafe {
            libc::kill(self.0.id() as i32, libc::SIGTERM);
        }
        let end = Instant::now() + Duration::from_millis(500);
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
    read: usize,
}

/// The probe that was built with this test.
pub fn probe_path(suffix: &str) -> PathBuf {
    let test = std::env::current_exe().unwrap();
    let folder = test.parent().and_then(Path::parent).unwrap();
    folder.join("examples").join(format!("probe{suffix}"))
}

impl Probe {
    /// Starts it with these variables besides those of `command`.
    pub fn start(mut command: Command, variables: &[(&str, &str)]) -> Self {
        // Nothing of the session the tests run in.
        for name in ["WAYLAND_DISPLAY", "DISPLAY", "MOSAIC_SCALE", "MOSAIC_DISPLAY", "MOSAIC_TITLE_BAR"] {
            if !command.get_envs().any(|(k, _)| k == name) {
                command.env_remove(name);
            }
        }
        command.envs(variables.iter().copied());
        let mut child = command.stdout(Stdio::piped()).stdin(Stdio::null()).spawn().unwrap();
        let log = Log::default();
        let (writer, out) = (log.clone(), child.stdout.take().unwrap());
        std::thread::spawn(move || {
            for line in BufReader::new(out).lines().map_while(Result::ok) {
                writer.0.lock().unwrap().push(line);
                writer.1.notify_all();
            }
        });
        Self { child, log, read: 0 }
    }

    /// Waits for the next line with all of these parts, and returns it.
    #[track_caller]
    pub fn wait_for(&mut self, parts: &[&str]) -> String {
        self.wait(parts, PATIENCE).unwrap_or_else(|| {
            let log = self.log.0.lock().unwrap();
            panic!("no line with {parts:?} after line {} of:\n{}", self.read, log.join("\n"));
        })
    }

    /// The same, but gives up after a while.
    pub fn wait(&mut self, parts: &[&str], patience: Duration) -> Option<String> {
        let end = Instant::now() + patience;
        let mut log = self.log.0.lock().unwrap();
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
        self.log.0.lock().unwrap().clone()
    }

    /// Forgets what was printed.
    pub fn forget(&mut self) {
        self.read = self.log.0.lock().unwrap().len();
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
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// A picture.
pub struct Image {
    pub width: usize,
    pub height: usize,
    pub rgb: Vec<[u8; 3]>,
}

impl Image {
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

    pub fn at(&self, x: usize, y: usize) -> [u8; 3] {
        assert!(x < self.width && y < self.height, "{x}, {y} is outside {}x{}", self.width, self.height);
        self.rgb[y * self.width + x]
    }

    /// Whether the picture of a probe with this size is at this place, except near a pointer. Allows the rounding of converters.
    #[track_caller]
    pub fn assert_probe(&self, left: usize, top: usize, width: usize, height: usize, pointer: Option<(usize, usize)>) {
        for y in 0..height {
            for x in 0..width {
                if pointer.is_some_and(|p| p.0.abs_diff(x) <= 32 && p.1.abs_diff(y) <= 32) {
                    continue;
                }
                let (is, wanted) = (self.at(left + x, top + y), color(x, y, width, height));
                let same = is.iter().zip(wanted).all(|(a, b)| a.abs_diff(b) <= 1);
                assert!(same, "{is:?} instead of {wanted:?} at {x}, {y} of {width}x{height}");
            }
        }
    }
}

/// What the probe draws. The same as `color` there.
pub fn color(x: usize, y: usize, width: usize, height: usize) -> [u8; 3] {
    let level = |v: usize, n: usize| (v * 255 / n.max(1)) as u8;
    let checked = (x / 16 + y / 16).is_multiple_of(2);
    [level(x, width), level(y, height), if checked { 200 } else { 120 }]
}

/// Runs a program and returns what it prints.
#[track_caller]
pub fn output(command: &mut Command) -> String {
    let result = command.stdin(Stdio::null()).output().unwrap();
    assert!(result.status.success(), "{command:?}: {}", String::from_utf8_lossy(&result.stderr));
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
