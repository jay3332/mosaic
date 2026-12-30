//! What a file says about itself, without making meshes and pictures of it.

use mosaic_base::json::Json;

use super::data::{Data, Result, extension, finite, flag, list, object, text, whole, whole_or};
use super::{Opened, Tree, open, place};
use crate::Error;
use crate::math::{Bounds, Matrix, Vec3};

/// What is in a model: its names, and how large it is.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct About {
    /// The names of its movements, and how many seconds each takes.
    pub clips: Vec<(String, f32)>,
    /// The names of its materials.
    pub materials: Vec<String>,
    /// The names of its nodes.
    pub parts: Vec<String>,
    /// The box around it while nothing in it moves. Around what a skeleton bends, there is room for the whole of it at each
    /// of its bones.
    pub bounds: Bounds,
    /// How many triangles are painted, each as often as it is shown.
    pub triangles: usize,
}

/// Numbers of a file, which are only read if it doesn't say how large they are.
struct Numbers<'a> {
    opened: &'a Opened<'a>,
    data: Option<Data<'a>>,
}

impl About {
    /// Reads it from a file in the format glTF 2.0 that is complete by itself: `.glb`.
    ///
    /// # Errors
    /// The same as [`Model::from_glb`](crate::Model::from_glb) for the text of the file. What is wrong in its meshes and
    /// pictures isn't found.
    pub fn of(bytes: &[u8], most: usize) -> std::result::Result<Self, Error> {
        let opened = open(bytes, most)?;
        let json = &opened.json;
        if bytes.len() > most {
            return Err(Error::TooLarge("a model"));
        }
        let mut numbers = Numbers {
            opened: &opened,
            data: None,
        };
        let mut meshes = Vec::new();
        for mesh in list(json, "meshes") {
            meshes.push(numbers.mesh(mesh)?);
        }
        let mut clips: Vec<(String, f32)> = Vec::new();
        for clip in list(json, "animations") {
            let mut length = 0.0_f32;
            for sampler in list(clip, "samplers") {
                let times = whole_or(sampler, "input", usize::MAX)?;
                length = length.max(numbers.sides::<1>(times)?[1][0]);
            }
            clips.push((text(clip, "name").into(), length));
        }
        let mut out = Self {
            clips,
            materials: names(list(json, "materials")),
            ..Self::default()
        };
        let all = list(json, "nodes");
        let tree = Tree::of(json)?;
        let mut worlds: Vec<Matrix> = Vec::with_capacity(all.len());
        let mut places = vec![0; all.len()];
        let mut bent = Vec::new();
        for (at, &(index, parent)) in tree.order.iter().enumerate() {
            let j = &all[index];
            let own = place(j).matrix();
            let world = parent.map_or(own, |p| worlds[p as usize] * own);
            worlds.push(world);
            places[index] = at;
            let name = text(j, "name");
            if !name.is_empty() {
                out.parts.push(name.into());
            }
            let Some(mesh) = whole(j, "mesh")?.filter(|_| tree.visible[at]) else {
                continue;
            };
            let Some(&(bounds, triangles)) = meshes.get(mesh) else {
                return Err(Error::Damaged("a mesh isn't there"));
            };
            let mut copies = 1;
            if let Some(many) = extension(j, "EXT_mesh_gpu_instancing") {
                let data = numbers.data()?;
                let places = super::instances(data, object(many, "attributes"))?;
                copies = places.len();
                for own in &places {
                    let around = bounds.transformed(&(world * own.matrix()));
                    out.bounds = out.bounds.union(around);
                }
            } else if let Some(skin) = whole(j, "skin")? {
                bent.push((skin, bounds));
            } else {
                out.bounds = out.bounds.union(bounds.transformed(&world));
            }
            out.triangles = out
                .triangles
                .saturating_add(triangles.saturating_mul(copies));
        }
        for (skin, bounds) in bent {
            for bone in numbers.bones(skin, &worlds, &places)? {
                out.bounds = out.bounds.union(bounds.transformed(&bone));
            }
        }
        // Looking for one goes from the first to the last, so the first one with a name counts.
        let mut seen = std::collections::HashSet::new();
        out.parts.retain(|name| seen.insert(name.clone()));
        seen.clear();
        let is_named = |(name, _): &(String, f32)| !name.is_empty() && seen.insert(name.clone());
        out.clips.retain(is_named);
        Ok(out)
    }

