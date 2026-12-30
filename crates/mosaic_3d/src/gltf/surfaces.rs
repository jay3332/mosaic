//! Materials of a file, and their textures.

use std::collections::HashMap;
use std::sync::Arc;

use mosaic_base::json::Json;

use super::data::{
    Data, Result, extension, fetch, flag, list, number, numbers, object, text, whole, whole_or,
};
use crate::Error;
use crate::material::{Cover, Material};
use crate::math::{sin_cos, to_linear, to_srgb};
use crate::texture::{self, Edge, Laid, Look, Meaning, Picture, Texture, Textures};

/// A material, and which places in textures its meshes need as their first and second ones.
#[derive(Clone)]
pub(super) struct Made {
    pub material: Arc<Material>,
    pub sets: [usize; 2],
}

/// How a picture is put on a surface. Those for which all of it is the same fit into one texture.
#[derive(Clone, Copy, PartialEq)]
struct Lie {
    look: Look,
    set: usize,
    rows: [[f32; 3]; 2],
}

/// A picture on a surface.
#[derive(Clone, Copy)]
struct Use {
    picture: usize,
    lie: Lie,
}

/// How light goes through something.
struct Glass {
    /// Where, in red.
    through: Option<Use>,
    factor: f32,
    /// What the opacity of the color means.
    cover: Cover,
}

/// Whether both are there and lie in the same way.
fn same(a: Option<Use>, b: Option<Use>) -> bool {
    a.is_some_and(|a| b.is_some_and(|b| a.lie == b.lie))
}

/// Which pictures a texture is made of, what they are for, and how they are looked at.
type Key = (Option<usize>, Option<usize>, u8, Look);

/// The same for something that light goes through, with how much of it does and what its opacity means.
type GlassKey = (Option<usize>, Option<usize>, u32, (u8, u32), Look);

/// Counts a texture that is about to be made of these, with its smaller versions.
fn room(pictures: [&Option<Arc<Picture>>; 2], data: &mut Data) -> Result<()> {
    let size = |of: fn(&Picture) -> u32| {
        let sizes = pictures.into_iter().flatten().map(|p| of(p) as usize);
        sizes.max().unwrap_or(0)
    };
    data.spend(size(|p| p.width) * size(|p| p.height), 6)
}

/// What a texture is for: its function in `texture`, a number for the key, and what the numbers of both pictures mean.
type Pack = (
    fn(
        Option<&Picture>,
        Option<&Picture>,
        Look,
    ) -> std::result::Result<Option<Arc<Texture>>, Error>,
    u8,
    [Meaning; 2],
);
const COLOR: Pack = (
    |a, b, look| texture::color(a, b, false, look),
    0,
    [Meaning::Color, Meaning::Plain],
);
const RELIEF: Pack = (texture::relief, 1, [Meaning::Plain; 2]);
const GLOW: Pack = (texture::glow, 2, [Meaning::Solid, Meaning::Plain]);
const SOLID: Pack = (
    |a, b, look| texture::color(a, b, true, look),
    3,
    [Meaning::Solid, Meaning::Plain],
);

/// The pixels of a picture. If it was too large, they are only right for one meaning.
type Read = (Option<Meaning>, Arc<Picture>);

pub(super) struct Surfaces {
    /// The files of all pictures, as they are, until one is needed.
    files: Vec<Vec<u8>>,
    /// How often each picture is used by materials that aren't made yet.
    uses: Vec<u32>,
    pictures: HashMap<usize, Vec<Read>>,
    /// The averages of pictures. Every material could ask for them.
    means: HashMap<usize, [f32; 4]>,
    textures: HashMap<Key, Arc<Texture>>,
    glasses: HashMap<GlassKey, Arc<Texture>>,
    /// Those that were made already. The last one is for meshes without a material.
    made: Vec<Option<Made>>,
}

impl Surfaces {
    pub fn new(json: &Json) -> Self {
        Self {
            files: Vec::new(),
            uses: Vec::new(),
            pictures: HashMap::new(),
            means: HashMap::new(),
            textures: HashMap::new(),
            glasses: HashMap::new(),
            made: vec![None; list(json, "materials").len() + 1],
        }
    }

