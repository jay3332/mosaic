//! Pictures of a program at several moments: before anything is done, and after each action.

use mosaic_live::{Lost, Moment, Program};
use mosaic_paint::Pixmap;
use mosaic_scene::Size;

use super::pen::{Pen, Words};
use super::sheet::{self, Cell, Sheet};
use super::{
    EDGE, Fit, Picture, Place, Room, choose, is_mostly_empty, most_of, paint, scale_of_one,
};
use crate::stage::{Surroundings, heading};

/// Pictures of the window of a program, each taken when it looks like that.
pub struct Film {
    /// How many pixels there are for each px.
    scale: f32,
    /// Nobody has said how many, and there would be more if there were room.
    is_smaller: bool,
    title: String,
    is_dark: bool,
    frames: Vec<Frame>,
    pen: Pen,
}

/// One picture.
struct Frame {
    label: String,
    size: Size,
    pixels: Pixmap,
    /// Where the views end, if nothing is in front of them.
    bottom: Option<f32>,
}

impl Film {
    /// Gets ready for pictures with these labels, but takes none yet. How many there are decides how large they can be on one sheet. With
    /// a `scale` they are as large as that. `moment` is how the program is before the first one.
    pub fn new(
        moment: &Moment,
        around: &Surroundings,
        labels: &[String],
        scale: Option<f32>,
    ) -> Self {
        let mut windows = moment.windows.iter();
        let window = windows.find(|window| window.number == moment.window);
        let [width, height] = window.map_or([1.0; 2], |window| window.size);
        let size = Size::new(width, height);
        let most = most_of(moment);
        let mut pen = Pen::new();
        let title = heading(moment);
        let fit = Fit::from(scale);
        let picked = match labels {
            [] | [_] => choose(fit, most, |scale, room| scale_of_one(size, scale, room)),
            labels => {
                let cells = labels
                    .iter()
                    .map(|label| cell(label, size))
                    .collect::<Vec<_>>();
                let words = [Words {
                    text: &title,
                    is_strong: true,
                }];
                let mut sheet = Sheet {
                    pen: &mut pen,
                    title: &words,
                    cells: &cells,
                    group: 0,
                };
                choose(fit, most, |scale, room| {
                    let plan = sheet.plan(scale, room);
                    (plan.scale == scale, plan.scale)
                })
            }
        };
        Self {
            scale: picked,
            is_smaller: scale.is_none() && picked < 1.0,
            title,
            is_dark: around.dark,
            frames: Vec::new(),
            pen,
        }
    }

    /// Takes a picture of a window as it is now. One that is closed looks as it did last.
    pub fn take(
        &mut self,
        program: &mut dyn Program,
        window: u32,
        label: &str,
    ) -> Result<(), Lost> {
        let (moment, pixels) = paint(program, window, self.scale, None)?;
        let last = self.frames.last();
        let mut windows = moment.windows.iter();
        let window = windows.find(|one| one.number == window);
        let size = match (window, last) {
            (Some(window), _) => Size::new(window.size[0], window.size[1]),
            (None, Some(last)) => last.size,
            (None, None) => Size::default(),
        };
        let pixels = pixels.or_else(|| last.map(|last| last.pixels.clone()));
        self.frames.push(Frame {
            label: label.to_owned(),
            size,
            pixels: pixels.unwrap_or_else(|| Pixmap::new(1, 1)),
            bottom: window.and_then(|window| window.bottom),
        });
        Ok(())
    }

    /// How many pictures there are.
    pub fn count(&self) -> usize {
        self.frames.len()
    }

    /// One of the pictures, with the whole window.
    pub(in crate::stage) fn single(&self, frame: usize) -> Picture {
        let pixels = self.frames[frame].pixels.clone();
        Picture {
            scale: self.scale,
            is_smaller: self.is_smaller,
            places: vec![Place::whole(&pixels)],
            pixels,
        }
    }

    /// All in one picture, each with its label. What is empty below the lowest view of all is left out if that is much.
    ///
    /// # Panics
    /// If no picture was taken.
    pub fn sheet(&mut self) -> Picture {
        if let [_] = self.frames[..] {
            return self.single(0);
        }
        let bottoms: Option<Vec<f32>> = self.frames.iter().map(|frame| frame.bottom).collect();
        let lowest = bottoms.map(|all| all.into_iter().fold(0.0, f32::max).ceil());
        let highest = self
            .frames
            .iter()
            .map(|frame| frame.size.height)
            .fold(0.0, f32::max);
        let empty = lowest.filter(|lowest| is_mostly_empty(*lowest, highest));
        let cells = self.frames.iter().map(|frame| {
            let height = empty.map_or(frame.size.height, |from| {
                (from + EDGE).min(frame.size.height)
            });
            cell(&frame.label, Size::new(frame.size.width, height))
        });
        let cells: Vec<Cell> = cells.collect();
        let title = [Words {
            text: &self.title,
            is_strong: true,
        }];
        let pen = &mut self.pen;
        let mut sheet = Sheet {
            pen,
            title: &title,
            cells: &cells,
            group: 0,
        };
        // They are painted already, so they need the room that they need.
        let plan = sheet.plan(self.scale, Room::ENDLESS);
        let mut pixels = plan.paint(&mut self.pen, self.is_dark);
        let places = self.frames.iter().zip(&plan.cells).map(|(frame, placed)| {
            sheet::place(&mut pixels, &frame.pixels, placed);
            Place {
                empty_below: empty,
                ..Place::of(placed, &frame.pixels)
            }
        });
        let places = places.collect();
        Picture {
            pixels,
            scale: self.scale,
            is_smaller: self.is_smaller,
            places,
        }
    }
}

fn cell(label: &str, size: Size) -> Cell {
    Cell {
        size,
        label: vec![label.to_owned()],
        columns: Vec::new(),
    }
}
