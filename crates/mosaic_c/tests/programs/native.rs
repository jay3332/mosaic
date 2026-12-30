//! Builds programs for a hidden window, and does there what a script says.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::Duration;

use mosaic_c::whole::{Front, Library, Whole};
use mosaic_c::{Options, Target};
use mosaic_paint::png;

use crate::Step;
use crate::source::Source;

/// Nobody listens there.
const NOWHERE: &str = "http://127.0.0.1:9";

/// How programs are built.
pub struct Native {
    root: PathBuf,
    /// For the programs of one test: two of different tests can have the same name.
    folder: PathBuf,
    /// What all programs share.
    cache: PathBuf,
    library: Option<PathBuf>,
    test_library: Option<PathBuf>,
    /// One with the feature `gpu`.
    gpu_library: Option<PathBuf>,
}

/// What is built.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// A program that is being written.
    Develop,
    /// The same, painted with the graphics processor.
    Gpu,
    /// A finished one.
    Release,
    /// The same, which looks after its memory.
    Checked,
    /// Its `test` blocks.
    Tests,
    /// The same, looking after their memory, as somebody runs them who writes the program.
    CheckedTests,
}

/// A program that was built.
pub struct Made {
    folder: PathBuf,
    kind: Kind,
}

impl Native {
    pub fn new(root: &Path) -> Self {
        let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("programs");
        let thread = std::thread::current();
        let test = thread.name().unwrap_or("other").replace("::", "_");
        Self {
            root: root.to_owned(),
            cache: folder.join("cache"),
            folder: folder.join(test),
            library: std::env::var_os("MOSAIC_LIBRARY").map(PathBuf::from),
            test_library: std::env::var_os("MOSAIC_TEST_LIBRARY").map(PathBuf::from),
            gpu_library: std::env::var_os("MOSAIC_GPU_LIBRARY").map(PathBuf::from),
        }
    }

    /// Whether [`Kind::Gpu`] is possible.
    pub fn has_gpu(&self) -> bool {
        self.gpu_library.is_some()
    }

    /// Builds a program that looks after its memory.
    pub fn build(&self, source: &Source) -> Result<Made, String> {
        self.build_with(source, Kind::Checked)
    }

    /// Builds the `test` blocks of a program.
    pub fn build_tests(&self, source: &Source, sanitize: bool) -> Result<Made, String> {
        let kind = if sanitize {
            Kind::CheckedTests
        } else {
            Kind::Tests
        };
        self.build_with(source, kind)
    }

    pub fn build_with(&self, source: &Source, kind: Kind) -> Result<Made, String> {
        let is_checked = matches!(kind, Kind::Checked | Kind::CheckedTests);
        let tests = matches!(kind, Kind::Tests | Kind::CheckedTests);
        let options = Options {
            sanitize: is_checked && std::env::var_os("NO_SANITIZER").is_none(),
            check_core: is_checked,
            tests,
            ..match kind {
                Kind::Develop | Kind::Gpu | Kind::CheckedTests => Options::develop(Target::host()),
                _ => Options::release(Target::host(), mosaic_ir::Optimize::Balanced),
            }
        };
        let folder = self.folder.join(&source.name);
        std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
        let translate =
            |program| mosaic_c::whole::translate(program, &source.sources, &options, None);
        let output = translate(source.program.clone()).map_err(|error| error.to_string())?;
        for file in &output.files {
            std::fs::write(folder.join(&file.name), &file.text).map_err(|e| e.to_string())?;
        }
        for (name, file) in &source.assets {
            std::fs::copy(file, folder.join(name)).map_err(|e| e.to_string())?;
        }
        // Without windows nobody else asks for these.
        let mut link = Vec::new();
        if kind == Kind::Gpu && cfg!(target_os = "macos") {
            link = ["AppKit", "IOSurface", "Metal", "QuartzCore"]
                .map(|name| format!("-Wl,-framework,{name}"))
                .into();
        }
        let whole = Whole {
            options: &options,
            component: None,
            fronts: &[Front::Hidden],
            library: match match kind {
                _ if tests => &self.test_library,
                Kind::Gpu => &self.gpu_library,
                _ => &self.library,
            } {
                Some(file) => Library::File(file),
                None => Library::Source(&self.root),
            },
            extra: &[],
            link: &link,
            links: &source.links,
            cache: &self.cache,
            program: &folder.join("app"),
        };
        mosaic_c::whole::link(&output, &whole).map_err(|error| error.to_string())?;
        Ok(Made { folder, kind })
    }
}