    /// Gets the files of all pictures that some material uses.
    pub fn fetch(
        &mut self,
        data: &mut Data,
        file: &mut dyn FnMut(&str) -> Option<Vec<u8>>,
    ) -> Result<()> {
        let json = data.json;
        self.uses = vec![0; list(json, "images").len()];
        for m in list(json, "materials") {
            for info in infos(m) {
                if let Some(uses) = picture_of(json, info)?.and_then(|i| self.uses.get_mut(i)) {
                    *uses += 1;
                }
            }
        }
        for (j, &uses) in list(json, "images").iter().zip(&self.uses) {
            let bytes = match whole(j, "bufferView")? {
                _ if uses == 0 => Vec::new(),
                Some(view) => {
                    data.spend(data.view(view)?.0.len(), 1)?;
                    data.view(view)?.0.to_vec()
                }
                None => {
                    let bytes = fetch(text(j, "uri"), file)?;
                    data.spend(bytes.len(), 1)?;
                    bytes
                }
            };
            self.files.push(bytes);
        }
        Ok(())
    }

    /// A picture whose numbers mean this.
    fn picture(&mut self, index: usize, meaning: Meaning, data: &mut Data) -> Result<Arc<Picture>> {
        let mut made = self.pictures.get(&index).into_iter().flatten();
        if let Some((_, p)) = made.find(|(own, _)| own.is_none_or(|own| own == meaning)) {
            return Ok(p.clone());
        }
        let Some(file) = self.files.get(index) else {
            return Err(Error::Damaged("a picture isn't there"));
        };
        // While it is decoded, it is there twice.
        let picture = Picture::decode_up_to(file, data.left as u64 / 8)?;
        data.pass(picture.pixels.len() * 8)?;
        let is_large = picture.width.max(picture.height) > Picture::LARGEST;
        let picture = Arc::new(picture.small_enough(meaning));
        data.spend(picture.pixels.len(), 4)?;
        let made = self.pictures.entry(index).or_default();
        made.push((is_large.then_some(meaning), picture.clone()));
        Ok(picture)
    }

    /// The averages of the four numbers of a picture.
    fn mean(&mut self, index: usize, data: &mut Data) -> Result<[f32; 4]> {
        if let Some(&mean) = self.means.get(&index) {
            return Ok(mean);
        }
        let mean = self.picture(index, Meaning::Plain, data)?.mean();
        self.means.insert(index, mean);
        Ok(mean)
    }

    /// Makes a texture of one or two pictures that lie in the same way.
    fn laid(
        &mut self,
        pack: Pack,
        first: Option<Use>,
        second: Option<Use>,
        data: &mut Data,
    ) -> Result<Option<Laid>> {
        let Some(lie) = first.or(second).map(|u| u.lie) else {
            return Ok(None);
        };
        let [a, b] = [first, second].map(|u| u.map(|u| u.picture));
        let key = (a, b, pack.1, lie.look);
        let texture = if let Some(t) = self.textures.get(&key) {
            t.clone()
        } else {
            let mut get = |index: Option<usize>, meaning| {
                index.map(|i| self.picture(i, meaning, data)).transpose()
            };
            let (a, b) = (get(a, pack.2[0])?, get(b, pack.2[1])?);
            room([&a, &b], data)?;
            let texture = pack.0(a.as_deref(), b.as_deref(), lie.look)?;
            let texture = texture.expect("there is a picture");
            self.textures.insert(key, texture.clone());
            texture
        };
        let mut laid = Laid::new(texture);
        laid.rows = lie.rows;
        Ok(Some(laid))
    }

