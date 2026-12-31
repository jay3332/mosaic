//! Comparing the parts of Mosaic with each other, and with what this crate knows about its
//! programs.
//!
//! A part that runs programs is a [`Backend`]: one function, that gets a [`Job`] and gives an
//! [`Outcome`].

#[cfg(any(feature = "js", feature = "c"))]
mod apart;
#[cfg(any(feature = "js", feature = "c"))]
mod batch;
#[cfg(feature = "c")]
pub mod c;
#[cfg(feature = "check")]
pub mod check;
#[cfg(feature = "interp")]
pub mod corpus;
#[cfg(feature = "interp")]
pub mod interp;
#[cfg(feature = "js")]
pub mod js;
#[cfg(feature = "check")]
pub mod levels;
#[cfg(feature = "check")]
pub mod mistakes;
#[cfg(all(feature = "c", feature = "interp"))]
pub mod native;
pub mod outside;
#[cfg(feature = "js")]
pub mod page;
pub mod parts;
pub mod process;
pub mod report;
pub mod script;
#[cfg(feature = "syntax")]
pub mod syntax;
#[cfg(feature = "interp")]
mod window;

use std::fmt;

use crate::machine::End;
use crate::make::Case;
use crate::ui::Action;

/// A program to run, and what to do with it.
#[derive(Clone, Debug)]
pub struct Job {
    /// The text of the only file. Its last item is a `test` that does what `script` says and prints
    /// with `print`.
    pub source: String,
    /// The name of the component that the test shows. It has no properties.
    pub app: String,
    /// The function without parameters that does everything, if the program has no interface.
    /// Calling it does what the test does, so a backend that doesn't show components yet can run
    /// these programs too.
    pub main: Option<String>,
    /// The same steps as data, for backends that can't run tests.
    pub script: Vec<Action>,
}

impl Job {
    /// The job of running a program.
    pub fn new(case: &Case) -> Self {
        let name = |id| case.program.name(id).to_string();
        let app = name(case.program.parts[case.app].name);
        let main = case.main.map(|func| name(case.program.funcs[func].name));
        Self {
            source: case.source(),
            app,
            main,
            script: case.script.clone(),
        }
    }

    /// The job of calling the function that does everything, for backends that call functions by
    /// themselves. The program has no test, because then every function stays as it is written.
    /// `None` if the program has an interface.
    pub fn of_main(case: &Case) -> Option<Self> {
        case.main?;
        Some(Self {
            source: crate::print::program(&case.program),
            script: Vec::new(),
            ..Self::new(case)
        })
    }

    /// The job of running a program that somebody wrote: its only test, or its function `main`, or
    /// its component `App`.
    pub fn of_file(source: String) -> Self {
        let has_main = source
            .lines()
            .any(|line| line.starts_with("func main(") || line.starts_with("async func main("));
        Self {
            app: "App".to_string(),
            main: has_main.then(|| "main".to_string()),
            script: script::script(&source).unwrap_or_default(),
            source,
        }
    }
}

/// How a run ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ending {
    /// The test came to its end.
    Fine,
    /// The program stopped, with the code of appendix E, or the test failed.
    Stop(String),
    /// It took more time or memory than this backend gives. That is compared with nothing.
    TooLong,
    /// The backend itself failed, with a reason for people. It never should.
    Broken(String),
}

impl fmt::Display for Ending {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Fine => f.write_str("came to its end"),
            Self::Stop(code) => write!(f, "stopped with {code}"),
            Self::TooLong => f.write_str("took too long"),
            Self::Broken(why) => write!(f, "broke: {why}"),
        }
    }
}

/// What a program did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outcome {
    /// Every text that was given to `print`, in order. One text can have line breaks.
    pub lines: Vec<String>,
    /// What was on the screen after the start and after every step, as text, if the backend can
    /// give that. All backends that do give the same: [`tree`] describes it.
    pub trees: Vec<String>,
    /// How it ended.
    pub end: Ending,
}

impl Outcome {
    /// Takes what a test has said about the screen out of what the program has printed: see [`Watch`](crate::make::Watch).
    fn with_seen_apart(mut self) -> Self {
        let is_seen = |line: &String| line.starts_with(crate::print::SEEN);
        self.trees
            .extend(self.lines.extract_if(.., |line| is_seen(line)));
        self
    }

    /// The same without what was on the screen.
    #[cfg(feature = "interp")]
    fn without_trees(&self) -> Self {
        Self {
            trees: Vec::new(),
            ..self.clone()
        }
    }
}

/// A number for all pixels of a picture that a test has compared, as one of the [`Outcome::trees`].
#[cfg(feature = "interp")]
fn all_pixels(name: &str, picture: &mosaic_paint::Pixmap) -> String {
    let start = u64::from(picture.width()) << 32 | u64::from(picture.height());
    let mixed = picture.pixels().iter().fold(start, |all, pixel| {
        // As in FNV, but with a whole pixel at a time.
        (all ^ u64::from(*pixel))
            .wrapping_mul(0x0000_0100_0000_01b3)
            .rotate_left(23)
    });
    format!("{}the pixels of {name}: {mixed:016x}", crate::print::SEEN)
}

/// Something that can run programs.
pub trait Backend {
    /// A short name, such as `interp` or `js`.
    fn name(&self) -> &str;

    /// Runs the test of a program. Calls don't have to be independent of each other: a backend may
    /// keep what it needs again.
    fn run(&mut self, job: &Job) -> Outcome;

