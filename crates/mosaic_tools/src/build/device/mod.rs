//! A program for a chip: C files for the project of a board, and pictures of it on a computer without one.

mod assets;
mod memory;
mod playing;
#[cfg(test)]
mod tests;

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread;
use std::time::{Duration, Instant};
use std::{env, fs};

use mosaic_base::progress::{self, What};
use mosaic_base::{Diagnostic, Span};
use mosaic_c::driver;
use mosaic_c::whole::{self, ForDevice};
use mosaic_c::{Options as How, Target};
use mosaic_check::Checked;
use mosaic_check::package::Loader;
use mosaic_image::Pixels;
use mosaic_ir::Optimize;
use mosaic_text::FontDb;

use super::folder::Folder;
use super::{Content, Ended, Options, Said, checked, level, native, size, wrong};
use crate::answer::Failure;
use crate::files::describe;
use crate::fonts::Fonts;
use crate::stage::Extent;
use crate::workspace::Workspace;

pub use memory::Memory;
pub use playing::Playing;

/// The files of a project, and what there is to say about it.
struct Project {
    files: Vec<(String, String)>,
    notes: Vec<String>,
}

/// Writes the C of a program that was checked and has an `app`.
pub(super) fn build(
    workspace: &Workspace,
    checked: &Checked,
    options: &Options,
    place: &Path,
) -> Result<Said, Failure> {
    if options.explain {
        let failure = Failure::usage("`--explain-size` doesn't work for `device` yet");
        return Err(failure.hint("The linker of the board's project knows what takes the space."));
    }
    let optimize = options.optimize.as_deref().map(level);
    let project = match project(workspace, checked, optimize)? {
        Ok(project) => project,
        Err(found) => return Ok(Err(found)),
    };
    // The files are good without this too, so nothing fails here.
    let (memory, unknown) = match compiled(workspace, &project) {
        Ok(Ok(played)) => match played.memory() {
            Ok(memory) => (Some(memory), None),
            Err(why) => (None, Some(why.message)),
        },
        Ok(Err(_)) => (
            None,
            Some("its C can't be compiled for this computer".to_owned()),
        ),
        Err(why) => (None, Some(why.message)),
    };
    let unknown =
        unknown.map(|why| format!("How much memory it needs isn't known, because {why}."));
    let mut folder = Folder::new(place)?;
    for (name, text) in &project.files {
        folder.write(name, text.as_bytes())?;
    }
    Ok(Ok(Content {
        files: folder.finish()?,
        notes: project.notes.into_iter().chain(unknown).collect(),
        memory,
        ..Content::default()
    }))
}

/// All files, or what is wrong with the program. Flash is what a chip has least of, so size counts unless somebody says otherwise.
fn project(
    workspace: &Workspace,
    checked: &Checked,
    optimize: Option<Optimize>,
) -> Result<Result<Project, Vec<Diagnostic>>, Failure> {
    let how = How::release(Target::DEVICE, optimize.unwrap_or(Optimize::Size));
    let of = workspace.project();
    let is_library = |span: Span| of.is_std(span.file);
    let made = whole::translate_for_device(
        checked.program.clone(),
        workspace.sources(),
        &how,
        &is_library,
    );
    let ForDevice {
        program,
        output,
        mut notes,
    } = match made {
        Ok(made) => made,
        Err(whole::Error::Problems(problems)) => {
            let found = problems.into_iter().map(|problem| {
                let message = format!("a device can't do this: {}", problem.text);
                Diagnostic::error("program.unsupported", problem.span, message)
            });
            return Ok(Err(found.collect()));
        }
        Err(other) => return native::wrong(other).map(Err),
    };
    let step = progress::begin(What::Assets);
    let mut db = FontDb::bundled();
    Fonts::of(workspace).register(&mut db);
    let assets = match assets::assets(&program, db) {
        Ok(assets) => assets,
        Err(found) => return Ok(Err(found)),
    };
    drop(step);
    notes.extend(assets.notes);
    Ok(Ok(Project {
        files: driver::device::project(&output, &assets.text),
        notes,
    }))
}

/// A program for a device that runs on this computer, without a board. Two are the same if nothing has changed that matters to it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Played {
    program: PathBuf,
    /// What isn't as good as it could be, one sentence each.
    pub notes: Vec<String>,
}

/// Builds the program that a path names, for a board that is only played.
///
/// # Errors
/// When the tool can't do its work. What is wrong with the program is the inner error, and always [`Ended::Wrong`].
pub fn play(path: &Path) -> Result<Result<Played, Ended>, Failure> {
    play_workspace(&Workspace::open(path)?)
}

