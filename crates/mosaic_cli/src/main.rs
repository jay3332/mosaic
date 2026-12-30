//! The `mosaic` program: the commands of [`mosaic_tools`] for the terminal.

#![forbid(unsafe_code)]

mod arguments;
mod commands;
mod complete;
mod help;
mod output;
mod progress;

use std::cell::RefCell;
use std::ffi::OsString;
use std::io::Write;
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::{env, io, panic, process, thread};

use mosaic_tools::{Answer, Color, Exit, Failure};

use arguments::{Call, Command};
use commands::{COMMANDS, HIDDEN};
use output::Output;

/// Room for programs that are nested as deeply as the parser allows. Systems give a main thread between 1 and 8 MB.
const STACK: usize = 128 << 20;

/// Whether failures are for programs.
static JSON: AtomicBool = AtomicBool::new(false);

/// Something to do for another thread.
type Job = Box<dyn FnOnce() + Send>;

thread_local! {
    /// The way from the thread with the command to the main thread, which waits meanwhile.
    static MAIN: RefCell<Option<Sender<Job>>> = const { RefCell::new(None) };
}

/// Does something on the main thread, the only one that can have windows on some systems, and gives what comes of it.
pub fn on_main_thread<R: Send + 'static>(job: impl FnOnce() -> R + Send + 'static) -> R {
    let main = MAIN.with_borrow(Clone::clone);
    let main = main.expect("only the thread with the command asks for this");
    let (sender, answer) = channel();
    let job = move || drop(sender.send(job()));
    main.send(Box::new(job))
        .expect("the main thread waits until the command has ended");
    // A panic ends the whole program before this could wait in vain.
    answer
        .recv()
        .expect("the main thread does what it is given")
}

fn main() -> ExitCode {
    panic::set_hook(Box::new(broken));
    let words: Vec<OsString> = env::args_os().skip(1).collect();
    let (sender, jobs) = channel::<Job>();
    let worker = thread::Builder::new()
        .name("mosaic".into())
        .stack_size(STACK)
        .spawn(move || {
            MAIN.set(Some(sender));
            run(words)
        });
    // Until the other thread has ended.
    jobs.iter().for_each(|job| job());
    let exit = match worker {
        Ok(worker) => worker.join().unwrap_or(Exit::Failure),
        Err(_) => {
            Output::new(false, Color::Auto).failure(&Failure::tool("the system gives no memory"))
        }
    };
    ExitCode::from(exit.code())
}

fn run(words: Vec<OsString>) -> Exit {
    // This has to be known before anything can be wrong with the rest.
    let json = words
        .iter()
        .take_while(|word| *word != "--")
        .any(|word| word == "--json");
    JSON.store(json, Ordering::Relaxed);
    if let Some((first, words)) = words.split_first()
        && first == complete::COMMAND
    {
        let mut output = Output::new(false, Color::Never);
        return finish(complete::complete(words, &mut output), &mut output);
    }
    // What only those need who look after a list of packages stands in no help.
    let is_hidden = |command: &Command| words.first().is_some_and(|word| word == command.name);
    let commands = if HIDDEN.iter().any(is_hidden) {
        HIDDEN
    } else {
        COMMANDS
    };
    match Call::read(commands, words) {
        Ok(call) => {
            let mut output = Output::new(call.json, call.color);
            output.quiet = call.quiet;
            let result = answer(&call, &mut output);
            finish(result.map_err(without_folder), &mut output)
        }
        Err(failure) => Output::new(json, Color::Auto).failure(&failure),
    }
}

fn answer(call: &Call, output: &mut Output) -> Result<Exit, Failure> {
    if call.version {
        return output.answer(&help::Version);
    }
    match call.command {
        Some(command) if call.help => output.answer(&help::Usage(command)),
        Some(command) => (command.run)(call, output),
        None => output.answer(&help::Overview(COMMANDS)),
    }
}

/// When somebody has taken the current folder away, everything that looks for it fails with a reason of its own, and only this
/// one helps.
fn without_folder(failure: Failure) -> Failure {
    match env::current_dir() {
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            Failure::tool("the folder where you are isn't there any more")
                .hint("Go to one that is there, for example with `cd ..`.")
        }
        _ => failure,
    }
}

fn finish(result: Result<Exit, Failure>, output: &mut Output) -> Exit {
    result.unwrap_or_else(|failure| output.failure(&failure))
}

/// What to say when this program has a mistake. Nobody who uses it can do something with a list of functions.
fn broken(problem: &panic::PanicHookInfo) {
    // Whoever runs tests catches this, and says it of the one test. The others go on.
    if thread::current().name() == Some(mosaic_tools::test::THREADS) {
        return;
    }
    progress::clear();
    let what = problem.payload();
    let what = match (what.downcast_ref::<&str>(), what.downcast_ref::<String>()) {
        (Some(text), _) => *text,
        (_, Some(text)) => text,
        _ => "something unknown",
    };
    let place = problem
        .location()
        .map_or(String::new(), |l| format!(" ({}:{})", l.file(), l.line()));
    let failure = Failure::tool(format!("mosaic itself is broken: {what}{place}"))
        .hint("This isn't the fault of your program. Please report it, with the command and the program if you can:")
        .hint(concat!(env!("CARGO_PKG_REPOSITORY"), "/issues"));
    let _ = if JSON.load(Ordering::Relaxed) {
        writeln!(io::stdout(), "{}", failure.json())
    } else {
        write!(io::stderr(), "{}", failure.text(Default::default()))
    };
    if env::var_os("RUST_BACKTRACE").is_some() {
        eprintln!("{}", std::backtrace::Backtrace::force_capture());
    }
    process::exit(Exit::Failure.code().into());
}
