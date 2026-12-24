//! Fonts, paints and shapes of the standard library as the scene takes them. Their parts are in the order of `std/core/style.mos` and
//! `std/core/drawing.mos`.

use std::collections::HashMap;
use std::fmt;
use std::rc::Rc;

use mosaic_paint::Point as PathPoint;
use mosaic_scene::{Cap, Font, ImageRef, Paint, Path, Point, Rect, Stop, Str, Stroke};

use crate::Value;
use crate::value::Image;

/// The pictures of a running program, which the scene knows by number.
#[derive(Default)]
pub struct Images {
    refs: HashMap<Key, ImageRef>,
    list: Vec<Rc<Image>>,
}

/// What makes two pictures the same.
#[derive(Debug, PartialEq, Eq, Hash)]
enum Key {
    Url(Str),
    Bytes(Vec<u8>),
    Asset(Str),
}

impl Images {
    /// The number of a picture. Equal pictures have the same one, and the first one has 1.
    pub fn of(&mut self, image: &Rc<Image>) -> ImageRef {
        // Most of the time it is the very same one.
        if let Some(at) = self.list.iter().rposition(|known| Rc::ptr_eq(known, image)) {
            return ImageRef(at as u32 + 1);
        }
        let key = match &**image {
            Image::Url(url) => Key::Url(url.clone()),
            Image::Bytes(bytes) => Key::Bytes(bytes.to_bytes().into_owned()),
            Image::Asset(path) => Key::Asset(path.clone()),
        };
        let next = ImageRef(self.list.len() as u32 + 1);
        let found = *self.refs.entry(key).or_insert(next);
        if found == next {
            self.list.push(image.clone());
        }
        found
    }

    /// The picture with this number.
    pub fn get(&self, image: ImageRef) -> Option<&Rc<Image>> {
        self.list.get((image.0 as usize).checked_sub(1)?)
    }
}

impl fmt::Debug for Images {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} pictures", self.list.len())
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
        italic: parts[5].as_bool(),
        tabular: parts[6].as_bool(),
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
        dash: parts[3]
            .as_list()
            .iter()
            .map(|length| number(&length))
            .collect(),
    }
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
}
