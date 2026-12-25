//! Pictures of a program at several moments: before anything is done, and after each action.

use mosaic_paint::{IRect, Pixmap};
use mosaic_scene::Size;

use super::pen::{Pen, Words};
use super::sheet::{self, Cell, Sheet};
use super::{EDGE, Fit, Picture, Room, choose, is_mostly_empty, scale_of_one};
use crate::stage::{Stage, bottom};

/// Pictures of the window of a stage, each taken when it looks like that.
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
    /// a `scale` they are as large as that.
    pub fn new(stage: &mut Stage, labels: &[String], scale: Option<f32>) -> Self {
        let size = stage.session().scene().window_size();
        let mut pen = Pen::new();
        let title = stage.name();
        let fit = Fit::from(scale);
        let picked = match labels {
            [] | [_] => choose(fit, |scale, room| scale_of_one(size, scale, room)),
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
                choose(fit, |scale, room| {
                    let plan = sheet.plan(scale, room);
                    (plan.scale == scale, plan.scale)
                })
            }
        };
        stage.session().rescale(picked);
        Self {
            scale: picked,
            is_smaller: scale.is_none() && picked < 1.0,
            title,
            is_dark: stage.play().around.dark,
            frames: Vec::new(),
            pen,
        }
    }

    /// Takes a picture of the window as it is now.
    pub fn take(&mut self, stage: &mut Stage, label: &str) {
        let session = stage.session();
        session.rescale(self.scale);
        self.frames.push(Frame {
            label: label.to_owned(),
            size: session.scene().window_size(),
            pixels: session.picture(),
            bottom: bottom(session),
        });
    }

    /// How many pictures there are.
    pub fn count(&self) -> usize {
        self.frames.len()
    }

    /// What a picture is of.
    pub fn label(&self, frame: usize) -> &str {
        &self.frames[frame].label
    }

    /// One of the pictures, with the whole window.
    pub fn single(&self, frame: usize) -> Picture {
        let pixels = self.frames[frame].pixels.clone();
        Picture {
            scale: self.scale,
            is_smaller: self.is_smaller,
            places: vec![pixels.bounds()],
            empty_below: vec![None],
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
        let places: Vec<IRect> = plan.cells.iter().map(|(place, ..)| *place).collect();
        for (frame, place) in self.frames.iter().zip(&places) {
            sheet::place(&mut pixels, &frame.pixels, *place);
        }
        Picture {
            pixels,
            scale: self.scale,
            is_smaller: self.is_smaller,
            empty_below: vec![empty; places.len()],
            places,
        }
    }
}

fn cell(label: &str, size: Size) -> Cell {
    Cell {
        size,
        label: vec![label.to_owned()],
    }
}
