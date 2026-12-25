//! A program as a page that follows its files, for browsers on this computer. The generator for the web makes it, as `mosaic build` does.

use std::path::Path;

use mosaic_base::obj;
use mosaic_tools::run::{Turn, in_browser};
use mosaic_tools::stage::{Subject, Surroundings};
use mosaic_tools::{Exit, Failure, Style, Workspace};

use crate::{Run, tell};

pub fn run(run: &Run, workspace: Workspace, subject: &Subject) -> Result<Exit, Failure> {
    // A file with one component is a whole program too.
    let is_part = |what: &String| !Path::new(what).exists();
    if matches!(subject, Subject::App(Some(_))) || run.what.as_ref().is_some_and(is_part) {
        let only = "a page shows the whole program from where it starts";
        return Err(Failure::usage(only)
            .hint("Without `--target web`, a component or an address opens in a window."));
    }
    if run.around != Surroundings::default() || run.dark.is_some() || run.language.is_some() {
        let own = "the browser decides on the size, the colors and the language of a page";
        return Err(Failure::usage(own).hint("Its tools for developers can change all of them."));
    }
    let mut style = Style::default();
    if !run.json {
        style = Style::for_stderr(run.color);
    }
    let tell = |turn| match turn {
        Turn::Open(address) => {
            let fields = obj! { "target" => "web", "address" => address.as_str() };
            tell::event("shown", fields, |style| {
                let hint = "It follows your changes. Ctrl+C ends it.";
                format!("{} {address}\n{}\n", style.good("Open"), style.dim(hint))
            });
        }
        Turn::New(time) => {
            let ms = (time.as_secs_f64() * 1000.0).round();
            tell::event("loaded", obj! { "ms" => ms }, |style| {
                format!("{} in {:.2} s\n", style.good("Changed"), time.as_secs_f64())
            });
        }
        Turn::Same => {}
        Turn::Wrong(text) => tell::event("problems", obj! { "text" => text.as_str() }, |_| {
            text.clone()
        }),
    };
    match in_browser(workspace, run.port, style, tell)? {}
}
