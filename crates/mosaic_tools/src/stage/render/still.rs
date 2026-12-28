//! Pictures as programs give them, and a program that is running at one moment.

use mosaic_image::Pixels;
use mosaic_live::{Lost, Moment, Paint, Program, Question};
use mosaic_paint::Pixmap;

use crate::stage::seen;

/// The most pixels for each px that a program can give. A stage has as many as anybody wants.
pub(super) fn most_of(moment: &Moment) -> f32 {
    let mut windows = moment.windows.iter();
    let window = windows.find(|window| window.number == moment.window);
    match window {
        Some(window) if !moment.is_still && window.scale > 0.0 => window.scale,
        _ => f32::INFINITY,
    }
}

/// Asks for a picture with so many pixels for each px, all of it or down to a height in px. There is none if the window is closed.
pub(super) fn paint(
    program: &mut dyn Program,
    window: u32,
    scale: f32,
    down_to: Option<f32>,
) -> Result<(Moment, Option<Pixmap>), Lost> {
    let mut moment = program.ask(&Question {
        window: Some(window),
        paint: Some(Paint {
            scale: Some(scale),
            down_to,
        }),
        ..Question::default()
    })?;
    let picture = moment.picture.take();
    let picture = picture.map(|picture| scaled(picture, scale)).transpose()?;
    Ok((moment, picture))
}

/// The same picture with other pixels for each px, if it doesn't have that many.
fn scaled(picture: mosaic_live::Pixels, scale: f32) -> Result<Pixmap, Lost> {
    let failed = || Lost::Broken("the picture can't be read".to_owned());
    let mut pixels = Pixels {
        width: picture.width,
        height: picture.height,
        data: picture.data,
    };
    if picture.scale != scale {
        let side = |side: u32| (side as f32 * scale / picture.scale).round().max(1.0) as u32;
        let (width, height) = (side(pixels.width), side(pixels.height));
        pixels = mosaic_image::resample(&pixels, width, height).map_err(|_| failed())?;
    }
    let (words, _) = pixels.data.as_chunks::<4>();
    let words = words.iter().map(|word| u32::from_le_bytes(*word)).collect();
    Pixmap::from_pixels(pixels.width, pixels.height, words).ok_or_else(failed)
}

/// A program that is running, as it was when somebody looked. It answers questions about its windows and for pictures, so a sheet can be
/// planned while the program goes on.
pub(super) struct Still {
    /// Each with a picture of its window.
    pub moments: Vec<Moment>,
}

impl Still {
    /// Looks at one window of a program, or at all.
    pub fn take(program: &mut dyn Program, window: Option<u32>) -> Result<Self, Lost> {
        let paint = Some(Paint::default());
        let moments = seen::each_window(program, window, paint)?;
        Ok(Self { moments })
    }

    /// What the program is called.
    pub fn name(&self) -> String {
        let first = self.moments.first();
        first.map_or(String::new(), |moment| moment.name.clone())
    }
}

impl Program for Still {
    fn ask(&mut self, question: &Question) -> Result<Moment, Lost> {
        let mut moments = self.moments.iter();
        let is_it = |moment: &&Moment| question.window.is_none_or(|window| moment.window == window);
        let mut moment = moments.find(is_it).cloned().ok_or(Lost::Ended)?;
        let Some(paint) = question.paint else {
            moment.picture = None;
            return Ok(moment);
        };
        if let (Some(picture), Some(down_to)) = (&mut moment.picture, paint.down_to) {
            // Only the upper part.
            let rows = (down_to * picture.scale).round().max(1.0) as u32;
            picture.height = picture.height.min(rows);
            let bytes = picture.width as usize * picture.height as usize * 4;
            picture.data.truncate(bytes);
        }
        Ok(moment)
    }
}
