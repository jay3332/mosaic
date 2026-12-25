//! Pictures and icons.

use std::rc::Rc;

use mosaic_abi::Fit;
use mosaic_paint::{Affine, Image, Numbers, Path, Pixmap, Rect as PxRect, Sampled};

use crate::glyphs::QuickMap;
use crate::{Icon, ImageRef, Size, Str};

/// A picture that is ready to be painted.
#[derive(Clone, Debug)]
pub struct Picture {
    /// Its pixels.
    pub image: Rc<Image>,
    /// Its natural size in px. A picture made for sharp screens has more pixels than that.
    pub size: Size,
    /// The numbers that it was made of, which a function for pixels reads instead of the colors.
    pub numbers: Option<Rc<Numbers>>,
}

impl Picture {
    /// A picture whose pixels are one px large.
    pub fn new(image: Image) -> Self {
        let size = Size::new(image.width() as f32, image.height() as f32);
        Self {
            image: Rc::new(image),
            size,
            numbers: None,
        }
    }

    /// A picture made of numbers. It is gray, from 0 for black to 1 for white.
    pub fn of_numbers(numbers: Numbers) -> Self {
        let mut pixmap = Pixmap::new(numbers.width(), numbers.height());
        for (pixel, value) in pixmap.pixels_mut().iter_mut().zip(numbers.values()) {
            // NaN is black.
            let gray = (value.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
            *pixel = u32::from_le_bytes([gray, gray, gray, 255]);
        }
        Self {
            numbers: Some(Rc::new(numbers)),
            ..Self::new(Image::new(pixmap))
        }
    }

    /// What a function for pixels reads.
    pub(crate) fn sampled(&self) -> Sampled<'_> {
        match &self.numbers {
            Some(numbers) => Sampled::Numbers(numbers),
            None => Sampled::Colors(&self.image),
        }
    }
}

/// What an `Image` node has.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct ImageNode {
    pub source: ImageRef,
    pub fit: Fit,
}

impl Default for ImageNode {
    fn default() -> Self {
        Self {
            source: ImageRef(0),
            fit: Fit::Cover,
        }
    }
}

/// What an `Icon` node has.
#[derive(Debug)]
pub(crate) struct IconNode {
    pub icon: Rc<Icon>,
    /// Thickness of its lines at its own size, or 0 when it is filled.
    pub lines: f32,
    /// Tells its path from others.
    pub number: u32,
    pub path: Rc<Path>,
    /// The path is that of the mirror.
    pub mirrored: bool,
}

impl PartialEq for IconNode {
    fn eq(&self, other: &Self) -> bool {
        // Equal data has the same number as long as both exist.
        self.number == other.number
            && self.lines == other.lines
            && self.icon.size == other.icon.size
            && self.icon.fill_rule == other.icon.fill_rule
            // The next change of the direction asks for it.
            && self.icon.mirrors == other.icon.mirrors
    }
}

/// More icons than this are only kept while they are used.
const MOST_ICONS: usize = 1024;

struct Parsed {
    /// Keeps the address in use.
    _text: Str,
    path: Rc<Path>,
}

/// Pictures by the numbers the host gave them, and icons that were read.
#[derive(Default)]
pub(crate) struct Pictures {
    /// `None` for those the host was asked for.
    images: QuickMap<u32, Option<Picture>>,
    /// Asked for since the last time the host was told.
    pub wanted: Vec<ImageRef>,
    icons: Vec<Option<Parsed>>,
    /// Where the path data of an icon is in memory and the size of the mirror it is seen in, or 0, and the number of the icon.
    numbers: QuickMap<(usize, u32), u32>,
    /// Icons were removed, so their numbers will mean others.
    pub renumbered: bool,
}

impl Pictures {
    pub fn get(&self, image: ImageRef) -> Option<&Picture> {
        self.images.get(&image.0)?.as_ref()
    }

    /// Natural size, or nothing while it isn't known.
    pub fn size(&self, image: ImageRef) -> Size {
        self.get(image).map_or(Size::default(), |p| p.size)
    }

    /// Notes that a picture is about to be shown.
    pub fn want(&mut self, image: ImageRef) {
        if image.0 != 0 && !self.images.contains_key(&image.0) {
            self.images.insert(image.0, None);
            self.wanted.push(image);
        }
    }

    pub fn set(&mut self, image: ImageRef, picture: Option<Picture>) {
        match picture {
            Some(picture) => {
                self.images.insert(image.0, Some(picture));
            }
            None => {
                self.images.remove(&image.0);
            }
        }
    }

    /// Reads the path of an icon, or finds it. `mirrored` gives the one that a mirror shows.
    pub fn icon(&mut self, icon: &Icon, mirrored: bool) -> (u32, Rc<Path>) {
        let mirror = if mirrored { icon.size.to_bits() } else { 0 };
        let key = (icon.path.address(), mirror);
        if let Some(&number) = self.numbers.get(&key)
            && let Some(Some(parsed)) = self.icons.get(number as usize)
        {
            return (number, parsed.path.clone());
        }
        if self.icons.len() >= MOST_ICONS {
            self.forget_unused();
        }
        // Path data with a mistake shows nothing; tools report it.
        let mut path = Path::from_svg(&icon.path).unwrap_or_default();
        if mirrored {
            path.transform(&Affine::new(-1.0, 0.0, 0.0, 1.0, icon.size, 0.0));
        }
        let path = Rc::new(path);
        let parsed = Some(Parsed {
            _text: icon.path.clone(),
            path: path.clone(),
        });
        let free = self.icons.iter().position(Option::is_none);
        let number = match free {
            Some(n) => {
                self.icons[n] = parsed;
                n
            }
            None => {
                self.icons.push(parsed);
                self.icons.len() - 1
            }
        } as u32;
        self.numbers.insert(key, number);
        (number, path)
    }

