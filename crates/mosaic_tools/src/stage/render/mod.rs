//! Pictures of what is in a window: each by itself, or all on one sheet with labels.

mod answer;
// There is no terminal in a browser, so `Play::is_in_cells` never holds there.
#[cfg_attr(target_family = "wasm", path = "no_cells.rs")]
mod cells;
mod film;
mod pen;
mod sheet;
mod still;
#[cfg(test)]
mod tests;

use std::ops::Range;

use mosaic_live::{Lost, Moment, Program};
use mosaic_paint::{IRect, Pixmap, png};
use mosaic_scene::Size;

use self::pen::{Pen, Words};
use self::sheet::{Cell, Placed, Room, Sheet};
use self::still::{Still, most_of, paint};
use super::{Notes, Play, Refusal, Stage, Subject, Surroundings, seen};
use crate::workspace::Workspace;

pub(super) use cells::{fonts as terminal_fonts, in_cells};

pub use answer::{File, Rendered};
pub use film::Film;

/// The most pixels of a picture on its longer side, unless somebody asks for more. Models that look at pictures make larger ones
/// smaller, and people have to scroll.
pub const SIDE: f32 = 1568.0;

/// What a window has below its last view is left out on a sheet if it is more than this part of it.
const EMPTY: f32 = 0.4;
/// Shadows and rings reach over the edge of a view, in px.
const EDGE: f32 = 16.0;

/// With fewer pixels for each px than this, text can't be read any more, and high windows come in columns.
const SMALL: f32 = 0.7;
/// Columns have to make a sheet so much larger.
const WORTH: f32 = 1.2;
/// The most columns.
const MOST_COLUMNS: usize = 12;

/// Two pixels for each px are easier to read, as long as the picture has fewer pixels than this. More would be a waste of the room
/// that an agent has.
const SHARP: f32 = 600_000.0;

/// What somebody would see, with each of the surroundings and in each window, ready to be painted.
///
/// ```
/// use mosaic_tools::Workspace;
/// use mosaic_tools::stage::{Shots, Subject, Surroundings};
///
/// let mut workspace = Workspace::in_memory("app");
/// workspace.set_modules(&[("a.mos", "component Save {\n  Button(\"Save\", on click {})\n}\nimport std.ui.{Button}\n")]);
/// let subject = Subject::find(&workspace, "Save")?;
/// let around = Surroundings::read([("size", "200x60"), ("dark", "both")])?;
/// let mut shots = Shots::take(&workspace, &subject, &around)?;
/// assert_eq!([shots.label(0), shots.label(1)], ["light", "dark"]);
/// // Nobody has said how many pixels there are for each px, so there are as many as are good to look at.
/// let sheet = shots.sheet(None);
/// assert_eq!(sheet.scale, 2.0);
/// assert_eq!(sheet.places[0].area.width(), 400);
/// # Ok::<_, mosaic_tools::stage::Refusal>(())
/// ```
pub struct Shots {
    /// What all of them are called together.
    pub title: String,
    /// All of them, in the order in which they were asked for.
    pub all: Vec<Shot>,
    /// What is around all of them, for a heading.
    common: Vec<String>,
    /// How many that follow each other are the same but for one thing.
    group: usize,
    programs: Vec<Box<dyn Program>>,
    /// The most pixels for each px that there are.
    most: f32,
    pen: Option<Pen>,
}

/// One window with some surroundings.
#[derive(Clone, Debug)]
pub struct Shot {
    /// What it is called: the component, or the app with its address and the title of the window.
    pub name: String,
    /// What is around it.
    pub around: Surroundings,
    /// The size of the window.
    pub size: Size,
    /// What is wrong, and what is made up.
    pub notes: Notes,
    /// What is different about it.
    label: Vec<String>,
    /// How far down its views reach, if nothing is in front of them.
    bottom: Option<f32>,
    /// Which of the programs it is in.
    program: usize,
    window: u32,
}

/// Something that was painted.
#[derive(Clone, Debug)]
pub struct Picture {
    /// The pixels.
    pub pixels: Pixmap,
    /// How many pixels there are for each px.
    pub scale: f32,
    /// Whether it would be larger if there were room.
    pub is_smaller: bool,
    /// Where each shot is.
    pub places: Vec<Place>,
}

