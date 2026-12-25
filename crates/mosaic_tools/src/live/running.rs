//! Programs that are running: which ones there are, and which one somebody means.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use mosaic_base::json::Json;
use mosaic_base::obj;
use mosaic_live::{Apps, Connection, Hello, Lost, Places, apps};
use mosaic_package::canonical;

use crate::answer::{Answer, Failure};
use crate::files::shown;
use crate::stage::{self, Subject};
use crate::style::{Style, printable, width};
use crate::workspace::Workspace;

/// What a command is about.
pub enum Meant {
    /// Something that is shown by itself, on a [`Stage`](crate::stage::Stage).
    Stage(Box<Workspace>, Subject),
    /// A program that is running.
    Running(Box<Connection>),
}

/// Finds what somebody means with `counter.mos`, `InviteRow`, `/message/1` or nothing at all, as [`stage::open`] does, or with `2`, the number
/// of a program that is running. A name means a running program if no component has it.
///
/// With `is_running`, only programs that are running are meant: by a number, a name, or the folder or file that it was started from. Nobody
/// clicks in a program that somebody uses because it comes from the folder that was named, unless this is said.
///
/// # Errors
/// When there is nothing like that, or several programs that fit.
pub fn open(what: Option<&str>, is_running: bool) -> Result<Meant, Failure> {
    let running = |connection| Meant::Running(Box::new(connection));
    if is_running {
        return find(what).map(running);
    }
    if let Some(number) = what.and_then(number) {
        return numbered(number).map(running);
    }
    let failure = match stage::open(what) {
        Ok((workspace, subject)) => return Ok(Meant::Stage(Box::new(workspace), subject)),
        Err(failure) => failure,
    };
    let is_word = |what: &&str| !what.contains(['/', '\\', ':', '.']);
    let Some((name, places)) = what.filter(is_word).zip(Places::usual()) else {
        return Err(failure);
    };
    let called = apps(&places).found.into_iter();
    let called: Vec<_> = called.filter(|app| is_called(app.hello(), name)).collect();
    match called.is_empty() {
        true => Err(failure),
        false => the_only(called, &format!("`{name}`")).map(running),
    }
}

/// Whether this is the number of a program that is running, and nothing else: `2`.
pub fn is_number(what: &str) -> bool {
    number(what).is_some()
}

/// `2`
fn number(what: &str) -> Option<u32> {
    let is_number = what.bytes().all(|byte| byte.is_ascii_digit());
    is_number.then(|| what.parse().ok()).flatten()
}

fn is_called(app: &Hello, name: &str) -> bool {
    app.name.eq_ignore_ascii_case(name)
}

/// The running program with a number, a name or a place, or the one from here.
fn find(what: Option<&str>) -> Result<Connection, Failure> {
    if let Some(number) = what.and_then(number) {
        return numbered(number);
    }
    let places = Places::usual().ok_or_else(off)?;
    let apps = apps(&places);
    let what = what.unwrap_or(".");
    let place = canonical(Path::new(what)).ok();
    let named = match what {
        "." => "from here".to_owned(),
        what => format!("`{what}`"),
    };
    let mut others = apps.found;
    for is_in in [is_from, has] {
        let fits = |app: &Connection| {
            let is_there = |place| is_in(app.hello(), place);
            is_called(app.hello(), what) || place.as_deref().is_some_and(is_there)
        };
        let (found, rest): (Vec<_>, Vec<_>) = others.into_iter().partition(fits);
        if !found.is_empty() {
            return the_only(found, &named);
        }
        others = rest;
    }
    let failure = Failure::usage(match what {
        "." => "nothing that is running was started from here".to_owned(),
        _ => format!("no program that is running is {named} or was started from there"),
    });
    Err(match &others[..] {
        [] => failure.hint("`mosaic run` starts a program."),
        _ => failure.hint(format!("These are running: {}.", list(&others))),
    })
}

/// Whether a program was started from a place: with this file, from this folder or one inside, or from the package that the folder is in.
fn is_from(app: &Hello, place: &Path) -> bool {
    let folder = Path::new(&app.folder);
    if !place.is_dir() {
        // `src/cards.mos:InviteRow`
        let file = app.what.split(':').next().unwrap_or_default();
        return !file.is_empty() && folder.join(file) == *place;
    }
    folder.starts_with(place) || package_of(place) == Some(folder)
}

/// Whether a file is in the package that a program shows, and not only a component of it.
fn has(app: &Hello, file: &Path) -> bool {
    app.what.is_empty() && package_of(file) == Some(Path::new(&app.folder))
}

/// The folder of the package that a file or a folder is in.
fn package_of(place: &Path) -> Option<&Path> {
    let mut around = place.ancestors();
    around.find(|folder| folder.join("mosaic.toml").is_file())
}

