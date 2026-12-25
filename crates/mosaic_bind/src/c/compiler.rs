//! Runs the preprocessor of the C compiler, so that macros, folders and platforms are right by definition.

use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Output, Stdio};

use crate::options::COptions;
use crate::problem::{Place, Problem};

/// A C compiler.
#[derive(Clone, Debug)]
pub(super) struct Compiler {
    /// The program, and the arguments that always come first.
    words: Vec<String>,
    /// Whether it is the one of Visual Studio, whose arguments look like `/E`.
    is_msvc: bool,
}

impl Compiler {
    /// Finds a compiler, in the same order as `mosaic_c`. It isn't run before it is needed, so what isn't there is only
    /// found by [`preprocess`](Self::preprocess).
    fn candidates(options: &COptions) -> Vec<Self> {
        let named = |name: &str| {
            std::env::var(name)
                .ok()
                .map(|words| split(&words))
                .filter(|words| !words.is_empty())
        };
        let is_host = options.target.is_none();
        let mut all: Vec<Vec<String>> = Vec::new();
        if options.compiler.is_empty() {
            all.extend(named("MOSAIC_CC"));
            all.extend(named("CC").filter(|_| is_host));
            all.extend(["clang", "gcc", "cc"].map(split));
            if cfg!(windows) {
                all.push(split("cl"));
            }
        } else {
            all.push(options.compiler.clone());
        }
        let is_named = |words: &[String]| {
            words
                .iter()
                .any(|word| word.starts_with("--target") || word == "-target")
        };
        all.into_iter()
            .map(|mut words| {
                let name = program(&words[0]).to_owned();
                if let Some(target) = &options.target
                    && !is_named(&words)
                {
                    if name.contains("clang") {
                        words.push(format!("--target={target}"));
                    } else if matches!(name.as_str(), "gcc" | "cc") {
                        words[0] = format!("{target}-gcc");
                    }
                }
                Self {
                    words,
                    is_msvc: matches!(name.as_str(), "cl" | "clang-cl"),
                }
            })
            .collect()
    }

    /// The program and its arguments.
    #[cfg(test)]
    pub(super) fn words(&self) -> &[String] {
        &self.words
    }

    /// Gives what the preprocessor makes of a C file: lines of code, `# 12 "file.h"` for places, and all definitions of
    /// macros.
    pub(super) fn preprocess(&self, code: &str, options: &COptions) -> Result<String, Failure> {
        let output = self.run(code, options)?;
        if output.status.success() {
            return Ok(String::from_utf8_lossy(&output.stdout).into_owned());
        }
        Err(Failure::Refused(
            String::from_utf8_lossy(&output.stderr).into_owned(),
        ))
    }

    /// The same for a file that has macros in it which can't stand alone, such as one for `__has_attribute`. The compiler
    /// complains about them and goes on with the next line.
    pub(super) fn preprocess_macros(&self, code: &str, options: &COptions) -> String {
        let output = self.run(code, options);
        output.map_or(String::new(), |output| {
            String::from_utf8_lossy(&output.stdout).into_owned()
        })
    }

    fn run(&self, code: &str, options: &COptions) -> Result<Output, Failure> {
        let mut command = Command::new(&self.words[0]);
        command.args(&self.words[1..]).env("LC_ALL", "C");
        // `./tiny.h` is next to the module.
        if !options.folder.as_os_str().is_empty() {
            command.current_dir(&options.folder);
        }
        let output = if self.is_msvc {
            // It reads no standard input. `/d1PP` keeps the definitions of macros.
            let file = std::env::temp_dir().join(format!("mosaic-bind-{}.c", std::process::id()));
            std::fs::write(&file, code).map_err(|error| Failure::Run(error.to_string()))?;
            command.args(["/nologo", "/E", "/d1PP", "/TC"]);
            command.args(
                options
                    .include
                    .iter()
                    .map(|folder| format!("/I{}", absolute(folder))),
            );
            command.args(options.defines.iter().map(|define| format!("/D{define}")));
            // The file is somewhere else, so `"./tiny.h"` is looked for in this folder.
            command.arg("/I.").arg(&file);
            let output = command.output();
            _ = std::fs::remove_file(&file);
            output
        } else {
            command.args(["-E", "-dD", "-x", "c"]);
            command.args(
                options
                    .include
                    .iter()
                    .map(|folder| format!("-I{}", absolute(folder))),
            );
            command.args(options.defines.iter().map(|define| format!("-D{define}")));
            command.arg("-");
            with_input(&mut command, code)
        };
        output.map_err(|error| match error.kind() {
            std::io::ErrorKind::NotFound => Failure::Missing,
            _ => Failure::Run(error.to_string()),
        })
    }
}