    /// The colors of something that light goes through, with its opacity. This is painted like glass: only reflections cover
    /// what is behind it.
    fn glass(
        &mut self,
        glass: &Glass,
        color: Option<Use>,
        number: &mut [f32; 4],
        data: &mut Data,
    ) -> Result<Option<Laid>> {
        if glass.cover == Cover::Whole {
            number[3] = 1.0;
        }
        let Glass {
            mut through,
            mut factor,
            cover,
        } = *glass;
        if let (Some(_), Some(other)) = (color, through)
            && !same(color, through)
        {
            factor *= self.mean(other.picture, data)?[0];
            through = None;
        }
        let [r, g, b, a] = *number;
        let screen = [to_srgb(r), to_srgb(g), to_srgb(b), a];
        let Some(lie) = color.or(through).map(|u| u.lie) else {
            let [r, g, b, a] = texture::as_glass(screen, factor);
            *number = [to_linear(r), to_linear(g), to_linear(b), a];
            return Ok(None);
        };
        if through.is_none() {
            // The texture gets the rest of the opacity.
            let [r, g, b, _] = texture::as_glass(screen, factor);
            *number = [to_linear(r), to_linear(g), to_linear(b), a];
        }
        // What the opacity means, as a number: whether it has holes, and up to which opacity.
        let holes = match cover {
            Cover::Whole => (0, 0),
            Cover::Cut(least) => (1, least.to_bits()),
            _ => (2, 0),
        };
        let [a, b] = [color, through].map(|u| u.map(|u| u.picture));
        let key = (a, b, factor.to_bits(), holes, lie.look);
        let texture = if let Some(t) = self.glasses.get(&key) {
            t.clone()
        } else {
            let mut get = |index: Option<usize>, meaning| {
                index.map(|i| self.picture(i, meaning, data)).transpose()
            };
            let colors = if cover == Cover::Whole {
                Meaning::Solid
            } else {
                Meaning::Color
            };
            let (a, b) = (get(a, colors)?, get(b, Meaning::Plain)?);
            room([&a, &b], data)?;
            let texture = texture::glass(a.as_deref(), b.as_deref(), factor, cover, lie.look)?;
            let texture = texture.expect("there is a picture");
            self.glasses.insert(key, texture.clone());
            texture
        };
        let mut laid = Laid::new(texture);
        laid.rows = lie.rows;
        Ok(Some(laid))
    }

    /// Those that were made and have a name.
    pub fn named(&self, json: &Json) -> Vec<(String, Arc<Material>)> {
        let all = list(json, "materials").iter().zip(&self.made);
        let all = all.filter_map(|(j, made)| Some((text(j, "name"), made.as_ref()?)));
        let all = all.filter(|(name, _)| !name.is_empty());
        all.map(|(name, made)| (name.to_owned(), made.material.clone()))
            .collect()
    }

    /// The material with this number, or the usual one.
    pub fn material(&mut self, index: Option<usize>, data: &mut Data) -> Result<Made> {
        let json = data.json;
        let all = list(json, "materials");
        let index = index.unwrap_or(all.len());
        match self.made.get(index) {
            Some(Some(made)) => return Ok(made.clone()),
            Some(None) => {}
            None => return Err(Error::Damaged("a material isn't there")),
        }
        let j = all.get(index).unwrap_or(&Json::Null);
        let made = self.make(j, data)?;
        // Its textures stay. The pixels of all pictures together would take nearly as much.
        for info in infos(j) {
            let Some(i) = picture_of(json, info)? else {
                continue;
            };
            if let Some(uses) = self.uses.get_mut(i) {
                *uses -= 1;
                if *uses == 0 {
                    for (_, picture) in self.pictures.remove(&i).into_iter().flatten() {
                        data.left += picture.pixels.len() * 4;
                    }
                }
            }
        }
        self.made[index] = Some(made.clone());
        Ok(made)
    }

