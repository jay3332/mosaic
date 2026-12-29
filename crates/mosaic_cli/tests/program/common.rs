//! Folders with files, and running the program in them.

use std::ffi::OsStr;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};

use mosaic_base::json::Json;

/// The program.
pub const MOSAIC: &str = env!("CARGO_BIN_EXE_mosaic");

/// The start of a manifest that is right.
pub const MANIFEST: &str = "name = \"small\"\nversion = \"1.0.0\"\n";

/// A folder that is there as long as this value. Its path has a space and a letter that isn't ASCII, as many real ones do.
pub struct Folder(PathBuf);

impl Folder {
    pub fn new(files: &[(&str, &str)]) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = format!("mosaic cli ö {} {number}", std::process::id());
        // That of macOS is so long that no line of a terminal has room for it.
        let place = if cfg!(target_os = "macos") {
            PathBuf::from("/tmp")
        } else {
            std::env::temp_dir()
        };
        let folder = place.join(name);
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).expect("a folder for temporary files");
        let folder = Self(folder);
        for (path, text) in files {
            folder.write(path, text);
        }
        folder
    }

    /// A small package with one module.
    pub fn package(main: &str) -> Self {
        Self::new(&[("mosaic.toml", MANIFEST), ("src/main.mos", main)])
    }

    pub fn path(&self) -> &Path {
        &self.0
    }

    pub fn write(&self, path: &str, text: impl AsRef<[u8]>) {
        let place = self.0.join(path);
        fs::create_dir_all(place.parent().expect("it is in the folder")).expect("a folder");
        fs::write(place, text).expect("a file");
    }

    pub fn read(&self, path: &str) -> String {
        fs::read_to_string(self.0.join(path)).expect("a file")
    }

    /// The program in this folder, without what the terminal around the tests wants.
    pub fn command<T: AsRef<OsStr>>(&self, words: &[T]) -> Command {
        let mut command = Command::new(MOSAIC);
        command
            .args(words)
            .current_dir(&self.0)
            .stdin(Stdio::null());
        for name in [
            "NO_COLOR",
            "FORCE_COLOR",
            "CLICOLOR_FORCE",
            "RUST_BACKTRACE",
        ] {
            command.env_remove(name);
        }
        // Programs of a test wait for tools of the same test, or for none.
        command.env("MOSAIC_LIVE", "off");
        // The list of packages of a test is a folder in it if it needs one, and never the one that everybody has.
        command.env("MOSAIC_PACKAGES", self.0.join(".list"));
        command
    }

    /// Runs `mosaic` with these words.
    pub fn run<T: AsRef<OsStr>>(&self, words: &[T]) -> Ran {
        Ran::of(self.command(words).output().expect("the program starts"))
    }

    /// Runs `mosaic` with something on standard input.
    pub fn run_with(&self, words: &[&str], input: impl AsRef<[u8]>) -> Ran {
        let mut command = self.command(words);
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = command.spawn().expect("the program starts");
        let mut stdin = child.stdin.take().expect("it is piped");
        stdin
            .write_all(input.as_ref())
            .expect("it reads all of its input");
        drop(stdin);
        Ran::of(child.wait_with_output().expect("the program ends"))
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// What a run gave.
#[derive(Debug)]
pub struct Ran {
    pub code: Option<i32>,
    pub out: String,
    pub err: String,
}

impl Ran {
    pub fn of(output: std::process::Output) -> Self {
        let text = |bytes| String::from_utf8(bytes).expect("all output is UTF-8");
        Self {
            code: output.status.code(),
            out: text(output.stdout),
            err: text(output.stderr),
        }
    }

    /// The output of a run that ended with `code` and said nothing on the other channel.
    #[track_caller]
    pub fn ended(self, code: i32) -> String {
        assert_eq!(self.code, Some(code), "{self:#?}");
        let (text, other) = match code {
            0 | 1 => (self.out, self.err),
            _ => (self.err, self.out),
        };
        assert_eq!(other, "", "after {text}");
        text
    }

    /// The JSON value of a run with `--json`. It is on standard output whatever happens.
    #[track_caller]
    pub fn json(self, code: i32) -> Json {
        assert_eq!(self.code, Some(code), "{self:#?}");
        assert_eq!(self.err, "");
        assert_eq!(
            self.out.lines().count(),
            1,
            "one value is one line: {}",
            self.out
        );
        Json::parse(&self.out).unwrap_or_else(|error| panic!("{error:?} in {}", self.out))
    }
}