/// Where a shot is on a picture, and how much of it.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    /// All of it, in pixels.
    pub area: IRect,
    /// In how many columns it is, because it would be too small to read in one. They go on at the top of the next.
    pub columns: usize,
    /// From which height in px on there is nothing in the window, if that part was left out.
    pub empty_below: Option<f32>,
    /// It is all of one color, so there is nothing to be seen.
    pub is_blank: bool,
}

impl Place {
    /// A picture without anything around it.
    fn whole(picture: &Pixmap) -> Self {
        Self {
            area: picture.bounds(),
            columns: 1,
            empty_below: None,
            is_blank: is_even(picture.pixels()),
        }
    }

    fn of(placed: &Placed, picture: &Pixmap) -> Self {
        Self {
            area: placed.area,
            columns: placed.parts.len(),
            ..Self::whole(picture)
        }
    }
}

/// Whether all pixels are the same.
fn is_even(pixels: &[u32]) -> bool {
    pixels.iter().all(|pixel| *pixel == pixels[0])
}

/// The middle of the rows without anything that are nearest to a height, and not farther away than `most`. If there are none, that
/// height.
fn end_near(free: &[bool], height: f32, most: f32) -> f32 {
    let (at, most) = (height as usize, most as usize);
    let is_free = |row: usize| free.get(row).copied().unwrap_or(false);
    let near = (0..most).flat_map(|far| [at.saturating_sub(far), at + far]);
    let Some(row) = near.into_iter().find(|row| is_free(*row)) else {
        return at as f32;
    };
    let above = (0..row).rev().take_while(|row| is_free(*row)).count();
    let below = (row + 1..free.len())
        .take_while(|row| is_free(*row))
        .count();
    (row - above + (above + below).div_ceil(2)) as f32
}

/// How large a picture is to be.
#[derive(Clone, Copy)]
enum Fit {
    /// As good to look at as possible.
    Good,
    /// So many pixels for each px, however many these are.
    Exact(f32),
    /// The same, or fewer if there is no room for them.
    Within(f32, Room),
}

impl From<Option<f32>> for Fit {
    fn from(scale: Option<f32>) -> Self {
        scale.map_or(Self::Good, Self::Exact)
    }
}

impl Picture {
    /// The picture as a file.
    pub fn png(&self) -> Vec<u8> {
        png::encode(&self.pixels)
    }
}

impl Shots {
    /// Shows something with each of the surroundings.
    pub fn take(
        workspace: &Workspace,
        subject: &Subject,
        around: &[Surroundings],
    ) -> Result<Self, Refusal> {
        let mut shots = Self::new(subject.to_string());
        let mut last: Option<Play> = None;
        for around in around {
            let play = match &last {
                Some(play) => play.with(workspace, around)?,
                None => Play::new(workspace, subject, around)?,
            };
            last = Some(play.clone());
            let mut stage = Stage::to_look_at(play)?;
            let moments = seen::each_window(&mut stage, None, None);
            let moments = moments.expect("a stage always answers");
            // The end of a test can have others than were asked for.
            let around = stage.play().around.clone();
            let has_failed_test = stage.has_failed_test();
            shots.add(Box::new(stage), moments, Some(&around));
            if has_failed_test {
                // With something else around it, it would only fail again.
                break;
            }
        }
        shots.name();
        Ok(shots)
    }

    /// Shows a program that is running: one of its windows, or all of them. It is only asked now, so everything is from the same moment.
    ///
    /// # Errors
    /// When it doesn't answer.
    pub fn running(program: &mut dyn Program, window: Option<u32>) -> Result<Self, Lost> {
        let still = Still::take(program, window)?;
        let mut shots = Self::new(still.name());
        let moments = still.moments.clone();
        shots.add(Box::new(still), moments, None);
        shots.name();
        Ok(shots)
    }

    fn new(title: String) -> Self {
        Self {
            title,
            all: Vec::new(),
            common: Vec::new(),
            group: 1,
            programs: Vec::new(),
            most: f32::INFINITY,
            pen: None,
        }
    }

    /// Adds the windows of a program. `around` is what is around it, if that isn't up to the program to say.
    fn add(
        &mut self,
        program: Box<dyn Program>,
        moments: Vec<Moment>,
        around: Option<&Surroundings>,
    ) {
        for mut moment in moments {
            let mut windows = moment.windows.iter();
            let Some(window) = windows.find(|window| window.number == moment.window) else {
                continue;
            };
            self.most = self.most.min(most_of(&moment));
            self.all.push(Shot {
                name: super::heading(&moment),
                around: around.cloned().unwrap_or_else(|| super::around(&moment)),
                size: Size::new(window.size[0], window.size[1]),
                bottom: window.bottom,
                label: Vec::new(),
                program: self.programs.len(),
                window: window.number,
                notes: Notes::of(&mut moment),
            });
        }
        self.programs.push(program);
    }