    fn make(&mut self, j: &Json, data: &mut Data) -> Result<Made> {
        let mut m = numbers_of(j);
        let mut uses = [None; 8];
        for (out, info) in uses.iter_mut().zip(infos(j)) {
            *out = using(data.json, info)?;
        }
        let [
            color,
            rough_metal,
            normal,
            occlusion,
            glow,
            through,
            coat,
            coat_roughness,
        ] = uses;

        // A normal and the roughness that lie differently don't fit into one texture. Then the mean roughness has to do.
        let rough_metal = match rough_metal {
            Some(other) if normal.is_some() && !same(normal, rough_metal) => {
                let mean = self.mean(other.picture, data)?;
                m.roughness *= mean[1];
                m.metal *= mean[2];
                None
            }
            other => other,
        };
        let glass = extension(j, "KHR_materials_transmission");
        let glass = glass.map_or(0.0, |t| number(t, "transmissionFactor", 0.0));
        let glass = (glass > 0.0).then(|| Glass {
            through,
            factor: glass.min(1.0),
            cover: m.cover,
        });
        if glass.is_some() {
            m.cover = Cover::Glass;
        }
        // These have no texture of their own here.
        for (number, other, channel) in [
            (&mut m.coat, coat, 0),
            (&mut m.coat_roughness, coat_roughness, 1),
        ] {
            if let Some(other) = other {
                *number *= self.mean(other.picture, data)?[channel];
            }
        }
        // Occlusion goes where there is room: next to the light, or in the place of an opacity that doesn't count, or
        // into a texture of its own. If the light has that one and lies differently, there is no occlusion.
        let in_glow = same(glow, occlusion);
        let in_color = !in_glow && m.cover == Cover::Whole && same(color, occlusion);
        let with_color = occlusion.filter(|_| in_color);
        let with_glow = occlusion.filter(|_| in_glow || glow.is_none() && !in_color);

        // Tangents follow the first places, so these are those of the normals.
        let first = normal
            .or(color)
            .or(uses[..6].iter().flatten().next().copied());
        let first = first.map_or(0, |u| u.lie.set);
        let second = uses[..6]
            .iter()
            .flatten()
            .map(|u| u.lie.set)
            .find(|&s| s != first);
        let sets = [first, second.unwrap_or(first)];

        m.textures = Textures {
            color: match glass {
                Some(glass) => self.glass(&glass, color, &mut m.color, data)?,
                None if m.cover == Cover::Whole => self.laid(SOLID, color, with_color, data)?,
                None => self.laid(COLOR, color, None, data)?,
            },
            relief: self.laid(RELIEF, normal, rough_metal, data)?,
            glow: self.laid(GLOW, glow, with_glow, data)?,
            color_has_occlusion: with_color.is_some(),
        };
        let own = [
            color.or(through),
            normal.or(rough_metal),
            glow.or(with_glow),
        ];
        let t = &mut m.textures;
        for (laid, own) in [&mut t.color, &mut t.relief, &mut t.glow]
            .into_iter()
            .zip(own)
        {
            if let (Some(laid), Some(own)) = (laid, own) {
                laid.second = own.lie.set == sets[1] && sets[0] != sets[1];
            }
        }
        Ok(Made {
            material: Arc::new(m),
            sets,
        })
    }
}

/// What a material says about its textures: color, roughness and metal, normals, occlusion, light, how much light goes
/// through, varnish, and how rough that is.
fn infos(m: &Json) -> [Option<&Json>; 8] {
    let pbr = object(m, "pbrMetallicRoughness");
    let of = |name, key| extension(m, name)?.get(key);
    [
        pbr.get("baseColorTexture"),
        pbr.get("metallicRoughnessTexture"),
        m.get("normalTexture"),
        m.get("occlusionTexture"),
        m.get("emissiveTexture"),
        of("KHR_materials_transmission", "transmissionTexture"),
        of("KHR_materials_clearcoat", "clearcoatTexture"),
        of("KHR_materials_clearcoat", "clearcoatRoughnessTexture"),
    ]
}

/// The number of the picture that a texture shows.
fn picture_of(json: &Json, info: Option<&Json>) -> Result<Option<usize>> {
    let Some(info) = info else { return Ok(None) };
    let index = whole_or(info, "index", usize::MAX)?;
    let Some(texture) = list(json, "textures").get(index) else {
        return Err(Error::Damaged("a texture isn't there"));
    };
    let other = extension(texture, "EXT_texture_webp").filter(|_| cfg!(feature = "webp"));
    match whole(other.unwrap_or(texture), "source")? {
        Some(picture) => Ok(Some(picture)),
        // Without a picture there is only one in a format that isn't known.
        None => Err(Error::Unsupported(
            "a texture that is neither PNG nor JPEG".into(),
        )),
    }
}

