//! Which number a program gets. The same program from the same folder gets it again the next time, and another one doesn't get it for a
//! long time: somebody who has noted a number must not click in something else with it.

use std::fs::{File, OpenOptions, TryLockError};
use std::io::{self, ErrorKind, Read, Seek, Write};
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

use mosaic_base::json::Json;
use mosaic_base::obj;

use crate::place::{self, Listener, Nobody, Places};
use crate::words::Hello;

/// So many numbers are kept in mind. They stay short enough to type.
const MOST: usize = 99;
/// How large the file with them can be, in bytes. A larger one isn't from here.
const LARGEST: u64 = 1 << 20;
/// How long to wait for another program that is starting too.
const PATIENCE: Duration = Duration::from_secs(2);

/// A program that ran before, or still does.
struct Known {
    number: u32,
    /// What makes it the same one.
    same: [String; 4],
}

impl Known {
    fn of(hello: &Hello) -> Self {
        let same = [&hello.name, &hello.folder, &hello.what, &hello.target];
        Self {
            number: hello.number,
            same: same.map(String::clone),
        }
    }

    fn json(&self) -> Json {
        let same = self.same.iter().map(|text| text.as_str().into());
        obj! { "number" => self.number, "same" => Json::Arr(same.collect()) }
    }

    fn read(json: &Json) -> Option<Self> {
        let same = json.get("same")?.as_arr()?.iter();
        let same: Option<Vec<String>> = same.map(|text| Some(text.as_str()?.to_owned())).collect();
        Some(Self {
            number: json.get("number")?.as_i64()?.try_into().ok()?,
            same: same?.try_into().ok()?,
        })
    }
}

/// Finds a number for a program, writes it into its hello, and waits for tools there.
pub(crate) fn listen(places: &Places, hello: &mut Hello) -> io::Result<Listener> {
    let mut why = io::Error::from(ErrorKind::Unsupported);
    for folder in &places.folders {
        match listen_in(folder, places, hello) {
            Ok(listener) => return Ok(listener),
            Err(other) => why = other,
        }
    }
    Err(why)
}

fn listen_in(folder: &Path, places: &Places, hello: &mut Hello) -> io::Result<Listener> {
    place::prepare(folder)?;
    // Nobody else looks for a number as long as this file is open.
    let mut file = locked(&folder.join("numbers"))?;
    let mut known = read(&mut file)?;
    let me = Known::of(hello);
    let before = known.iter().filter(|one| one.same == me.same);
    let before: Vec<u32> = before.map(|one| one.number).collect();
    let new = (1..=MOST as u32).filter(|number| known.iter().all(|one| one.number != *number));
    // The first in the file is the one that nobody has seen for the longest time.
    let old = known.iter().map(|one| one.number);
    let mut numbers = before.into_iter().chain(new).chain(old);
    let is_free = |number: &u32| {
        let mut folders = places.folders.iter();
        folders.all(|other| match place::connect(other, *number) {
            Err(Nobody::Gone) => true,
            // Nobody finds the programs of a folder that can't be opened.
            Err(Nobody::Failed(_)) => other != folder,
            Ok(_) | Err(Nobody::Stranger) => false,
        })
    };
    let number = numbers.find(is_free);
    let number = number.ok_or_else(|| io::Error::other("too many programs run"))?;
    let listener = place::listen(folder, number)?;
    hello.number = number;
    known.retain(|one| one.number != number);
    known.push(Known { number, ..me });
    write(&mut file, &known)?;
    Ok(listener)
}

fn locked(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    let file = options.read(true).write(true).create(true).truncate(false);
    let file = file.open(path)?;
    let end = Instant::now() + PATIENCE;
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(file),
            Err(TryLockError::Error(why)) => return Err(why),
            Err(TryLockError::WouldBlock) if Instant::now() > end => {
                return Err(ErrorKind::TimedOut.into());
            }
            Err(TryLockError::WouldBlock) => thread::sleep(Duration::from_millis(5)),
        }
    }
}

/// What can't be read is forgotten: then programs get other numbers, and nothing else happens.
fn read(file: &mut File) -> io::Result<Vec<Known>> {
    let mut text = Vec::new();
    file.take(LARGEST).read_to_end(&mut text)?;
    let json = Json::parse(&String::from_utf8_lossy(&text)).unwrap_or_default();
    let all = json.as_arr().unwrap_or_default().iter();
    Ok(all.filter_map(Known::read).collect())
}

fn write(file: &mut File, known: &[Known]) -> io::Result<()> {
    let all = known.iter().map(Known::json).collect();
    file.rewind()?;
    file.set_len(0)?;
    file.write_all(Json::Arr(all).to_string().as_bytes())
}