/// How a `test` block ended.
#[derive(PartialEq, Debug, Default)]
pub struct Ended {
    pub printed: String,
    /// Code and message, if it failed.
    pub stop: Option<String>,
    /// What somebody who watches programs says about it, or how it broke.
    pub wrong: String,
}

/// The code and the message of what a program says when it stops.
fn without_place(stop: &str) -> &str {
    let end = stop.rfind(", at ").or_else(|| stop.rfind(" in turn "));
    &stop[..end.unwrap_or(stop.len())]
}

impl Made {
    /// Nobody has to look at it, because everything was right.
    pub fn remove(self) {
        _ = std::fs::remove_dir_all(self.folder);
    }

    /// Where everything about the program is.
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// Whether the C of the program has this somewhere.
    pub fn has_code(&self, of: &str) -> bool {
        let files = std::fs::read_dir(&self.folder).expect("a folder");
        let mut files = files.map(|file| file.expect("a file").path());
        files.any(|file| {
            file.extension().is_some_and(|name| name == "c")
                && std::fs::read_to_string(&file).is_ok_and(|text| text.contains(of))
        })
    }

    /// Starts the program where nobody can be reached.
    fn command(&self) -> Command {
        let mut command = Command::new(self.folder.join("app"));
        command
            .env("UBSAN_OPTIONS", "print_stacktrace=1")
            .envs(
                ["HTTPS_PROXY", "HTTP_PROXY", "https_proxy", "http_proxy"]
                    .map(|name| (name, NOWHERE)),
            )
            .env_remove("NO_PROXY")
            .env_remove("no_proxy");
        if self.kind == Kind::Gpu {
            command.env("MOSAIC_RENDERER", "gpu");
        }
        command
    }

    /// Runs it to its end.
    fn output(command: &mut Command) -> Result<Output, String> {
        for _ in 0..200 {
            match command.output() {
                // Another thread that started a program at the wrong moment still has the file open for writing.
                Err(e) if e.kind() == ErrorKind::ExecutableFileBusy => {
                    std::thread::sleep(Duration::from_millis(20));
                }
                done => return done.map_err(|e| e.to_string()),
            }
        }
        Err("its file is still open for writing after four seconds".into())
    }

    /// The names of its `test` blocks.
    pub fn tests(&self) -> Result<Vec<String>, String> {
        let done = Self::output(self.command().arg("--list"))?;
        let names = String::from_utf8_lossy(&done.stdout);
        Ok(names.lines().map(str::to_owned).collect())
    }

    /// Runs one of them.
    pub fn run_test(&self, test: usize) -> Result<Ended, String> {
        let done = Self::output(self.command().args(["--run", &test.to_string()]))?;
        let errors = String::from_utf8_lossy(&done.stderr);
        // A picture that nothing shows is still a value. Only native programs say already then that nothing can show it.
        let is_wrong = |line: &&str| !line.starts_with("image.broken: ");
        let errors: String = errors.split_inclusive('\n').filter(is_wrong).collect();
        let stop = errors.strip_prefix("stopped: ");
        let is_only_stop =
            stop.is_some_and(|stop| stop.trim_end().ends_with(|c: char| c.is_ascii_digit()));
        Ok(Ended {
            printed: String::from_utf8_lossy(&done.stdout).into_owned(),
            stop: stop.map(|stop| without_place(stop.trim_end()).to_owned()),
            wrong: match (done.status.success() && errors.is_empty()) || is_only_stop {
                true => String::new(),
                false => format!("{}\n{errors}", done.status),
            },
        })
    }

    /// Runs it until nothing is under way, with servers on this machine in reach, and gives what it prints. It may let a few seconds pass in between, as
    /// before it connects again: the time of the program only goes on in a `wait`.
    pub fn run_with_server(&self) -> Result<String, String> {
        const PAUSE: &str = "wait 1000\nfinish\n";
        let path = self.folder.join("script.txt");
        let script = format!("finish\n{}", PAUSE.repeat(5));
        std::fs::write(&path, script).map_err(|e| e.to_string())?;
        let mut command = self.command();
        command
            .env("MOSAIC_SCRIPT", &path)
            // Its files are in here, too, where there is such a place.
            .env("XDG_DATA_HOME", self.folder.join("data"))
            .env("NO_PROXY", "127.0.0.1,localhost");
        let done = Self::output(&mut command)?;
        let errors = String::from_utf8_lossy(&done.stderr);
        if !done.status.success() || !errors.is_empty() {
            return Err(format!("{}\n{errors}", done.status));
        }
        let printed = String::from_utf8_lossy(&done.stdout).replace("> finish\n", "");
        Ok(printed.replace("> wait 1000\n", ""))
    }

