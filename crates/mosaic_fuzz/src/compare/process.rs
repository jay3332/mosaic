//! Running other programs, for a limited time.

use std::io::Read;
use std::process::{Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

/// What a command did.
#[derive(Clone, Debug)]
pub struct Ran {
    /// What it wrote. After 64 MB, the rest is left out.
    pub output: Vec<u8>,
    /// What it wrote about mistakes.
    pub errors: String,
    /// How it ended, or nothing if it was stopped because it took too long.
    pub status: Option<ExitStatus>,
}

/// Most bytes that are kept.
const MOST: u64 = 64 << 20;

/// Runs a command, and stops it after this time.
///
/// # Errors
/// If it can't be started, or says that it can't be watched.
pub fn run(command: &mut Command, limit: Duration) -> Result<Ran, String> {
    let name = command.get_program().to_string_lossy().into_owned();
    let failed = |e: std::io::Error| format!("{name}: {e}");
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(failed)?;
    let read = |pipe: Option<Box<dyn Read + Send>>| {
        move || {
            let mut out = Vec::new();
            // What was read before an error counts too.
            let _ = pipe.map(|pipe| pipe.take(MOST).read_to_end(&mut out));
            out
        }
    };
    let output = child.stdout.take().map(|pipe| Box::new(pipe) as _);
    let errors = child.stderr.take().map(|pipe| Box::new(pipe) as _);
    std::thread::scope(|scope| {
        let (output, errors) = (scope.spawn(read(output)), scope.spawn(read(errors)));
        let start = Instant::now();
        let mut pause = Duration::from_micros(200);
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break Some(status),
                Ok(None) if start.elapsed() < limit => {
                    std::thread::sleep(pause);
                    pause = (pause * 2).min(Duration::from_millis(20));
                }
                over_or_lost => {
                    let _ = child.kill();
                    let _ = child.wait();
                    over_or_lost.map_err(failed)?;
                    break None;
                }
            }
        };
        let text = |thread: std::thread::ScopedJoinHandle<'_, Vec<u8>>| {
            thread
                .join()
                .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
        };
        Ok(Ran {
            output: text(output),
            errors: String::from_utf8_lossy(&text(errors)).into_owned(),
            status,
        })
    })
}

/// A folder of this process, which is removed at the end.
#[derive(Debug)]
pub struct Folder(std::path::PathBuf);

impl Folder {
    /// Makes one with this name.
    ///
    /// # Errors
    /// If there can't be one.
    pub fn new(name: &str) -> Result<Self, String> {
        // Two of the same name can be there at once.
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let (process, next) = (std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        let path = std::env::temp_dir().join(format!("mosaic_fuzz_{process}_{name}_{next}"));
        std::fs::create_dir_all(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(Self(path))
    }

    /// Where it is.
    pub fn path(&self) -> &std::path::Path {
        &self.0
    }

    /// Writes a file.
    ///
    /// # Errors
    /// If there is no room, for example.
    pub fn write(&self, name: &str, text: &str) -> Result<(), String> {
        let path = self.0.join(name);
        std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        if std::env::var_os("MOSAIC_KEEP").is_none() {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    fn sh(script: &str, limit: Duration) -> Ran {
        run(Command::new("sh").args(["-c", script]), limit).expect("there is a shell")
    }

    #[test]
    fn a_command_says_what_it_did() {
        let ran = sh("echo out; echo no >&2; exit 3", Duration::from_secs(60));
        assert_eq!(ran.output, b"out\n");
        assert_eq!(ran.errors, "no\n");
        assert_eq!(ran.status.and_then(|s| s.code()), Some(3));
    }

    #[test]
    fn a_command_that_takes_too_long_is_stopped() {
        let ran = sh("echo first; exec sleep 600", Duration::from_millis(300));
        assert_eq!(ran.output, b"first\n");
        assert!(ran.status.is_none());
    }
}
