//! Pictures and icons.

use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::Arc;

use mosaic_abi::Fit;
use mosaic_paint::{Affine, Image, Numbers, Path, Pixmap, Rect as PxRect, Sampled};

use crate::geometry::When;
use crate::glyphs::QuickMap;
use crate::look::Fill;
use crate::node::{Content, Flags};
use crate::{Host, Icon, ImageRef, Scene, Size, Str, fill};

/// A picture that is ready to be painted.
#[derive(Clone, Debug)]
pub struct Picture {
    /// Its pixels.
    pub image: Rc<Image>,
    /// Its natural size in px. A picture made for sharp screens has more pixels than that.
    pub size: Size,
    /// The numbers that it was made of, which a function for pixels reads instead of the colors.
    pub numbers: Option<Rc<Numbers>>,
    /// The file that it was made of, if that is a drawing, which has no pixels of its own.
    pub drawing: Option<Arc<[u8]>>,
    /// The file itself, if that is a model in space. It has no pixels, and only things in space can show it.
    pub model: Option<Arc<[u8]>>,
    /// The same drawing with more pixels than `image`, for where it is shown larger.
    /// See [`Host::larger_image_wanted`](crate::Host::larger_image_wanted).
    pub larger: Option<Rc<Image>>,
}

impl Picture {
    /// A picture whose pixels are one px large.
    pub fn new(image: Image) -> Self {
        let size = Size::new(image.width() as f32, image.height() as f32);
        Self {
            image: Rc::new(image),
            size,
            numbers: None,
            drawing: None,
            model: None,
            larger: None,
        }
    }

    /// One of a video or a camera, with red in the lowest byte of each opaque pixel. All that are given for the same place have the same number. Nothing if
    /// there aren't as many pixels as the size says.
    pub fn live(number: u64, (width, height): (u32, u32), pixels: Vec<u32>) -> Option<Self> {
        let pixmap = Pixmap::from_pixels(width, height, pixels)?;
        Some(Self::new(Image::live(number, pixmap)))
    }

    /// Its memory, if nobody else has it, for the next one.
    pub fn into_pixels(self) -> Option<Vec<u32>> {
        let image = Rc::try_unwrap(self.image).ok()?;
        Some(image.into_pixmap().into_pixels())
    }