    fn picture(&self, step: usize) -> PathBuf {
        self.folder.join(format!("{step}.png"))
    }

    /// Does what a script says. Gives what it printed, and the file with everything that was heard meanwhile.
    pub fn hear(&self, script: &str) -> (String, PathBuf) {
        self.hear_and_say(script, None)
    }

    /// The same with a file that the microphone hears.
    pub fn hear_and_say(&self, script: &str, says: Option<&Path>) -> (String, PathBuf) {
        let says = says.map(|says| ("MOSAIC_MICROPHONE", says));
        self.hear_with(script, says.as_slice())
    }

    /// The same with these variables.
    pub fn hear_with(&self, script: &str, variables: &[(&str, &Path)]) -> (String, PathBuf) {
        let (path, sound) = (
            self.folder.join("script.txt"),
            self.folder.join("heard.wav"),
        );
        std::fs::write(&path, script).expect("a file");
        let mut command = self.command();
        let command = (command.env("MOSAIC_SCRIPT", &path)).env("MOSAIC_SOUND", &sound);
        command.envs(variables.iter().copied());
        let done = Self::output(command).expect("it runs");
        let text = [done.stdout, done.stderr].concat();
        (String::from_utf8_lossy(&text).into_owned(), sound)
    }

    /// Does the steps, and gives what came of them, and what is wrong in the end.
    pub fn run(&self, steps: &[Step]) -> Result<(Vec<Step>, String), String> {
        let mut script = String::new();
        for (at, step) in steps.iter().enumerate() {
            // In quotes, because spaces at the ends count.
            let line = match step.line.strip_prefix("type ") {
                Some(text) => format!("type \"{text}\""),
                None => step.line.clone(),
            };
            script.push_str(&format!("{line}\nfinish\ndump\n"));
            if step.picture.is_some() {
                script.push_str(&format!("picture {}\n", self.picture(at).display()));
            }
        }
        let path = self.folder.join("script.txt");
        std::fs::write(&path, script).map_err(|e| e.to_string())?;
        let done = Self::output(
            (self.command())
                .env("MOSAIC_SCRIPT", &path)
                .env("MOSAIC_SIZE", "800x600@1"),
        )?;
        let text = String::from_utf8_lossy(&done.stdout);
        let errors = String::from_utf8_lossy(&done.stderr).into_owned();
        _ = std::fs::write(self.folder.join("out.txt"), text.as_bytes());
        _ = std::fs::write(self.folder.join("err.txt"), &errors);
        let mut found: Vec<Step> = Vec::new();
        let mut in_tree = false;
        for line in text.lines() {
            match line.strip_prefix("> ") {
                Some("finish") => {}
                Some("dump") => in_tree = true,
                Some(line) if line.starts_with("picture ") => {
                    let picture = std::fs::read(self.picture(found.len() - 1)).ok();
                    let picture = picture.and_then(|file| png::decode(&file).ok());
                    if let Some(step) = found.last_mut() {
                        step.picture = picture;
                    }
                }
                Some(line) => {
                    in_tree = false;
                    found.push(Step {
                        line: line.to_owned(),
                        ..Step::default()
                    });
                }
                None => match found.last_mut() {
                    Some(step) if in_tree => {
                        step.tree.push_str(line);
                        step.tree.push('\n');
                    }
                    Some(step) => step.printed.push(line.to_owned()),
                    None => {}
                },
            }
        }
        // `stopped: list.index: the message, at file.mos:12 in turn 3`
        if found.is_empty() {
            // It didn't get as far as the first line.
            found.extend(steps.first().map(|step| Step {
                line: step.line.clone(),
                ..Step::default()
            }));
        }
        let stop = errors
            .lines()
            .find_map(|line| line.strip_prefix("stopped: "));
        if let (Some(stop), Some(last)) = (stop, found.last_mut()) {
            last.stopped = Some(without_place(stop).to_owned());
            last.tree.clear();
            return Ok((found, String::new()));
        }
        let end = if done.status.success() && errors.is_empty() {
            String::new()
        } else {
            let first: Vec<&str> = errors.lines().take(12).collect();
            format!("{}\n{}", done.status, first.join("\n"))
        };
        Ok((found, end))
    }
}
