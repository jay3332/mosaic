//! `mosaic-preview` shows a program in a window, run by the interpreter, and loads it again whenever a file is saved.
//!
//! [`source`] makes programs from files on a thread of its own. [`preview`] runs one, [`world`] is the computer around it, and [`window`]
//! connects both to the screen. Without a window, `--picture` uses everything but the last.

mod http;
mod preview;
mod source;
mod window;
mod world;

#[path = "../../mosaic_rt/src/fonts.rs"]
mod fonts;
/// What mosaic_rt has for the same purpose. It is a library for finished programs, which gives it to nobody else.
#[path = "../../mosaic_rt/src/front/keys.rs"]
mod keys;

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::rc::Rc;

use mosaic_interp::Look;
use mosaic_scene::Size;

use preview::{Around, Preview};
use window::Window;
use world::World;

const HELP: &str = "\
Shows a Mosaic program in a window, and loads it again whenever a file is saved.

Usage: mosaic-preview [options] [path]

The path is a file or the folder of a package. Without it, that is the current folder.

  --component <name>    Shows this component, and not the `app`, `Main`, `App` or the first one
  --size <w>x<h>        The size of the window, such as 800x600
  --picture <file.png>  Writes a picture without opening a window, and ends
  --dark                With --picture: dark colors
";

/// What somebody wants.
#[derive(Debug, Default, PartialEq)]
struct Call {
    path: Option<PathBuf>,
    component: Option<String>,
    size: Option<Size>,
    picture: Option<PathBuf>,
    dark: bool,
    help: bool,
}

impl Call {
    fn read(mut words: impl Iterator<Item = String>) -> Result<Self, String> {
        let mut call = Self::default();
        while let Some(word) = words.next() {
            let mut value = || words.next().ok_or(format!("`{word}` needs a value"));
            match word.as_str() {
                "--component" => call.component = Some(value()?),
                "--size" => call.size = Some(size(&value()?)?),
                "--picture" => call.picture = Some(value()?.into()),
                "--dark" => call.dark = true,
                "--help" | "-h" => call.help = true,
                option if option.starts_with('-') => {
                    return Err(format!("there is no option `{option}`"));
                }
                _ if call.path.is_some() => return Err("only one path is possible".to_owned()),
                path => call.path = Some(path.into()),
            }
        }
        Ok(call)
    }
}

fn size(text: &str) -> Result<Size, String> {
    let side = |side: &str| side.parse().ok().filter(|n| (1..=16_384).contains(n));
    let sides = text.split_once('x');
    let sides = sides.and_then(|(w, h)| Some((side(w)?, side(h)?)));
    let (width, height): (u16, u16) =
        sides.ok_or(format!("`{text}` isn't a size such as 800x600"))?;
    Ok(Size::new(width.into(), height.into()))
}

/// Tells whoever started the preview something.
fn say(text: &str) {
    // Nobody may be there to read it.
    let _ = io::stderr().write_all(text.as_bytes());
}

fn main() -> ExitCode {
    let call = match Call::read(std::env::args().skip(1)) {
        Ok(call) => call,
        Err(why) => {
            say(&format!("error: {why}\n\n{HELP}"));
            return ExitCode::from(2);
        }
    };
    if call.help {
        let _ = io::stdout().write_all(HELP.as_bytes());
        return ExitCode::SUCCESS;
    }
    let path = call.path.clone().unwrap_or_else(|| ".".into());
    let result = match &call.picture {
        Some(file) => picture(&call, path, file),
        None => show(&call, path),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            say(&why);
            ExitCode::FAILURE
        }
    }
}

fn show(call: &Call, path: PathBuf) -> Result<(), String> {
    let data = world::data_folder(&path);
    let (programs, bell) = source::load(path, call.component.clone(), true);
    // A window needs something to show. Until there is something, all that is wrong is printed.
    let Ok(first) = programs.recv() else {
        return Err(String::new());
    };
    let around = around(call, false);
    let window = Window::new(first, programs, bell, around, data);
    window.run().map_err(|why| format!("error: {why}\n"))
}

/// Everything that happens in the first second is in the picture.
fn picture(call: &Call, path: PathBuf, file: &Path) -> Result<(), String> {
    const TIME: f64 = 1000.0;
    let (programs, bell) = source::load(path, call.component.clone(), false);
    let program = programs.recv().map_err(|_| String::new())?;
    let around = around(call, true);
    let language = around.language.clone();
    let world = Rc::new(move || World::new(language.clone(), None, bell.clone()));
    let mut preview =
        Preview::start(program, around, world, 0.0).map_err(|wrong| format!("error: {wrong}\n"))?;
    preview.advance(TIME);
    let bytes = mosaic_paint::png::encode(&preview.picture());
    std::fs::write(file, bytes).map_err(|why| format!("error: {}: {why}\n", file.display()))?;
    match preview.has_stopped() {
        true => Err(String::new()),
        false => Ok(()),
    }
}

/// What is around the program where no window says something else.
fn around(call: &Call, still: bool) -> Around {
    Around {
        look: Look {
            dark: call.dark,
            ..Look::default()
        },
        language: "en-US".to_owned(),
        size: call.size,
        still,
    }
}