    /// Its width, height and depth.
    pub fn size(&self) -> Vec3 {
        if self.bounds.is_empty() {
            return Vec3::ZERO;
        }
        self.bounds.max - self.bounds.min
    }
}

/// The names of some things in their order, each once.
fn names(all: &[Json]) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    let names = all.iter().map(|j| text(j, "name"));
    let names = names.filter(|name| !name.is_empty() && seen.insert(*name));
    names.map(str::to_owned).collect()
}

impl<'a> Numbers<'a> {
    fn data(&mut self) -> Result<&mut Data<'a>> {
        if self.data.is_none() {
            self.data = Some(self.opened.data(&mut |_| None)?);
        }
        Ok(self.data.as_mut().expect("it was made"))
    }

    /// The box around a mesh, and how many triangles it has.
    fn mesh(&mut self, mesh: &Json) -> Result<(Bounds, usize)> {
        let json = &self.opened.json;
        let count = |list_index: usize| {
            let numbers = list(json, "accessors").get(list_index);
            numbers.map_or(Ok(0), |j| whole_or(j, "count", 0))
        };
        let (mut bounds, mut triangles) = (Bounds::EMPTY, 0_usize);
        for j in list(mesh, "primitives") {
            let mode = whole_or(j, "mode", 4)?;
            let Some(positions) = whole(object(j, "attributes"), "POSITION")? else {
                continue;
            };
            if !(4..=6).contains(&mode) {
                continue;
            }
            let corners = count(whole(j, "indices")?.unwrap_or(positions))?;
            triangles = triangles.saturating_add(match mode {
                4 => corners / 3,
                _ => corners.saturating_sub(2),
            });
            let [min, max] = self.sides::<3>(positions)?.map(Vec3::from);
            bounds = bounds.union(Bounds { min, max });
        }
        Ok((bounds, triangles))
    }

    /// The matrices of the bones of a skeleton, where they are by themselves.
    fn bones(&mut self, skin: usize, worlds: &[Matrix], places: &[usize]) -> Result<Vec<Matrix>> {
        let Some(j) = list(&self.opened.json, "skins").get(skin) else {
            return Err(Error::Damaged("a node uses a skeleton that isn't there"));
        };
        let back = match whole(j, "inverseBindMatrices")? {
            Some(index) => self.data()?.numbers::<16>(index)?,
            None => Vec::new(),
        };
        let mut out = Vec::new();
        for (i, bone) in list(j, "joints").iter().enumerate() {
            let bone = bone.as_i64().and_then(|b| usize::try_from(b).ok());
            let world = bone.and_then(|b| worlds.get(*places.get(b)?));
            let Some(world) = world else {
                return Err(Error::Damaged("a skeleton has the wrong bones"));
            };
            let back = back.get(i).map_or(Matrix::IDENTITY, super::matrix);
            out.push(*world * back);
        }
        Ok(out)
    }

    /// The smallest and the largest of some numbers. Files have to say it for places and times, but not all do.
    fn sides<const N: usize>(&mut self, index: usize) -> Result<[[f32; N]; 2]> {
        let Some(j) = list(&self.opened.json, "accessors").get(index) else {
            return Err(Error::Damaged("a list isn't there"));
        };
        let said = ["min", "max"].map(|key| {
            let all: Vec<f32> = list(j, key).iter().filter_map(finite).collect();
            <[f32; N]>::try_from(all).ok()
        });
        if let [Some(min), Some(max)] = said {
            // Whole numbers that stand for parts of 1 are told as they are in the list.
            let whole = match whole_or(j, "componentType", 0)? {
                _ if !flag(j, "normalized") => 1.0,
                5120 => 127.0,
                5121 => 255.0,
                5122 => 32767.0,
                5123 => 65535.0,
                _ => 1.0,
            };
            return Ok([min, max].map(|side| side.map(|v| (v / whole).max(-limit(whole)))));
        }
        let all = self.data()?.numbers::<N>(index)?;
        let mut sides = [[f32::INFINITY; N], [f32::NEG_INFINITY; N]];
        for one in all {
            for i in 0..N {
                sides[0][i] = sides[0][i].min(one[i]);
                sides[1][i] = sides[1][i].max(one[i]);
            }
        }
        if sides[0][0] > sides[1][0] {
            sides = [[0.0; N]; 2];
        }
        Ok(sides)
    }
}

/// How far numbers can go: parts of 1 not beyond -1.
const fn limit(whole: f32) -> f32 {
    if whole == 1.0 { f32::INFINITY } else { 1.0 }
}
