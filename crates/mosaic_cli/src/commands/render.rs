//! `mosaic render`: pictures of a program.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use mosaic_base::json::Json;
use mosaic_base::obj;
use mosaic_live::Hello;
use mosaic_tools::build::device::{self, Step};
use mosaic_tools::live::{self, Meant};
use mosaic_tools::stage::{File, Rendered, Setting, Shots};
use mosaic_tools::{Answer, Exit, Failure, Style, Workspace, files};
use mosaic_tui::Inline;

use super::seeing;
use crate::arguments::Call;
use crate::output::Output;

/// Where pictures go.
pub(super) enum Out {
    /// All in one, in this file.
    File(PathBuf),
    /// Each in a file of its own, in this folder.
    Folder(PathBuf),
    /// All in one, to standard output.
    Standard,
}

impl Out {
    pub(super) fn read(text: &str) -> Result<Self, Failure> {
        let path = PathBuf::from(text);
        let ending = path.extension().map(|ending| ending.to_ascii_lowercase());
        if text == "-" {
            Ok(Self::Standard)
        } else if path.is_dir() || text.ends_with(['/', std::path::MAIN_SEPARATOR]) {
            Ok(Self::Folder(path))
        } else if ending.as_ref().is_some_and(|ending| ending == "png") {
            Ok(Self::File(path))
        } else if ending.is_none() {
            Ok(Self::Folder(path))
        } else {
            let failure = Failure::usage(format!("`{text}` isn't a name for a PNG file"));
            Err(failure.hint("Write `out.png` for one picture, or `pictures/` for a folder with one file for each."))
        }
    }
}

pub fn render(call: &Call, output: &mut Output) -> Result<Exit, Failure> {
    let out = call.value("out").map(|out| Out::read(&out)).transpose()?;
    if output.json && matches!(out, Some(Out::Standard)) {
        let failure = Failure::usage("a picture and JSON can't both go to standard output");
        return Err(failure.hint("Name a file for the picture: `--out out.png`."));
    }
    if call.has("target") {
        return of_device(call, out, output);
    }
    let around = seeing::surroundings(call)?;
    let scale = call.has("scale").then(|| around[0].scale);
    let (mut shots, usual) = match seeing::open(call)? {
        Meant::Running(mut program) => {
            seeing::has_its_own(call)?;
            let folder = folder_of(program.hello());
            let shots = Shots::running(&mut program, None).map_err(live::failure)?;
            (shots, folder)
        }
        Meant::Stage(workspace, subject) => match Shots::take(&workspace, &subject, &around) {
            Ok(shots) => (shots, usual_folder(&workspace)),
            Err(refusal) => return seeing::refused(refusal, &workspace, output),
        },
    };
    let name = file_name(shots.all.iter().map(|shot| &shot.name[..]).take(1));
    let is_named = out.is_some();
    let out = out.unwrap_or_else(|| Out::File(usual.join(name + ".png")));
    let mut made = Vec::new();
    match out {
        Out::Standard => {
            print(&shots.sheet(scale).png())?;
            return Ok(Exit::Fine);
        }
        Out::File(path) => {
            if !is_named && !output.json {
                show(&mut shots)?;
            }
            let picture = shots.sheet(scale);
            write(&path, &picture.png()).map_err(|failure| match is_named {
                true => failure,
                false => failure.hint("Say where it goes: `--out out.png`."),
            })?;
            made.push(File::new(Some(path), &picture, 0));
        }
        Out::Folder(folder) => {
            for shot in 0..shots.all.len() {
                let label = shots.label(shot);
                let name = file_name([&shots.all[shot].name[..], &label].into_iter());
                let mut path = folder.join(format!("{name}.png"));
                // Different labels can have the same letters in them, and long ones the same beginning.
                let mut count = 1;
                while made
                    .iter()
                    .any(|file: &File| file.path.as_ref() == Some(&path))
                {
                    count += 1;
                    path = folder.join(format!("{name}-{count}.png"));
                }
                let picture = shots.single(shot, scale);
                write(&path, &picture.png())?;
                made.push(File::new(Some(path), &picture, shot));
            }
        }
    }
    output.answer(&Rendered::new(&shots, made))
}

/// How large displays of small devices often are.
const DISPLAY: (u32, u32) = (320, 240);