    /// Whether it wants programs that are checked already, for [`run_checked`](Self::run_checked).
    /// Then it isn't asked about those that the checker refuses.
    #[cfg(feature = "check")]
    fn wants_checked(&self) -> bool {
        false
    }

    /// Runs programs that were checked together, which is quicker than one after the other for a
    /// backend that starts a compiler. Gives an outcome for each, or nothing for those that it
    /// can't run yet, such as those with an interface.
    #[cfg(feature = "check")]
    fn run_checked(&mut self, programs: &[(&Job, &check::Accepted)]) -> Vec<Option<Outcome>> {
        (programs.iter())
            .map(|(job, _)| Some(self.run(job)))
            .collect()
    }
}

/// The text of a tree, from its items: the depth, what a screen reader says, and the place on the
/// screen, rounded to whole pixels.
pub fn tree(items: impl IntoIterator<Item = (u32, String, [f64; 4])>) -> String {
    let mut out = String::new();
    for (depth, spoken, place) in items {
        for _ in 0..depth {
            out.push_str("  ");
        }
        let [x, y, width, height] = place.map(|n| n.round() + 0.0);
        out.push_str(&format!("{spoken} at {x},{y} {width}x{height}\n"));
    }
    out
}

/// Something that isn't as it should be.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    /// What was compared, and what kind of difference it is. The shrinker keeps this the same.
    pub kind: String,
    /// More about it, for people.
    pub detail: String,
}

impl Finding {
    pub(crate) fn new(kind: impl Into<String>, detail: impl Into<String>) -> Self {
        Self {
            kind: kind.into(),
            detail: detail.into(),
        }
    }
}

/// What this crate says that a program does.
pub fn expected(case: &Case) -> Option<Outcome> {
    let (lines, end) = case.expected.clone()?;
    let end = match end {
        End::Fine => Ending::Fine,
        End::Stop(code) => Ending::Stop(code.to_string()),
        End::Unknown => return None,
    };
    Some(Outcome {
        lines,
        trees: Vec::new(),
        end,
    })
}

/// What is found if a backend fails.
fn broken(name: &str, why: &str) -> Finding {
    // The parts of the program that the reason mentions change when the program is made smaller.
    let first = why.lines().next().unwrap_or_default();
    let words = first.split('`').step_by(2).collect::<Vec<_>>().join("`…`");
    let words: String = words
        .chars()
        .map(|c| if c.is_ascii_digit() { '0' } else { c })
        .collect();
    Finding::new(format!("{name}: broken: {words}"), why)
}

/// Whether a page may end in another way than the interpreter.
fn is_left_open(a: &Outcome, page: &Outcome) -> bool {
    match (&a.end, &page.end) {
        // Of two mistakes in what one picture shows, nobody says which comes first.
        (Ending::Stop(_), Ending::Stop(_)) if a.lines == page.lines => true,
        // The stand-in for a browser doesn't know what covers what.
        (Ending::Stop(code), _) => code == "test.gone" && page.lines.starts_with(&a.lines),
        _ => false,
    }
}

/// Compares what two parts say about the same program. `a` is the one that is right if they aren't
/// the same.
pub fn compare(a: &Outcome, name: &str, b: &Outcome) -> Result<(), Finding> {
    if let Ending::Broken(why) = &b.end {
        return Err(broken(name, why));
    }
    if a.end == Ending::TooLong || b.end == Ending::TooLong {
        return Ok(());
    }
    if name.starts_with("page") && is_left_open(a, b) {
        return Ok(());
    }
    let by_line;
    let a = if name.starts_with("native") {
        // It writes texts one after the other.
        let lines = a.lines.iter().flat_map(|text| text.split('\n'));
        by_line = Outcome {
            lines: lines.map(str::to_owned).collect(),
            ..a.clone()
        };
        &by_line
    } else {
        a
    };
    let count = a
        .lines
        .iter()
        .zip(&b.lines)
        .take_while(|(a, b)| a == b)
        .count();
    let line = |o: &Outcome| {
        o.lines
            .get(count)
            .map_or_else(|| format!("nothing: it {}", o.end), |l| format!("{l:?}"))
    };
    if count < a.lines.len() || count < b.lines.len() {
        // A backend that stops too early is another mistake than one that prints something else.
        let kind = match (a.lines.get(count), b.lines.get(count), &b.end) {
            (Some(_), None, Ending::Stop(code)) => format!("{name}: stops with {code}"),
            (None, _, _) if a.end != Ending::Fine => format!("{name}: doesn't stop with {}", a.end),
            _ => format!("{name}: prints something else"),
        };
        return Err(Finding::new(
            kind,
            format!(
                "line {}: expected {}\nbut {name} gave {}",
                count + 1,
                line(a),
                line(b)
            ),
        ));
    }
    if a.end != b.end {
        let kind = format!("{name}: {} instead of {}", b.end, a.end);
        return Err(Finding::new(
            kind,
            format!("expected that it {}, but in {name} it {}", a.end, b.end),
        ));
    }
    if !a.trees.is_empty() && !b.trees.is_empty() {
        if a.trees.len() != b.trees.len() {
            let detail = format!("{} trees instead of {}", b.trees.len(), a.trees.len());
            return Err(Finding::new(
                format!("{name}: other number of trees"),
                detail,
            ));
        }
        if let Some(i) = (0..a.trees.len()).find(|i| a.trees[*i] != b.trees[*i]) {
            let detail = format!(
                "after step {i}, expected\n{}but {name} gave\n{}",
                a.trees[i], b.trees[i]
            );
            return Err(Finding::new(
                format!("{name}: shows something else"),
                detail,
            ));
        }
    }
    Ok(())
}