/// The one of these programs, unless there are several.
fn the_only(mut found: Vec<Connection>, named: &str) -> Result<Connection, Failure> {
    if found.len() == 1 {
        return Ok(found.remove(0));
    }
    let message = format!("{} programs fit {named}", found.len());
    let hint = format!("Name one by its number: {}.", list(&found));
    Err(Failure::usage(message).hint(hint))
}

/// `1 is Board from examples/board, 2 is Mail from examples/mail`
fn list(apps: &[Connection]) -> String {
    let app = |app: &Connection| {
        let hello = app.hello();
        let from = match shown(&place_of(hello)) {
            from if from == "." => "here".to_owned(),
            from => from,
        };
        format!("{} is {} from {from}", hello.number, hello.name)
    };
    apps.iter().map(app).collect::<Vec<_>>().join(", ")
}

/// The file or folder that a program was started from.
fn place_of(app: &Hello) -> PathBuf {
    let folder = Path::new(&app.folder);
    match &app.what[..] {
        "" => folder.to_owned(),
        what => folder.join(what),
    }
}

/// The running program with this number.
fn numbered(number: u32) -> Result<Connection, Failure> {
    let places = Places::usual().ok_or_else(off)?;
    Connection::open(&places, number).map_err(|lost| match lost {
        Lost::Nobody => {
            let failure = Failure::usage(format!(
                "no program that is running has the number {number}"
            ));
            match &apps(&places).found[..] {
                [] => failure
                    .hint("`mosaic run` starts a program, and `mosaic apps` lists those that run."),
                found => failure.hint(format!("These are running: {}.", list(found))),
            }
        }
        lost => failure(lost),
    })
}

fn off() -> Failure {
    let message = format!(
        "`{}` is `off`, so no program lets tools in",
        mosaic_live::VARIABLE
    );
    Failure::usage(message).hint("Remove this variable, and start the program again.")
}

/// Why there is no answer from a program, and what to do about it.
pub fn failure(lost: Lost) -> Failure {
    let failure = Failure::tool(lost.to_string());
    match lost {
        Lost::Nobody | Lost::Ended => failure.hint("`mosaic apps` lists the programs that run."),
        Lost::Closed(_) => failure.hint("Allow this tool to use the sockets of the user, or start both in the same surroundings."),
        Lost::Busy { .. } => failure.hint("Look at it again in a moment with `mosaic tree`. If it hangs, end it and start it again."),
        Lost::Mistakes(_) => failure.hint("`mosaic check` says all of them. It starts as soon as they are corrected."),
        Lost::ByPerson => failure.hint("The person can let tools in again by starting the program anew."),
        _ => failure,
    }
}

/// What runs now: the answer of `mosaic apps`.
#[derive(Clone, Debug, Default)]
pub struct Running {
    /// The programs, by their numbers.
    pub apps: Vec<App>,
    /// The numbers of programs that don't say who they are, and why.
    pub silent: Vec<(u32, String)>,
    /// Folders in which there could be more programs, and why nobody can look into them.
    pub closed: Vec<(PathBuf, String)>,
}

/// A program that runs.
#[derive(Clone, Debug)]
pub struct App {
    /// Who it is.
    pub hello: Hello,
    /// How long it runs already.
    pub age: Duration,
}

impl Running {
    /// Asks every program of this user who it is.
    ///
    /// # Errors
    /// When programs were told not to let tools in.
    pub fn look() -> Result<Self, Failure> {
        Ok(Self::of(&apps(&Places::usual().ok_or_else(off)?)))
    }

    fn of(apps: &Apps) -> Self {
        let now = SystemTime::now().duration_since(UNIX_EPOCH);
        let now = now.unwrap_or_default();
        let app = |app: &Connection| App {
            hello: app.hello().clone(),
            age: now.saturating_sub(Duration::from_secs(app.hello().since)),
        };
        let silent = apps.silent.iter();
        Self {
            apps: apps.found.iter().map(app).collect(),
            silent: silent
                .map(|(number, why)| (*number, why.to_string()))
                .collect(),
            closed: apps.closed.clone(),
        }
    }
}

impl Answer for Running {
    fn text(&self, style: Style) -> String {
        let row = |app: &App| {
            let hello = &app.hello;
            let what = shown(&place_of(hello));
            // As they are written, because that can be wider.
            [
                hello.number.to_string(),
                printable(&hello.name).into_owned(),
                printable(&hello.target).into_owned(),
                age(app.age),
                printable(&what).into_owned(),
            ]
        };
        let rows: Vec<_> = self.apps.iter().map(row).collect();
        let column = |at: usize| rows.iter().map(|row| width(&row[at])).max().unwrap_or(0);
        let widths: [usize; 4] = std::array::from_fn(column);
        let mut out = String::new();
        for row in &rows {
            let [number, name, .., what] = row;
            for (at, text) in row[..4].iter().enumerate() {
                out.push_str(&match at {
                    0 => style.name(number),
                    1 => style.bold(name),
                    _ => text.clone(),
                });
                out.push_str(&" ".repeat(widths[at] - width(text) + 2));
            }
            out.push_str(what);
            out.push('\n');
        }
        for (number, why) in &self.silent {
            out.push_str(&format!("{number}  {}\n", printable(why)));
        }
        if out.is_empty() {
            out.push_str(
                "nothing is running that tools can look at. `mosaic run` starts a program\n",
            );
        }
        for (folder, why) in &self.closed {
            let folder = shown(folder);
            out.push_str(&format!(
                "There may be more: {folder} can't be opened: {why}\n"
            ));
        }
        out
    }

