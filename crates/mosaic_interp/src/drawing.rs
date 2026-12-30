//! Fonts, paints and shapes of the standard library as the scene takes them. Their parts are in the order of `std/core/style.mos` and
//! `std/core/drawing.mos`.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;
use std::hash::{Hash, Hasher};
use std::rc::Rc;

use mosaic_paint::Point as PathPoint;
use mosaic_scene::{Cap, Font, ImageRef, Join, Paint, Path, Point, Rect, Sprite, Stop, Stroke};

use crate::Value;
use crate::value::{Image, float_bits, same_image};

/// The pictures of a running program, which the scene knows by number.
#[derive(Default)]
pub struct Images {
    refs: HashMap<Key, ImageRef>,
    /// By number, from 1.
    all: BTreeMap<u32, Known>,
    last: u32,
    /// Bytes in pictures that can be forgotten.
    size: usize,
    /// With more bytes than this, it is worth looking for some that nobody shows.
    most: usize,
}

struct Known {
    image: Rc<Image>,
    /// A style or a theme has it.
    stays: bool,
}

/// Fewer bytes than this are kept in any case.
const LEAST: usize = 64 << 20;

/// What makes two pictures the same.
struct Key(Rc<Image>);

impl PartialEq for Key {
    fn eq(&self, other: &Self) -> bool {
        same_image(&self.0, &other.0)
    }
}

impl Eq for Key {}

impl Hash for Key {
    fn hash<H: Hasher>(&self, state: &mut H) {
        match &*self.0 {
            Image::Url(text) | Image::Asset(text) => text.hash(state),
            Image::Live(line) => line.hash(state),
            Image::Bytes(bytes) => bytes.to_bytes().hash(state),
            Image::Pixels(width, colors) => (width, colors.to_bytes()).hash(state),
            Image::Values(width, values) => {
                width.hash(state);
                float_bits(values).for_each(|bits| bits.hash(state));
            }
        }
    }
}

/// How much is freed when a picture is forgotten. Only those that a program makes are, because it can make a new one for every frame.
fn size_of(image: &Image) -> Option<usize> {
    match image {
        Image::Pixels(_, colors) => Some(colors.len() + 256),
        // Those here, and what is painted.
        Image::Values(_, values) => Some(values.len() * (std::mem::size_of::<Value>() + 8) + 256),
        Image::Url(_) | Image::Bytes(_) | Image::Asset(_) | Image::Live(_) => None,
    }
}

impl Images {
    /// The number of a picture. Equal pictures have the same one, and the first one has 1.
    pub fn of(&mut self, image: &Rc<Image>) -> ImageRef {
        // Most of the time it is the very same one.
        let mut newest = self.all.iter().rev();
        if let Some((number, _)) = newest.find(|(_, known)| Rc::ptr_eq(&known.image, image)) {
            return ImageRef(*number);
        }
        let next = ImageRef(self.last + 1);
        let found = *self.refs.entry(Key(image.clone())).or_insert(next);
        if found == next {
            self.last += 1;
            self.size += size_of(image).unwrap_or(0);
            let known = Known {
                image: image.clone(),
                stays: false,
            };
            self.all.insert(self.last, known);
        }
        found
    }

    /// Something that lasts as long as the program has this picture.
    pub fn stays(&mut self, image: ImageRef) {
        if let Some(known) = self.all.get_mut(&image.0)
            && !std::mem::replace(&mut known.stays, true)
        {
            self.size -= size_of(&known.image).unwrap_or(0);
        }
    }

    /// The picture with this number.
    pub fn get(&self, image: ImageRef) -> Option<&Rc<Image>> {
        self.all.get(&image.0).map(|known| &known.image)
    }

    /// Whether there is so much that it is time for [`forget`](Self::forget).
    pub fn are_many(&self) -> bool {
        self.size > self.most.max(LEAST)
    }

    /// Forgets the pictures made from numbers that nobody shows, and gives what they were.
    pub fn forget(&mut self, shown: &HashSet<ImageRef>) -> Vec<ImageRef> {
        let mut gone = Vec::new();
        self.all.retain(|number, known| {
            let Some(size) = size_of(&known.image) else {
                return true;
            };
            let keep = known.stays || shown.contains(&ImageRef(*number));
            if !keep {
                self.size -= size;
                self.refs.remove(&Key(known.image.clone()));
                gone.push(ImageRef(*number));
            }
            keep
        });
        self.most = self.size * 2;
        gone
    }
}

impl fmt::Debug for Images {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} pictures", self.all.len())
    }
}

fn number(value: &Value) -> f32 {
    value.as_float() as f32
}

/// `Point`
pub(crate) fn point(value: &Value) -> Point {
    let parts = value.as_struct();
    Point::new(number(&parts[0]), number(&parts[1]))
}

/// `Rect`
pub(crate) fn rect(value: &Value) -> Rect {
    let [x, y, width, height] = [0, 1, 2, 3].map(|i| number(&value.as_struct()[i]));
    Rect::new(x, y, width, height)
}

/// `Font`
pub(crate) fn font(value: &Value) -> Font {
    let parts = value.as_struct();
    Font {
        family: parts[0].as_str().clone(),
        size: number(&parts[1]),
        line: number(&parts[2]),
        weight: parts[3].as_int().clamp(1, 1000) as u16,
        tracking: number(&parts[4]),
        words: 0.0,
        italic: parts[5].as_bool(),
        tabular: parts[6].as_bool(),
        ligatures: parts[7].as_bool(),
    }
}