    fn forget_unused(&mut self) {
        let icons = &mut self.icons;
        self.numbers.retain(|_, number| {
            let slot = &mut icons[*number as usize];
            let used = slot
                .as_ref()
                .is_some_and(|icon| Rc::strong_count(&icon.path) > 1);
            if !used {
                *slot = None;
            }
            used
        });
        self.renumbered = true;
    }
}

/// The middle of a box, as [`origin_of`](crate::look::origin_of) gives it.
pub(crate) const MIDDLE: (f32, f32) = (0.5, 0.5);

/// Where all of a picture goes so that it fits a box. `at` says which point of the picture lies on the same point of the box, as parts of
/// width and height.
pub(crate) fn fitted(fit: Fit, at: (f32, f32), picture: Size, area: &PxRect, scale: f32) -> PxRect {
    let (width, height) = (area.width(), area.height());
    let (own_width, own_height) = (picture.width, picture.height);
    if own_width <= 0.0 || own_height <= 0.0 {
        return *area;
    }
    let by = match fit {
        Fit::Fill => return *area,
        Fit::Cover => (width / own_width).max(height / own_height),
        Fit::Contain => (width / own_width).min(height / own_height),
        Fit::None => scale,
    };
    let (w, h) = (own_width * by, own_height * by);
    // The free space on both sides is divided into whole pixels, so that nothing gets blurred that doesn't have to. At the end there is
    // nothing to divide, and a part of a pixel would be left open.
    let side = |low: f32, room: f32, size: f32, at: f32| {
        let free = (room - size) * at;
        low + if at < 1.0 {
            (free + 0.01).floor()
        } else {
            free
        }
    };
    let even = |v: f32| {
        if (v - v.round()).abs() < 0.01 {
            v.round()
        } else {
            v
        }
    };
    let (w, h) = (even(w), even(h));
    PxRect::new(
        side(area.left, width, w, at.0),
        side(area.top, height, h, at.1),
        w,
        h,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::FillRule;

    #[test]
    fn fitting() {
        let area = PxRect::new(10.0, 10.0, 100.0, 50.0);
        let fit = |fit| fitted(fit, MIDDLE, Size::new(20.0, 20.0), &area, 2.0);
        assert_eq!(fit(Fit::Fill), area);
        assert_eq!(fit(Fit::Cover), PxRect::new(10.0, -15.0, 100.0, 100.0));
        assert_eq!(fit(Fit::Contain), PxRect::new(35.0, 10.0, 50.0, 50.0));
        assert_eq!(fit(Fit::None), PxRect::new(40.0, 15.0, 40.0, 40.0));
    }

    #[test]
    fn corners_and_edges() {
        let area = PxRect::new(10.0, 10.0, 100.0, 50.0);
        let place = |fit, at| fitted(fit, at, Size::new(20.0, 20.0), &area, 2.0);
        // The top of a picture that is too high, and its bottom.
        assert_eq!(place(Fit::Cover, (0.5, 0.0)).top, 10.0);
        assert_eq!(place(Fit::Cover, (0.5, 1.0)).bottom, 60.0);
        assert_eq!(place(Fit::Contain, (0.0, 0.5)).left, 10.0);
        assert_eq!(place(Fit::Contain, (1.0, 0.5)).right, 110.0);
        assert_eq!(
            place(Fit::None, (1.0, 1.0)),
            PxRect::new(70.0, 20.0, 40.0, 40.0)
        );
        assert_eq!(place(Fit::Fill, (1.0, 1.0)), area);
        // Nothing stays open at the end if the picture ends within a pixel.
        let odd = fitted(Fit::Cover, (1.0, 0.5), Size::new(33.0, 20.0), &area, 1.0);
        assert_eq!((odd.left, odd.right), (10.0, 110.0));
        let high = fitted(Fit::Cover, (0.5, 1.0), Size::new(33.0, 20.0), &area, 1.0);
        assert_eq!(high.bottom, 60.0);
    }

    #[test]
    fn icons_are_read_once() {
        let icon = |path: &Str| Icon {
            name: Str::default(),
            size: 24.0,
            path: path.clone(),
            stroke: 2.0,
            fill_rule: FillRule::NonZero,
            mirrors: false,
        };
        let mut pictures = Pictures::default();
        let line = Str::from("M4 12h16");
        let (first, path) = pictures.icon(&icon(&line), false);
        assert!(!path.is_empty());
        let (again, same) = pictures.icon(&icon(&line), false);
        assert!(first == again && Rc::ptr_eq(&path, &same));
        // The one in a mirror has a number of its own.
        let (mirrored, other) = pictures.icon(&icon(&line), true);
        assert!(mirrored != first && !Rc::ptr_eq(&path, &other));
        assert_eq!(pictures.icon(&icon(&line), true).0, mirrored);
        for n in 0..3 * MOST_ICONS {
            pictures.icon(&icon(&Str::from(format!("M4 {n}h16"))), false);
        }
        assert!(pictures.icons.len() <= MOST_ICONS + 1 && pictures.renumbered);
        assert_eq!(pictures.icon(&icon(&line), false).0, first);
    }
}
