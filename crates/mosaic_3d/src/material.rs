//! What surfaces are made of.

use crate::math::{Vec3, to_linear};
use crate::mesh::Vertex;
use crate::texture::Textures;

/// How a surface covers what is behind it.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Cover {
    /// Completely. Opacity doesn't count.
    #[default]
    Whole,
    /// Completely where the opacity is at least this, and not at all elsewhere.
    Cut(f32),
    /// As much as the opacity says, with everything that is on it: smoke, leaves, something that fades.
    Partly,
    /// Where it isn't opaque, light goes through it and takes its color, and reflections stay: glass, or a drink.
    Glass,
    /// Not at all: its light is added.
    Add,
    /// Only with the shadows that fall on it, as dark as on white paper, so that things seem to stand on whatever is behind the
    /// picture. Of its numbers only the opacity counts. It casts no shadow itself, and rays go through it.
    Shadow,
}

/// What a surface is made of.
///
/// Light is computed as in glTF 2.0: with a share of metal, and with microfacets whose slopes follow GGX.
#[derive(Clone, Debug)]
pub struct Material {
    /// The color in linear light, and the opacity. [`Material::srgb`] converts others.
    pub color: [f32; 4],
    /// From 0 for a mirror to 1.
    pub roughness: f32,
    /// How much of it is metal, whose reflections have its color: usually 0 or 1.
    pub metal: f32,
    /// How much light it reflects that comes from straight ahead, unless it is metal. Water has 0.02, plastic and glass
    /// 0.04, a gem up to 0.17.
    pub reflection: f32,
    /// A layer of clear varnish, from 0 to 1.
    pub coat: f32,
    /// The roughness of that layer.
    pub coat_roughness: f32,
    /// Light that it gives off, in linear light. 1 is as bright as white paper.
    pub glow: Vec3,
    /// How strong the normals of the textures are.
    pub relief: f32,
    /// How strong the occlusion of the textures is, from 0 to 1.
    pub occlusion: f32,
    /// How it covers what is behind it.
    pub cover: Cover,
    /// Whether it can be seen from behind too.
    pub both_sides: bool,
    /// Without light: it has its color, whatever is around, as in the rest of an interface.
    pub plain: bool,
    /// Whether it keeps light from what is behind it. What covers partly does so partly, and what is added never does.
    pub casts_shadow: bool,
    /// How it differs from place to place. Numbers above are multiplied with what textures say.
    pub textures: Textures,
}

impl Default for Material {
    fn default() -> Self {
        Self {
            color: [1.0; 4],
            roughness: 0.5,
            metal: 0.0,
            reflection: 0.04,
            coat: 0.0,
            coat_roughness: 0.0,
            glow: Vec3::ZERO,
            relief: 1.0,
            occlusion: 1.0,
            cover: Cover::Whole,
            both_sides: false,
            plain: false,
            casts_shadow: true,
            textures: Textures::default(),
        }
    }
}

impl Material {
    /// Something that isn't metal, with a color in sRGB: `0xrrggbb`.
    pub fn new(color: u32) -> Self {
        Self {
            color: Self::srgb(color, 1.0),
            ..Self::default()
        }
    }

    /// Metal with a color in sRGB: `0xrrggbb`.
    pub fn metal(color: u32, roughness: f32) -> Self {
        Self {
            roughness,
            metal: 1.0,
            ..Self::new(color)
        }
    }

    /// A color without light, in sRGB: `0xrrggbb`.
    pub fn plain(color: u32) -> Self {
        Self {
            plain: true,
            ..Self::new(color)
        }
    }

    /// A color in sRGB, `0xrrggbb`, in linear light.
    pub fn srgb(color: u32, opacity: f32) -> [f32; 4] {
        let part = |shift: u32| to_linear((color >> shift & 255) as f32 / 255.0);
        [part(16), part(8), part(0), opacity]
    }

    /// Whether what is behind it can be seen, so that it has to be painted later.
    pub(crate) fn is_transparent(&self) -> bool {
        !matches!(self.cover, Cover::Whole | Cover::Cut(_))
    }

    /// The opacity in a triangle, where each corner counts so much. Textures are looked at at a level.
    pub(crate) fn opacity(&self, corners: [&Vertex; 3], shares: [f32; 3], level: f32) -> f32 {
        let mix = |get: &dyn Fn(&Vertex) -> f32| -> f32 {
            (0..3).map(|k| get(corners[k]) * shares[k]).sum()
        };
        let own = self.color[3] * mix(&|v| f32::from(v.color[3])) / f32::from(Vertex::FULL);
        match &self.textures.color {
            // In a texture without opacity there is something else.
            Some(laid) if !self.textures.color_has_occlusion => {
                let uv = std::array::from_fn(|i| mix(&|v| v.uv[i]));
                own * laid.texture.sample(laid.place(uv), level)[3]
            }
            _ => own,
        }
    }
}