/// `Paint`
pub(crate) fn paint(value: &Value, images: &mut Images) -> Paint {
    let parts = value.as_payload();
    match value.as_case() {
        0 => Paint::Solid(parts[0].as_color()),
        1 => Paint::Linear {
            angle: number(&parts[0]),
            stops: stops(&parts[1]),
        },
        2 => Paint::Radial {
            x: number(&parts[0]),
            y: number(&parts[1]),
            radius: number(&parts[2]),
            stops: stops(&parts[3]),
        },
        3 => Paint::Conic {
            x: number(&parts[0]),
            y: number(&parts[1]),
            angle: number(&parts[2]),
            stops: stops(&parts[3]),
        },
        4 => Paint::Layers(
            parts[0]
                .as_list()
                .iter()
                .map(|layer| paint(&layer, images))
                .collect(),
        ),
        _ => Paint::Picture(images.of(parts[0].as_image())),
    }
}

fn stops(value: &Value) -> Vec<Stop> {
    let stop = |stop: Value| {
        let parts = stop.as_struct();
        Stop {
            color: parts[0].as_color(),
            at: number(&parts[1]),
        }
    };
    value.as_list().iter().map(stop).collect()
}

/// `Stroke`
pub(crate) fn stroke(value: &Value) -> Stroke {
    let parts = value.as_struct();
    Stroke {
        width: number(&parts[0]),
        color: parts[1].as_color(),
        cap: match parts[2].as_case() {
            0 => Cap::Butt,
            1 => Cap::Round,
            _ => Cap::Square,
        },
        join: match parts[3].as_case() {
            0 => Join::Miter,
            1 => Join::Round,
            _ => Join::Bevel,
        },
        dash: parts[4]
            .as_list()
            .iter()
            .map(|length| number(&length))
            .collect(),
        dash_offset: number(&parts[5]),
    }
}

/// A list of `Sprite`
pub(crate) fn sprites(value: &Value) -> Vec<Sprite> {
    let sprite = |sprite: Value| {
        let parts = sprite.as_struct();
        Sprite {
            rect: rect(&parts[0]),
            part: (!matches!(parts[1], Value::None)).then(|| rect(&parts[1])),
            mirrored: parts[2].as_bool(),
            rotate: number(&parts[3]),
            opacity: number(&parts[4]),
            tint: parts[5].as_color(),
        }
    };
    value.as_list().iter().map(sprite).collect()
}

/// `Path`
pub(crate) fn path(value: &Value) -> Path {
    let mut path = Path::new();
    for command in value.as_struct()[0].as_list().iter() {
        let at = |i: usize| {
            let p = point(&command.as_payload()[i]);
            PathPoint::new(p.x, p.y)
        };
        match command.as_case() {
            0 => path.move_to(at(0)),
            1 => path.line_to(at(0)),
            2 => path.quad_to(at(0), at(1)),
            3 => path.cubic_to(at(0), at(1), at(2)),
            _ => path.close(),
        }
    }
    path
}

#[cfg(test)]
mod tests {
    use mosaic_scene::Str;

    use super::*;

    #[test]
    fn equal_pictures_have_one_number() {
        let mut images = Images::default();
        let url = |text: &str| Rc::new(Image::Url(Str::new(text)));
        let bytes = |bytes: &[u8]| Rc::new(Image::Bytes(bytes.to_vec().into()));
        let first = url("a");
        assert_eq!(images.of(&first), ImageRef(1));
        assert_eq!(images.of(&bytes(b"a")), ImageRef(2));
        assert_eq!(
            images.of(&Rc::new(Image::Asset(Str::new("a")))),
            ImageRef(3)
        );
        assert_eq!(images.of(&url("a")), ImageRef(1));
        assert_eq!(images.of(&first), ImageRef(1));
        assert_eq!(images.of(&bytes(b"a")), ImageRef(2));
        assert!(matches!(
            images.get(ImageRef(2)).map(|image| &**image),
            Some(Image::Bytes(_))
        ));
        assert!(images.get(ImageRef(0)).is_none() && images.get(ImageRef(4)).is_none());
    }

    #[test]
    fn frames_that_nobody_shows_are_forgotten() {
        let mut images = Images::default();
        let frame = |n: u8| Rc::new(Image::Pixels(1024, vec![n; 8 << 20].into()));
        let logo = images.of(&frame(100));
        images.stays(logo);
        images.stays(logo);
        let url = images.of(&Rc::new(Image::Url(Str::new("a"))));
        let mut freed = 0;
        for n in 0..50 {
            let shown = images.of(&frame(n));
            assert_eq!(images.of(&frame(n)), shown);
            if images.are_many() {
                let gone = images.forget(&HashSet::from([shown]));
                freed += gone.len();
                assert!(gone.iter().all(|image| images.get(*image).is_none()));
                assert!(images.get(shown).is_some() && !images.are_many());
            }
            assert!(images.all.len() < 12);
        }
        assert!(freed > 40);
        assert!(images.get(logo).is_some() && images.get(url).is_some());
        // One that comes back is a new one.
        assert!(images.of(&frame(0)).0 > 50);
    }
}