    /// Finds out what the shots have in common, and what is different about each.
    fn name(&mut self) {
        let props = Surroundings::different_props(self.all.iter().map(|shot| &shot.around));
        let traits = self
            .all
            .iter()
            .zip(props)
            .map(|(shot, props)| shot.traits(props));
        let traits: Vec<_> = traits.collect();
        let Some(first) = traits.first() else {
            return;
        };
        let mut different = Vec::new();
        for (kind, one) in first.iter().enumerate() {
            if traits.iter().any(|traits| traits[kind] != *one) {
                different.push(kind);
            } else if let Trait::Said(text) = one {
                self.common.push(text.clone());
            }
        }
        for (shot, traits) in self.all.iter_mut().zip(&traits) {
            let texts = different.iter().map(|kind| match &traits[*kind] {
                Trait::Said(text) | Trait::Usual(text) => text.clone(),
            });
            shot.label = texts.filter(|text| !text.is_empty()).collect();
        }
        // What is different between the first two is what changes with each picture, and a row ends where it begins again. With the same
        // width, others can be higher.
        let count = traits.len();
        let is_as_first = |at: usize, kind: usize| match kind {
            SIZE => self.all[at].around.size == self.all[0].around.size,
            _ => traits[at][kind] == first[kind],
        };
        let changes = |kind: &&usize| count > 1 && !is_as_first(1, **kind);
        let changing: Vec<usize> = different.iter().filter(changes).copied().collect();
        let begins = |at: &usize| changing.iter().all(|kind| is_as_first(*at, *kind));
        let group = (1..count).find(begins).unwrap_or(count);
        self.group = if count.is_multiple_of(group) {
            group
        } else {
            count
        };
    }

    /// What is different about a shot: `390x844, dark`. Empty if there is only one.
    pub fn label(&self, shot: usize) -> String {
        self.all[shot].label.join(", ")
    }

    /// All in one picture. If there is only one shot, it is that, without anything around it. Otherwise each has a label with what is
    /// different about it.
    ///
    /// Without a `scale`, there are as many pixels for each px as are good to look at, and at most [`SIDE`] on the longer side. If most
    /// of a window is empty below what is in it, that part is left out then, and the label says so.
    pub fn sheet(&mut self, scale: Option<f32>) -> Picture {
        self.sheet_that(scale.into())
    }

    /// The same for a place with so many pixels from side to side and from top to bottom, such as a terminal. There are at most `scale`
    /// of them for each px.
    pub fn sheet_within(&mut self, scale: f32, (width, height): (i32, i32)) -> Picture {
        let room = Room {
            width: width as f32,
            height: height as f32,
            pixels: f32::INFINITY,
        };
        self.sheet_that(Fit::Within(scale, room))
    }

    fn sheet_that(&mut self, fit: Fit) -> Picture {
        match self.all.len() {
            1 => self.single_that(0, fit),
            count => self.sheet_of(0..count, fit),
        }
    }

    /// One of them, without anything around it. `scale` is as for [`Self::sheet`]. One that would get too small to read because it is so
    /// high comes in columns, also as there.
    pub fn single(&mut self, shot: usize, scale: Option<f32>) -> Picture {
        self.single_that(shot, scale.into())
    }

    fn single_that(&mut self, shot: usize, fit: Fit) -> Picture {
        let size = self.all[shot].size;
        let scale = choose(fit, self.most, |scale, room| {
            scale_of_one(size, scale, room)
        });
        let is_free = !matches!(fit, Fit::Exact(_));
        if is_free && scale < SMALL && size.height > size.width {
            let sheet = self.sheet_of(shot..shot + 1, fit);
            if sheet.places[0].columns > 1 {
                return sheet;
            }
        }
        let pixels = self.paint(shot, scale, size.height);
        Picture {
            is_smaller: is_free && scale < 1.0,
            scale,
            places: vec![Place::whole(&pixels)],
            pixels,
        }
    }

