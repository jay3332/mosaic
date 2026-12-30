//! Drawings that are a function from a position to a color: a `draw` with `pixel`, and effects.

use std::any::Any;
use std::borrow::Cow;
use std::fmt;
use std::rc::Rc;

use mosaic_paint::{
    Backdrop, Color, Computed, Painter, PixelShader, Point, Rect, Reference, Sampled,
};

use crate::ImageRef;
use crate::picture::{Picture, Pictures};

/// What [`Canvas::pixels`](crate::Canvas::pixels) paints.
#[derive(Clone)]
pub struct Pixels {
    /// Stands for the function. One that gives other colors has another number.
    pub key: u64,
    /// What it reads besides the position and the size, as the shader wants it. With the same key, values and pictures, all colors are the
    /// same.
    pub values: Rc<[f32]>,
    /// The pictures that it reads, in the order that the shader wants them. The function gets them from [`Backdrop::picture`].
    pub pictures: Rc<[ImageRef]>,
    /// The function for graphics cards.
    pub shader: Option<Rc<ShaderTexts>>,
    /// The function itself, for a position in px.
    pub reference: PixelFunction,
    /// Whether it sees what is behind it, and takes its place.
    pub is_effect: bool,
}

type Shared = dyn Fn(Point, &Backdrop) -> Color + Sync;
type Own = dyn Fn(Point, &Backdrop) -> Color;

/// Gives the color for a position.
#[derive(Clone)]
pub enum PixelFunction {
    /// Several threads can call it at the same time.
    Shared(Rc<Shared>),
    /// Only the thread of the scene can call it.
    Own(Rc<Own>),
    /// Nobody computes the colors, and nothing is painted: for whoever only measures a window and hasn't the time for them.
    /// [`Scene::problems`](crate::Scene::problems) says nothing about the colors of what is on it.
    Unseen,
}

/// A shader, as `mosaic_shader::Pixel` makes it.
pub struct ShaderTexts {
    /// For vertices, and for pixels.
    pub glsl: [Cow<'static, str>; 2],
    /// With `vertex_main` and `fragment_main`.
    pub metal: Cow<'static, str>,
    /// The words that `mosaic_spirv` makes of `glsl`, or nothing.
    pub spirv: [Cow<'static, [u32]>; 2],
    /// What runs it: `mosaic_gpu::SHADERS`.
    pub runner: &'static (dyn Any + Send + Sync),
}

impl Pixels {
    pub(crate) fn paint(&self, p: &mut dyn Painter, pictures: &Pictures, rect: Rect, opacity: f32) {
        let reference = match &self.reference {
            PixelFunction::Shared(f) => Reference::Shared(&**f),
            PixelFunction::Own(f) => Reference::Own(&**f),
            PixelFunction::Unseen => return,
        };
        let mut computed = Computed::new(rect, reference);
        computed.shader = self.shader.as_ref().map(|texts| PixelShader {
            key: self.key,
            glsl: [&texts.glsl[0], &texts.glsl[1]],
            metal: &texts.metal,
            spirv: [&texts.spirv[0], &texts.spirv[1]],
            runner: texts.runner,
        });
        computed.values = &self.values;
        let pictures: Vec<_> = self
            .pictures
            .iter()
            .map(|image| {
                pictures
                    .get(*image)
                    .map_or(Sampled::Missing, Picture::sampled)
            })
            .collect();
        computed.pictures = &pictures;
        computed.is_effect = self.is_effect;
        computed.opacity = opacity;
        p.computed(&computed);
    }
}

impl Pixels {
    pub(crate) fn is_unseen(&self) -> bool {
        matches!(self.reference, PixelFunction::Unseen)
    }
}

impl PartialEq for Pixels {
    fn eq(&self, other: &Self) -> bool {
        let bits = |pixels: &Self| {
            pixels
                .values
                .iter()
                .map(|v| v.to_bits())
                .collect::<Vec<_>>()
        };
        self.key == other.key
            && self.is_effect == other.is_effect
            && self.is_unseen() == other.is_unseen()
            && self.pictures == other.pictures
            && bits(self) == bits(other)
    }
}

impl fmt::Debug for Pixels {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Pixels")
            .field("key", &self.key)
            .field("values", &self.values)
            .field("pictures", &self.pictures)
            .field("is_effect", &self.is_effect)
            .finish_non_exhaustive()
    }
}
