//! A program for a chip: C files for the project of a board, and pictures of it on a computer without one.

mod assets;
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
use super::{Content, Ended, Options, Said, checked, level, native, wrong};
use crate::answer::Failure;
use crate::files::describe;
use crate::fonts::Fonts;
use crate::workspace::Workspace;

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
    let mut folder = Folder::new(place)?;
    for (name, text) in &project.files {
        folder.write(name, text.as_bytes())?;
    }
    Ok(Ok(Content {
        files: folder.finish()?,
        notes: project.notes,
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

/// A program for a device that runs on this computer, without a board.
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
    let workspace = Workspace::open(path)?;
    let project = match checked(&workspace) {
        Ok(checked) => project(&workspace, &checked, None)?,
        Err(found) => Err(found),
    };
    let project = match project {
        Ok(project) => project,
        Err(found) => return Ok(Err(wrong(&workspace, found))),
    };
    let cache = Loader::default().cache.join("build");
    let step = progress::begin(What::Compiling);
    let program = driver::device::play(&project.files, &cache);
    drop(step);
    match program {
        Ok(program) => Ok(Ok(Played {
            program,
            notes: project.notes,
        })),
        Err(error) => native::wrong(error.into()).map(|found| Err(wrong(&workspace, found))),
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
    /// Milliseconds pass.
    Wait(u32),
    /// Somebody looks.
    Look,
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
        static NUMBER: AtomicU32 = AtomicU32::new(0);
        let number = NUMBER.fetch_add(1, Ordering::Relaxed);
        let folder = env::temp_dir().join(format!("mosaic-device-{}-{number}", std::process::id()));
        let failed = |error: std::io::Error| {
            Failure::tool(format!("the device can't be played: {}", describe(&error)))
        };
        fs::create_dir_all(&folder).map_err(failed)?;
        let seen = self.run_in(&folder, width, height, steps);
        let _ = fs::remove_dir_all(&folder);
        seen.map_err(failed)?
    }

    fn run_in(
        &self,
        folder: &Path,
        width: u32,
        height: u32,
        steps: &[Step],
    ) -> std::io::Result<Result<Vec<Seen>, Failure>> {
        let mut command = Command::new(&self.program);
        command.current_dir(folder);
        command.args([width.to_string(), height.to_string()]);
        let mut looks = 0;
        for step in steps {
            let argument = match step {
                Step::Down(x, y) => format!("down:{x},{y}"),
                Step::Move(x, y) => format!("move:{x},{y}"),
                Step::Up(x, y) => format!("up:{x},{y}"),
                Step::Wait(ms) => format!("wait:{ms}"),
                Step::Look => {
                    command.arg(format!("tree:{looks}.txt"));
                    looks += 1;
                    format!("picture:{}.bmp", looks - 1)
                }
            };
            command.arg(argument);
        }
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
                return Ok(Err(Failure::tool(message)));
            }
            thread::sleep(Duration::from_millis(2));
        };
        if !status.success() {
            let said = fs::read_to_string(&said)?;
            let message = match said.trim() {
                "" => format!("the program ended on the device: {status}"),
                said => format!("on the device, the program {said}"),
            };
            return Ok(Err(Failure::tool(message)));
        }
        let mut all = Vec::new();
        for look in 0..looks {
            let picture = fs::read(folder.join(format!("{look}.bmp")))?;
            let tree = fs::read_to_string(folder.join(format!("{look}.txt")))?;
            all.extend(Seen::read(&picture, &tree, width, height));
        }
        Ok(Ok(all))
    }
}