/// The same for a program whose files are open.
///
/// # Errors
/// As for [`play`].
pub fn play_workspace(workspace: &Workspace) -> Result<Result<Played, Ended>, Failure> {
    let project = match checked(workspace) {
        Ok(checked) => project(workspace, &checked, None)?,
        Err(found) => Err(found),
    };
    let project = match project {
        Ok(project) => project,
        Err(found) => return Ok(Err(wrong(workspace, found))),
    };
    Ok(compiled(workspace, &project)?.map(|played| Played {
        notes: project.notes,
        ..played
    }))
}

/// The program of a project for this computer, without its notes.
fn compiled(workspace: &Workspace, project: &Project) -> Result<Result<Played, Ended>, Failure> {
    let cache = Loader::default().cache.join("build");
    let step = progress::begin(What::Compiling);
    let program = driver::device::play(&project.files, &cache);
    drop(step);
    match program {
        Ok(program) => Ok(Ok(Played {
            program,
            notes: Vec::new(),
        })),
        Err(error) => native::wrong(error.into()).map(|found| Err(wrong(workspace, found))),
    }
}

/// How large displays of small devices often are.
const DISPLAY: (u32, u32) = (320, 240);

/// How many pixels a display has: what somebody asks for, or the usual size.
///
/// # Errors
/// When no display can have that size.
pub fn display(asked: Option<Extent>) -> Result<(u32, u32), Failure> {
    // As much as the runtime can paint in one line, and count in 16 bits.
    let fits = |x: f32| x.fract() == 0.0 && (1.0..=5000.0).contains(&x);
    match asked.map(|size| (size.width, size.height)) {
        None => Ok(DISPLAY),
        Some((width, Some(height))) if fits(width) && fits(height) => {
            Ok((width as u32, height as u32))
        }
        Some(_) => {
            let failure = Failure::usage("a display has whole pixels, 5000 at most on each side");
            Err(failure.hint("Give both sides, such as `--size 320x240`."))
        }
    }
}

/// Something that happens to a device.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Step {
    /// A finger touches the display here. Before this and the next two, 20 ms pass.
    Down(i32, i32),
    /// It is here now.
    Move(i32, i32),
    /// It leaves the display.
    Up(i32, i32),
    /// A key: a character, or one of those in [`key`]. 20 ms pass before this too.
    Key(u32),
    /// Milliseconds pass.
    Wait(u32),
    /// Somebody looks.
    Look,
}

impl Step {
    /// As `device/computer/board.c` reads it. Nothing for looking, which has files.
    fn argument(self) -> Option<String> {
        Some(match self {
            Self::Down(x, y) => format!("down:{x},{y}"),
            Self::Move(x, y) => format!("move:{x},{y}"),
            Self::Up(x, y) => format!("up:{x},{y}"),
            Self::Key(key) => format!("key:{key}"),
            Self::Wait(ms) => format!("wait:{ms}"),
            Self::Look => return None,
        })
    }
}

/// The keys that aren't characters, as `device/board.h` numbers them.
pub mod key {
    /// Presses what has the focus.
    pub const ENTER: u32 = 13;
    /// The focus goes on.
    pub const NEXT: u32 = 9;
    /// The focus goes back.
    pub const BEFORE: u32 = 11;
    /// Closes what is open.
    pub const ESCAPE: u32 = 27;
    /// Takes away the last letter.
    pub const BACKSPACE: u32 = 8;
    /// Delete.
    pub const DELETE: u32 = 127;
    /// The four arrows.
    pub const UP: u32 = 28;
    #[allow(missing_docs)]
    pub const DOWN: u32 = 29;
    #[allow(missing_docs)]
    pub const LEFT: u32 = 30;
    #[allow(missing_docs)]
    pub const RIGHT: u32 = 31;
}

/// Why a program has ended that has said this.
fn said_by(said: &str, otherwise: &str) -> Failure {
    Failure::tool(match said.trim() {
        "" => format!("on the device, the program ended: {otherwise}"),
        said => format!("on the device, the program {said}"),
    })
}

/// What a device shows.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Seen {
    /// Pixels from side to side.
    pub width: u32,
    /// Pixels from top to bottom.
    pub height: u32,
    /// Rows from top to bottom: 5 bits of red, 6 of green, 5 of blue.
    pub display: Vec<u16>,
    /// Every view, in the order of the tree.
    pub views: Vec<Placed>,
}

/// A view of a device.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Placed {
    /// How many views are around it.
    pub depth: u32,
    /// The name of its `NodeKind`.
    pub kind: String,
    /// From the left and the top of the display, its width and its height, in 1/64 px.
    pub place: [i32; 4],
}