/// How a material uses a texture.
fn using(json: &Json, info: Option<&Json>) -> Result<Option<Use>> {
    let Some((picture, info)) = picture_of(json, info)?.zip(info) else {
        return Ok(None);
    };
    let texture = &list(json, "textures")[whole_or(info, "index", 0)?];
    let sampler = whole(texture, "sampler")?.and_then(|s| list(json, "samplers").get(s));
    let sampler = sampler.unwrap_or(&Json::Null);
    let edge = |key| {
        Ok(match whole_or(sampler, key, 10497)? {
            33071 => Edge::Hold,
            33648 => Edge::Mirror,
            _ => Edge::Repeat,
        })
    };
    let mut set = whole_or(info, "texCoord", 0)?;
    let mut rows = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
    if let Some(t) = extension(info, "KHR_texture_transform") {
        set = whole_or(t, "texCoord", set)?;
        let (sin, cos) = sin_cos(f64::from(number(t, "rotation", 0.0)).to_degrees());
        let (sin, cos) = (sin as f32, cos as f32);
        let [w, h] = numbers(t, "scale", [1.0; 2]);
        let [x, y] = numbers(t, "offset", [0.0; 2]);
        rows = [[cos * w, sin * h, x], [-sin * w, cos * h, y]];
    }
    Ok(Some(Use {
        picture,
        lie: Lie {
            look: Look {
                edges: [edge("wrapS")?, edge("wrapT")?],
                sharp: whole_or(sampler, "magFilter", 9729)? == 9728,
            },
            set,
            rows,
        },
    }))
}

