//! `mosaic run --target web`: a page in a browser that follows the source.
//!
//! - [`server`] gives it to the browser.
//! - `client.js` is what the page has in addition: it takes new versions, and shows what is wrong.

mod server;

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use mosaic_base::Diagnostic;

use self::server::Server;
use crate::answer::{Answer, Failure};
use crate::build::{self, Options};
use crate::files::describe;
use crate::report;
use crate::style::Style;
use crate::watch::Watcher;
use crate::workspace::Workspace;

/// What happens to a page while somebody writes its program.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Turn {
    /// It can be opened at this address.
    Open(String),
    /// There is a new version, after this time.
    New(Duration),
    /// The source was changed, and the page is the same.
    Same,
    /// The newest source can't be built, for this reason. The version before stays.
    Wrong(String),
}

/// Runs a program as a page, until the tool is ended. `tell` hears what happens.
///
/// # Errors
/// When there is no port, or when the program isn't made for pages.
pub fn in_browser(
    mut workspace: Workspace,
    port: Option<u16>,
    style: Style,
    mut tell: impl FnMut(Turn),
) -> Result<std::convert::Infallible, Failure> {
    let server = Server::start(port).map_err(|error| {
        let at = port.map_or_else(String::new, |port| format!(" at port {port}"));
        Failure::tool(format!(
            "no page can be given to browsers{at}: {}",
            describe(&error)
        ))
    })?;
    let options = Options {
        target: Some("web".to_owned()),
        develop: true,
        keeps_state: true,
        ..Options::default()
    };
    let mut assets: Vec<PathBuf> = Vec::new();
    let mut make = |workspace: &Workspace, assets: &mut Vec<PathBuf>, is_first: bool| {
        let begun = Instant::now();
        let work = || build::page(workspace, &options, assets);
        // A mistake of the compiler ends this version, and not the work of somebody.
        let made = catch_unwind(AssertUnwindSafe(work)).unwrap_or_else(|_| {
            Err(Failure::tool(
                "mosaic itself is broken, and this version can't be built",
            ))
        });
        let wrong = match made {
            Ok(Ok(files)) => {
                let is_new = server.give(files);
                if !is_first {
                    tell(if is_new {
                        Turn::New(begun.elapsed())
                    } else {
                        Turn::Same
                    });
                }
                None
            }
            Ok(Err(found)) => Some(found),
            Err(failure) if is_first => return Err(failure),
            Err(failure) => {
                server.complain(failure.text(Style::default()));
                tell(Turn::Wrong(failure.text(style)));
                None
            }
        };
        if let Some(found) = wrong {
            server.complain(text(workspace, &found, Style::default()));
            tell(Turn::Wrong(text(workspace, &found, style)));
        }
        if is_first {
            tell(Turn::Open(server.address()));
        }
        Ok(())
    };
    let places = |workspace: &Workspace, assets: &[PathBuf]| {
        let mut places = workspace.watched();
        places.extend_from_slice(assets);
        places
    };
    let mut watcher = Watcher::for_sources(workspace.watched());
    make(&workspace, &mut assets, true)?;
    loop {
        watcher.set_places(places(&workspace, &assets));
        let changed = watcher.wait(None, &|| true);
        // The package can be gone for a moment, as when somebody goes to another commit.
        let has_changed = workspace.refresh().unwrap_or(false);
        if has_changed || changed.iter().any(|place| assets.contains(place)) {
            make(&workspace, &mut assets, false)?;
        }
    }
}

fn text(workspace: &Workspace, found: &[Diagnostic], style: Style) -> String {
    let sources = workspace.sources();
    let all = found
        .iter()
        .map(|found| report::text(sources, found, style));
    all.collect::<Vec<_>>().join("\n")
}
