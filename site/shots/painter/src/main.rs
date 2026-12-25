//! Takes pictures of Mosaic programs, without a screen or a browser.
//!
//! A program is loaded and checked as `mosaic check` does it, runs in the interpreter, and its window is painted by the same code that paints
//! windows on a desktop. What surrounds it is always the same: files in memory, no network, a clock that starts at a fixed moment, and motion
//! that takes no time. So the same command gives the same picture, today and next year.
//!
//! ```text
//! painter PROGRAM out.png [WIDTH HEIGHT|fit [SCALE]] [flags]
//! ```
//!
//! `PROGRAM` is a `.mos` file or a folder with a `mosaic.toml`. A file in a package brings all of its package. Without a size, the window is as
//! large as the `app` says; `fit` makes it as high as what is in it.
//!
//! | What to show | |
//! | --- | --- |
//! | `--at /notes/7` | the address where the app starts, `/` without it |
//! | `--window Name` | another window of the app than the first one |
//! | `--view 'Card(title: "Hello")'` | these views in place of the window. They know the names in the file, or in the file with the `app` |
//! | `--steps 'click button:Add; type Milk'` | what a person does before the picture: see [`steps`]. `--steps @file` reads them from a file |
//!
//! | What surrounds it | |
//! | --- | --- |
//! | `--fake fakes.mos` | services in place of those of the app or the library: each one that the file exports, or those that an `app` in it provides |
//! | `--files folder` | the files that the program finds |
//! | `--now 2026-12-24T09:30:00Z` | when it starts; this moment is the usual one |
//! | `--platform terminal` | what `system.platform()` says, `web` without it |
//! | `--library folder` | the standard library in this folder, in place of the one that was there when this tool was built |
//!
//! | How it looks | |
//! | --- | --- |
//! | `--dark`, `--rtl`, `--less-motion` | what the person prefers |
//! | `--theme Name` | another theme than that of the app |
//! | `--terminal` | as a terminal shows it: everything in cells of 8 by 16 px. Apps that are only for terminals always look like this |
//! | `--transparent` | nothing behind the views |
//! | `--widths 320,480,640` | a picture for each width, `out-320.png` and so on |
//!
//! | What else to give | |
//! | --- | --- |
//! | `--boxes out.json` | where everything is |
//! | `--list` | what is there, by role and label, as steps name it |
//! | `--tree`, `--problems` | the tree of nodes, and what people would have trouble with |
//! | `--no-png` | no picture |
//! | `--verbose` | warnings of the checker, everything that this tool adds to the program, and the lowered program |
//!
//! `--hover T`, `--press T`, `--click T` and `--focus` are short for steps.

mod load;
mod run;
mod source;
mod steps;
mod templates;
mod terminal;
mod themes;

use std::path::{Path, PathBuf};
use std::rc::Rc;

use mosaic_base::json::Json;
use mosaic_base::obj;
use mosaic_interp::Look;

use crate::load::Wanted;
use crate::run::{Around, Frame, Window};
use crate::steps::{Hands, Step};

/// Everything here fails with a message for people.
pub type Result<T> = std::result::Result<T, String>;

/// A failure with this message.
pub fn wrong<T>(message: impl Into<String>) -> Result<T> {
    Err(message.into())
}

/// How high a window is while `fit` looks for the end of what is in it, in pixels.
const TALLEST: f32 = 4096.0;
/// Flags that something follows.
const WITH_VALUE: [&str; 16] = [
    "--at",
    "--window",
    "--view",
    "--steps",
    "--fake",
    "--files",
    "--now",
    "--platform",
    "--library",
    "--theme",
    "--widths",
    "--boxes",
    "--hover",
    "--press",
    "--click",
    "--scale",
];
/// Flags that stand alone.
const ALONE: [&str; 11] = [
    "--dark",
    "--rtl",
    "--less-motion",
    "--terminal",
    "--transparent",
    "--list",
    "--tree",
    "--problems",
    "--no-png",
    "--verbose",
    "--focus",
];

/// What stands behind the name of this program.
struct Args {
    plain: Vec<String>,
    flags: Vec<(String, String)>,
}

impl Args {
    fn read(mut args: impl Iterator<Item = String>) -> Result<Self> {
        let (mut plain, mut flags) = (Vec::new(), Vec::new());
        while let Some(arg) = args.next() {
            if WITH_VALUE.contains(&arg.as_str()) {
                let Some(value) = args.next() else {
                    return wrong(format!("something has to follow {arg}"));
                };
                flags.push((arg, value));
            } else if ALONE.contains(&arg.as_str()) {
                flags.push((arg, String::new()));
            } else if arg.starts_with("--") {
                return wrong(format!(
                    "there is no {arg}. There are {} and {}",
                    WITH_VALUE.join(", "),
                    ALONE.join(", ")
                ));
            } else {
                plain.push(arg);
            }
        }
        Ok(Self { plain, flags })
    }

    fn has(&self, name: &str) -> bool {
        self.flags.iter().any(|(flag, _)| flag == name)
    }

    fn get(&self, name: &str) -> Option<&str> {
        self.flags
            .iter()
            .find(|(flag, _)| flag == name)
            .map(|(_, value)| value.as_str())
    }

    fn text(&self, name: &str) -> Option<String> {
        self.get(name).map(str::to_owned)
    }

