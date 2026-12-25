//! Pictures of what is on a stage: each by itself, or all on one sheet with labels.

mod answer;
mod film;
mod pen;
mod sheet;
#[cfg(test)]
mod tests;

use mosaic_interp::tools::Session;
use mosaic_paint::{IRect, Pixmap, png};
use mosaic_scene::Size;

use self::pen::{Pen, Words};
use self::sheet::{Cell, Room, Sheet};
use super::{Notes, Play, Refusal, Stage, Subject, Surroundings};
use crate::workspace::Workspace;

pub use answer::{File, Rendered};
pub use film::Film;

/// The most pixels of a picture on its longer side, unless somebody asks for more. Models that look at pictures make larger ones
/// smaller, and people have to scroll.
pub const SIDE: f32 = 1568.0;

/// What a window has below its last view is left out on a sheet if it is more than this part of it.
const EMPTY: f32 = 0.4;
/// Shadows and rings reach over the edge of a view, in px.
const EDGE: f32 = 16.0;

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
/// workspace.set_modules(&[("a.mos", "component Save {\n  Button(\"Save\", on click {})\n}\n")]);
/// let subject = Subject::find(&workspace, "Save")?;
/// let around = Surroundings::read([("size", "200x60"), ("dark", "both")])?;
/// let mut shots = Shots::take(&workspace, &subject, &around)?;
/// assert_eq!([shots.label(0), shots.label(1)], ["light", "dark"]);
/// // Nobody has said how many pixels there are for each px, so there are as many as are good to look at.
/// let sheet = shots.sheet(None);
/// assert_eq!(sheet.scale, 2.0);
/// assert_eq!(sheet.places[0].width(), 400);
/// # Ok::<_, mosaic_tools::stage::Refusal>(())
/// ```
pub struct Shots {
    /// What is shown.
    pub subject: Subject,
    /// All of them, in the order in which they were asked for.
    pub all: Vec<Shot>,
    /// What is around all of them, for a heading.
    common: Vec<String>,
    /// How many that follow each other are the same but for one thing.
    group: usize,
    stages: Vec<Stage>,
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
    stage: usize,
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
    pub places: Vec<IRect>,
    /// For each shot, from which height in px on there is nothing, if that part was left out.
    pub empty_below: Vec<Option<f32>>,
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
        let mut all: Vec<Shot> = Vec::new();
        let mut stages = Vec::new();
        let mut last: Option<Play> = None;
        for around in around {
            let play = match &last {
                Some(play) => play.with(workspace, around)?,
                None => Play::new(workspace, subject, around)?,
            };
            last = Some(play.clone());
            let mut stage = Stage::of(play)?;
            for window in stage.session().windows() {
                stage.session().use_window(window);
                all.push(Shot {
                    name: stage.name(),
                    around: around.clone(),
                    size: stage.session().scene().window_size(),
                    notes: stage.notes(),
                    label: Vec::new(),
                    stage: stages.len(),
                    window,
                });
            }
            stages.push(stage);
        }
        let mut shots = Self {
            subject: subject.clone(),
            all,
            common: Vec::new(),
            group: 1,
            stages,
            pen: None,
        };
        shots.name();
        Ok(shots)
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
        // What is different between the first two is what changes with each picture, and a row ends where it begins again.
        let count = traits.len();
        let changes = |kind: &&usize| count > 1 && traits[0][**kind] != traits[1][**kind];
        let changing: Vec<usize> = different.iter().filter(changes).copied().collect();
        let begins = |at: &usize| {
            changing
                .iter()
                .all(|kind| traits[*at][*kind] == first[*kind])
        };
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
        if let [_] = self.all[..] {
            return self.single_that(0, fit);
        }
        let empty_below: Vec<Option<f32>> = match fit {
            Fit::Exact(_) => vec![None; self.all.len()],
            _ => (0..self.all.len())
                .map(|shot| self.empty_below(shot))
                .collect(),
        };
        let pen = self.pen.get_or_insert_with(Pen::new);
        let name = match self.all.first() {
            Some(first) if self.all.iter().all(|shot| shot.name == first.name) => {
                first.name.clone()
            }
            _ => self.subject.to_string(),
        };
        let common = format!("  {}", self.common.join(", "));
        let title = [(name.as_str(), true), (common.as_str(), false)];
        let title = title.map(|(text, is_strong)| Words { text, is_strong });
        let cells = self.all.iter().zip(&empty_below).map(|(shot, empty)| {
            let mut label = shot.label.clone();
            label.extend(empty.map(|from| format!("empty below {from}px")));
            let height = empty.map_or(shot.size.height, |from| from + EDGE);
            let size = Size::new(shot.size.width, height);
            Cell { size, label }
        });
        let cells: Vec<Cell> = cells.collect();
        let mut sheet = Sheet {
            pen: &mut *pen,
            title: &title,
            cells: &cells,
            group: self.group,
        };
        let plan = choose(fit, |scale, room| {
            let plan = sheet.plan(scale, room);
            (plan.scale == scale, plan)
        });
        let is_dark = self.all.iter().all(|shot| shot.around.dark);
        let mut pixels = plan.paint(pen, is_dark);
        let places: Vec<IRect> = plan.cells.iter().map(|(place, ..)| *place).collect();
        for (shot, place) in places.iter().enumerate() {
            let picture = self.paint(shot, plan.scale, cells[shot].size.height);
            sheet::place(&mut pixels, &picture, *place);
        }
        Picture {
            pixels,
            is_smaller: !matches!(fit, Fit::Exact(_)) && plan.scale < 1.0,
            scale: plan.scale,
            places,
            empty_below,
        }
    }

    /// One of them, without anything around it. `scale` is as for [`Self::sheet`].
    pub fn single(&mut self, shot: usize, scale: Option<f32>) -> Picture {
        self.single_that(shot, scale.into())
    }

    fn single_that(&mut self, shot: usize, fit: Fit) -> Picture {
        let Size { width, height } = self.all[shot].size;
        let scale = choose(fit, |scale, room| scale_of_one(self.all[shot].size, scale, room));
        let pixels = self.paint(shot, scale, height);
        Picture {
            is_smaller: !matches!(fit, Fit::Exact(_)) && scale < 1.0,
            scale,
            places: vec![pixels.bounds()],
            empty_below: vec![None],
            pixels,
        }
    }

    /// A shot down to a height in px.
    fn paint(&mut self, shot: usize, scale: f32, height: f32) -> Pixmap {
        let session = self.session(shot);
        session.rescale(scale);
        session.picture_down_to(height)
    }

    fn session(&mut self, shot: usize) -> &mut Session {
        let Shot { stage, window, .. } = self.all[shot];
        let session = self.stages[stage].session();
        session.use_window(window);
        session
    }

    /// Where the views of a shot end, if so much is empty below them that nobody has to see it.
    fn empty_below(&mut self, shot: usize) -> Option<f32> {
        let height = self.all[shot].size.height;
        let from = super::bottom(self.session(shot))?.max(0.0).ceil();
        let end = from + EDGE;
        if !is_mostly_empty(from, height) {
            return None;
        }
        // Views can paint outside of their place.
        let picture = self.paint(shot, 1.0, height);
        let below = &picture.pixels()[end as usize * picture.width() as usize..];
        let is_empty = below.iter().all(|pixel| *pixel == below[0]);
        is_empty.then_some(from)
    }
}

/// Finds out how many pixels there are for each px. `plan` says what comes out of so many with so much room, and whether it fits.
fn choose<T>(fit: Fit, mut plan: impl FnMut(f32, Room) -> (bool, T)) -> T {
    let room = |side, pixels| Room {
        width: side,
        height: side,
        pixels,
    };
    match fit {
        Fit::Good => {}
        Fit::Exact(scale) => return plan(scale, room(super::MOST, f32::INFINITY)).1,
        Fit::Within(scale, room) => return plan(scale, room).1,
    }
    match plan(2.0, room(SIDE, SHARP)) {
        (true, plan) => plan,
        (false, _) => plan(1.0, room(SIDE, f32::INFINITY)).1,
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
            Trait::Usual(props),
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
            of(
                around.services.is_empty(),
                services.collect::<Vec<_>>().join(", "),
            ),
            match around.described_after() {
                Some(after) => Trait::Said(after),
                None => Trait::Usual("at the start".into()),
            },
        ]
    }
}