    /// A model in space, from the bytes of its file. It is as large as nothing.
    pub fn of_model(file: Arc<[u8]>) -> Self {
        Self {
            size: Size::default(),
            model: Some(file),
            ..Self::new(Image::new(Pixmap::new(1, 1)))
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

    /// The pixels for where it is so many device pixels wide.
    pub(crate) fn for_width(&self, width: f32) -> &Image {
        match &self.larger {
            Some(larger) if width > self.image.width() as f32 => larger,
            _ => &self.image,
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
    /// Its path is the other way round.
    pub mirrored: bool,
    /// Thickness of its lines at its own size, or 0 when it is filled.
    pub lines: f32,
    /// Tells its path from others.
    pub number: u32,
    pub path: Rc<Path>,
}

impl PartialEq for IconNode {
    fn eq(&self, other: &Self) -> bool {
        // Equal data has the same number as long as both exist.
        self.number == other.number
            && self.lines == other.lines
            && self.icon.size == other.icon.size
            && self.icon.fill_rule == other.icon.fill_rule
    }
}

/// More icons than this are only kept while they are used.
const MOST_ICONS: usize = 1024;

struct Parsed {
    /// Keeps the address in use.
    _text: Str,
    path: Rc<Path>,
}

/// The longest side of a drawing that the host is asked for, in pixels.
const LONGEST: f32 = 4096.0;

/// A drawing may be enlarged by so much before the host is asked for more pixels.
const ENOUGH: f32 = 1.05;

/// Where a node shows pictures.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Shows {
    Content,
    Background,
    Scrim,
}

/// What a place shows until the picture is there that it should show.
struct Until {
    node: u32,
    place: Shows,
    /// The one that it should show.
    image: ImageRef,
    /// The last one that was there.
    before: Option<(ImageRef, Picture)>,
    /// Those that it should have shown since then and that may still come, the oldest first.
    passed: Vec<ImageRef>,
}

/// Pictures by the numbers the host gave them, and icons that were read.
#[derive(Default)]
pub(crate) struct Pictures {
    /// `None` for those the host was asked for.
    images: QuickMap<u32, Option<Picture>>,
    /// Asked for since the last time the host was told.
    pub wanted: Vec<ImageRef>,
    until: Vec<Until>,
    /// Those that can't be shown.
    broken: Vec<ImageRef>,
    /// Drawings that the host was asked for with more pixels, and hasn't given yet.
    asked: Vec<ImageRef>,
    has_drawings: bool,
    icons: Vec<Option<Parsed>>,
    /// The number of an icon by where its path data is in memory, and by the bits of the size of its canvas, which is negative
    /// if it is shown the other way round.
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

    /// What a node shows where this picture should be: another one until it is there. With the number of what it shows.
    pub fn shown(&self, node: u32, image: ImageRef) -> Option<(ImageRef, &Picture)> {
        if let Some(picture) = self.get(image) {
            return Some((image, picture));
        }
        let mut all = self.until.iter();
        let until = all.find(|until| until.node == node && until.image == image)?;
        let (image, picture) = until.before.as_ref()?;
        Some((*image, picture))
    }

    /// The natural size of what a node shows where this picture should be.
    pub fn shown_size(&self, node: u32, image: ImageRef) -> Size {
        self.shown(node, image)
            .map_or(Size::default(), |(_, picture)| picture.size)
    }

    /// A place of a node shows other pictures from now on. Until one of them is there, the one before it stays.
    pub fn replace(&mut self, node: u32, place: Shows, old: &[ImageRef], new: &[ImageRef]) {
        let is_here = |until: &mut Until| until.node == node && until.place == place;
        let mut before: Vec<_> = self.until.extract_if(.., is_here).collect();
        if old.len() != new.len() {
            return;
        }
        for (&old, &image) in old.iter().zip(new) {
            if image.0 == 0 || self.get(image).is_some() || self.broken.contains(&image) {
                continue;
            }
            let at = before.iter().position(|until| until.image == old);
            let mut until = at.map_or_else(
                || Until {
                    node,
                    place,
                    image,
                    before: None,
                    passed: Vec::new(),
                },
                |at| before.swap_remove(at),
            );
            if old != image {
                if let Some(picture) = self.get(old) {
                    until.before = Some((old, picture.clone()));
                    until.passed.clear();
                } else if old.0 != 0 {
                    until.passed.push(old);
                }
                if let Some(at) = until.passed.iter().position(|passed| *passed == image) {
                    until.passed.truncate(at);
                }
            }
            until.image = image;
            if until.before.is_some() || !until.passed.is_empty() {
                self.until.push(until);
            }
        }
    }

    /// Notes that a picture can't be shown.
    pub fn set_broken(&mut self, image: ImageRef) {
        if !self.broken.contains(&image) {
            self.broken.push(image);
        }
    }

    /// A picture is there, or never will be. Gives the places that show something else now.
    pub fn came(&mut self, image: ImageRef) -> Vec<(u32, Shows)> {
        let picture = self.get(image).cloned();
        let mut changed = Vec::new();
        self.until.retain_mut(|until| {
            if until.image == image {
                changed.push((until.node, until.place));
                return false;
            }
            if let Some(at) = until.passed.iter().position(|passed| *passed == image) {
                match &picture {
                    Some(picture) => {
                        until.passed.drain(..=at);
                        until.before = Some((image, picture.clone()));
                        changed.push((until.node, until.place));
                    }
                    None => {
                        until.passed.remove(at);
                    }
                }
            }
            true
        });
        changed
    }

    /// Whether a node shows a picture only because another one isn't there yet.
    #[cfg(test)]
    pub fn some_stay(&self) -> bool {
        self.until.iter().any(|until| until.before.is_some())
    }

    /// A node is gone, and its number can be that of another one.
    pub fn forget_node(&mut self, node: u32) {
        self.until.retain(|until| until.node != node);
    }

    /// How many pixels the host should give a drawing that is shown `by` times as large as it is. Nothing if it has enough, or if the host
    /// was asked already. Each time after the first it is much more than before, so that this isn't asked in each frame while it grows.
    fn ask_larger(&mut self, image: ImageRef, by: f32) -> Option<(u32, u32)> {
        let picture = self.get(image)?;
        let Size { width, height } = picture.size;
        let larger = picture.larger.as_deref();
        let has = larger.unwrap_or(&picture.image).width() as f32 / width;
        let next = if larger.is_some() { has * 1.5 } else { by };
        let to = by.max(next).min(LONGEST / width.max(height));
        if by.min(to) <= has * ENOUGH || self.asked.contains(&image) {
            return None;
        }
        self.asked.push(image);
        let side = |own: f32| (own * to - 0.01).ceil().max(1.0) as u32;
        Some((side(width), side(height)))
    }

    /// Notes that a picture is about to be shown.
    pub fn want(&mut self, image: ImageRef) {
        if image.0 != 0 && !self.images.contains_key(&image.0) {
            self.images.insert(image.0, None);
            self.wanted.push(image);
        }
    }

    pub fn set(&mut self, image: ImageRef, picture: Option<Picture>) {
        self.asked.retain(|asked| *asked != image);
        self.broken.retain(|broken| *broken != image);
        self.has_drawings |= picture.as_ref().is_some_and(|p| p.drawing.is_some());
        match picture {
            Some(picture) => {
                self.images.insert(image.0, Some(picture));
            }
            None => {
                self.images.remove(&image.0);
            }
        }
    }

    /// Reads the path of an icon, or finds it. If it is `mirrored`, left and right change places.
    pub fn icon(&mut self, icon: &Icon, mirrored: bool) -> (u32, Rc<Path>) {
        let size = if mirrored { -icon.size } else { icon.size };
        let key = (icon.path.address(), size.to_bits());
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

/// The pictures of a fill.
pub(crate) fn pictures_of(fill: &Fill) -> Vec<ImageRef> {
    let mut all = Vec::new();
    if let Fill::Paint(paint) = fill {
        fill::each_image(paint, &mut |image| all.push(image));
    }
    all
}

impl Scene {
    /// Asks the host for more pixels of the drawings that are shown larger than they are.
    pub(crate) fn want_larger(&mut self, host: &mut dyn Host) {
        let paints = !self.repaint.is_empty() || !self.damage.is_empty();
        if !self.pictures.has_drawings || !paints {
            return;
        }
        let mut needed = BTreeMap::<u32, f32>::new();
        for ix in self.nodes.alive() {
            if self.nodes[ix].has(Flags::ATTACHED) {
                self.each_drawing(ix, &mut |image, by| {
                    let most = needed.entry(image.0).or_default();
                    *most = most.max(by);
                });
            }
        }
        for (image, by) in needed {
            let image = ImageRef(image);
            if let Some((width, height)) = self.pictures.ask_larger(image, by) {
                host.larger_image_wanted(self, image, width, height);
            }
        }
    }

    /// Calls a function with every drawing that a node shows, and how many device pixels a px of it has there.
    fn each_drawing(&self, ix: u32, f: &mut dyn FnMut(ImageRef, f32)) {
        let node = &self.nodes[ix];
        let scale = self.window.scale;
        let mut tell = |image: ImageRef, fit: Fit, width: f32, height: f32, scale: f32| {
            let Some(picture) = self.pictures.get(image) else {
                return;
            };
            let Size {
                width: own_width,
                height: own_height,
            } = picture.size;
            let area = PxRect::new(0.0, 0.0, width * scale, height * scale);
            if picture.drawing.is_none() || area.is_empty() || own_width.min(own_height) <= 0.0 {
                return;
            }
            let all = fitted(fit, MIDDLE, picture.size, &area, scale);
            let by = (all.width() / own_width).max(all.height() / own_height);
            f(image, by * self.enlarged(ix));
        };
        let rect = node.full_rect();
        match &node.content {
            Content::Image(own) => {
                let [top, right, bottom, left] = self.geometry().insets(node);
                let (width, height) = (rect.width - left - right, rect.height - top - bottom);
                tell(own.source, own.fit, width, height, scale);
            }
            Content::Canvas(drawn) => drawn.each_place(&self.pictures, &mut |image, size| {
                tell(image, Fit::Cover, size.width, size.height, scale);
            }),
            _ => {}
        }
        for image in pictures_of(&node.look.background) {
            tell(image, Fit::Cover, rect.width, rect.height, scale);
        }
        for image in pictures_of(&node.look.scrim) {
            let Size { width, height } = self.window.size;
            tell(image, Fit::Cover, width, height, scale);
        }
    }

    /// How much larger a node is on the screen than its box, because of `scale` of itself and of what it is in.
    fn enlarged(&self, ix: u32) -> f32 {
        let geometry = self.geometry();
        let mut by = 1.0;
        let mut at = Some(ix);
        while let Some(ix) = at {
            let pose = geometry.pose(ix, When::Now);
            by *= pose.scale.abs() * pose.stretch.0.abs().max(pose.stretch.1.abs());
            at = self.nodes.parent(ix);
        }
        by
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
            mirrored: true,
        };
        let mut pictures = Pictures::default();
        let line = Str::from("M4 12h16");
        let (first, path) = pictures.icon(&icon(&line), false);
        assert!(!path.is_empty());
        let (again, same) = pictures.icon(&icon(&line), false);
        assert!(first == again && Rc::ptr_eq(&path, &same));
        let (other, turned) = pictures.icon(&icon(&line), true);
        assert!(other != first && turned.bounds() == path.bounds());
        let arrow = Str::from("M4 12h2");
        let bounds = pictures.icon(&icon(&arrow), true).1.bounds();
        assert_eq!((bounds.left, bounds.right), (18.0, 20.0));
        for n in 0..3 * MOST_ICONS {
            pictures.icon(&icon(&Str::from(format!("M4 {n}h16"))), false);
        }
        assert!(pictures.icons.len() <= MOST_ICONS + 1 && pictures.renumbered);
        assert_eq!(pictures.icon(&icon(&line), false).0, first);
    }
}