/// A picture of a program on a small device: it runs on a board that is only played.
fn of_device(call: &Call, out: Option<Out>, output: &mut Output) -> Result<Exit, Failure> {
    let known = ["target", "size", "out"];
    let mut options = call.options().map(|(name, _)| name);
    if let Some(name) = options.find(|name| {
        !known.contains(name)
            && (matches!(*name, "test" | "live") || Setting::ALL.iter().any(|s| s.name == *name))
    }) {
        let failure = Failure::usage(format!("`--{name}` doesn't work with `--target device`"));
        return Err(failure.hint("Only `--size` and `--out` do."));
    }
    let (width, height) = match call.has("size") {
        false => DISPLAY,
        true => {
            let around = seeing::one_window(call, "a device shows a program")?;
            let size = around.size.map(|size| (size.width, size.height));
            // As much as the runtime can paint in one line, and count in 16 bits.
            let fits = |x: f32| x.fract() == 0.0 && (1.0..=5000.0).contains(&x);
            match size {
                Some((width, Some(height))) if fits(width) && fits(height) => {
                    (width as u32, height as u32)
                }
                _ => {
                    let failure =
                        Failure::usage("a display has whole pixels, 5000 at most on each side");
                    return Err(failure.hint("Give both sides, such as `--size 320x240`."));
                }
            }
        }
    };
    let path = call.path();
    let played = match device::play(&path)? {
        Ok(played) => played,
        Err(ended) => return output.answer(&ended),
    };
    let seen = played.run(width, height, &[Step::Look])?;
    let seen = seen
        .first()
        .ok_or_else(|| Failure::tool("the device has shown nothing"))?;
    let png = seen.png()?;
    let name = path.canonicalize().unwrap_or(path);
    let name = name.file_stem().unwrap_or_default().to_string_lossy();
    let name = file_name([&*name, "device"].into_iter()) + ".png";
    let path = match out {
        Some(Out::Standard) => {
            print(&png)?;
            return Ok(Exit::Fine);
        }
        Some(Out::File(path)) => path,
        Some(Out::Folder(folder)) => folder.join(name),
        None => usual_folder(&Workspace::open(&call.path())?).join(name),
    };
    write(&path, &png)?;
    output.answer(&OnDevice {
        path,
        width,
        height,
        notes: played.notes,
    })
}

/// A picture of a program on a small device.
struct OnDevice {
    path: PathBuf,
    width: u32,
    height: u32,
    notes: Vec<String>,
}

impl Answer for OnDevice {
    fn text(&self, style: Style) -> String {
        let path = files::shown(&self.path);
        let mut text = format!("{}  {}x{}\n", style.bold(&path), self.width, self.height);
        for note in &self.notes {
            text.push_str(&format!("  {}\n", style.wrap(note, 2, 2)));
        }
        text
    }

    fn json(&self) -> Json {
        obj! {
            "path" => files::shown(&self.path).to_string(),
            "width" => self.width,
            "height" => self.height,
            "notes" => self.notes.clone(),
        }
    }
}

/// Shows them right here, if this is a terminal that has pictures.
fn show(shots: &mut Shots) -> Result<(), Failure> {
    let Some(terminal) = Inline::ask() else {
        return Ok(());
    };
    let picture = shots.sheet_within(terminal.scale(), terminal.room());
    if picture.places.iter().all(|place| place.is_blank) {
        return Ok(());
    }
    print(&terminal.show(&picture.pixels, &picture.png()))
}

/// Writes to standard output, unless nobody wants it any more.
fn print(bytes: &[u8]) -> Result<(), Failure> {
    let mut output = io::stdout().lock();
    match output.write_all(bytes).and_then(|()| output.flush()) {
        Err(error) if error.kind() != io::ErrorKind::BrokenPipe => {
            let reason = files::describe(&error);
            let message = format!("the picture can't be written: {reason}");
            Err(Failure::tool(message))
        }
        _ => Ok(()),
    }
}

/// Where pictures go that nobody has named: a folder of the package that Git leaves alone.
pub(super) fn usual_folder(workspace: &Workspace) -> PathBuf {
    let package = workspace.package();
    match package.manifest {
        Some(_) => package.folder.join(".mosaic"),
        None => std::env::temp_dir().join("mosaic"),
    }
}

/// The same for a program that is running.
pub(super) fn folder_of(app: &Hello) -> PathBuf {
    let folder = Path::new(&app.folder);
    match folder.join("mosaic.toml").is_file() {
        true => folder.join(".mosaic"),
        false => std::env::temp_dir().join("mosaic"),
    }
}

/// The most bytes that a name for a file gets from what is on it.
const LONG: usize = 120;

/// `Mail-message-1`: a name for a file on every system.
pub(super) fn file_name<'a>(parts: impl Iterator<Item = &'a str>) -> String {
    let mut name = String::new();
    for part in parts.flat_map(|part| part.split(|c: char| !c.is_alphanumeric() && c != '.')) {
        if !name.is_empty() && !part.is_empty() {
            name.push('-');
        }
        name.push_str(part);
    }
    // Systems have at most 255 bytes for a name.
    while name.len() > LONG {
        name.pop();
    }
    name
}

/// Writes a picture at once: whoever looks at it sees the old one or the new one.
pub(super) fn write(path: &Path, picture: &[u8]) -> Result<(), Failure> {
    let failed = |error: io::Error| {
        let reason = files::describe(&error);
        Failure::tool(format!("{} can't be written: {reason}", files::shown(path)))
    };
    if let Some(folder) = path
        .parent()
        .filter(|folder| !folder.as_os_str().is_empty())
        && !folder.is_dir()
    {
        fs::create_dir_all(folder).map_err(failed)?;
        if folder.ends_with(".mosaic") {
            fs::write(folder.join(".gitignore"), "*\n").map_err(failed)?;
        }
    }
    let new = path.with_extension(format!("{}.tmp", std::process::id()));
    let result = fs::write(&new, picture).and_then(|()| fs::rename(&new, path));
    result.map_err(|error| {
        let _ = fs::remove_file(&new);
        failed(error)
    })
}