impl Seen {
    /// The display with 8 bits for each color.
    pub fn pixels(&self) -> Pixels {
        let wider = |value: u16, bits: u32| {
            let most = (1 << bits) - 1;
            let value = u32::from(value) & most;
            (value << (8 - bits) | value >> (2 * bits - 8)) as u8
        };
        let colors = (self.display.iter())
            .flat_map(|p| [wider(p >> 11, 5), wider(p >> 5, 6), wider(*p, 5), 255]);
        Pixels {
            width: self.width,
            height: self.height,
            data: colors.collect(),
        }
    }

    /// The same as a file.
    ///
    /// # Errors
    /// When there isn't enough memory for it.
    pub fn png(&self) -> Result<Vec<u8>, Failure> {
        let png = mosaic_image::encode_png(&self.pixels());
        png.map_err(|error| Failure::tool(format!("the picture can't be written: {error}")))
    }

    /// Reads what `device/computer/board.c` has written.
    fn read(picture: &[u8], tree: &str, width: u32, height: u32) -> Option<Self> {
        let line = (width as usize * 2).next_multiple_of(4);
        let rows = picture.get(66..66 + line * height as usize)?.chunks(line);
        let rows = rows.flat_map(|row| row[..width as usize * 2].chunks(2));
        let view = |line: &str| {
            let mut words = line.split(' ');
            let depth = words.next()?.parse().ok()?;
            let kind = words.next()?.to_owned();
            let mut place = [0; 4];
            for number in &mut place {
                *number = words.next()?.parse().ok()?;
            }
            Some(Placed { depth, kind, place })
        };
        Some(Self {
            width,
            height,
            display: rows.map(|p| u16::from_le_bytes([p[0], p[1]])).collect(),
            views: tree.lines().map(view).collect::<Option<_>>()?,
        })
    }
}

/// After this time, a program that is only played has a mistake.
const PATIENCE: Duration = Duration::from_secs(20);

impl Played {
    /// Starts it on a display of this size, and gives what is on it for each [`Step::Look`].
    ///
    /// # Errors
    /// When it stops, or never rests.
    pub fn run(&self, width: u32, height: u32, steps: &[Step]) -> Result<Vec<Seen>, Failure> {
        let mut arguments = Vec::new();
        let mut looks = 0;
        for step in steps {
            if let Some(argument) = step.argument() {
                arguments.push(argument);
                continue;
            }
            arguments.extend([format!("tree:{looks}.txt"), format!("picture:{looks}.bmp")]);
            looks += 1;
        }
        self.run_with(width, height, &arguments, |folder| {
            let mut all = Vec::new();
            for look in 0..looks {
                let picture = fs::read(folder.join(format!("{look}.bmp")))?;
                let tree = fs::read_to_string(folder.join(format!("{look}.txt")))?;
                all.extend(Seen::read(&picture, &tree, width, height));
            }
            Ok(all)
        })
    }

    /// Runs it with these steps in a folder of its own, and gives what `read` finds there.
    fn run_with<T>(
        &self,
        width: u32,
        height: u32,
        steps: &[String],
        read: impl FnOnce(&Path) -> std::io::Result<T>,
    ) -> Result<T, Failure> {
        static NUMBER: AtomicU32 = AtomicU32::new(0);
        let number = NUMBER.fetch_add(1, Ordering::Relaxed);
        let folder = env::temp_dir().join(format!("mosaic-device-{}-{number}", std::process::id()));
        let failed = |error: std::io::Error| {
            Failure::tool(format!("the device can't be played: {}", describe(&error)))
        };
        fs::create_dir_all(&folder).map_err(failed)?;
        let ended = self.run_in(&folder, width, height, steps);
        let ended = ended.and_then(|ended| match ended {
            None => read(&folder).map(Ok),
            Some(failure) => Ok(Err(failure)),
        });
        let _ = fs::remove_dir_all(&folder);
        ended.map_err(failed)?
    }

    /// Why it has failed, if it has.
    fn run_in(
        &self,
        folder: &Path,
        width: u32,
        height: u32,
        steps: &[String],
    ) -> std::io::Result<Option<Failure>> {
        let mut command = Command::new(&self.program);
        command.current_dir(folder);
        command.args([width.to_string(), height.to_string()]);
        command.args(steps);
        let said = folder.join("said.txt");
        command.stdin(Stdio::null()).stdout(Stdio::null());
        command.stderr(fs::File::create(&said)?);
        let mut child = command.spawn()?;
        let begun = Instant::now();
        let status = loop {
            if let Some(status) = child.try_wait()? {
                break status;
            }
            if begun.elapsed() > PATIENCE {
                child.kill()?;
                child.wait()?;
                let message = "the program doesn't come to rest on the device";
                return Ok(Some(Failure::tool(message)));
            }
            thread::sleep(Duration::from_millis(2));
        };
        if status.success() {
            return Ok(None);
        }
        let said = fs::read_to_string(&said)?;
        Ok(Some(said_by(&said, &status.to_string())))
    }
}