    fn json(&self) -> Json {
        let app = |App { hello, age }: &App| {
            obj! {
                "number" => hello.number,
                "name" => hello.name.as_str(),
                "target" => hello.target.as_str(),
                "folder" => hello.folder.as_str(),
                "what" => hello.what.as_str(),
                "seconds" => age.as_secs(),
            }
        };
        let silent =
            |(number, why): &(u32, String)| obj! { "number" => *number, "why" => why.as_str() };
        let closed = |(folder, why): &(PathBuf, String)| {
            obj! { "folder" => folder.to_string_lossy().as_ref(), "why" => why.as_str() }
        };
        obj! {
            "ok" => true,
            "apps" => Json::Arr(self.apps.iter().map(app).collect()),
            "silent" => Json::Arr(self.silent.iter().map(silent).collect()),
            "closed" => Json::Arr(self.closed.iter().map(closed).collect()),
        }
    }
}

/// `40 s`, `12 min`, `3 h`, `2 days`
fn age(age: Duration) -> String {
    let seconds = age.as_secs();
    match seconds {
        0..60 => format!("{seconds} s"),
        60..3600 => format!("{} min", seconds / 60),
        3600..172_800 => format!("{} h", seconds / 3600),
        _ => format!("{} days", seconds / 86_400),
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn app(number: u32, name: &str, folder: &str, what: &str, seconds: u64) -> App {
        App {
            hello: Hello {
                number,
                name: name.into(),
                folder: folder.into(),
                what: what.into(),
                target: "window".into(),
                ..Hello::default()
            },
            age: Duration::from_secs(seconds),
        }
    }

    #[test]
    fn what_runs_is_a_table() {
        let nothing = Running::default().text(Style::default());
        assert!(nothing.starts_with("nothing is running"), "{nothing}");
        let running = Running {
            apps: vec![
                app(1, "Board", "/code/board", "", 5),
                app(12, "Mail\x1b[2J", "/code", "mail.mos", 7300),
            ],
            silent: vec![(3, "it hangs".into())],
            closed: Vec::new(),
        };
        let text = running.text(Style::default());
        let lines: Vec<&str> = text.lines().collect();
        assert!(
            lines[0].starts_with("1   Board  ") && lines[0].contains("  window  5 s  "),
            "{text}"
        );
        assert!(
            lines[1].starts_with("12  Mail\u{fffd}[2J  window  2 h  "),
            "{text}"
        );
        assert!(lines[1].ends_with("mail.mos"), "{text}");
        assert_eq!(lines[2], "3  it hangs");
    }

    #[test]
    fn a_program_is_from_its_folder_and_its_file() {
        let folder = std::env::temp_dir().join(format!("mosaic-from-{}", std::process::id()));
        let inside = folder.join("board/src/parts");
        fs::create_dir_all(&inside).expect("a folder");
        fs::write(folder.join("board/mosaic.toml"), "").expect("a file");
        fs::write(folder.join("a.mos"), "").expect("a file");
        let board = app(1, "Board", &folder.join("board").to_string_lossy(), "", 0).hello;
        let a = app(2, "A", &folder.to_string_lossy(), "a.mos:Row", 0).hello;
        for (place, expected) in [
            (folder.clone(), [true, true]),
            (folder.join("board"), [true, false]),
            // Somewhere in the package.
            (inside, [true, false]),
            (folder.join("a.mos"), [false, true]),
            (folder.join("b.mos"), [false, false]),
            (folder.join("board/mosaic.toml"), [false, false]),
        ] {
            let is = [&board, &a].map(|app| is_from(app, &place));
            assert_eq!(is, expected, "{place:?}");
        }
        // A file of the package means the program of the package, if nothing was started from the file itself.
        assert!(has(&board, &folder.join("board/mosaic.toml")));
        assert!(!has(&board, &folder.join("a.mos")) && !has(&a, &folder.join("a.mos")));
        fs::remove_dir_all(folder).expect("it is gone");
    }

    #[test]
    fn numbers_mean_programs() {
        assert_eq!(number("2"), Some(2));
        for what in ["2.mos", "-1", "Board", "99999999999"] {
            assert_eq!(number(what), None, "{what}");
        }
    }
}