    /// Some that follow each other with their labels.
    fn sheet_of(&mut self, shots: Range<usize>, fit: Fit) -> Picture {
        let is_free = !matches!(fit, Fit::Exact(_));
        let empty_below = shots.clone().map(|shot| match is_free {
            true => self.empty_below(shot),
            false => None,
        });
        let empty_below: Vec<Option<f32>> = empty_below.collect();
        let some = &self.all[shots.clone()];
        let name = match &some[0].name {
            name if some.iter().all(|shot| shot.name == *name) => name.clone(),
            _ => self.title.clone(),
        };
        let mut common = self.common.clone();
        if let [only] = some {
            common.extend(only.label.iter().cloned());
        }
        let common = format!("  {}", common.join(", "));
        let title = [(name.as_str(), true), (common.as_str(), false)];
        let title = title.map(|(text, is_strong)| Words { text, is_strong });
        let cells = some.iter().zip(&empty_below).map(|(shot, empty)| {
            let is_only = some.len() == 1;
            let mut label = if is_only {
                Vec::new()
            } else {
                shot.label.clone()
            };
            label.extend(empty.map(|from| format!("empty below {from}px")));
            let height = empty.map_or(shot.size.height, |from| from + EDGE);
            Cell {
                size: Size::new(shot.size.width, height),
                label,
                columns: Vec::new(),
            }
        });
        let mut cells: Vec<Cell> = cells.collect();
        let is_dark = some.iter().all(|shot| shot.around.dark);
        let group = if some.len() == 1 { 1 } else { self.group };
        let mut pen = self.pen.take().unwrap_or_else(Pen::new);
        let most = self.most;
        let mut plan = |cells: &[Cell]| {
            let mut sheet = Sheet {
                pen: &mut pen,
                title: &title,
                cells,
                group,
            };
            choose(fit, most, |scale, room| {
                let plan = sheet.plan(scale, room);
                (plan.scale == scale, plan)
            })
        };
        let mut best = plan(&cells);
        if is_free && best.scale < SMALL {
            for folded in self.folded(shots.start, &cells) {
                let plan = plan(&folded);
                if plan.scale > best.scale * WORTH {
                    (best, cells) = (plan, folded);
                }
            }
        }
        let mut pixels = best.paint(&mut pen, is_dark);
        self.pen = Some(pen);
        let all = shots.zip(&best.cells).zip(cells.iter().zip(empty_below));
        let places = all.map(|((shot, placed), (cell, empty_below))| {
            let picture = self.paint(shot, best.scale, cell.size.height);
            sheet::place(&mut pixels, &picture, placed);
            Place {
                empty_below,
                ..Place::of(placed, &picture)
            }
        });
        let places = places.collect();
        Picture {
            is_smaller: is_free && best.scale < 1.0,
            scale: best.scale,
            places,
            pixels,
        }
    }

    /// The same with the highest ones in more and more columns. Where one ends there is nothing if possible, so that no line of text is
    /// cut in two.
    fn folded(&mut self, first: usize, cells: &[Cell]) -> Vec<Vec<Cell>> {
        let highest = cells
            .iter()
            .map(|cell| cell.size.height)
            .fold(0.0, f32::max);
        let mut free_rows: Vec<Option<Vec<bool>>> = vec![None; cells.len()];
        let mut all = Vec::new();
        for count in 2..=MOST_COLUMNS {
            let high = highest / count as f32;
            // Not even as high as wide: more columns don't help any more.
            if cells.iter().all(|cell| high < cell.size.width / 2.0) {
                break;
            }
            let mut folded = cells.to_vec();
            for (at, cell) in folded.iter_mut().enumerate() {
                let height = cell.size.height;
                let count = (height / high - 0.1).ceil();
                if count < 2.0 {
                    continue;
                }
                let free = free_rows[at].get_or_insert_with(|| self.free_rows(first + at, height));
                let mut from = 0.0;
                for column in 1..=count as usize {
                    let to = match column as f32 {
                        column if column == count => height,
                        column => end_near(free, height * column / count, height / count / 5.0),
                    };
                    cell.columns.push((from, to));
                    from = to;
                }
                cell.label.push(format!("in {count} columns"));
            }
            all.push(folded);
        }
        all
    }

    /// Which rows of a shot have only one color.
    fn free_rows(&mut self, shot: usize, height: f32) -> Vec<bool> {
        let picture = self.paint(shot, 1.0, height);
        let rows = picture.pixels().chunks(picture.width().max(1) as usize);
        rows.map(is_even).collect()
    }

