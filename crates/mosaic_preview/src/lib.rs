//! `mosaic run`: a program in a window or in a terminal, run by the interpreter, that changes when its files are saved.
//!
//! | Module | |
//! | --- | --- |
//! | [`source`] | Makes programs from files on a thread of its own, now and after each change, and says what is wrong |
//! | [`preview`] | Runs one: what a person does goes in, and what to paint, to ask the system and to wait for comes out |
//! | [`shown`] | The running program, with what is wrong lying over it |
//! | [`trouble`] | Mistakes, in words for what lies over the program |
//! | [`world`] | This computer, as programs see it |
//! | [`browser`] | Gives a page to browsers, made by the generator for the web |
//! | [`device`] | Shows a program as a small device does, with the C that runs there |
//! | [`live`] | Tools look at the program and use it, while a person does |
//! | [`window`], [`terminal`] | Connect that to `mosaic_shell` and to `mosaic_tui` |
//! | [`hidden`] | Runs a program that only tools see |
//! | [`line`] | Runs a program for the command line, once |
//! | [`interrupt`] | Ctrl+C in the terminal ends what is in a window |
//! | [`tell`] | Tells whoever started it what happens |

mod access;
mod browser;
mod device;
mod hidden;
mod interrupt;
mod line;
mod live;
mod messages;
mod preview;
mod prompt;
mod shown;
mod source;
mod tell;
mod terminal;
mod trouble;
mod window;
mod world;

#[path = "../../mosaic_rt/src/fonts.rs"]
mod fonts;
/// What mosaic_rt has for the same purpose. It is a library for finished programs, which gives it to nobody else.
#[path = "../../mosaic_rt/src/front/keys.rs"]
mod keys;
/// Both do the same with the streams of a program for the command line.
#[path = "../../mosaic_rt/src/streams.rs"]
mod streams;

use std::time::Instant;

use mosaic_base::obj;
use mosaic_interp::Look;
use mosaic_live::Hello;
use mosaic_tools::stage::{self, Subject, Surroundings};
use mosaic_tools::{Color, Exit, Failure, Workspace};

use source::Source;

/// Where a program runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// In a window of this computer.
    Native,
    /// In the terminal that the command was started from.
    Terminal,
    /// In a browser.
    Web,
    /// In a window, as the display of a small device shows it.
    Device,
}

impl Target {
    /// As they are written after `--target`.
    pub const NAMES: &'static [&'static str] = &["native", "web", "terminal", "device"];

    /// The one with this name.
    pub fn named(name: &str) -> Option<Self> {
        Some(match name {
            "native" => Self::Native,
            "web" => Self::Web,
            "terminal" => Self::Terminal,
            "device" => Self::Device,
            _ => return None,
        })
    }

    /// Its name.
    pub fn name(self) -> &'static str {
        match self {
            Self::Native => "native",
            Self::Web => "web",
            Self::Terminal => "terminal",
            Self::Device => "device",
        }
    }
}

/// What to run, and what is around it.
#[derive(Clone, Debug, Default)]
pub struct Run {
    /// The program, as [`stage::open`] takes it. Without it, the package around the current folder.
    pub what: Option<String>,
    /// Without it, what the program is made for and this computer has.
    pub target: Option<Target>,
    /// The port of a page. Without it, a free one.
    pub port: Option<u16>,
    /// What somebody has said about what is around it.
    pub around: Surroundings,
    /// Dark or light colors, whatever the system prefers.
    pub dark: Option<bool>,
    /// The language of the person, in place of that of the system.
    pub language: Option<String>,
    /// Tells what happens in lines of JSON.
    pub json: bool,
    /// Whether messages have colors.
    pub color: Color,
    /// Shows it to nobody but the tools that look at it, so it needs no display.
    pub is_hidden: bool,
    /// What a program for the command line gets.
    pub arguments: Vec<String>,
}

/// Runs a program until somebody closes it. This has to be called on the main thread, because some systems only have windows there.
///
/// # Errors
/// When there is nothing to run, or no place for it.
pub fn run(run: Run) -> Result<Exit, Failure> {
    let start = Instant::now();
    tell::begin(run.json, run.color);
    let (workspace, subject) = stage::open(run.what.as_deref())?;
    if matches!(subject, Subject::App(_)) && source::is_command(&workspace) {
        return in_line(run, workspace, subject, start);
    }
    if !run.arguments.is_empty() {
        let failure = Failure::usage(
            "this program takes no arguments, because it isn't for the command line",
        );
        return Err(failure.hint("One that does has `run = main` in its `app`."));
    }
    if run.is_hidden {
        if run.port.is_some() || run.target.is_some_and(|target| target != Target::Native) {
            let failure = Failure::usage("`--hidden` runs a program as it is in a window");
            return Err(failure.hint("Leave out `--target` and `--port`, or `--hidden`."));
        }
        let (show, source) = prepare(run, Target::Native, None, workspace, subject, start);
        return hidden::run(show, source);
    }
    let (target, why) = target(&run, &source::targets(&workspace))?;
    if target == Target::Web {
        return browser::run(&run, workspace, &subject);
    }
    if target == Target::Device && run.port.is_none() {
        return device::run(&run, workspace, &subject, start);
    }
    if run.port.is_some() {
        return Err(Failure::usage("`--port` is for pages").hint("Add `--target web`."));
    }
    if target == Target::Terminal {
        return in_terminal(run, why, workspace, subject, start);
    }
    let (show, source) = prepare(run.clone(), target, why, workspace, subject, start);
    match window::run(show, source) {
        Ok(ended) => ended,
        Err(_) if run.target.is_none() => {
            // `DISPLAY` can be left over from a display that is gone.
            let why = "The display here can't be reached, so it ran in the terminal.";
            let (workspace, subject) = stage::open(run.what.as_deref())?;
            in_terminal(run, Some(why), workspace, subject, start)
        }
        Err(failure) => Err(failure),
    }
}