/// Why there is no output.
#[derive(Clone, Debug)]
pub(super) enum Failure {
    /// The compiler isn't there.
    Missing,
    /// It can't be run.
    Run(String),
    /// It doesn't accept the code. What it says.
    Refused(String),
}

/// Preprocesses a file that includes the header, with the first compiler that is there.
pub(super) fn include(
    header: &str,
    code: &str,
    options: &COptions,
) -> Result<(Compiler, String), Problem> {
    let mut tried = Vec::new();
    for compiler in Compiler::candidates(options) {
        match compiler.preprocess(code, options) {
            Ok(text) => return Ok((compiler, text)),
            Err(Failure::Missing) => tried.push(format!("`{}`", compiler.words.join(" "))),
            Err(Failure::Run(message)) => {
                return Err(Problem::new(format!(
                    "`{}` can't be run: {message}",
                    compiler.words[0]
                )));
            }
            Err(Failure::Refused(message)) => return Err(refused(header, &message, options)),
        }
    }
    let problem = Problem::new(format!(
        "there is no C compiler. Looked for {}",
        tried.join(", ")
    ));
    Err(problem.hint("Reading a header needs one: `apt install gcc`, `xcode-select --install`, or Visual Studio's tools for C++."))
}

/// What the compiler says about the header.
fn refused(header: &str, message: &str, options: &COptions) -> Problem {
    // `zlib.h:34:10: fatal error: zconf.h: No such file or directory`, `zlib.h(34): fatal error C1083: …`
    let line = message
        .lines()
        .find(|line| line.contains("error"))
        .or_else(|| message.lines().next())
        .unwrap_or("")
        .trim();
    let missing = [
        "No such file or directory",
        "file not found",
        "Cannot open include file",
    ];
    let place = place(line, options);
    if missing.iter().any(|text| line.contains(text)) {
        let after = line.split("error").nth(1).unwrap_or(line);
        let name = after
            .split([' ', '\'', '"'])
            .map(|word| word.trim_matches(':'))
            .find(|word| word.contains('.'));
        let name = name.unwrap_or(header);
        let problem = Problem::new(format!("the header `{name}` isn't there"));
        if name != header {
            let problem = match place {
                Some(place) => problem.at(place),
                None => problem,
            };
            return problem.hint(format!(
                "`{header}` includes it. Say in which folder it is, with `--include`."
            ));
        }
        return problem
            .hint("Install the package of the library for developers, such as `libsqlite3-dev`, or say in which folder the header is, with `--include`.")
            .hint(format!("A header next to the module is written `./{}`.", name.trim_start_matches("./")));
    }
    let what = line.split_once("error: ").map_or(line, |(_, what)| what);
    let problem = Problem::new(format!("the C compiler doesn't accept `{header}`: {what}"));
    let problem = match place {
        Some(place) => problem.at(place),
        None => problem,
    };
    problem.hint("Some headers need others before them, or a macro that says which parts are wanted. Write a header of your own that does this and then includes this one, and take that.")
}

/// The place in `zlib.h:34:10: …`. Lines of the code that includes the header have none.
fn place(line: &str, options: &COptions) -> Option<Place> {
    let mut parts = line.splitn(4, ':');
    let (path, number, column) = (
        parts.next()?,
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
    );
    if path.starts_with('<') {
        return None;
    }
    let text = std::fs::read_to_string(options.folder.join(path)).unwrap_or_default();
    Some(Place {
        path: path.to_owned(),
        line: number,
        column,
        text: text
            .lines()
            .nth(number as usize - 1)
            .unwrap_or("")
            .to_owned(),
    })
}

/// Runs a command with a text as its input. It is written on a thread, because the command may write before it has read
/// everything.
fn with_input(command: &mut Command, text: &str) -> std::io::Result<Output> {
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let input = child.stdin.take();
    std::thread::scope(|scope| {
        // If the command ends early, it says why itself.
        scope.spawn(move || input.map(|mut input| input.write_all(text.as_bytes())));
        child.wait_with_output()
    })
}

/// A folder that stays the same in another current folder.
fn absolute(folder: &Path) -> String {
    std::path::absolute(folder)
        .unwrap_or_else(|_| folder.to_owned())
        .to_string_lossy()
        .into_owned()
}

fn split(words: &str) -> Vec<String> {
    words.split_whitespace().map(str::to_owned).collect()
}

/// `cl` for `C:\…\cl.exe`.
fn program(path: &str) -> &str {
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
    name.strip_suffix(".exe").unwrap_or(name)
}