    /// A shot down to a height in px.
    fn paint(&mut self, shot: usize, scale: f32, height: f32) -> Pixmap {
        let shot = &self.all[shot];
        let program = &mut *self.programs[shot.program];
        let painted = paint(program, shot.window, scale, Some(height));
        // They are on a stage or were there before, so they always answer.
        let picture = painted.ok().and_then(|(_, picture)| picture);
        picture.unwrap_or_else(|| Pixmap::new(1, 1))
    }

    /// Where the views of a shot end, if so much is empty below them that nobody has to see it.
    fn empty_below(&mut self, shot: usize) -> Option<f32> {
        let height = self.all[shot].size.height;
        let from = self.all[shot].bottom?.max(0.0).ceil();
        let end = from + EDGE;
        if !is_mostly_empty(from, height) {
            return None;
        }
        // Views can paint outside of their place.
        let picture = self.paint(shot, 1.0, height);
        let below = &picture.pixels()[end as usize * picture.width() as usize..];
        is_even(below).then_some(from)
    }
}

/// Finds out how many pixels there are for each px, but at most `most`. `plan` says what comes out of so many with so much room, and whether
/// it fits.
fn choose<T>(fit: Fit, most: f32, mut plan: impl FnMut(f32, Room) -> (bool, T)) -> T {
    let room = |side, pixels| Room {
        width: side,
        height: side,
        pixels,
    };
    match fit {
        Fit::Good => {}
        Fit::Exact(scale) => return plan(scale.min(most), room(super::MOST, f32::INFINITY)).1,
        Fit::Within(scale, room) => return plan(scale.min(most), room).1,
    }
    match plan(2.0_f32.min(most), room(SIDE, SHARP)) {
        (true, plan) => plan,
        (false, _) => plan(1.0_f32.min(most), room(SIDE, f32::INFINITY)).1,
    }
}

/// How many pixels for each px a single picture gets, and whether these are as many as asked for.
fn scale_of_one(Size { width, height }: Size, scale: f32, room: Room) -> (bool, f32) {
    let (wide, high) = ((width * scale).round(), (height * scale).round());
    let fits = wide <= room.width && high <= room.height && wide * high <= room.pixels;
    match fits {
        true => (true, scale),
        false => (false, (room.width / width).min(room.height / height)),
    }
}

/// Whether so much is empty below the last view of a window that nobody has to see it.
fn is_mostly_empty(from: f32, height: f32) -> bool {
    height - from - EDGE >= height * EMPTY
}

/// Which of the [traits](Shot::traits) is the size.
const SIZE: usize = 1;

/// Something about a shot.
#[derive(PartialEq)]
enum Trait {
    /// Worth saying in any case.
    Said(String),
    /// Only worth saying where others are different.
    Usual(String),
}

impl Shot {
    /// Everything that can be different, always in the same order.
    fn traits(&self, props: String) -> Vec<Trait> {
        let (around, usual) = (&self.around, Surroundings::default());
        let of = |is_usual: bool, text: String| match is_usual {
            true => Trait::Usual(text),
            false => Trait::Said(text),
        };
        let yes = |is_it: bool, text: &str| match is_it {
            true => Trait::Said(text.into()),
            false => Trait::Usual(String::new()),
        };
        let services = around.services.iter();
        let services = services.map(|(service, by)| format!("{service}={by}"));
        vec![
            // Windows of an app have names of their own.
            Trait::Usual(self.name.clone()),
            Trait::Said(format!("{}x{}", self.size.width, self.size.height)),
            match around.dark {
                true => Trait::Said("dark".into()),
                false => Trait::Usual("light".into()),
            },
            match &around.theme {
                Some(theme) => Trait::Said(theme.clone()),
                None => Trait::Usual("usual theme".into()),
            },
            of(around.language == usual.language, around.language.clone()),
            yes(around.rtl == Some(true), "from right to left"),
            of(
                around.text_scale == 1.0,
                format!("text {}x", around.text_scale),
            ),
            yes(around.reduced_motion, "reduced motion"),
            yes(around.touch, "touch"),
            yes(around.terminal, "terminal"),
            of(
                around.services.is_empty(),
                services.collect::<Vec<_>>().join(", "),
            ),
            match around.described_after() {
                Some(after) => Trait::Said(after),
                None => Trait::Usual("at the start".into()),
            },
            // They can be long, and a label ends where there is no more room.
            Trait::Usual(props),
        ]
    }
}