/// A material without its textures.
fn numbers_of(j: &Json) -> Material {
    let pbr = object(j, "pbrMetallicRoughness");
    let of = |name: &str| extension(j, name).unwrap_or(&Json::Null);
    let cover = match text(j, "alphaMode") {
        "MASK" => Cover::Cut(number(j, "alphaCutoff", 0.5)),
        "BLEND" => Cover::Partly,
        _ => Cover::Whole,
    };
    let ior = number(of("KHR_materials_ior"), "ior", 1.5);
    let reflection = if ior > 0.0 {
        let k = (ior - 1.0) / (ior + 1.0);
        k * k
    } else {
        1.0
    };
    let coat = of("KHR_materials_clearcoat");
    let glow = number(
        of("KHR_materials_emissive_strength"),
        "emissiveStrength",
        1.0,
    );
    let glow = numbers(j, "emissiveFactor", [0.0; 3]).map(|v| v * glow);
    // What isn't lit has its color and nothing else. The light is for those who don't know the extension.
    let plain = extension(j, "KHR_materials_unlit").is_some();
    let glow = if plain { [0.0; 3] } else { glow };
    // With more than all of it, there would be less than no light.
    let part = |j: &Json, name: &str, or: f32| number(j, name, or).clamp(0.0, 1.0);
    Material {
        color: numbers(pbr, "baseColorFactor", [1.0; 4]),
        roughness: number(pbr, "roughnessFactor", 1.0),
        metal: number(pbr, "metallicFactor", 1.0),
        reflection: reflection * number(of("KHR_materials_specular"), "specularFactor", 1.0),
        coat: part(coat, "clearcoatFactor", 0.0),
        coat_roughness: part(coat, "clearcoatRoughnessFactor", 0.0),
        glow: glow.into(),
        relief: number(object(j, "normalTexture"), "scale", 1.0),
        occlusion: part(object(j, "occlusionTexture"), "strength", 1.0),
        cover,
        both_sides: flag(j, "doubleSided"),
        plain,
        casts_shadow: true,
        textures: Textures::default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Wide pictures are halved after they were decoded, so that little is kept of them, but each took its time.
    #[test]
    fn many_wide_pictures() {
        let wide = mosaic_image::encode_png(&mosaic_image::Pixels {
            width: 8192,
            height: 2,
            data: vec![255; 8192 * 2 * 4],
        });
        let json = Json::parse("{}").unwrap();
        let mut data = Data::new(&json, None, &mut |_| None, 0, 1 << 30).unwrap();
        data.passing = 8192 * 2 * 8 * 2;
        let mut surfaces = Surfaces::new(&json);
        surfaces.files = vec![wide.unwrap(); 3];
        let mut read = |i| {
            let picture = surfaces.picture(i, Meaning::Plain, &mut data);
            picture.map(|p| (p.width, p.height))
        };
        assert_eq!(read(0), Ok((4096, 1)));
        assert_eq!(read(1), Ok((4096, 1)));
        assert_eq!(read(2), Err(Error::TooLarge("a model")));
        // Those that are there already cost nothing.
        assert_eq!(read(1), Ok((4096, 1)));
    }

    /// Black and white are gray in linear light where they are colors, and not where they are only numbers.
    #[test]
    fn wide_pictures_by_what_they_mean() {
        let json = r#"{"images":[{"uri":"a"}],"textures":[{"source":0}],"materials":[{"emissiveTexture":{"index":0},
            "pbrMetallicRoughness":{"baseColorTexture":{"index":0},"metallicRoughnessTexture":{"index":0}}}]}"#;
        let json = Json::parse(json).unwrap();
        let stripes = mosaic_image::encode_png(&mosaic_image::Pixels {
            width: 8192,
            height: 1,
            data: [0, 0, 0, 255, 255, 255, 255, 255].repeat(4096),
        });
        let stripes = stripes.unwrap();
        let mut data = Data::new(&json, None, &mut |_| None, 0, 1 << 30).unwrap();
        let mut surfaces = Surfaces::new(&json);
        let mut file = |_: &str| Some(stripes.clone());
        surfaces.fetch(&mut data, &mut file).unwrap();
        let made = surfaces.material(Some(0), &mut data).unwrap();
        let t = &made.material.textures;
        let first = |laid: &Option<Laid>| laid.as_ref().unwrap().texture.levels[0].pixels[0];
        assert_eq!(first(&t.color), [188, 188, 188, 255]);
        assert_eq!(first(&t.glow)[..3], [188; 3]);
        assert_eq!(first(&t.relief), [128; 4]);
    }

    /// What is transparent in a picture counts for something opaque like the rest of it.
    #[test]
    fn opacity_that_does_not_count() {
        let json = r#"{"images":[{"uri":"a"}],"textures":[{"source":0}],"materials":[
            {"pbrMetallicRoughness":{"baseColorTexture":{"index":0}}},
            {"pbrMetallicRoughness":{"baseColorTexture":{"index":0}},"alphaMode":"MASK"}]}"#;
        let json = Json::parse(json).unwrap();
        let hidden = mosaic_image::encode_png(&mosaic_image::Pixels {
            width: 2,
            height: 1,
            data: vec![255, 0, 0, 0, 0, 0, 255, 255],
        });
        let hidden = hidden.unwrap();
        let mut data = Data::new(&json, None, &mut |_| None, 0, 1 << 30).unwrap();
        let mut surfaces = Surfaces::new(&json);
        let mut file = |_: &str| Some(hidden.clone());
        surfaces.fetch(&mut data, &mut file).unwrap();
        for (i, right) in [[188, 0, 188], [0, 0, 255]].into_iter().enumerate() {
            let made = surfaces.material(Some(i), &mut data).unwrap();
            let color = made.material.textures.color.as_ref().unwrap();
            let [r, g, b, _] = color.texture.levels[1].pixels[0];
            assert_eq!([r, g, b], right);
            // Its pixels stay as long as another material needs them.
            assert_eq!(surfaces.pictures.len(), 1 - i);
        }
    }

    /// There has to be room for all textures and one more picture, but not for all pictures.
    #[test]
    fn pictures_go_when_textures_are_there() {
        let list = |item: &dyn Fn(usize) -> String| (0..10).map(item).collect::<Vec<_>>().join(",");
        let json = format!(
            r#"{{"images":[{}],"textures":[{}],"materials":[{}]}}"#,
            list(&|i| format!(r#"{{"uri":"{i}"}}"#)),
            list(&|i| format!(r#"{{"source":{i}}}"#)),
            list(&|i| format!(r#"{{"emissiveTexture":{{"index":{i}}}}}"#)),
        );
        let json = Json::parse(&json).unwrap();
        let picture = mosaic_image::encode_png(&mosaic_image::Pixels {
            width: 64,
            height: 64,
            data: vec![255; 64 * 64 * 4],
        });
        let picture = picture.unwrap();
        let mut data = Data::new(&json, None, &mut |_| None, 0, 1 << 30).unwrap();
        let mut surfaces = Surfaces::new(&json);
        surfaces
            .fetch(&mut data, &mut |_| Some(picture.clone()))
            .unwrap();
        // A texture takes at most 6 bytes for each pixel, and a picture 8 while it is decoded.
        data.left = 64 * 64 * (10 * 6 + 8);
        for i in 0..10 {
            assert!(surfaces.material(Some(i), &mut data).is_ok(), "{i}");
        }
        assert_eq!(data.left, 64 * 64 * 8);
    }
}