/// Runs a program for the command line, which no window and no tool shows.
fn in_line(
    run: Run,
    workspace: Workspace,
    subject: Subject,
    start: Instant,
) -> Result<Exit, Failure> {
    let has_place = run.target.is_some_and(|target| target != Target::Native);
    if has_place || run.is_hidden || run.port.is_some() || run.json {
        let failure = Failure::usage(
            "a program for the command line runs right here, with nothing around it",
        );
        return Err(failure.hint("Leave out `--target`, `--port`, `--hidden` and `--json`. What is for the program stands after `--`."));
    }
    let (show, source) = prepare(run, Target::Native, None, workspace, subject, start);
    line::run(show, source)
}

fn in_terminal(
    run: Run,
    why: Option<&'static str>,
    workspace: Workspace,
    subject: Subject,
    start: Instant,
) -> Result<Exit, Failure> {
    if run.json {
        let picture =
            "in a terminal, standard output is for the picture of the program and not for JSON";
        return Err(
            Failure::usage(picture).hint("`mosaic tree --json` says what is on the screen.")
        );
    }
    let (show, source) = prepare(run, Target::Terminal, why, workspace, subject, start);
    terminal::run(show, source)
}

fn prepare(
    run: Run,
    target: Target,
    why: Option<&'static str>,
    workspace: Workspace,
    subject: Subject,
    start: Instant,
) -> (Show, Source) {
    let what = source::title(&workspace, &subject);
    let hello = Hello {
        target: match target {
            _ if run.is_hidden => "hidden",
            Target::Native => "window",
            Target::Terminal => "terminal",
            Target::Web => "page",
            Target::Device => "device",
        }
        .to_owned(),
        ..source::hello(&workspace, &subject)
    };
    let around = Surroundings {
        terminal: target == Target::Terminal,
        ..run.around.clone()
    };
    let source = Source {
        workspace,
        what: run.what.clone(),
        subject,
        around,
    };
    let show = Show {
        run,
        what,
        hello,
        why,
        start,
    };
    (show, source)
}

/// What both kinds of places need to show a program.
struct Show {
    run: Run,
    /// What is shown, for messages.
    what: String,
    /// Who the program is, for tools that look for it.
    hello: Hello,
    /// Why it isn't where somebody may expect it.
    why: Option<&'static str>,
    /// When the command began.
    start: Instant,
}

impl Show {
    /// The language of the person: what was asked for, or that of the system.
    fn language(&self, system: &str) -> String {
        let said = self.run.language.as_deref();
        said.unwrap_or(system).to_owned()
    }

    /// What the person prefers: what was asked for, or what the system says.
    fn look(&self, dark: bool, reduced_motion: bool, can_hover: bool, text_scale: f32) -> Look {
        Look {
            dark: self.run.dark.unwrap_or(dark),
            reduced_motion: reduced_motion || self.run.around.reduced_motion,
            // The language of the program that is shown decides.
            rtl: self.run.around.rtl,
            can_hover: can_hover && !self.run.around.touch,
            text_size: mosaic_abi::text_step(text_scale),
        }
    }

    /// The first picture is there. Tools call the program by this number.
    fn tell_shown(&self, number: Option<u32>) {
        let ms = self.start.elapsed().as_secs_f64() * 1000.0;
        let fields = obj! {
            "what" => self.what.as_str(),
            "target" => Target::Native.name(),
            "ms" => ms.round(),
            "number" => number,
        };
        tell::event("shown", fields, |style| {
            let what = style.bold(&self.what);
            let where_it_runs = match (self.why, self.run.is_hidden) {
                (Some(why), _) => why.to_owned(),
                (None, true) => format!("{what} runs, and nobody sees it but tools."),
                (None, false) => format!("{what} runs in a window."),
            };
            let end = match self.run.is_hidden {
                true => "Ctrl+C ends it.",
                false => "Ctrl+C or closing the window ends it.",
            };
            let look = number.map(|number| {
                format!(" `mosaic tree {number}` and `mosaic try {number}` look at it and use it.")
            });
            let hint = format!(
                "Save a change, and it shows at once. {end}{}",
                look.unwrap_or_default()
            );
            format!("{where_it_runs}\n{}\n", style.dim(&hint))
        });
    }

    /// There is nothing to show yet.
    fn tell_waiting(&self) {
        tell::event("waiting", obj! {}, |style| {
            let hint = "It starts as soon as this is corrected. Ctrl+C ends it.";
            format!("\n{}\n", style.dim(hint))
        });
    }
}

/// Where the program runs, and what to say about that.
fn target(run: &Run, made_for: &[String]) -> Result<(Target, Option<&'static str>), Failure> {
    let no_display = "There is no display here for a window, so it ran in the terminal.";
    match run.target {
        Some(Target::Native) if !window::is_possible() => {
            Err(Failure::usage("there is no display here for a window")
                .hint("With `--target terminal`, the program runs in this terminal."))
        }
        Some(target) => Ok((target, None)),
        None if made_for == ["terminal"] => Ok((Target::Terminal, None)),
        None if made_for == ["web"] => Ok((Target::Web, None)),
        None if !window::is_possible() => Ok((Target::Terminal, Some(no_display))),
        None => Ok((Target::Native, None)),
    }
}