    /// The steps of all flags, in their order.
    fn steps(&self) -> Result<Vec<Step>> {
        let mut all = Vec::new();
        for (flag, value) in &self.flags {
            match flag.as_str() {
                "--steps" => match value.strip_prefix('@') {
                    Some(path) => all.extend(Step::all(&read(Path::new(path))?)?),
                    None => all.extend(Step::all(value)?),
                },
                "--hover" | "--press" | "--click" => {
                    all.push(Step::one(&format!("{} {value}", &flag[2..]))?)
                }
                "--focus" => all.push(Step::one("key Tab")?),
                _ => {}
            }
        }
        Ok(all)
    }
}

fn read(path: &Path) -> Result<String> {
    std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))
}

/// `out.png` with something more in its name.
fn with_end(path: &Path, end: &str) -> PathBuf {
    let stem = path
        .file_stem()
        .map_or_else(String::new, |stem| stem.to_string_lossy().into_owned());
    path.with_file_name(format!("{stem}{end}.png"))
}

/// Does the steps. Pictures on the way go where `place` says.
pub fn act(window: &mut Window, steps: &[Step], place: &dyn Fn(&str) -> PathBuf) -> Result<()> {
    let mut hands = Hands::new();
    for step in steps {
        match step {
            Step::Shot(name) => window.save(&place(name))?,
            Step::List => print!("{}", window.list()),
            _ => hands.act(window, step)?,
        }
    }
    Ok(())
}

fn paint(args: &Args) -> Result<()> {
    let [program, rest @ ..] = &args.plain[..] else {
        return wrong(
            "say which program to show: painter PROGRAM out.png [WIDTH HEIGHT|fit [SCALE]]",
        );
    };
    let has_picture = !args.has("--no-png");
    let (out, rest) = match rest {
        [out, rest @ ..] => (PathBuf::from(out), rest),
        [] if has_picture => return wrong("say where the picture goes, or --no-png"),
        [] => (PathBuf::from("out.png"), rest),
    };
    let number = |text: &String| {
        text.parse::<f32>()
            .map_err(|_| format!("{text} isn't a number"))
    };
    let wanted = Wanted {
        path: program.into(),
        library: args.get("--library").map(PathBuf::from),
        view: args.text("--view"),
        window: args.text("--window"),
        theme: args.text("--theme"),
        at: args.text("--at"),
        fakes: args.get("--fake").map(PathBuf::from),
        verbose: args.has("--verbose"),
    };
    let steps = args.steps()?;
    let loaded = load::load(&wanted)?;
    let program_of = Rc::new(loaded.program);
    let is_terminal = args.has("--terminal") || loaded.is_for_terminals;
    let fits = rest.get(1).is_some_and(|text| text == "fit");
    let width = rest
        .first()
        .map(number)
        .transpose()?
        .or(loaded.size.0)
        .unwrap_or(1280.0);
    let height = rest
        .get(1)
        .filter(|_| !fits)
        .map(number)
        .transpose()?
        .or(loaded.size.1)
        .unwrap_or(800.0);
    let scale = rest
        .get(2)
        .map(number)
        .transpose()?
        .or(args.text("--scale").as_ref().map(number).transpose()?)
        .unwrap_or(1.0);
    let look = Look {
        dark: args.has("--dark"),
        reduced_motion: args.has("--less-motion"),
        rtl: args.has("--rtl"),
    };
    let around = Around {
        now: args.get("--now").map_or(Ok(run::USUAL_NOW), run::moment)?,
        platform: args
            .text("--platform")
            .unwrap_or_else(|| if is_terminal { "terminal" } else { "web" }.to_owned()),
        files: args
            .get("--files")
            .map_or(Ok(Vec::new()), |folder| run::files_in(Path::new(folder)))?,
    };
    let widths: Vec<f32> = match args.get("--widths") {
        Some(widths) => widths
            .split(',')
            .map(|width| number(&width.trim().to_owned()))
            .collect::<Result<_>>()?,
        None => vec![width],
    };
    let mut views = Vec::new();
    for &width in &widths {
        let end = if widths.len() > 1 {
            format!("-{width}")
        } else {
            String::new()
        };
        let frame = Frame {
            width,
            height: if fits { TALLEST } else { height },
            scale,
            look,
            is_transparent: args.has("--transparent"),
            is_terminal,
        };
        let mut window = Window::open(&program_of, frame, &around)?;
        if fits {
            let bottom = window.bottom().ceil();
            if bottom < TALLEST {
                window.resize(width, bottom.max(1.0));
            } else {
                eprintln!(
                    "note: this fills any height, so `fit` says nothing about it, and the picture is {height} px high"
                );
                window.resize(width, height);
            }
        }
        act(&mut window, &steps, &|name| {
            with_end(&out.with_file_name(name), &end)
        })?;
        if args.has("--tree") {
            println!("{}", window.session.tree());
        }
        if args.has("--list") {
            print!("{}", window.list());
        }
        if args.has("--problems") {
            println!(
                "{}",
                mosaic_scene::Problem::list(&window.session.problems(false))
            );
        }
        let place = with_end(&out, &end);
        if has_picture {
            window.save(&place)?;
        }
        if args.has("--boxes") {
            views.push(obj! {
                "width" => window.size().width,
                "height" => window.size().height,
                "png" => has_picture.then(|| place.display().to_string()),
                "boxes" => run::boxes(window.scene()),
            });
        }
    }
    if let Some(path) = args.get("--boxes") {
        let all = obj! { "program" => program.as_str(), "dark" => look.dark, "scale" => scale, "views" => Json::Arr(views) };
        std::fs::write(path, all.pretty()).map_err(|e| format!("{path}: {e}"))?;
    }
    Ok(())
}

fn main() {
    if let Err(message) = Args::read(std::env::args().skip(1)).and_then(|args| paint(&args)) {
        eprintln!("painter: {message}");
        std::process::exit(1);
    }
}
